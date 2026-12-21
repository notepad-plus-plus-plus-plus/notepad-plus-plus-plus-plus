//! `libtextdetect` — the primary native C library of EncodeDetect.
//!
//! This cdylib is what new C and C++ applications link against
//! (`-ltextdetect`, `#include <textdetect.h>`). It exports:
//!
//! * the **primary `textdetect_*` C API** — a clean, documented
//!   interface mirroring the Rust API; and
//! * the twelve **`uchardet_*` compatibility symbols** of upstream
//!   uchardet, so a single shared object also serves source-level
//!   uchardet consumers.
//!
//! The drop-in replacement *file* for upstream `libuchardet`
//! (`libuchardet.so.0` / `uchardet.dll` with exactly upstream's twelve
//! exported symbols and SONAME) is built by the sibling crate
//! `uchardet-compat`. Both libraries wrap the same
//! [`encode-detect-ffi`] implementation and the same safe
//! [`encode-detect`] engine — there is exactly one detector.
//!
//! Semantics, ownership rules, lifetimes, null handling and threading
//! guarantees are documented in [`encode-detect-ffi`] and in
//! `include/textdetect.h` / `include/uchardet.h`.

use std::ffi::{c_char, c_float, c_int};

use encode_detect_ffi as ffi;

/// Opaque detector handle (`textdetect_t` in the public header is
/// `struct textdetect *`). Never construct or inspect this from Rust;
/// it only exists so the exported functions can carry the pointer.
#[repr(C)]
pub struct textdetect {
    _private: [u8; 0],
}

/// Opaque uchardet-compatible handle (`struct uchardet`). The same
/// underlying handle as [`textdetect`]; the distinct Rust type only
/// documents which API family a pointer came from.
#[repr(C)]
pub struct uchardet {
    _private: [u8; 0],
}

// ------------------------------------------------------------------
// Primary textdetect_* C API (see include/textdetect.h)
// ------------------------------------------------------------------

/// Creates an encoding detector.
///
/// Returns an opaque handle owned by the caller; release it with
/// [`textdetect_free`].
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_new() -> *mut textdetect {
    ffi::alloc_handle().cast()
}

/// Deletes an encoding detector. `NULL` is a no-op.
///
/// Using the handle afterwards is undefined behaviour.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_free(td: *mut textdetect) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::free_handle(td.cast()) };
}

/// Feeds `len` bytes from `data` to the detector.
///
/// Returns `0` on success, non-zero on failure (null handle, or null
/// data with a positive length). A zero length is a no-op returning
/// `0`. The buffer is not retained and may be freed immediately.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_feed(
    td: *mut textdetect,
    data: *const std::ffi::c_void,
    len: usize,
) -> c_int {
    // Safety: forwarded to the FFI layer, which validates both
    // pointers and the length.
    unsafe { ffi::feed(td.cast(), data.cast(), len) }
}

/// Notifies the detector that all data has been fed; results become
/// available through the getters.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_finish(td: *mut textdetect) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::finish(td.cast()) };
}

/// Resets the detector for reuse. Language weights survive a reset
/// (and the previously weighed candidate list remains observable until
/// new data arrives — upstream-observable behaviour, see the FFI docs).
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_reset(td: *mut textdetect) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::reset(td.cast()) };
}

/// Returns the number of reported candidates.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_num_candidates(td: *const textdetect) -> usize {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::n_candidates(td.cast()) }
}

/// Returns the iconv-compatible encoding name of candidate `index`,
/// or an empty string when out of range. The string is owned by the
/// detector; see the FFI docs for its lifetime.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_encoding(td: *const textdetect, index: usize) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::encoding(td.cast(), index) }
}

/// Returns the language of candidate `index`, or `NULL` when the
/// candidate has no language or the index is out of range.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_language(td: *const textdetect, index: usize) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::language(td.cast(), index) }
}

/// Returns the confidence of candidate `index` in `0.0..=1.0`, or
/// `0.0` when out of range.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_confidence(td: *const textdetect, index: usize) -> c_float {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::confidence(td.cast(), index) }
}

/// Weights a language: matching candidates get their confidence
/// multiplied by `weight` for ranking. `language` is a NUL-terminated
/// string; `NULL` is a no-op. Calling this activates weighted ranking
/// even for unknown language names.
///
/// # Safety
///
/// `language` must be `NULL` or a valid NUL-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn textdetect_weigh_language(
    td: *mut textdetect,
    language: *const c_char,
    weight: c_float,
) {
    // Safety: forwarded to the FFI layer, which validates the handle
    // and the NUL-terminated string.
    unsafe { ffi::weigh_language(td.cast(), language, weight) };
}

/// Sets the default weight applied to candidates whose language has
/// no explicit weight (and to language-less candidates).
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_set_default_weight(td: *mut textdetect, weight: c_float) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::set_default_weight(td.cast(), weight) };
}

/// Returns the EncodeDetect library version as a NUL-terminated string
/// (e.g. `"0.1.0"`). Static; valid for the lifetime of the process.
#[unsafe(no_mangle)]
pub extern "C" fn textdetect_version() -> *const c_char {
    ffi::version()
}

// ------------------------------------------------------------------
// uchardet_* compatibility symbols (see include/uchardet.h)
// ------------------------------------------------------------------

/// Creates an encoding detector (uchardet-compatible entry point).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_new() -> *mut uchardet {
    ffi::alloc_handle().cast()
}

/// Deletes an encoding detector. `NULL` is a no-op, like upstream.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_delete(ud: *mut uchardet) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::free_handle(ud.cast()) };
}

/// Feeds `len` bytes from `data` to the detector; returns `0` on
/// success and non-zero on failure (uchardet-compatible).
///
/// # Safety
///
/// `data` must be `NULL` or point to at least `len` readable,
/// initialized bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uchardet_handle_data(
    ud: *mut uchardet,
    data: *const c_char,
    len: usize,
) -> c_int {
    // Safety: forwarded to the FFI layer, which validates both
    // pointers and the length.
    unsafe { ffi::feed(ud.cast(), data.cast(), len) }
}

/// Notifies the detector that all data has been fed
/// (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_data_end(ud: *mut uchardet) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::finish(ud.cast()) };
}

/// Resets the detector for reuse (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_reset(ud: *mut uchardet) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::reset(ud.cast()) };
}

/// Returns the name of the best detected encoding, or `""` when
/// nothing was detected. Equivalent to `uchardet_get_encoding` with
/// index 0; upstream marks this function deprecated.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_charset(ud: *mut uchardet) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::encoding(ud.cast(), 0) }
}

/// Returns the number of reported candidates
/// (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_n_candidates(ud: *mut uchardet) -> usize {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::n_candidates(ud.cast()) }
}

/// Returns the confidence of candidate `i`, or `0.0` when out of
/// range (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_confidence(ud: *mut uchardet, candidate: usize) -> c_float {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::confidence(ud.cast(), candidate) }
}

/// Returns the encoding name of candidate `i`, or an empty string
/// when out of range (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_encoding(ud: *mut uchardet, candidate: usize) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::encoding(ud.cast(), candidate) }
}

/// Returns the language of candidate `i`, or `NULL` when the
/// candidate has no language or the index is out of range
/// (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_language(ud: *mut uchardet, candidate: usize) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::language(ud.cast(), candidate) }
}

/// Weights a language (uchardet-compatible).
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
    // Safety: forwarded to the FFI layer, which validates the handle
    // and the NUL-terminated string.
    unsafe { ffi::weigh_language(ud.cast(), language, weight) };
}

/// Sets the default weight (uchardet-compatible).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_set_default_weight(ud: *mut uchardet, weight: c_float) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::set_default_weight(ud.cast(), weight) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cstr(p: *const c_char) -> std::borrow::Cow<'static, str> {
        // Safety: every pointer handed out by this crate's getters is
        // either a static NUL-terminated string or an interned one.
        unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy()
    }

    /// The primary API and the compatibility API must be the same
    /// engine: a detector driven through one family reports the same
    /// results through the other.
    #[test]
    fn primary_and_compat_are_the_same_engine() {
        let td = textdetect_new();
        let ud = uchardet_new();
        let russian =
            "Утро в маленьком портовом городе начиналось тихо. Рыбаки проверяли сети, чинили лодки и спорили."
                .as_bytes();
        // Safety: both feed functions take raw pointers; the buffer is
        // valid for `russian.len()` bytes and both handles are live.
        unsafe {
            assert_eq!(
                textdetect_feed(td, russian.as_ptr().cast(), russian.len()),
                0
            );
            assert_eq!(
                uchardet_handle_data(ud, russian.as_ptr().cast(), russian.len()),
                0
            );
        }
        textdetect_finish(td);
        uchardet_data_end(ud);
        assert_eq!(
            cstr(textdetect_encoding(td, 0)),
            cstr(uchardet_get_encoding(ud, 0))
        );
        assert_eq!(textdetect_num_candidates(td), uchardet_get_n_candidates(ud));
        // Both free functions are safe entry points (they validate
        // their arguments internally).
        textdetect_free(td);
        uchardet_delete(ud);
    }

    #[test]
    fn primary_lifecycle_smoke() {
        let td = textdetect_new();
        // `textdetect_feed` is a safe entry point (it validates its
        // arguments internally); the buffer is valid and 13 bytes long.
        assert_eq!(
            textdetect_feed(td, b"\xEF\xBB\xBFhello".as_ptr().cast(), 13),
            0
        );
        textdetect_finish(td);
        assert_eq!(cstr(textdetect_encoding(td, 0)), "UTF-8");
        assert!((textdetect_confidence(td, 0) - 0.99).abs() < 1e-6);
        assert!(textdetect_language(td, 0).is_null());
        textdetect_reset(td);
        assert_eq!(textdetect_num_candidates(td), 0);
        assert_eq!(cstr(textdetect_encoding(td, 0)), "");
        textdetect_free(td);
    }

    #[test]
    fn null_handles_are_defined() {
        // Safety: deliberate null handles.
        unsafe {
            assert_eq!(
                textdetect_feed(std::ptr::null_mut(), std::ptr::null(), 4),
                1
            );
            textdetect_finish(std::ptr::null_mut());
            assert_eq!(textdetect_num_candidates(std::ptr::null()), 0);
            assert_eq!(cstr(textdetect_encoding(std::ptr::null(), 0)), "");
            assert!(textdetect_language(std::ptr::null(), 0).is_null());
            assert_eq!(textdetect_confidence(std::ptr::null(), 0), 0.0);
            textdetect_weigh_language(std::ptr::null_mut(), std::ptr::null(), 1.0);
            textdetect_set_default_weight(std::ptr::null_mut(), 1.0);
            textdetect_reset(std::ptr::null_mut());
            textdetect_free(std::ptr::null_mut());
        }
    }

    #[test]
    fn version_reports_workspace_version() {
        assert_eq!(cstr(textdetect_version()), env!("CARGO_PKG_VERSION"));
    }
}
