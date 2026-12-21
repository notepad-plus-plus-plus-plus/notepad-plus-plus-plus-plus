//! `libuchardet` — the drop-in uchardet-compatible native library.
//!
//! This cdylib is what existing C and C++ applications link against
//! when they depend on upstream
//! [uchardet](https://gitlab.freedesktop.org/uchardet/uchardet)
//! (`-luchardet`, `#include <uchardet.h>`). It exports **exactly** the
//! twelve public functions of upstream uchardet (pinned revision
//! `06029ec3340cdf6bf9a6a537dafb3f39eda0560e`, `src/uchardet.h`), with
//! upstream's soname (`libuchardet.so.0`), under upstream's import
//! names (`uchardet.dll` / `uchardet.lib`).
//!
//! It is a *replacement*, not a fork: every symbol is a thin wrapper
//! over the shared [`textdetect-ffi`] implementation and the safe
//! [`encode-detect`] engine — the same detector the primary
//! `libtextdetect` library exposes through the `textdetect_*` API.
//!
//! Ownership rules, string lifetimes, defensive null handling and
//! threading guarantees are documented in [`encode-detect-ffi`] and in
//! `include/uchardet.h` (upstream's own header, kept verbatim).

use std::ffi::{c_char, c_float, c_int};

use encode_detect_ffi as ffi;

/// Opaque detector handle (`uchardet_t` in the public header is
/// `struct uchardet *`). Never construct or inspect this from Rust;
/// it only exists so the exported functions can carry the pointer.
#[repr(C)]
pub struct uchardet {
    _private: [u8; 0],
}

/// Creates an encoding detector.
///
/// Returns an opaque handle owned by the caller; release it with
/// [`uchardet_delete`]. Allocation failure aborts the process (the
/// Rust allocator does not return null), matching upstream's
/// terminating `new`.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_new() -> *mut uchardet {
    ffi::alloc_handle().cast()
}

/// Deletes an encoding detector. `NULL` is a no-op, like upstream.
///
/// Using the handle afterwards is undefined behaviour (as upstream).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_delete(ud: *mut uchardet) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::free_handle(ud.cast()) };
}

/// Feeds `len` bytes from `data` to the detector.
///
/// Returns `0` on success and non-zero on failure. A zero length is a
/// no-op that returns `0` without touching `ud` or `data` (upstream
/// issue #10). `NULL` `ud` or `NULL` `data` with `len > 0` returns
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

/// Notifies the detector that all data has been fed; results become
/// available through the getters.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_data_end(ud: *mut uchardet) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::finish(ud.cast()) };
}

/// Resets the detector for reuse. Language weights survive a reset,
/// like upstream (and, like upstream, the weighed candidate list from
/// before the reset remains observable until new data arrives).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_reset(ud: *mut uchardet) {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::reset(ud.cast()) };
}

/// Returns the iconv-compatible name of the detected encoding, or an
/// empty string when nothing was detected. Equivalent to
/// [`uchardet_get_encoding`] with index 0 (upstream marks this
/// function deprecated).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_charset(ud: *mut uchardet) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::encoding(ud.cast(), 0) }
}

/// Returns the number of reported candidates of the unweighed list
/// (identical to the weighed list length while weights are active).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_n_candidates(ud: *mut uchardet) -> usize {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::n_candidates(ud.cast()) }
}

/// Returns the confidence of candidate `i`, or `0.0` when out of
/// range.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_confidence(ud: *mut uchardet, candidate: usize) -> c_float {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::confidence(ud.cast(), candidate) }
}

/// Returns the encoding name of candidate `i`, or an empty string when
/// out of range. The string is owned by the detector (see the FFI
/// docs for its lifetime).
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_encoding(ud: *mut uchardet, candidate: usize) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::encoding(ud.cast(), candidate) }
}

/// Returns the language of candidate `i`, or `NULL` when the candidate
/// has no language or the index is out of range.
#[unsafe(no_mangle)]
pub extern "C" fn uchardet_get_language(ud: *mut uchardet, candidate: usize) -> *const c_char {
    // Safety: forwarded to the FFI layer, which validates the handle.
    unsafe { ffi::language(ud.cast(), candidate) }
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
    // Safety: forwarded to the FFI layer, which validates the handle
    // and the NUL-terminated string.
    unsafe { ffi::weigh_language(ud.cast(), language, weight) };
}

/// Sets the default weight applied to candidates whose language has no
/// explicit weight (and to language-less candidates).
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

    #[test]
    fn compat_lifecycle_smoke() {
        let ud = uchardet_new();
        // Safety: live handle throughout; valid buffers.
        unsafe {
            assert_eq!(
                uchardet_handle_data(ud, b"\xEF\xBB\xBFhello".as_ptr().cast(), 8),
                0
            );
            uchardet_data_end(ud);
            assert_eq!(cstr(uchardet_get_charset(ud)), "UTF-8");
            assert!((uchardet_get_confidence(ud, 0) - 0.99).abs() < 1e-6);
            uchardet_delete(ud);
        }
    }

    #[test]
    fn null_handles_are_defined() {
        // Safety: deliberate null handles.
        unsafe {
            assert_eq!(
                uchardet_handle_data(std::ptr::null_mut(), std::ptr::null(), 0),
                0
            );
            assert_eq!(
                uchardet_handle_data(std::ptr::null_mut(), std::ptr::null(), 4),
                1
            );
            uchardet_data_end(std::ptr::null_mut());
            uchardet_reset(std::ptr::null_mut());
            assert_eq!(cstr(uchardet_get_charset(std::ptr::null_mut())), "");
            assert_eq!(uchardet_get_n_candidates(std::ptr::null_mut()), 0);
            uchardet_weigh_language(std::ptr::null_mut(), std::ptr::null(), 1.0);
            uchardet_set_default_weight(std::ptr::null_mut(), 1.0);
            uchardet_delete(std::ptr::null_mut());
        }
    }
}
