//! `ced-cabi` — the upstream-compatible C ABI for [`textdetect`].
//!
//! This crate builds the drop-in native library `uchardet`
//! (`libuchardet.so` / `uchardet.dll` / `libuchardet.dylib` and static
//! counterparts) exporting exactly the twelve public functions of
//! upstream uchardet (pinned revision
//! `06029ec3340cdf6bf9a6a537dafb3f39eda0560e`, `src/uchardet.h`).
//!
//! # Safety model
//!
//! The detection engine (`textdetect`) is `#![forbid(unsafe_code)]` and is
//! reused unmodified. This crate is the **only** place in the workspace
//! where `unsafe` appears, and it is limited to the FFI boundary:
//!
//! * dereferencing the opaque handle returned by [`uchardet_new`];
//! * reading the caller's `data` / `language` buffers;
//! * handing out pointers to NUL-terminated name strings.
//!
//! Every entry point catches Rust panics before they can unwind across
//! the C boundary; a caught panic yields the function's documented
//! failure value (upstream cannot panic — this is defense in depth).
//!
//! # Ownership and lifetime rules
//!
//! * [`uchardet_new`] allocates the detector; [`uchardet_delete`] frees
//!   it. Exactly one owner: the C caller.
//! * Strings returned by [`uchardet_get_charset`],
//!   [`uchardet_get_encoding`] and [`uchardet_get_language`] are owned
//!   by the detector and remain valid **until the next mutating call**
//!   ([`uchardet_handle_data`] with `len > 0`, [`uchardet_data_end`],
//!   [`uchardet_reset`], [`uchardet_weigh_language`],
//!   [`uchardet_set_default_weight`]) or [`uchardet_delete`]. Copy them
//!   if you need them longer. (This is at least as strict as upstream,
//!   whose returned `strdup`ed buffers can additionally be released by
//!   a higher-confidence re-report.)
//! * [`uchardet_get_language`] returns `NULL` for candidates without a
//!   language (e.g. UTF-8) and for out-of-range indices.
//! * [`uchardet_get_encoding`] returns a pointer to an empty string for
//!   out-of-range indices; [`uchardet_get_confidence`] returns `0.0`.
//!
//! # Defensive null handling (documented divergence)
//!
//! Upstream dereferences the handle unconditionally, so passing `NULL`
//! is undefined behaviour there. TextDetect instead defines it:
//!
//! * `uchardet_delete(NULL)` is a no-op (identical to upstream).
//! * All other functions accept `NULL` handles as no-ops / empty
//!   results, and `uchardet_handle_data(ud, NULL, len > 0)` returns
//!   failure (`1`) without reading the buffer.
//! * `uchardet_handle_data(ud, data, 0)` returns `0` without touching
//!   `ud` or `data` — exactly like upstream.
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
//!   the certified `textdetect` engine (see `docs/parity-certification.md`)
//!   and are bit-exact with upstream wherever upstream behaviour is
//!   defined.
//! * Inputs longer than `u32::MAX` bytes are processed in full;
//!   upstream truncates the length to 32 bits (documented improvement).
//! * A language name that is not valid UTF-8 is converted lossily; it
//!   can never match a detected language name, but — like upstream —
//!   it still activates language weighting mode.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_float, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};

use textdetect::Detector;

/// Opaque detector handle (`uchardet_t` in the public header is
/// `struct uchardet *`). Never construct or inspect this from Rust;
/// it only exists so the exported functions can carry the pointer.
#[repr(C)]
pub struct uchardet {
    _private: [u8; 0],
}

/// The static empty string returned for "no charset" (upstream returns
/// `""`).
static EMPTY_NAME: &[u8] = b"\0";

/// Upper bound when rebuilding the candidate snapshot; real candidate
/// lists never exceed a few dozen entries.
const MAX_SNAPSHOT: usize = 4096;

/// One cached candidate: pointers into `Handle::interned` (or NULL for
/// a missing language) plus the confidence value.
struct SnapshotEntry {
    encoding: *const c_char,
    language: *const c_char,
    confidence: f32,
}

/// Representation behind the opaque handle. Besides the certified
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
struct Handle {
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
    /// resolve candidates: `encoding(i)` walks the weighed list when
    /// weights are active and the plain list otherwise, and returns
    /// `""` past the end. This also reproduces upstream's observable
    /// quirk that, after `uchardet_reset` with weights active, the
    /// stale weighed entries remain readable (upstream returns
    /// dangling pointers there; the safe engine returns the same
    /// logical values without undefined behaviour).
    fn refresh(&mut self) {
        self.snapshot.clear();
        for i in 0..MAX_SNAPSHOT {
            let encoding = self.det.encoding(i);
            if encoding.is_empty() {
                break;
            }
            let language = self.det.language(i);
            let entry = SnapshotEntry {
                encoding: self.intern(encoding),
                language: language.map(|l| self.intern(l)).unwrap_or(std::ptr::null()),
                confidence: self.det.confidence(i),
            };
            self.snapshot.push(entry);
        }
    }
}

/// Runs `f`, converting an escaping panic into the function's
/// documented failure value. Panics never legitimately occur in the
/// engine (fuzz-verified); this guard only ensures that even a future
/// regression cannot abort a C host process through unwinding.
fn catch_panics<R>(default: R, f: impl FnOnce() -> R) -> R {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => default,
    }
}

/// Null-handle-safe dispatch: `NULL` yields `default`; otherwise `f`
/// runs on the live handle.
///
/// # Safety (caller = this crate only)
///
/// `ud` must be `NULL` or a handle returned by [`uchardet_new`] that
/// has not been passed to [`uchardet_delete`]; concurrent calls on the
/// same handle are a data race (same contract as upstream).
fn with_handle<R>(ud: *mut uchardet, default: R, f: impl FnOnce(&mut Handle) -> R) -> R {
    if ud.is_null() {
        return default;
    }
    catch_panics(default, move || {
        // Safety: non-null live handle per the contract above.
        let handle = unsafe { &mut *ud.cast::<Handle>() };
        f(handle)
    })
}

/// Creates an encoding detector.
///
/// Returns an opaque handle owned by the caller; release it with
/// [`uchardet_delete`]. Allocation failure aborts the process (the
/// Rust allocator does not return null), matching upstream's
/// terminating `new`.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_new() -> *mut uchardet {
    catch_panics(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(Handle::new())) as *mut uchardet
    })
}

/// Deletes an encoding detector. `NULL` is a no-op, like upstream.
///
/// Using the handle afterwards is undefined behaviour (as upstream).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_delete(ud: *mut uchardet) {
    if ud.is_null() {
        return;
    }
    catch_panics((), || {
        // Safety: non-null live handle; this is exactly one
        // `uchardet_delete` call for one `uchardet_new`.
        drop(unsafe { Box::from_raw(ud.cast::<Handle>()) });
    });
}

/// Feeds `len` bytes from `data` to the detector.
///
/// Returns `0` on success and non-zero on failure. A zero length is a
/// no-op that returns `0` without touching `ud` or `data` (upstream
/// issue #10). `NULL` `ud` or `NULL` `data` with `len > 0` returns `1`
/// (upstream dereferences them — undefined behaviour; this is the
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uchardet_handle_data(
    ud: *mut uchardet,
    data: *const c_char,
    len: usize,
) -> c_int {
    if len == 0 {
        return 0;
    }
    if ud.is_null() || data.is_null() {
        return 1;
    }
    with_handle(ud, 1, |handle| {
        // Safety: `data` points to `len` readable, initialized bytes
        // per the C contract; the slice is not retained after the call.
        let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
        handle.det.handle_data(bytes);
        // No snapshot refresh: candidates only change in data_end
        // (reports), reset, and the weighing functions.
        0
    })
}

/// Notifies the detector that all data has been fed; results become
/// available through the getters.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_data_end(ud: *mut uchardet) {
    with_handle(ud, (), |handle| {
        handle.det.data_end();
        handle.refresh();
    });
}

/// Resets the detector for reuse. Language weights survive a reset,
/// like upstream (and, like upstream, the weighed candidate list from
/// before the reset remains observable until new data arrives).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_reset(ud: *mut uchardet) {
    with_handle(ud, (), |handle| {
        handle.det.reset();
        handle.refresh();
    });
}

/// Returns the iconv-compatible name of the detected encoding, or an
/// empty string when nothing was detected. Equivalent to
/// [`uchardet_get_encoding`] with index 0 (upstream marks this
/// function deprecated).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_charset(ud: *mut uchardet) -> *const c_char {
    uchardet_get_encoding(ud, 0)
}

/// Returns the number of reported candidates of the unweighed list
/// (identical to the weighed list length while weights are active).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_n_candidates(ud: *mut uchardet) -> usize {
    with_handle(ud, 0, |handle| handle.det.n_candidates())
}

/// Returns the confidence of candidate `i`, or `0.0` when out of
/// range.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_confidence(ud: *mut uchardet, candidate: usize) -> c_float {
    with_handle(ud, 0.0, |handle| {
        handle.snapshot.get(candidate).map_or(0.0, |e| e.confidence)
    })
}

/// Returns the encoding name of candidate `i`, or an empty string when
/// out of range. The string is owned by the detector (see the crate
/// docs for its lifetime).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_encoding(ud: *mut uchardet, candidate: usize) -> *const c_char {
    with_handle(ud, EMPTY_NAME.as_ptr().cast(), |handle| {
        handle
            .snapshot
            .get(candidate)
            .map_or(EMPTY_NAME.as_ptr().cast(), |e| e.encoding)
    })
}

/// Returns the language of candidate `i`, or `NULL` when the candidate
/// has no language or the index is out of range.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_language(ud: *mut uchardet, candidate: usize) -> *const c_char {
    with_handle(ud, std::ptr::null(), |handle| {
        handle
            .snapshot
            .get(candidate)
            .map_or(std::ptr::null(), |e| e.language)
    })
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
/// `language` must be `NULL` or a valid NUL-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uchardet_weigh_language(
    ud: *mut uchardet,
    language: *const c_char,
    weight: c_float,
) {
    if language.is_null() {
        return;
    }
    with_handle(ud, (), |handle| {
        // Safety: `language` points to a NUL-terminated C string.
        let name = unsafe { CStr::from_ptr(language) };
        // Byte strings that are not UTF-8 can never equal a detected
        // (ASCII) language name; the placeholder keeps upstream's
        // observable behaviour of activating weighed mode without ever
        // matching a candidate.
        let name = name.to_str().unwrap_or("\u{FFFD}");
        handle.det.weigh_language(name, weight);
        handle.refresh();
    });
}

/// Sets the default weight applied to candidates whose language has no
/// explicit weight (and to language-less candidates).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_set_default_weight(ud: *mut uchardet, weight: c_float) {
    with_handle(ud, (), |handle| {
        handle.det.set_default_weight(weight);
        handle.refresh();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn cstr<'a>(p: *const c_char) -> std::borrow::Cow<'a, str> {
        unsafe { CStr::from_ptr(p) }.to_string_lossy()
    }

    fn feed(ud: *mut uchardet, data: &[u8]) -> c_int {
        // Safety: test helper — `data` is a valid slice.
        unsafe { uchardet_handle_data(ud, data.as_ptr().cast(), data.len()) }
    }

    const RUSSIAN: &[u8] =
        "Утро в маленьком портовом городе начиналось тихо. Рыбаки проверяли сети, чинили лодки и спорили."
            .as_bytes();

    #[test]
    fn null_handle_is_safe_everywhere() {
        assert!(!uchardet_get_charset(std::ptr::null_mut()).is_null());
        assert_eq!(cstr(uchardet_get_charset(std::ptr::null_mut())), "");
        assert_eq!(uchardet_get_n_candidates(std::ptr::null_mut()), 0);
        assert_eq!(uchardet_get_confidence(std::ptr::null_mut(), 0), 0.0);
        assert_eq!(cstr(uchardet_get_encoding(std::ptr::null_mut(), 0)), "");
        assert!(uchardet_get_language(std::ptr::null_mut(), 0).is_null());
        // Zero length never touches the handle, like upstream.
        // Safety: null pointers, deliberately, to test the defensive path.
        assert_eq!(
            unsafe { uchardet_handle_data(std::ptr::null_mut(), std::ptr::null(), 0) },
            0
        );
        assert_eq!(
            unsafe { uchardet_handle_data(std::ptr::null_mut(), std::ptr::null(), 8) },
            1
        );
        uchardet_data_end(std::ptr::null_mut());
        uchardet_reset(std::ptr::null_mut());
        // Safety: null language name, deliberately.
        unsafe { uchardet_weigh_language(std::ptr::null_mut(), std::ptr::null(), 1.0) };
        uchardet_set_default_weight(std::ptr::null_mut(), 1.0);
        uchardet_delete(std::ptr::null_mut());
    }

    #[test]
    fn null_data_with_positive_length_fails() {
        let ud = uchardet_new();
        // Safety: null data pointer, deliberately.
        assert_eq!(unsafe { uchardet_handle_data(ud, std::ptr::null(), 4) }, 1);
        uchardet_data_end(ud);
        // No data was consumed: no candidates.
        assert_eq!(uchardet_get_n_candidates(ud), 0);
        uchardet_delete(ud);
    }

    #[test]
    fn basic_detection_lifecycle() {
        let ud = uchardet_new();
        assert_eq!(uchardet_get_n_candidates(ud), 0);
        assert_eq!(cstr(uchardet_get_charset(ud)), "");
        assert_eq!(feed(ud, b"\xEF\xBB\xBFhello world"), 0);
        uchardet_data_end(ud);
        assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
        assert!((uchardet_get_confidence(ud, 0) - 0.99).abs() < 1e-6);
        assert_eq!(cstr(uchardet_get_encoding(ud, 0)), "UTF-8");
        // UTF-8 candidates have no language: NULL, per upstream.
        assert!(uchardet_get_language(ud, 0).is_null());
        // Out-of-range access.
        assert_eq!(cstr(uchardet_get_encoding(ud, 999)), "");
        assert_eq!(uchardet_get_confidence(ud, 999), 0.0);
        assert!(uchardet_get_language(ud, 999).is_null());
        uchardet_delete(ud);
    }

    #[test]
    fn empty_input_reports_nothing() {
        let ud = uchardet_new();
        uchardet_data_end(ud);
        assert_eq!(uchardet_get_n_candidates(ud), 0);
        assert_eq!(cstr(uchardet_get_charset(ud)), "");
        uchardet_delete(ud);
    }

    #[test]
    fn zero_length_feed_is_noop() {
        let ud = uchardet_new();
        assert_eq!(feed(ud, b""), 0);
        // The BOM window is still armed after an empty feed.
        assert_eq!(feed(ud, b"\xEF\xBB\xBF"), 0);
        assert_eq!(feed(ud, b"x"), 0);
        uchardet_data_end(ud);
        assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
        uchardet_delete(ud);
    }

    #[test]
    fn language_candidate_and_weighting() {
        let ud = uchardet_new();
        assert_eq!(feed(ud, RUSSIAN), 0);
        uchardet_data_end(ud);
        assert!(uchardet_get_n_candidates(ud) >= 1);
        assert_eq!(cstr(uchardet_get_encoding(ud, 0)), "UTF-8");
        assert!(!uchardet_get_language(ud, 0).is_null());
        let plain = uchardet_get_confidence(ud, 0);
        let n = uchardet_get_n_candidates(ud);

        // Down-weight Russian: the confidence must drop.
        let name = b"ru\0";
        // Safety: `name` is a NUL-terminated literal.
        unsafe { uchardet_weigh_language(ud, name.as_ptr().cast(), 0.01) };
        let weighed = uchardet_get_confidence(ud, 0);
        assert!(weighed < plain);
        // n_candidates is unaffected by weighing.
        assert_eq!(uchardet_get_n_candidates(ud), n);
        uchardet_delete(ud);
    }

    #[test]
    fn reset_clears_results_but_keeps_weights() {
        let ud = uchardet_new();
        let name = b"ru\0";
        // Safety: `name` is a NUL-terminated literal.
        unsafe { uchardet_weigh_language(ud, name.as_ptr().cast(), 0.01) };
        assert_eq!(feed(ud, RUSSIAN), 0);
        uchardet_data_end(ud);
        assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
        uchardet_reset(ud);
        assert_eq!(uchardet_get_n_candidates(ud), 0);
        // Upstream quirk: with weights active the stale weighed list
        // stays observable after reset (upstream hands out pointers
        // into freed memory; the safe engine returns the same values).
        assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
        assert_eq!(cstr(uchardet_get_encoding(ud, 0)), "UTF-8");
        // Weights survive: the second run is still down-weighted.
        assert_eq!(feed(ud, RUSSIAN), 0);
        uchardet_data_end(ud);
        let conf = uchardet_get_confidence(ud, 0);
        assert!(conf > 0.0 && conf < 0.99);
        uchardet_delete(ud);
    }

    #[test]
    fn default_weight_alone_does_not_switch_to_weighed_list() {
        // Upstream quirk: set_default_weight alone (no weigh_language)
        // never activates the weighed getters.
        let ud = uchardet_new();
        uchardet_set_default_weight(ud, 0.5);
        assert_eq!(feed(ud, b"\xEF\xBB\xBFhello"), 0);
        uchardet_data_end(ud);
        // Confidence is the raw 0.99, not 0.99 * 0.5.
        assert!((uchardet_get_confidence(ud, 0) - 0.99).abs() < 1e-6);
        uchardet_delete(ud);
    }

    #[test]
    fn invalid_utf8_language_name_activates_weighing() {
        // Upstream stores arbitrary bytes in the weights map; any entry
        // flips the getters to the weighed list. A non-UTF-8 name can
        // never match, but must still activate weighing.
        let ud = uchardet_new();
        let bad = b"\xFF\xFE\0";
        // Safety: `bad` is a NUL-terminated literal (invalid UTF-8 body).
        unsafe { uchardet_weigh_language(ud, bad.as_ptr().cast(), 1.0) };
        uchardet_set_default_weight(ud, 0.5);
        assert_eq!(feed(ud, b"\xEF\xBB\xBFhello"), 0);
        uchardet_data_end(ud);
        // Weighed mode active: 0.99 * 0.5.
        assert!((uchardet_get_confidence(ud, 0) - 0.495).abs() < 1e-6);
        uchardet_delete(ud);
    }

    #[test]
    fn multiple_independent_handles() {
        let a = uchardet_new();
        let b = uchardet_new();
        assert_eq!(feed(a, b"\xEF\xBB\xBFutf8 text"), 0);
        assert_eq!(feed(b, b"plain ascii text"), 0);
        uchardet_data_end(a);
        uchardet_data_end(b);
        assert_eq!(cstr(uchardet_get_charset(a)), "UTF-8");
        assert_eq!(cstr(uchardet_get_charset(b)), "ASCII");
        uchardet_delete(a);
        uchardet_delete(b);
    }

    #[test]
    fn repeated_create_use_destroy_cycles() {
        for _ in 0..2000 {
            let ud = uchardet_new();
            assert_eq!(feed(ud, RUSSIAN), 0);
            uchardet_data_end(ud);
            assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
            uchardet_reset(ud);
            assert_eq!(feed(ud, b"\xEF\xBB\xBFx"), 0);
            uchardet_data_end(ud);
            assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
            uchardet_delete(ud);
        }
    }

    #[test]
    fn separate_threads_with_separate_handles() {
        let mut handles = Vec::new();
        for _ in 0..4 {
            handles.push(std::thread::spawn(|| {
                let ud = uchardet_new();
                for _ in 0..50 {
                    assert_eq!(feed(ud, RUSSIAN), 0);
                    uchardet_data_end(ud);
                    assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
                    uchardet_reset(ud);
                }
                uchardet_delete(ud);
            }));
        }
        for h in handles {
            h.join().expect("thread must not panic");
        }
    }

    #[test]
    fn large_single_feed() {
        let ud = uchardet_new();
        let big = vec![b'a'; 8 * 1024 * 1024];
        assert_eq!(feed(ud, &big), 0);
        uchardet_data_end(ud);
        assert_eq!(cstr(uchardet_get_charset(ud)), "ASCII");
        uchardet_delete(ud);
    }

    #[test]
    fn double_data_end_is_idempotent_for_results() {
        let ud = uchardet_new();
        assert_eq!(feed(ud, b"\xEF\xBB\xBFhello"), 0);
        uchardet_data_end(ud);
        uchardet_data_end(ud);
        assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
        uchardet_delete(ud);
    }

    #[test]
    fn candidate_ordering_is_descending() {
        let ud = uchardet_new();
        assert_eq!(feed(ud, RUSSIAN), 0);
        uchardet_data_end(ud);
        let n = uchardet_get_n_candidates(ud);
        assert!(n >= 2, "expected several candidates, got {n}");
        let mut prev = f32::INFINITY;
        for i in 0..n {
            let c = uchardet_get_confidence(ud, i);
            assert!(c <= prev, "candidate {i} out of order: {c} after {prev}");
            assert!((0.0..=1.0).contains(&c), "confidence {c} out of range");
            prev = c;
        }
        uchardet_delete(ud);
    }

    #[test]
    fn caught_panic_yields_default() {
        assert_eq!(catch_panics(7, || panic!("boom")), 7);
    }

    #[test]
    fn string_pointers_stable_between_queries() {
        let ud = uchardet_new();
        assert_eq!(feed(ud, RUSSIAN), 0);
        uchardet_data_end(ud);
        let p1 = uchardet_get_encoding(ud, 0);
        let p2 = uchardet_get_encoding(ud, 0);
        assert_eq!(p1, p2, "repeated queries must not reallocate");
        let n = uchardet_get_n_candidates(ud);
        for i in 0..n {
            let _ = cstr(uchardet_get_encoding(ud, i));
        }
        uchardet_delete(ud);
    }
}
