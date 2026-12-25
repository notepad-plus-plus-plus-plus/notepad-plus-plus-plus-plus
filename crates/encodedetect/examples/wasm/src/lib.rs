//! Minimal WebAssembly consumer of EncodeDetect.
//!
//! The whole point of this crate: the engine builds `no_std`
//! (`default-features = false` — `core` + `alloc` only), so it
//! cross-compiles to `wasm32-unknown-unknown` with no tooling
//! beyond cargo itself — no wasm-pack, no wasm-bindgen, no
//! dependencies. This crate wraps it in the smallest honest C ABI
//! a WebAssembly host can call:
//!
//! * [`detect_encoding`] — bytes in, one stable encoding id out
//!   (the id space of the engine's `Encoding::id`, the same
//!   append-only table the `textdetect2_*` C surface exposes);
//! * [`encoding_name`] — the iconv-compatible name for an id,
//!   copied into a caller buffer.
//!
//! Run the host-side tests with `cargo test` in this directory
//! (the logic is target-independent), build the module with
//! `cargo build --release --target wasm32-unknown-unknown`, and
//! see `README.md` for the JavaScript side.
//!
//! The `unsafe` blocks below are exactly one slice construction and
//! one buffer copy — the same audited-FFI discipline the native
//! crates apply; the engine itself stays `#![forbid(unsafe_code)]`.

// `no_std` for real: the engine runs on `core` + `alloc`, and this
// wrapper needs neither `std` nor `alloc` items of its own.
#![no_std]

use encode_detect::{Detector, Encoding, Method};

/// The id returned when no encoding could be detected
/// (`u32::MAX` — `TEXTDETECT2_ID_NONE` in the C ABI).
pub const ID_NONE: u32 = u32::MAX;

/// Detect the encoding of a byte buffer: Modern mode, one shot.
///
/// Returns the detected encoding's stable id ([`ID_NONE`] when
/// nothing could be detected), or the confidence through
/// [`detect_encoding_confidence`].
///
/// # Safety
///
/// `data` must be `NULL` (with `len == 0`) or point to `len`
/// readable, initialized bytes for the duration of the call; the
/// buffer is not retained.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn detect_encoding(data: *const u8, len: usize) -> u32 {
    detect_best(data, len).map_or(ID_NONE, |(e, _)| e.id())
}

/// The confidence of [`detect_encoding`]'s answer, `-1.0` when
/// nothing was detected. Same safety contract as
/// [`detect_encoding`].
///
/// # Safety
///
/// `data` must be `NULL` (with `len == 0`) or point to `len`
/// readable, initialized bytes for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn detect_encoding_confidence(data: *const u8, len: usize) -> f32 {
    detect_best(data, len).map_or(-1.0, |(_, c)| c)
}

/// The encoding id a detection reports, with its confidence.
fn detect_best(data: *const u8, len: usize) -> Option<(Encoding, f32)> {
    // `NULL` with a zero length is the documented empty input.
    if data.is_null() {
        return None;
    }
    // Safety: the caller guarantees `len` readable bytes at `data`
    // for the duration of this call; the engine reads them and
    // retains nothing.
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    detect_slice(bytes)
}

/// The target-independent core: a fresh Modern detector over the
/// whole buffer, best candidate out. Shared by the exported
/// functions and the host-side tests.
fn detect_slice(bytes: &[u8]) -> Option<(Encoding, f32)> {
    let mut detector = Detector::modern();
    detector.feed(bytes);
    detector.finish();
    detector.best().map(|c| (c.encoding, c.confidence))
}

/// The number of registered encoding ids (`54` today, append-only).
#[unsafe(no_mangle)]
pub extern "C" fn id_count() -> u32 {
    // The id space is contiguous by contract (append-only, never
    // renumbered), so the count is the first absent id.
    let mut n = 0u32;
    while Encoding::from_id(n).is_some() {
        n += 1;
    }
    n
}

/// Copy the iconv-compatible name of an encoding id (the same
/// string the engine's `name()` reports, NUL-terminated) into `out`.
///
/// Returns the name's byte length excluding the NUL, `-1` for an
/// out-of-range id or a `NULL` `out`, and `-2` when `out_cap` is
/// too small to hold the name plus its NUL (the longest possible
/// name fits 17 bytes; a 32-byte buffer always suffices).
///
/// # Safety
///
/// `out` must point to `out_cap` writable bytes for the duration
/// of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn encoding_name(id: u32, out: *mut u8, out_cap: usize) -> isize {
    let Some(name) = Encoding::from_id(id).map(|e| e.name()) else {
        return -1;
    };
    let need = name.len() + 1; // payload + NUL
    if out.is_null() {
        return -1;
    }
    if need > out_cap {
        return -2;
    }
    // Safety: `out` is non-null and `out_cap >= need` was just
    // checked; the caller guarantees `out_cap` writable bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(name.as_ptr(), out, name.len());
        *out.add(name.len()) = 0;
    }
    name.len() as isize
}

/// The provenance code of a detection (`0` BOM, `1` validated
/// UTF-8, `2` statistical, `3` heuristic), or `-1` when nothing
/// was detected — the `TEXTDETECT2_METHOD_*` codes.
///
/// # Safety
///
/// Same contract as [`detect_encoding`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn detect_encoding_method(data: *const u8, len: usize) -> i32 {
    if data.is_null() {
        return -1;
    }
    // Safety: same contract as `detect_encoding`.
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    let mut detector = Detector::modern();
    detector.feed(bytes);
    detector.finish();
    detector.best().map_or(-1, |c| match c.method {
        Method::Bom => 0,
        Method::ValidatedUtf8 => 1,
        Method::Statistical => 2,
        Method::Heuristic => 3,
    })
}

// -------------------------------------------------------------------
// The module's own substrate: a bump allocator and a panic handler.
//
// A `no_std` cdylib that links `alloc` needs exactly these two
// definitions, and neither may exist when the host-side test
// profile links `std` back in — hence the `cfg(not(test))` gates.
// -------------------------------------------------------------------

#[cfg(not(test))]
mod heap {
    use core::alloc::{GlobalAlloc, Layout};
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicUsize, Ordering};

    /// 64 KiB backing store: the engine's allocations are the lazy
    /// fixed-capacity buffers, so this is room for tens of thousands
    /// of detection cycles (the steady state allocates nothing).
    pub const HEAP_SIZE: usize = 64 * 1024;

    /// A bump allocator over a static block: allocation claims the
    /// next aligned range, deallocation is a no-op (the module's
    /// memory resets with the next instantiation).
    pub struct Bump {
        heap: UnsafeCell<[u8; HEAP_SIZE]>,
        next: AtomicUsize,
    }

    impl Bump {
        pub const fn new() -> Self {
            Bump {
                heap: UnsafeCell::new([0; HEAP_SIZE]),
                next: AtomicUsize::new(0),
            }
        }
    }

    // Safety: the allocator only ever hands out disjoint raw ranges
    // into its own block; the `UnsafeCell` never escapes as a
    // reference, so `Sync` is sound.
    unsafe impl Sync for Bump {}

    unsafe impl GlobalAlloc for Bump {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let base = self.heap.get() as usize;
            let mut claimed = self.next.load(Ordering::Relaxed);
            loop {
                let start = (base + claimed + layout.align() - 1) & !(layout.align() - 1);
                let end = start + layout.size();
                if end - base > HEAP_SIZE {
                    // Out of memory: return NULL and let the engine's
                    // `Box` fail its allocation loudly upstream.
                    return core::ptr::null_mut();
                }
                match self.next.compare_exchange_weak(
                    claimed,
                    end - base,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => return start as *mut u8,
                    Err(actual) => claimed = actual,
                }
            }
        }

        unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {
            // A bump allocator: freed only by the next instantiation
            // of the module. Detection is allocate-once,
            // steady-state free, so this is never a growth concern.
        }
    }
}

#[cfg(not(test))]
#[global_allocator]
static ALLOC: heap::Bump = heap::Bump::new();

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // The engine documents no-panic behaviour on any input; reaching
    // this is an invariant violation. On wasm there is no unwinding:
    // halt the module.
    loop {}
}

#[cfg(test)]
mod tests {
    // The test profile links `std` (for the test harness); the logic
    // under test is the same target-independent core the exported
    // functions call.
    use super::*;

    fn russian() -> &'static [u8] {
        "Утро в маленьком портовом городе начиналось тихо. Рыбаки
         проверяли сети, чинили лодки и спорили о погоде."
            .as_bytes()
    }

    #[test]
    fn detects_the_expected_encodings() {
        let (utf8, conf) = detect_slice(russian()).unwrap();
        assert_eq!(utf8, Encoding::Utf8);
        assert!(conf > 0.5);

        let bom = b"\xEF\xBB\xBFhello";
        let (enc, _) = detect_slice(bom).unwrap();
        assert_eq!(enc, Encoding::Utf8);

        let empty: &[u8] = b"";
        assert!(detect_slice(empty).is_none());
    }

    #[test]
    fn exported_surface_is_callable_on_the_host() {
        // The extern "C" surface itself, driven exactly the way a
        // WebAssembly host would drive it.
        let ru = russian();
        // Safety: valid readable buffer of `ru.len()` bytes.
        let id = unsafe { detect_encoding(ru.as_ptr(), ru.len()) };
        assert_eq!(id, Encoding::Utf8.id());
        // Safety: same buffer.
        let conf = unsafe { detect_encoding_confidence(ru.as_ptr(), ru.len()) };
        assert!(conf > 0.5);

        // NULL with length zero: the documented empty input.
        // Safety: NULL/0 is the contract's empty case.
        assert_eq!(unsafe { detect_encoding(core::ptr::null(), 0) }, ID_NONE);
        // Safety: same.
        assert_eq!(unsafe { detect_encoding_method(core::ptr::null(), 0) }, -1);
    }

    #[test]
    fn name_lookup_round_trips_every_id() {
        let count = id_count();
        assert_eq!(count, 54, "the id space today (append-only)");
        for i in 0..count {
            let e = Encoding::from_id(i).unwrap();
            let mut buf = [0u8; 32];
            // Safety: 32 writable bytes, capacity checked per call.
            let n = unsafe { encoding_name(i, buf.as_mut_ptr(), buf.len()) };
            assert_eq!(n as usize, e.name().len());
            assert_eq!(&buf[..n as usize], e.name().as_bytes());
            assert_eq!(buf[n as usize], 0, "NUL-terminated");
            // Out of range and short-capacity are the two errors.
            assert_eq!(
                unsafe { encoding_name(ID_NONE, buf.as_mut_ptr(), buf.len()) },
                -1
            );
            assert_eq!(unsafe { encoding_name(i, buf.as_mut_ptr(), 1) }, -2);
        }
    }

    #[test]
    fn method_code_matches_the_engine() {
        // Safety: valid buffers.
        let ru = russian();
        let bom = b"\xEF\xBB\xBFhello".to_vec();
        assert_eq!(
            unsafe { detect_encoding_method(ru.as_ptr(), ru.len()) },
            1,
            "validated UTF-8"
        );
        assert_eq!(
            unsafe { detect_encoding_method(bom.as_ptr(), bom.len()) },
            0,
            "BOM"
        );
    }
}
