//! Simple timing harness. Run with `cargo bench` or `BENCH=1`; exits
//! immediately under plain `cargo test`. Prints measurements, asserts
//! nothing.

use std::time::Instant;

use rust_ced::detect;

fn enabled() -> bool {
    std::env::args().any(|a| a == "--bench") || std::env::var("BENCH").is_ok_and(|v| v == "1")
}

fn bench(name: &str, iterations: usize, mut f: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..iterations {
        f();
    }
    let elapsed = start.elapsed();
    let per_op = elapsed / iterations as u32;
    println!("{name:<38} {iterations:>6} iterations  {per_op:>12?}/op");
}

fn main() {
    if !enabled() {
        eprintln!("benchmarks skipped (run with `cargo bench` or BENCH=1)");
        return;
    }
    let latin = "the quick brown fox jumps over the lazy dog. ".repeat(500);
    let utf8 = "Утро в маленьком портовом городе начиналось тихо. ".repeat(200);
    let mut sjis_like = Vec::new();
    for i in 0..10_000 {
        sjis_like.push(0x82);
        sjis_like.push(0xA0 + (i % 90) as u8);
    }

    bench("detect ascii / 22KB", 100, || {
        let _ = detect(latin.as_bytes()).unwrap();
    });
    bench("detect utf8 cyrillic / 8.6KB", 200, || {
        let _ = detect(utf8.as_bytes()).unwrap();
    });
    bench("detect legacy high bytes / 20KB", 50, || {
        let _ = detect(&sjis_like).unwrap();
    });
}
