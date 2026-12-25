//! Allocation-free steady state of the *engine* (Phase 6, instalment 2).
//!
//! This test lives in the FFI crate — the workspace's one sanctioned
//! `unsafe` boundary — because a counting global allocator requires
//! `unsafe impl GlobalAlloc`, which the engine crate's
//! `forbid(unsafe_code)` (rightly) rejects. It measures the engine
//! crate (`encode-detect`) through its public Rust API only.
//!
//! This file deliberately contains a **single** test: integration
//! test binaries run their tests on parallel threads, and the global
//! counting allocator counts every allocation in the process — with
//! another test running alongside, its allocations would pollute the
//! count. One test per binary keeps the measurement exact. The
//! capacity pins live in the engine's `tests/capacity.rs`.
//!
//! The contract pinned here: after the first detection primes every
//! lazily created buffer (the candidate stores, the output buffer,
//! the group-prober scratch), any number of subsequent
//! feed/finish/reset cycles — compat or Modern, hinted or not,
//! weighed or not, across every script family — perform **zero heap
//! allocations**.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn corpus(rel: &str) -> Vec<u8> {
    let path = format!(
        "{}/../encode-detect/tests/corpus/{rel}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

#[test]
fn steady_state_is_allocation_free() {
    // One workload per family: Latin/Cyrillic single-byte, validated
    // UTF-8 (the step-4 path), CJK multi-byte, Thai, Hebrew, Greek,
    // pure ASCII, and the breadth charsets.
    let workloads: Vec<Vec<u8>> = vec![
        corpus("ru/windows-1251.txt"),
        corpus("ru/utf-8.txt"),
        corpus("ja/shift_jis.txt"),
        corpus("th/windows-874.txt"),
        corpus("he/windows-1255.txt"),
        corpus("en/ascii.txt"),
        corpus("el/iso-8859-7.txt"),
        corpus("zh/big5.txt"),
        corpus("cy/iso-8859-14.txt"),
        corpus("de/mac-roman.txt"),
        corpus("uk/koi8-u.txt"),
    ];

    // --- prime (construction and first-cycle growth allocate; that
    // is the documented construction cost, not the steady state).
    let mut d_compat = encode_detect::Detector::new();
    let mut d_modern = encode_detect::Detector::modern();
    let mut hints = encode_detect::Hints::new();
    hints.weigh_language("ru", 1.2);
    let mut d_hinted = encode_detect::Detector::modern_with_hints(&hints);
    d_hinted.set_bomless_utf16_32(true);
    for data in &workloads {
        for d in [&mut d_compat, &mut d_modern, &mut d_hinted] {
            d.feed(data);
            d.finish();
            d.reset();
        }
    }

    // --- measured window: pure steady-state cycling on a warm,
    // reused detector, every mode, every family.
    let before = ALLOCS.load(Ordering::Relaxed);
    {
        for data in &workloads {
            for _ in 0..10 {
                d_compat.feed(data);
                d_compat.finish();
                d_compat.reset();

                d_modern.feed(data);
                d_modern.finish();
                d_modern.reset();

                d_hinted.feed(data);
                d_hinted.finish();
                d_hinted.reset();
            }
        }
        // Keep the last cycle's results alive so nothing is optimized
        // away, and sanity-check that detections actually happened.
        d_modern.feed(&workloads[0]);
        d_modern.finish();
        assert!(!d_modern.candidates().is_empty());
        assert!(d_modern.n_candidates() < 64);
    }
    let after = ALLOCS.load(Ordering::Relaxed);
    assert_eq!(
        before,
        after,
        "steady-state detection allocated {} more times: \
         feed/finish/reset must be allocation-free on a warm detector",
        after - before
    );

    // --- the one-shot convenience path is documented as paying for a
    // fresh detector's construction (the weight store, the group
    // probers' entry vectors) plus the returned Vec — bounded below
    // so a construction-path regression is caught, but it is not the
    // steady-state contract, which the window above pins.
    let before = ALLOCS.load(Ordering::Relaxed);
    let cands = encode_detect::detect(&workloads[0]);
    let after = ALLOCS.load(Ordering::Relaxed);
    assert!(
        after - before <= 40,
        "one-shot construction allocs: {}",
        after - before
    );
    assert!(!cands.is_empty());
}
