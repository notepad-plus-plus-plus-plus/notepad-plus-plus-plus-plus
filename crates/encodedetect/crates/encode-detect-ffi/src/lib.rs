//! `encode-detect-ffi` — the shared C-ABI implementation layer of EncodeDetect.
//!
//! This rlib contains everything the native libraries need at the FFI
//! boundary: the opaque detector handle, C-string interning, defensive
//! null handling and panic containment. It declares **no** exported
//! symbols of its own; the `#[no_mangle]` entry points live in the two
//! thin wrapper crates that link it:
//!
//! * [`encode-detect-capi` crate](crates/encode-detect-capi)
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
//! The detection engine (`encode-detect`) is `#![forbid(unsafe_code)]` and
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
//! passing `NULL` is undefined behaviour there. EncodeDetect instead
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
//!   the `encode-detect` engine (see
//!   `docs/compatibility.md`) and are bit-exact with upstream
//!   wherever upstream behaviour is defined.
//! * Inputs longer than `u32::MAX` bytes are processed in full;
//!   upstream truncates the length to 32 bits (documented improvement).
//! * A language name that is not valid UTF-8 is converted lossily; it
//!   can never match a detected language name, but — like upstream —
//!   it still activates language weighting mode.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_float, c_int};

use encode_detect::{Detector, Encoding, Hints, Iso2022JpPolicy, Method, Utf8Policy};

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
        let cands: Vec<encode_detect::Candidate> = self
            .det
            .candidates()
            .iter()
            .copied()
            .take(MAX_SNAPSHOT)
            .collect();
        for cand in cands {
            let entry = SnapshotEntry {
                encoding: self.intern(cand.encoding.name()),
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

/// Returns the EncodeDetect library version as a NUL-terminated string
/// (e.g. `"0.1.0"`). The string is static and valid for the lifetime
/// of the process.
pub fn version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast()
}

// ------------------------------------------------------------------
// ABI v2: the textdetect2_* support layer (Phase 7)
// ------------------------------------------------------------------
//
// The v2 surface is designed once and frozen exactly like v1: purely
// additive symbols, no change to the twenty-four existing ones, and
// the SONAME policy stays "libtextdetect.so.0 while purely additive".
// v2 adds what v1 cannot express without breaking it: typed integer
// EncodingIds (stable, append-only, documented in textdetect.h), a
// one-shot batch detection entry point with mode/hint flags, and
// id/name/label lookup helpers. The wrapper crates export these as
// the seven textdetect2_* symbols.

/// The ABI v2 revision implemented by this layer (`2`).
pub const V2_ABI_VERSION: u32 = 2;

/// The absent/invalid encoding id (`0xFFFFFFFF`): `textdetect2_*`
/// lookups return it for unknown names and labels, and C consumers
/// compare against it.
pub const V2_ID_NONE: u32 = u32::MAX;

/// v2 detection flags (mirrored as `TEXTDETECT2_FLAG_*` in
/// `include/textdetect.h`).
///
/// The policy flags only take effect together with
/// [`V2_FLAG_MODE_MODERN`]: compat mode is the frozen reference
/// pipeline and takes no configuration (the compatibility contract).
pub const V2_FLAG_MODE_MODERN: u32 = 0x01;
/// Forbid the UTF-8 answer (Modern mode only): valid UTF-8 falls
/// through to the legacy statistical ranking — legacy-content
/// sniffing.
pub const V2_FLAG_UTF8_DENY: u32 = 0x02;
/// Never run the ISO-2022-JP escape machine (Modern mode only): the
/// Web-content posture.
pub const V2_FLAG_ISO2022JP_DENY: u32 = 0x04;
/// Enable the BOM-less UTF-16/32 heuristic (Modern mode only).
pub const V2_FLAG_BOMLESS_UTF16_32: u32 = 0x08;

/// One row of the v2 one-shot result array (the C
/// `textdetect2_result_t`).
///
/// `encoding` is a stable EncodingId (or [`V2_ID_NONE`] cannot occur
/// for a reported candidate — candidates always carry an encoding);
/// `language` is a static NUL-terminated ISO code or `NULL`;
/// `confidence` is in `0.0..=1.0`; `method` is the provenance code
/// (0 BOM, 1 validated-UTF-8, 2 statistical, 3 heuristic —
/// `TEXTDETECT2_METHOD_*` in the header).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Textdetect2Result {
    /// The encoding's stable identifier.
    pub encoding: u32,
    /// The language code, or `NULL` when the encoding implies none.
    pub language: *const c_char,
    /// The relative confidence in `0.0..=1.0`.
    pub confidence: c_float,
    /// The provenance code (see the struct documentation).
    pub method: u32,
}

/// NUL-terminated iconv-compatible names, table index == EncodingId;
/// kept in exact lockstep with the engine's registry by
/// `v2_id_tables_match_the_engine`.
static ID_NAMES: [&[u8]; 54] = [
    b"ASCII\0",
    b"UTF-8\0",
    b"UTF-16\0",
    b"UTF-32\0",
    b"SHIFT_JIS\0",
    b"EUC-JP\0",
    b"GB18030\0",
    b"UHC\0",
    b"BIG5\0",
    b"EUC-TW\0",
    b"Johab\0",
    b"ISO-2022-JP\0",
    b"ISO-2022-KR\0",
    b"ISO-2022-CN\0",
    b"HZ-GB-2312\0",
    b"ISO-8859-1\0",
    b"ISO-8859-2\0",
    b"ISO-8859-3\0",
    b"ISO-8859-4\0",
    b"ISO-8859-5\0",
    b"ISO-8859-6\0",
    b"ISO-8859-7\0",
    b"ISO-8859-8\0",
    b"ISO-8859-9\0",
    b"ISO-8859-10\0",
    b"ISO-8859-11\0",
    b"ISO-8859-13\0",
    b"ISO-8859-14\0",
    b"ISO-8859-15\0",
    b"ISO-8859-16\0",
    b"KOI8-R\0",
    b"KOI8-U\0",
    b"WINDOWS-1250\0",
    b"WINDOWS-1251\0",
    b"WINDOWS-1252\0",
    b"WINDOWS-1253\0",
    b"WINDOWS-1255\0",
    b"WINDOWS-1256\0",
    b"WINDOWS-1257\0",
    b"WINDOWS-1258\0",
    b"WINDOWS-874\0",
    b"IBM852\0",
    b"IBM855\0",
    b"IBM862\0",
    b"IBM865\0",
    b"IBM866\0",
    b"CP737\0",
    b"MAC-CENTRALEUROPE\0",
    b"MAC-CYRILLIC\0",
    b"MAC-ROMAN\0",
    b"TIS-620\0",
    b"VISCII\0",
    b"GEORGIAN-ACADEMY\0",
    b"GEORGIAN-PS\0",
];
/// NUL-terminated canonical (WHATWG-preferred) labels, index == EncodingId;
static ID_LABELS: [&[u8]; 54] = [
    b"US-ASCII\0",
    b"UTF-8\0",
    b"UTF-16\0",
    b"UTF-32\0",
    b"Shift_JIS\0",
    b"EUC-JP\0",
    b"gb18030\0",
    b"EUC-KR\0",
    b"Big5\0",
    b"EUC-TW\0",
    b"Johab\0",
    b"ISO-2022-JP\0",
    b"ISO-2022-KR\0",
    b"ISO-2022-CN\0",
    b"HZ-GB-2312\0",
    b"ISO-8859-1\0",
    b"ISO-8859-2\0",
    b"ISO-8859-3\0",
    b"ISO-8859-4\0",
    b"ISO-8859-5\0",
    b"ISO-8859-6\0",
    b"ISO-8859-7\0",
    b"ISO-8859-8\0",
    b"ISO-8859-9\0",
    b"ISO-8859-10\0",
    b"ISO-8859-11\0",
    b"ISO-8859-13\0",
    b"ISO-8859-14\0",
    b"ISO-8859-15\0",
    b"ISO-8859-16\0",
    b"KOI8-R\0",
    b"KOI8-U\0",
    b"windows-1250\0",
    b"windows-1251\0",
    b"windows-1252\0",
    b"windows-1253\0",
    b"windows-1255\0",
    b"windows-1256\0",
    b"windows-1257\0",
    b"windows-1258\0",
    b"windows-874\0",
    b"IBM852\0",
    b"IBM855\0",
    b"IBM862\0",
    b"IBM865\0",
    b"IBM866\0",
    b"CP737\0",
    b"MAC-CENTRALEUROPE\0",
    b"x-mac-cyrillic\0",
    b"macintosh\0",
    b"TIS-620\0",
    b"VISCII\0",
    b"GEORGIAN-ACADEMY\0",
    b"GEORGIAN-PS\0",
];
/// NUL-terminated language codes, sorted (== encode_detect::LANGUAGE_CODES);
static LANGUAGE_CSTRS: [&[u8]; 49] = [
    b"ar\0", b"az\0", b"be\0", b"bg\0", b"ca\0", b"cs\0", b"cy\0", b"da\0", b"de\0", b"el\0",
    b"en\0", b"eo\0", b"es\0", b"et\0", b"eu\0", b"fi\0", b"fr\0", b"ga\0", b"gl\0", b"he\0",
    b"hi\0", b"hr\0", b"hu\0", b"hy\0", b"id\0", b"it\0", b"ja\0", b"ka\0", b"kk\0", b"ko\0",
    b"lt\0", b"lv\0", b"mk\0", b"mn\0", b"mt\0", b"no\0", b"pl\0", b"pt\0", b"ro\0", b"ru\0",
    b"sk\0", b"sl\0", b"sr\0", b"sv\0", b"th\0", b"tr\0", b"uk\0", b"vi\0", b"zh\0",
];

/// The static pointer for a language code, or `NULL` for `None`.
///
/// Taking `as_ptr` of a static byte-string is a borrow, not a
/// dereference: no `unsafe` needed, and the pointer is valid for the
/// lifetime of the process. A language that misses the table (an
/// engine/table drift prevented by the sync tests below) yields
/// `NULL` — the documented "no language" value — rather than a wrong
/// string.
fn language_cstr(lang: Option<&'static str>) -> *const c_char {
    lang.and_then(|l| {
        LANGUAGE_CSTRS
            .iter()
            .find(|c| c[..c.len() - 1].eq(l.as_bytes()))
            .map(|c| c.as_ptr().cast())
    })
    .unwrap_or(std::ptr::null())
}

/// The provenance code for a [`Method`] (0..3, stable ABI values).
fn method_id(method: Method) -> u32 {
    match method {
        Method::Bom => 0,
        Method::ValidatedUtf8 => 1,
        Method::Statistical => 2,
        Method::Heuristic => 3,
    }
}

/// The number of stable encoding ids (`54` today, append-only).
pub fn v2_id_count() -> u32 {
    ID_NAMES.len() as u32
}

/// The iconv-compatible name for an id, or `NULL` when the id is out
/// of range. The pointer is static for the process lifetime.
pub fn v2_id_name(id: u32) -> *const c_char {
    ID_NAMES
        .get(id as usize)
        .map_or(std::ptr::null(), |c| c.as_ptr().cast())
}

/// The canonical (WHATWG-preferred) label for an id, or `NULL` when
/// the id is out of range. Static for the process lifetime.
pub fn v2_id_label(id: u32) -> *const c_char {
    ID_LABELS
        .get(id as usize)
        .map_or(std::ptr::null(), |c| c.as_ptr().cast())
}

/// The id for an iconv-compatible name (the exact, case-sensitive
/// spelling the engine reports), or [`V2_ID_NONE`] for `NULL`,
/// invalid UTF-8 or an unknown name.
///
/// # Safety
///
/// `name` must be `NULL` or a valid NUL-terminated C string.
pub unsafe fn v2_name_id(name: *const c_char) -> u32 {
    if name.is_null() {
        return V2_ID_NONE;
    }
    // Safety: forwarded per the function contract above.
    let name = unsafe { CStr::from_ptr(name) };
    Encoding::from_name(&name.to_string_lossy()).map_or(V2_ID_NONE, |e| e.id())
}

/// The id for a WHATWG-style label (case- and whitespace-insensitive,
/// the same folding `textdetect2_label_id` documents in the header),
/// or [`V2_ID_NONE`] for `NULL` or an unknown label.
///
/// # Safety
///
/// `label` must be `NULL` or a valid NUL-terminated C string.
pub unsafe fn v2_label_id(label: *const c_char) -> u32 {
    if label.is_null() {
        return V2_ID_NONE;
    }
    // Safety: forwarded per the function contract above.
    let label = unsafe { CStr::from_ptr(label) };
    Encoding::for_label(label.to_bytes()).map_or(V2_ID_NONE, |e| e.id())
}

/// The v2 one-shot detection: one call, one buffer, the ranked
/// candidates out.
///
/// Runs a fresh detector over `data` (the same per-call state a
/// `textdetect_new` / `textdetect_feed`* / `textdetect_finish`
/// sequence would build — no cross-call state, no handle to manage)
/// with the mode selected by `flags`:
///
/// * `flags == 0` (or without [`V2_FLAG_MODE_MODERN`]): compat mode,
///   bit-exact with the v1 API over the same bytes;
/// * [`V2_FLAG_MODE_MODERN`]: Modern mode, with the UTF-8 and
///   ISO-2022-JP policy flags and the BOM-less UTF-16/32 heuristic
///   applied on top (the policy flags only take effect in Modern
///   mode).
///
/// Up to `out_cap` result rows are written to `out` in ranked order;
/// the return value is the full candidate count (a count larger than
/// `out_cap` means the buffer was too small — query the size with
/// `out_cap == 0` and a `NULL`/unused `out`, then call again).
/// `-1` signals invalid arguments: a `NULL` `out` with a positive
/// `out_cap`, or a `NULL` `data` with a positive `len`.
///
/// The language and name pointers in the results are static for the
/// process lifetime (unlike the v1 getters, whose strings live on the
/// handle); the encoding arrives as an id for
/// [`v2_id_name`](fn@v2_id_name).
///
/// # Safety
///
/// `data` must be `NULL` or point to at least `len` readable,
/// initialized bytes; `out` must be `NULL` or point to `out_cap`
/// writable `textdetect2_result_t` rows.
pub unsafe fn v2_detect(
    data: *const u8,
    len: usize,
    flags: u32,
    out: *mut Textdetect2Result,
    out_cap: usize,
) -> isize {
    if out_cap > 0 && out.is_null() {
        return -1;
    }
    if len > 0 && data.is_null() {
        return -1;
    }
    catch_panics(-1, move || {
        let mut detector = build_v2_detector(flags);
        if len > 0 {
            // Safety: `data` is a valid readable buffer of `len` bytes
            // per the C contract; the slice is not retained.
            detector.feed(unsafe { core::slice::from_raw_parts(data, len) });
        }
        detector.finish();
        let cands = detector.candidates();
        let n = cands.len();
        for (i, c) in cands.iter().enumerate().take(out_cap) {
            // Safety: `out` is non-null with `out_cap` writable rows;
            // `i` is below both.
            unsafe {
                *out.add(i) = Textdetect2Result {
                    encoding: c.encoding.id(),
                    language: language_cstr(c.language),
                    confidence: c.confidence,
                    method: method_id(c.method),
                };
            }
        }
        n as isize
    })
}

/// The detector a `textdetect2_detect` flag set maps to.
fn build_v2_detector(flags: u32) -> Detector {
    if flags & V2_FLAG_MODE_MODERN == 0 {
        // Policy flags are documented Modern-only: compat is the
        // frozen reference pipeline and ignores them.
        return Detector::new();
    }
    let mut hints = Hints::new();
    if flags & V2_FLAG_UTF8_DENY != 0 {
        hints.utf8_policy(Utf8Policy::Deny);
    }
    if flags & V2_FLAG_ISO2022JP_DENY != 0 {
        hints.iso_2022_jp(Iso2022JpPolicy::Deny);
    }
    let mut d = Detector::modern_with_hints(&hints);
    if flags & V2_FLAG_BOMLESS_UTF16_32 != 0 {
        d.set_bomless_utf16_32(true);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- ABI v2 (textdetect2_*) --------------------------------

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

    // ---- ABI v2 (textdetect2_*) ----------------------------------

    use encode_detect::LANGUAGE_CODES;

    fn sans_nul(bytes: &[u8]) -> &[u8] {
        &bytes[..bytes.len() - 1]
    }

    #[test]
    fn v2_id_tables_match_the_engine() {
        // The static C-string tables are generated from the engine's
        // registry; this is the sync pin that fails CI on any drift
        // (new encoding, renamed label, reordered variant).
        let count = v2_id_count();
        assert_eq!(count as usize, ID_NAMES.len());
        for i in 0..count {
            let e = Encoding::from_id(i).expect("id space is contiguous");
            let i = i as usize;
            assert_eq!(sans_nul(ID_NAMES[i]), e.name().as_bytes());
            assert_eq!(sans_nul(ID_LABELS[i]), e.canonical_name().as_bytes());
            // The id is the engine's own identifier, and the name
            // lookup inverts it.
            assert_eq!(e.id() as usize, i);
            let name = CString::new(e.name()).unwrap();
            // Safety: valid NUL-terminated C string.
            assert_eq!(unsafe { v2_name_id(name.as_ptr()) } as usize, i);
        }
        // The id space ends exactly at the table.
        assert!(Encoding::from_id(count).is_none());
        // Out of range: no name, no label, no id.
        assert!(v2_id_name(count).is_null());
        assert!(v2_id_label(u32::MAX).is_null());
        assert!(v2_id_name(u32::MAX).is_null());
    }

    #[test]
    fn v2_language_table_matches_the_engine() {
        assert_eq!(LANGUAGE_CSTRS.len(), LANGUAGE_CODES.len());
        for (c, code) in LANGUAGE_CSTRS.iter().zip(LANGUAGE_CODES) {
            assert_eq!(sans_nul(c), code.as_bytes());
        }
        // Every code the engine can emit has a NUL-terminated static.
        for code in LANGUAGE_CODES {
            assert!(
                LANGUAGE_CSTRS
                    .iter()
                    .any(|c| sans_nul(c) == code.as_bytes())
            );
        }
    }

    #[test]
    fn v2_name_and_label_lookups() {
        // Safety: valid NUL-terminated C strings.
        let koi8r = CString::new("KOI8-R").unwrap();
        assert_eq!(unsafe { v2_name_id(koi8r.as_ptr()) }, Encoding::Koi8R.id());
        // Names are the exact engine spelling (case-sensitive).
        let lower = CString::new("koi8-r").unwrap();
        assert_eq!(unsafe { v2_name_id(lower.as_ptr()) }, V2_ID_NONE);
        // Labels fold case and surrounding whitespace, like the
        // WHATWG label algorithm the engine implements.
        let label = CString::new("  Windows-1252  ").unwrap();
        assert_eq!(
            unsafe { v2_label_id(label.as_ptr()) },
            Encoding::Windows1252.id()
        );
        let sjis = CString::new("x-sjis").unwrap();
        assert_eq!(
            unsafe { v2_label_id(sjis.as_ptr()) },
            Encoding::ShiftJis.id()
        );
        // Unknown and NULL are the absent id.
        assert_eq!(unsafe { v2_name_id(std::ptr::null()) }, V2_ID_NONE);
        assert_eq!(unsafe { v2_label_id(std::ptr::null()) }, V2_ID_NONE);
        let unknown = CString::new("no such encoding").unwrap();
        assert_eq!(unsafe { v2_name_id(unknown.as_ptr()) }, V2_ID_NONE);
        assert_eq!(unsafe { v2_label_id(unknown.as_ptr()) }, V2_ID_NONE);
    }

    // Safety-free helper: the row a v2 one-shot reports for `data`.
    fn v2_rows(data: &[u8], flags: u32, cap: usize) -> Vec<(u32, Option<String>, f32, u32)> {
        let mut out = vec![Textdetect2Result::default(); cap];
        // Safety: `out` holds `cap` writable rows; `data` is valid.
        let n = unsafe { v2_detect(data.as_ptr(), data.len(), flags, out.as_mut_ptr(), cap) };
        assert!(n >= 0, "one-shot rejected valid arguments");
        // The full count may exceed `cap`; only the first `cap` rows
        // are written (the truncation test pins that separately).
        let n = (n as usize).min(cap);
        out.iter()
            .take(n)
            .map(|r| {
                let lang = if r.language.is_null() {
                    None
                } else {
                    // Safety: static NUL-terminated language code.
                    Some(
                        unsafe { CStr::from_ptr(r.language) }
                            .to_string_lossy()
                            .into_owned(),
                    )
                };
                (r.encoding, lang, r.confidence, r.method)
            })
            .collect()
    }

    #[test]
    fn v2_detect_compat_matches_the_handle_api() {
        // flags == 0 is the compat pipeline: the same answers the v1
        // handle API reports for the same bytes, row for row.
        let ud = alloc_handle();
        assert_eq!(feed_bytes(ud, RUSSIAN), 0);
        // Safety: live handle throughout.
        unsafe {
            finish(ud);
            let n = n_candidates(ud);
            let rows = v2_rows(RUSSIAN, 0, n);
            assert_eq!(rows.len(), n);
            for (i, row) in rows.iter().enumerate() {
                assert_eq!(cstr(encoding(ud, i)), cstr(v2_id_name(row.0)));
                if language(ud, i).is_null() {
                    assert!(row.1.is_none());
                } else {
                    assert_eq!(cstr(language(ud, i)), row.1.as_deref().unwrap());
                }
                assert!((confidence(ud, i) - row.2).abs() < 1e-6);
            }
            assert_eq!(rows[0].0, Encoding::Utf8.id());
            assert_eq!(rows[0].1.as_deref(), Some("ru"));
            free_handle(ud);
        }
    }

    #[test]
    fn v2_detect_koi8r_corpus_parity() {
        // The labelled corpus sample the differential suites use:
        // compat one-shot, engine direct, v1 handles all agree.
        const KOI8_R: &[u8] = include_bytes!("../../encode-detect/tests/corpus/ru/koi8-r.txt");
        let rows = v2_rows(KOI8_R, 0, 64);
        assert_eq!(rows[0].0, Encoding::Koi8R.id());
        assert_eq!(rows[0].1.as_deref(), Some("ru"));
        let mut d = Detector::new();
        d.feed(KOI8_R);
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Koi8R);
    }

    #[test]
    fn v2_detect_modern_flags_behave() {
        // Valid UTF-8 with enough non-ASCII evidence: Modern mode
        // answers UTF-8 via validation (method 1); with UTF8_DENY the
        // answer falls through to the legacy ranking.
        let text = "Café au lait déjà vu, s'il vous plaît.".as_bytes();
        let rows = v2_rows(text, V2_FLAG_MODE_MODERN, 16);
        assert_eq!(rows[0].0, Encoding::Utf8.id());
        assert_eq!(rows[0].3, 1, "validated-UTF-8 provenance");
        let denied = v2_rows(text, V2_FLAG_MODE_MODERN | V2_FLAG_UTF8_DENY, 16);
        assert!(denied.iter().all(|r| r.0 != Encoding::Utf8.id()));
        // Compat ignores the policy flag (frozen reference pipeline).
        let compat = v2_rows(text, V2_FLAG_UTF8_DENY, 16);
        assert_eq!(compat[0].0, Encoding::Utf8.id());
        // The BOM-less UTF-16 heuristic answers method 3 (heuristic).
        let le: Vec<u8> = b"no BOM here".iter().flat_map(|&c| [c, 0]).collect();
        let rows = v2_rows(&le, V2_FLAG_MODE_MODERN | V2_FLAG_BOMLESS_UTF16_32, 16);
        assert_eq!(rows[0].0, Encoding::Utf16.id());
        assert_eq!(rows[0].3, 3, "heuristic provenance");
        // Without the flag the same bytes stay unresolved as UTF-16.
        let off = v2_rows(&le, V2_FLAG_MODE_MODERN, 16);
        assert!(off.iter().all(|r| r.0 != Encoding::Utf16.id()));
    }

    #[test]
    fn v2_detect_bom_and_method_codes() {
        let bom = b"\xEF\xBB\xBFhello";
        let rows = v2_rows(bom, 0, 8);
        assert_eq!(rows[0].0, Encoding::Utf8.id());
        assert_eq!(rows[0].3, 0, "BOM provenance");
        assert!((rows[0].2 - 0.99).abs() < 1e-6);
        assert!(rows[0].1.is_none(), "UTF-8 carries no language");
        // Pure 7-bit compat: the ISO-8859-1/ASCII quirk answers via
        // the shortcut (heuristic), 2 = statistical for the rest.
        let rows = v2_rows(b"plain ascii text", 0, 8);
        assert_eq!(rows[0].0, Encoding::Ascii.id());
    }

    #[test]
    fn v2_detect_rejects_invalid_arguments() {
        let mut out = [Textdetect2Result::default(); 4];
        // Safety: deliberate invalid argument combinations.
        unsafe {
            // NULL out with a positive capacity.
            assert_eq!(
                v2_detect(RUSSIAN.as_ptr(), RUSSIAN.len(), 0, std::ptr::null_mut(), 4),
                -1
            );
            // NULL data with a positive length.
            assert_eq!(v2_detect(std::ptr::null(), 8, 0, out.as_mut_ptr(), 4), -1);
            // Valid: empty input reports zero candidates.
            assert_eq!(v2_detect(std::ptr::null(), 0, 0, out.as_mut_ptr(), 4), 0);
            // Capacity zero is a size query: nothing is written.
            let before = out;
            assert!(v2_detect(RUSSIAN.as_ptr(), RUSSIAN.len(), 0, std::ptr::null_mut(), 0) >= 1);
            assert_eq!(out, before);
        }
    }

    #[test]
    fn v2_detect_cap_smaller_than_count_truncates() {
        // The full count is returned; only `cap` rows land.
        let full = v2_rows(RUSSIAN, 0, 64);
        let cap = 3;
        // Safety: `out` has `cap` writable rows.
        let mut out = vec![Textdetect2Result::default(); cap];
        let n = unsafe { v2_detect(RUSSIAN.as_ptr(), RUSSIAN.len(), 0, out.as_mut_ptr(), cap) };
        assert_eq!(n as usize, full.len());
        for i in 0..cap {
            assert_eq!(out[i].encoding, full[i].0);
            assert!((out[i].confidence - full[i].2).abs() < 1e-6);
        }
    }

    #[test]
    fn v2_detect_language_pointers_are_static() {
        // Repeated one-shots must hand out the same static language
        // pointers (no per-call interning like the v1 handles).
        // Safety: valid buffers.
        let p1 = unsafe {
            let mut out = [Textdetect2Result::default(); 1];
            v2_detect(RUSSIAN.as_ptr(), RUSSIAN.len(), 0, out.as_mut_ptr(), 1);
            out[0].language
        };
        let p2 = unsafe {
            let mut out = [Textdetect2Result::default(); 1];
            v2_detect(RUSSIAN.as_ptr(), RUSSIAN.len(), 0, out.as_mut_ptr(), 1);
            out[0].language
        };
        assert!(!p1.is_null() && p1 == p2);
        assert_eq!(cstr(p1), "ru");
    }
}
