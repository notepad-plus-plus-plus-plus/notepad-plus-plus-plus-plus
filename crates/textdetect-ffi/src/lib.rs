//! `textdetect-ffi` — the shared C-ABI implementation layer of TextDetect.
//!
//! This rlib contains everything the native libraries need at the FFI
//! boundary: the opaque detector handle, C-string interning, defensive
//! null handling and panic containment. It declares **no** exported
//! symbols of its own; the `#[no_mangle]` entry points live in the two
//! thin wrapper crates that link it:
//!
//! * [`textdetect-capi`](https://github.com/notepad-plus-plus-plus-plus/TextDetect)
//!   builds `libtextdetect` (`libtextdetect.so.0` / `textdetect.dll`),
//!   the primary native library exporting the `textdetect_*` C API and,
//!   for convenience, the `uchardet_*` compatibility symbols.
//! * `uchardet-compat` builds `libuchardet`
//!   (`libuchardet.so.0` / `uchardet.dll`), the drop-in replacement for
//!   upstream uchardet exporting exactly its twelve public symbols.
//!
//! Both libraries are the same engine behind the same implementation —
//! there are not two competing detectors.
//!
//! # Safety model
//!
//! The detection engine (`textdetect`) is `#![forbid(unsafe_code)]` and
//! is reused unmodified. This crate is one of only three places in the
//! workspace where `unsafe` appears (with the two wrapper crates), and
//! it is limited to the FFI boundary:
//!
//! * dereferencing the opaque handle returned by [`alloc_handle`];
//! * reading the caller's `data` / `language` buffers;
//! * handing out pointers to NUL-terminated name strings.
//!
//! Every entry point catches Rust panics before they can unwind across
//! the C boundary; a caught panic yields the function's documented
//! failure value (upstream cannot panic — this is defense in depth).
//!
//! # Ownership and lifetime rules (identical for both native APIs)
//!
//! * [`alloc_handle`] allocates the detector; [`free_handle`] frees it.
//!   Exactly one owner: the C caller.
//! * Strings returned by the encoding/language getters are owned by the
//!   detector and remain valid **until the next mutating call**
//!   (feeding data with `len > 0`, finishing, resetting, or a weighting
//!   call) or [`free_handle`]. Copy them if you need them longer.
//!   (This is at least as strict as upstream uchardet, whose returned
//!   `strdup`ed buffers can additionally be released by a
//!   higher-confidence re-report.)
//! * Language getters return `NULL` for candidates without a language
//!   (e.g. UTF-8) and for out-of-range indices; encoding getters return
//!   a pointer to an empty string for out-of-range indices; confidence
//!   getters return `0.0`.
//!
//! # Defensive null handling (documented divergence)
//!
//! Upstream uchardet dereferences the handle unconditionally, so
//! passing `NULL` is undefined behaviour there. TextDetect instead
//! defines it:
//!
//! * [`free_handle`] on `NULL` is a no-op (identical to upstream).
//! * All other functions accept `NULL` handles as no-ops / empty
//!   results, and feeding data with a `NULL` pointer and `len > 0`
//!   returns failure (`1`) without reading the buffer.
//! * A zero-length feed returns `0` without touching the handle or the
//!   data pointer — exactly like upstream.
//!
//! # Threading
//!
//! Distinct handles are fully independent and may be used from
//! different threads simultaneously. A single handle must not be used
//! concurrently from multiple threads (upstream makes the same
//! requirement implicitly; it has no synchronization either).
//!
//! # Behavioural notes
//!
//! * Candidate semantics, ordering, weighting, reset behaviour and the
//!   "weighed list survives reset" upstream quirk are inherited from
//!   the certified `textdetect` engine (see
//!   `docs/parity-certification.md`) and are bit-exact with upstream
//!   wherever upstream behaviour is defined.
//! * Inputs longer than `u32::MAX` bytes are processed in full;
//!   upstream truncates the length to 32 bits (documented improvement).
//! * A language name that is not valid UTF-8 is converted lossily; it
//!   can never match a detected language name, but — like upstream —
//!   it still activates language weighting mode.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_float, c_int};

use textdetect::Detector;

/// One cached candidate: pointers into `Handle::interned` (or NULL for
/// a missing language) plus the confidence value.
struct SnapshotEntry {
    encoding: *const c_char,
    language: *const c_char,
    confidence: f32,
}

/// Representation behind the opaque C handle. Besides the certified
/// [`Detector`], it owns the C-string cache:
///
/// * `interned` maps every distinct `&'static str` name the detector
///   has ever emitted to one NUL-terminated copy. `CString` owns a
///   stable heap buffer, so the pointers handed to C stay valid for
///   the lifetime of the handle (the map only ever grows, and moving a
///   `CString` never moves its buffer).
/// * `snapshot` mirrors the *effective* candidate list (weighed list
///   when weights are active, plain list otherwise) so that the getter
///   functions perform no allocation and no mutation.
pub struct Handle {
    det: Detector,
    interned: HashMap<&'static str, CString>,
    snapshot: Vec<SnapshotEntry>,
}

impl Handle {
    fn new() -> Self {
        Handle {
            det: Detector::new(),
            interned: HashMap::new(),
            snapshot: Vec::new(),
        }
    }

    /// Interns a name: returns a pointer to a NUL-terminated copy that
    /// stays valid as long as the handle lives.
    fn intern(&mut self, name: &'static str) -> *const c_char {
        if let Some(c) = self.interned.get(name) {
            return c.as_ptr().cast();
        }
        // Encoding/language names never contain interior NUL bytes.
        let c = CString::new(name).unwrap_or_default();
        let ptr = c.as_ptr().cast();
        self.interned.insert(name, c);
        ptr
    }

    /// Rebuilds the candidate snapshot after a mutating call.
    ///
    /// The effective list is enumerated exactly the way the getters
    /// resolve candidates: the weighed list when weights are active
    /// and the plain list otherwise, with `""` past the end. This also
    /// reproduces upstream's observable quirk that, after a reset with
    /// weights active, the stale weighed entries remain readable
    /// (upstream returns dangling pointers there; the safe engine
    /// returns the same logical values without undefined behaviour).
    fn refresh(&mut self) {
        self.snapshot.clear();
        // `Candidate` is `Copy`; copy the effective list out first so
        // interning can mutate the handle while iterating.
        let cands: Vec<textdetect::Candidate> = self
            .det
            .candidates()
            .iter()
            .copied()
            .take(MAX_SNAPSHOT)
            .collect();
        for cand in cands {
            let entry = SnapshotEntry {
                encoding: self.intern(cand.encoding),
                language: cand
                    .language
                    .map(|l| self.intern(l))
                    .unwrap_or(std::ptr::null()),
                confidence: cand.confidence,
            };
            self.snapshot.push(entry);
        }
    }
}

/// The static empty string returned for "no encoding".
static EMPTY_NAME: &[u8] = b"\0";

/// The static version string returned by [`version`].
static VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();

/// Upper bound when rebuilding the candidate snapshot; real candidate
/// lists never exceed a few dozen entries.
const MAX_SNAPSHOT: usize = 4096;

/// Runs `f`, converting an escaping panic into the function's
/// documented failure value. Panics never legitimately occur in the
/// engine (fuzz-verified); this guard only ensures that even a future
/// regression cannot abort a C host process through unwinding.
fn catch_panics<R>(default: R, f: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => default,
    }
}

/// Null-handle-safe dispatch: `NULL` yields `default`; otherwise `f`
/// runs on the live handle.
///
/// # Safety (caller = the wrapper crates only)
///
/// `h` must be `NULL` or a handle returned by [`alloc_handle`] that
/// has not been passed to [`free_handle`]; concurrent calls on the
/// same handle are a data race (same contract as upstream).
unsafe fn with_handle<R>(h: *mut Handle, default: R, f: impl FnOnce(&mut Handle) -> R) -> R {
    if h.is_null() {
        return default;
    }
    catch_panics(default, move || {
        // Safety: non-null live handle per the contract above.
        let handle = unsafe { &mut *h };
        f(handle)
    })
}

/// Allocates a detector handle for a C caller; pair with exactly one
/// [`free_handle`]. Allocation failure aborts the process (the Rust
/// allocator does not return null), matching upstream's terminating
/// `new`.
pub fn alloc_handle() -> *mut Handle {
    catch_panics(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(Handle::new()))
    })
}

/// Frees a detector handle. `NULL` is a no-op, like upstream.
///
/// Using the handle afterwards is undefined behaviour (as upstream).
///
/// # Safety
///
/// `h` must be `NULL` or a live handle from [`alloc_handle`] that has
/// not been freed yet; this must not race with any other use.
pub unsafe fn free_handle(h: *mut Handle) {
    if h.is_null() {
        return;
    }
    catch_panics((), || {
        // Safety: non-null live handle; this is exactly one
        // `free_handle` call for one `alloc_handle`.
        unsafe { drop(Box::from_raw(h)) };
    });
}

/// Feeds `len` bytes from `data` to the detector.
///
/// Returns `0` on success and `1` on failure. A zero length is a no-op
/// that returns `0` without touching the handle or `data` (upstream
/// issue #10). A `NULL` handle or `NULL` data with `len > 0` returns
/// `1` (upstream dereferences them — undefined behaviour; this is the
/// documented safe result). The buffer is copied conceptually during
/// the call only; it may be freed immediately afterwards.
///
/// Inputs longer than `u32::MAX` bytes are processed in full (upstream
/// truncates the length to 32 bits).
///
/// # Safety
///
/// `data` must be `NULL` or point to at least `len` readable,
/// initialized bytes, as the C calling convention guarantees for
/// well-formed callers.
pub unsafe fn feed(h: *mut Handle, data: *const u8, len: usize) -> c_int {
    if len == 0 {
        return 0;
    }
    if h.is_null() || data.is_null() {
        return 1;
    }
    unsafe {
        with_handle(h, 1, |handle| {
            // Safety: `data` points to `len` readable, initialized
            // bytes per the C contract; the slice is not retained
            // after the call.
            let bytes = std::slice::from_raw_parts(data, len);
            handle.det.feed(bytes);
            // No snapshot refresh: candidates only change when the
            // input is finished, on reset, and in the weighing calls.
            0
        })
    }
}

/// Notifies the detector that all data has been fed; results become
/// available through the getters.
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn finish(h: *mut Handle) {
    unsafe {
        with_handle(h, (), |handle| {
            handle.det.finish();
            handle.refresh();
        });
    }
}

/// Resets the detector for reuse. Language weights survive a reset,
/// like upstream (and, like upstream, the weighed candidate list from
/// before the reset remains observable until new data arrives).
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn reset(h: *mut Handle) {
    unsafe {
        with_handle(h, (), |handle| {
            handle.det.reset();
            handle.refresh();
        });
    }
}

/// Returns the number of reported candidates of the unweighed list
/// (identical to the weighed list length while weights are active).
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn n_candidates(h: *const Handle) -> usize {
    unsafe { with_handle(h.cast_mut(), 0, |handle| handle.det.n_candidates()) }
}

/// Returns the confidence of candidate `index`, or `0.0` when out of
/// range.
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn confidence(h: *const Handle, index: usize) -> c_float {
    unsafe {
        with_handle(h.cast_mut(), 0.0, |handle| {
            handle.snapshot.get(index).map_or(0.0, |e| e.confidence)
        })
    }
}

/// Returns the encoding name of candidate `index`, or an empty string
/// when out of range. The string is owned by the detector (see the
/// crate docs for its lifetime).
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn encoding(h: *const Handle, index: usize) -> *const c_char {
    unsafe {
        with_handle(h.cast_mut(), EMPTY_NAME.as_ptr().cast(), |handle| {
            handle
                .snapshot
                .get(index)
                .map_or(EMPTY_NAME.as_ptr().cast(), |e| e.encoding)
        })
    }
}

/// Returns the language of candidate `index`, or `NULL` when the
/// candidate has no language or the index is out of range.
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn language(h: *const Handle, index: usize) -> *const c_char {
    unsafe {
        with_handle(h.cast_mut(), std::ptr::null(), |handle| {
            handle
                .snapshot
                .get(index)
                .map_or(std::ptr::null(), |e| e.language)
        })
    }
}

/// Weights a language: matching candidates get their confidence
/// multiplied by `weight` for ranking. `language` is a NUL-terminated
/// string; `NULL` is a no-op (upstream would construct a `std::string`
/// from it — undefined behaviour).
///
/// Calling this activates weighed mode even for unknown or invalid
/// language names, exactly like upstream.
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]);
/// `language` must be `NULL` or a valid NUL-terminated C string.
pub unsafe fn weigh_language(h: *mut Handle, language: *const c_char, weight: c_float) {
    if language.is_null() {
        return;
    }
    unsafe {
        with_handle(h, (), |handle| {
            // Safety: `language` points to a NUL-terminated C string.
            let name = CStr::from_ptr(language);
            // Byte strings that are not UTF-8 can never equal a
            // detected (ASCII) language name; the placeholder keeps
            // upstream's observable behaviour of activating weighed
            // mode without ever matching a candidate.
            let name = name.to_str().unwrap_or("\u{FFFD}");
            handle.det.weigh_language(name, weight);
            handle.refresh();
        });
    }
}

/// Sets the default weight applied to candidates whose language has no
/// explicit weight (and to language-less candidates).
///
/// # Safety
///
/// `h` must be `NULL` or a live handle (see [`free_handle`]).
pub unsafe fn set_default_weight(h: *mut Handle, weight: c_float) {
    unsafe {
        with_handle(h, (), |handle| {
            handle.det.set_default_weight(weight);
            handle.refresh();
        });
    }
}

/// Returns the TextDetect library version as a NUL-terminated string
/// (e.g. `"0.1.0"`). The string is static and valid for the lifetime
/// of the process.
pub fn version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cstr<'a>(p: *const c_char) -> std::borrow::Cow<'a, str> {
        unsafe { CStr::from_ptr(p) }.to_string_lossy()
    }

    fn feed_bytes(h: *mut Handle, data: &[u8]) -> c_int {
        // Safety: test helper — `data` is a valid slice.
        unsafe { feed(h, data.as_ptr().cast(), data.len()) }
    }

    const RUSSIAN: &[u8] =
        "Утро в маленьком портовом городе начиналось тихо. Рыбаки проверяли сети, чинили лодки и спорили."
            .as_bytes();

    #[test]
    fn null_handle_is_safe_everywhere() {
        assert!(!unsafe { encoding(std::ptr::null(), 0) }.is_null());
        assert_eq!(cstr(unsafe { encoding(std::ptr::null(), 0) }), "");
        assert_eq!(unsafe { n_candidates(std::ptr::null()) }, 0);
        assert_eq!(unsafe { confidence(std::ptr::null(), 0) }, 0.0);
        assert!(unsafe { language(std::ptr::null(), 0) }.is_null());
        // Zero length never touches the handle, like upstream.
        // Safety: null pointers, deliberately, to test the defensive path.
        assert_eq!(
            unsafe { feed(std::ptr::null_mut(), std::ptr::null(), 0) },
            0
        );
        assert_eq!(
            unsafe { feed(std::ptr::null_mut(), std::ptr::null(), 8) },
            1
        );
        // Safety: null handles, deliberately.
        unsafe {
            finish(std::ptr::null_mut());
            reset(std::ptr::null_mut());
            weigh_language(std::ptr::null_mut(), std::ptr::null(), 1.0);
            set_default_weight(std::ptr::null_mut(), 1.0);
            free_handle(std::ptr::null_mut());
        }
    }

    #[test]
    fn null_data_with_positive_length_fails() {
        let ud = alloc_handle();
        // Safety: null data pointer, deliberately.
        assert_eq!(unsafe { feed(ud, std::ptr::null(), 4) }, 1);
        // Safety: live handle.
        unsafe { finish(ud) };
        // No data was consumed: no candidates.
        assert_eq!(unsafe { n_candidates(ud) }, 0);
        // Safety: live handle.
        unsafe { free_handle(ud) };
    }

    #[test]
    fn basic_detection_lifecycle() {
        let ud = alloc_handle();
        assert_eq!(unsafe { n_candidates(ud) }, 0);
        assert_eq!(cstr(unsafe { encoding(ud, 0) }), "");
        assert_eq!(feed_bytes(ud, b"\xEF\xBB\xBFhello world"), 0);
        // Safety: live handle.
        unsafe { finish(ud) };
        assert_eq!(cstr(unsafe { encoding(ud, 0) }), "UTF-8");
        assert!((unsafe { confidence(ud, 0) } - 0.99).abs() < 1e-6);
        assert_eq!(cstr(unsafe { encoding(ud, 0) }), "UTF-8");
        // UTF-8 candidates have no language: NULL, per upstream.
        assert!(unsafe { language(ud, 0) }.is_null());
        // Out-of-range access.
        assert_eq!(cstr(unsafe { encoding(ud, 999) }), "");
        assert_eq!(unsafe { confidence(ud, 999) }, 0.0);
        assert!(unsafe { language(ud, 999) }.is_null());
        // Safety: live handle.
        unsafe { free_handle(ud) };
    }

    #[test]
    fn empty_input_reports_nothing() {
        let ud = alloc_handle();
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            assert_eq!(n_candidates(ud), 0);
            assert_eq!(cstr(encoding(ud, 0)), "");
            free_handle(ud);
        }
    }

    #[test]
    fn zero_length_feed_is_noop() {
        let ud = alloc_handle();
        assert_eq!(feed_bytes(ud, b""), 0);
        // The BOM window is still armed after an empty feed.
        assert_eq!(feed_bytes(ud, b"\xEF\xBB\xBF"), 0);
        assert_eq!(feed_bytes(ud, b"x"), 0);
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
            free_handle(ud);
        }
    }

    #[test]
    fn language_candidate_and_weighting() {
        let ud = alloc_handle();
        assert_eq!(feed_bytes(ud, RUSSIAN), 0);
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            assert!(n_candidates(ud) >= 1);
            assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
            assert!(!language(ud, 0).is_null());
            let plain = confidence(ud, 0);
            let n = n_candidates(ud);

            // Down-weight Russian: the confidence must drop.
            let name = b"ru\0";
            weigh_language(ud, name.as_ptr().cast(), 0.01);
            let weighed = confidence(ud, 0);
            assert!(weighed < plain);
            // n_candidates is unaffected by weighing.
            assert_eq!(n_candidates(ud), n);
            free_handle(ud);
        }
    }

    #[test]
    fn reset_clears_results_but_keeps_weights() {
        let ud = alloc_handle();
        let name = b"ru\0";
        // Safety: live handle throughout; `name` is NUL-terminated.
        unsafe {
            weigh_language(ud, name.as_ptr().cast(), 0.01);
            assert_eq!(feed_bytes(ud, RUSSIAN), 0);
            finish(ud);
            assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
            reset(ud);
            assert_eq!(n_candidates(ud), 0);
            // Upstream quirk: with weights active the stale weighed
            // list stays observable after reset (upstream hands out
            // pointers into freed memory; the safe engine returns the
            // same values).
            assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
            // Weights survive: the second run is still down-weighted.
            assert_eq!(feed_bytes(ud, RUSSIAN), 0);
            finish(ud);
            let conf = confidence(ud, 0);
            assert!(conf > 0.0 && conf < 0.99);
            free_handle(ud);
        }
    }

    #[test]
    fn default_weight_alone_does_not_switch_to_weighed_list() {
        // Upstream quirk: set_default_weight alone (no weigh_language)
        // never activates the weighed getters.
        let ud = alloc_handle();
        // Safety: live handle throughout.
        unsafe {
            set_default_weight(ud, 0.5);
            assert_eq!(feed_bytes(ud, b"\xEF\xBB\xBFhello"), 0);
            finish(ud);
            // Confidence is the raw 0.99, not 0.99 * 0.5.
            assert!((confidence(ud, 0) - 0.99).abs() < 1e-6);
            free_handle(ud);
        }
    }

    #[test]
    fn invalid_utf8_language_name_activates_weighing() {
        // Upstream stores arbitrary bytes in the weights map; any entry
        // flips the getters to the weighed list. A non-UTF-8 name can
        // never match, but must still activate weighing.
        let ud = alloc_handle();
        let bad = b"\xFF\xFE\0";
        // Safety: live handle; `bad` is NUL-terminated (invalid UTF-8
        // body).
        unsafe {
            weigh_language(ud, bad.as_ptr().cast(), 1.0);
            set_default_weight(ud, 0.5);
            assert_eq!(feed_bytes(ud, b"\xEF\xBB\xBFhello"), 0);
            finish(ud);
            // Weighed mode active: 0.99 * 0.5.
            assert!((confidence(ud, 0) - 0.495).abs() < 1e-6);
            free_handle(ud);
        }
    }

    #[test]
    fn multiple_independent_handles() {
        let a = alloc_handle();
        let b = alloc_handle();
        assert_eq!(feed_bytes(a, b"\xEF\xBB\xBFutf8 text"), 0);
        assert_eq!(feed_bytes(b, b"plain ascii text"), 0);
        // Safety: live handles.
        unsafe {
            finish(a);
            finish(b);
            assert_eq!(cstr(encoding(a, 0)), "UTF-8");
            assert_eq!(cstr(encoding(b, 0)), "ASCII");
            free_handle(a);
            free_handle(b);
        }
    }

    #[test]
    fn repeated_create_use_destroy_cycles() {
        for _ in 0..2000 {
            let ud = alloc_handle();
            assert_eq!(feed_bytes(ud, RUSSIAN), 0);
            // Safety: live handle throughout.
            unsafe {
                finish(ud);
                assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
                reset(ud);
                assert_eq!(feed_bytes(ud, b"\xEF\xBB\xBFx"), 0);
                finish(ud);
                assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
                free_handle(ud);
            }
        }
    }

    #[test]
    fn separate_threads_with_separate_handles() {
        let mut handles = Vec::new();
        for _ in 0..4 {
            handles.push(std::thread::spawn(|| {
                let ud = alloc_handle();
                for _ in 0..50 {
                    assert_eq!(feed_bytes(ud, RUSSIAN), 0);
                    // Safety: live handle owned by this thread only.
                    unsafe {
                        finish(ud);
                        assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
                        reset(ud);
                    }
                }
                // Safety: final free.
                unsafe { free_handle(ud) };
            }));
        }
        for h in handles {
            h.join().expect("thread must not panic");
        }
    }

    #[test]
    fn large_single_feed() {
        let ud = alloc_handle();
        let big = vec![b'a'; 8 * 1024 * 1024];
        assert_eq!(feed_bytes(ud, &big), 0);
        // Safety: live handle.
        unsafe {
            finish(ud);
            assert_eq!(cstr(encoding(ud, 0)), "ASCII");
            free_handle(ud);
        }
    }

    #[test]
    fn double_finish_is_idempotent_for_results() {
        let ud = alloc_handle();
        assert_eq!(feed_bytes(ud, b"\xEF\xBB\xBFhello"), 0);
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            finish(ud);
            assert_eq!(cstr(encoding(ud, 0)), "UTF-8");
            free_handle(ud);
        }
    }

    #[test]
    fn candidate_ordering_is_descending() {
        let ud = alloc_handle();
        assert_eq!(feed_bytes(ud, RUSSIAN), 0);
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            let n = n_candidates(ud);
            assert!(n >= 2, "expected several candidates, got {n}");
            let mut prev = f32::INFINITY;
            for i in 0..n {
                let c = confidence(ud, i);
                assert!(c <= prev, "candidate {i} out of order: {c} after {prev}");
                assert!((0.0..=1.0).contains(&c), "confidence {c} out of range");
                prev = c;
            }
            free_handle(ud);
        }
    }

    #[test]
    fn caught_panic_yields_default() {
        assert_eq!(catch_panics(7, || panic!("boom")), 7);
    }

    #[test]
    fn string_pointers_stable_between_queries() {
        let ud = alloc_handle();
        assert_eq!(feed_bytes(ud, RUSSIAN), 0);
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            let p1 = encoding(ud, 0);
            let p2 = encoding(ud, 0);
            assert_eq!(p1, p2, "repeated queries must not reallocate");
            let n = n_candidates(ud);
            for i in 0..n {
                let _ = cstr(encoding(ud, i));
            }
            free_handle(ud);
        }
    }

    #[test]
    fn version_string_is_nul_terminated_semver() {
        let v = cstr(version());
        assert_eq!(v, env!("CARGO_PKG_VERSION"));
    }
}
