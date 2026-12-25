//! Allocation-counting harness for the encode-detect engine.
//!
//! Run:  cargo run --release --manifest-path examples/alloc-bench/Cargo.toml
//!
//! Installs a counting global allocator and reports the number of
//! allocations (and bytes) per detection lifecycle stage. Timing is
//! meaningless here; only the counts matter. This lives outside the
//! main workspace because a global allocator implementation needs
//! `unsafe`, which the engine package forbids by design.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

use encode_detect::{Detector, detect};

thread_local! {
    static ALLOCS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.with(|c| {
            let (n, b) = c.get();
            c.set((n + 1, b + layout.size() as u64));
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.with(|c| {
            let (n, b) = c.get();
            c.set((n + 1, b + new_size as u64));
        });
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn counted(f: impl FnOnce()) -> (u64, u64) {
    let before = ALLOCS.with(|c| c.get());
    f();
    let after = ALLOCS.with(|c| c.get());
    (after.0 - before.0, after.1 - before.1)
}

fn report(stage: &str, counts: (u64, u64)) {
    let (n, b) = counts;
    println!("{stage:<38} {n:>6} allocs  {b:>9} bytes");
}

fn main() {
    let ru_utf8: &[u8] = include_bytes!("../../../crates/encode-detect/tests/corpus/ru/utf-8.txt");
    let koi8r: &[u8] = include_bytes!("../../../crates/encode-detect/tests/corpus/ru/koi8-r.txt");
    let big5: &[u8] = include_bytes!("../../../crates/encode-detect/tests/corpus/zh/big5.txt");
    let mut big = Vec::new();
    while big.len() < 1 << 20 {
        big.extend_from_slice(ru_utf8);
    }
    big.truncate(1 << 20);

    println!("== Allocations per stage (thread-local counter) ==\n");

    let c = counted(|| {
        black_box(Detector::new());
    });
    report("Detector::new()", c);

    let mut d = Detector::new();
    let c = counted(|| {
        d.feed(b"plain ascii text");
    });
    report("feed 17 ASCII bytes", c);

    let c = counted(|| {
        d.feed(ru_utf8);
    });
    report("feed Russian UTF-8 (first, lazy init)", c);

    let c = counted(|| {
        d.feed(ru_utf8);
    });
    report("feed Russian UTF-8 (steady state)", c);

    let c = counted(|| {
        d.feed(&big);
    });
    report("feed 1 MiB UTF-8", c);

    let c = counted(|| {
        d.finish();
    });
    report("finish()", c);

    let c = counted(|| {
        black_box(d.candidates());
    });
    report("candidates()", c);

    let c = counted(|| {
        black_box(d.n_candidates());
    });
    report("n_candidates()", c);

    let c = counted(|| {
        d.reset();
    });
    report("reset()", c);

    let c = counted(|| {
        d.feed(koi8r);
        d.finish();
    });
    report("reuse: feed KOI8-R + finish", c);

    let c = counted(|| {
        d.reset();
        d.feed(big5);
        d.finish();
    });
    report("reuse: feed Big5 + finish", c);

    let c = counted(|| {
        black_box(detect(&big));
    });
    report("detect() one-shot 1 MiB UTF-8", c);

    println!(
        "\nsize_of::<Detector>()              {:>6} bytes",
        std::mem::size_of::<Detector>()
    );

    println!("\n== Incremental feeding, 1 MiB UTF-8 ==\n");
    let c = counted(|| {
        let mut d = Detector::new();
        for b in &big {
            d.feed(std::slice::from_ref(b));
        }
        d.finish();
    });
    report("byte-at-a-time (total)", c);

    let c = counted(|| {
        let mut d = Detector::new();
        for chunk in big.chunks(64) {
            d.feed(chunk);
        }
        d.finish();
    });
    report("64-byte chunks (total)", c);

    let c = counted(|| {
        let mut d = Detector::new();
        d.feed(&big);
        d.finish();
    });
    report("whole-buffer (total)", c);

    println!("\nDone.");
}
