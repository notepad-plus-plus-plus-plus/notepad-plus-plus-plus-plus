//! Timing harness for the EncodeDetect engine.
//!
//! Run with `BENCH=1 cargo bench` (or `cargo bench --bench timings`);
//! exits immediately under plain `cargo test`. Prints one aligned line
//! per measurement: workload, mode, size, throughput or per-op cost.
//!
//! Workloads are deterministic: real text comes from the committed
//! corpus (repeated to size), synthetic patterns from fixed seeds.
//! Nothing here is randomized between runs, so results are comparable
//! across builds on the same machine.
//!
//! The allocation-counting harness lives in `benches/allocs.rs`.

use std::hint::black_box;
use std::time::Instant;

use encode_detect::{Detector, detect, detect_encoding};

fn enabled() -> bool {
    std::env::args().any(|a| a == "--bench") || std::env::var("BENCH").is_ok_and(|v| v == "1")
}

// ---------------------------------------------------------------------------
// Deterministic workload construction
// ---------------------------------------------------------------------------

fn rep(bytes: &[u8], target: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target);
    while out.len() < target {
        let take = target - out.len().min(bytes.len());
        out.extend_from_slice(&bytes[..take.min(bytes.len())]);
    }
    out.truncate(target);
    out
}

/// A named workload.
struct Workload {
    name: &'static str,
    data: Vec<u8>,
}

fn workloads() -> Vec<Workload> {
    let ru_utf8: &[u8] = include_bytes!("../tests/corpus/ru/utf-8.txt");
    let zh_utf8: &[u8] = include_bytes!("../tests/corpus/zh/utf-8.txt");
    let ja_utf8: &[u8] = include_bytes!("../tests/corpus/ja/utf-8.txt");
    let koi8r: &[u8] = include_bytes!("../tests/corpus/ru/koi8-r.txt");
    let win1252: &[u8] = include_bytes!("../tests/corpus/de/windows-1252.txt");
    let big5: &[u8] = include_bytes!("../tests/corpus/zh/big5.txt");
    let gb18030: &[u8] = include_bytes!("../tests/corpus/zh/gb18030.txt");
    let sjis: &[u8] = include_bytes!("../tests/corpus/ja/shift_jis.txt");
    let eucjp: &[u8] = include_bytes!("../tests/corpus/ja/euc-jp.txt");
    let euckr: &[u8] = include_bytes!("../tests/corpus/ko/uhc.smi");
    let iso2022jp: &[u8] = include_bytes!("../tests/corpus/ja/iso-2022-jp.txt");

    // Pure-ASCII English prose (synthetic, fixed).
    let ascii_prose = rep(
        b"the quick brown fox jumps over the lazy dog. Pack my box with \
          five dozen liquor jugs. How vexingly quick daft zebras jump! ",
        1 << 20,
    );

    // Invalid UTF-8: Russian UTF-8 with every 97th continuation byte
    // replaced by an ASCII letter (breaks sequences deterministically).
    let mut invalid = rep(ru_utf8, 1 << 20);
    for i in (96..invalid.len()).step_by(97) {
        invalid[i] = b'x';
    }

    // Random bytes from a fixed-seed LCG (not a crypto PRNG; it just
    // needs to be deterministic).
    let mut x: u64 = 0x2545F4914F6CDD1D;
    let mut random = Vec::with_capacity(1 << 20);
    for _ in 0..1 << 20 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        random.push(x as u8);
    }

    // Adversarial: alternating high-byte patterns that keep every
    // single-byte and multi-byte prober alive (no early certainty).
    let mut adversarial = Vec::with_capacity(1 << 20);
    for i in 0..1 << 19 {
        adversarial.push(0x80 + (i % 0x7F) as u8);
        adversarial.push(b' ');
    }

    let mut v = Vec::new();
    let mut w = |name: &'static str, data: Vec<u8>| v.push(Workload { name, data });
    w("ascii-prose", ascii_prose);
    w("utf8-russian", rep(ru_utf8, 1 << 21));
    w("utf8-cjk", rep(&[zh_utf8, ja_utf8].concat(), 1 << 21));
    w("invalid-utf8", invalid);
    w("koi8-r", rep(koi8r, 1 << 20));
    w("windows-1252", rep(win1252, 1 << 20));
    w("big5", rep(big5, 1 << 20));
    w("gb18030", rep(gb18030, 1 << 20));
    w("shift-jis", rep(sjis, 1 << 20));
    w("euc-jp", rep(eucjp, 1 << 20));
    w("euc-kr", rep(euckr, 1 << 20));
    w("iso-2022-jp", rep(iso2022jp, 1 << 20));
    w("random-bytes", random);
    w("adversarial-highbits", adversarial);
    v
}

// Short single-shot corpus files (as committed, no repetition).
fn short_workloads() -> Vec<Workload> {
    let ru_utf8: &[u8] = include_bytes!("../tests/corpus/ru/utf-8.txt");
    let koi8r: &[u8] = include_bytes!("../tests/corpus/ru/koi8-r.txt");
    let big5: &[u8] = include_bytes!("../tests/corpus/zh/big5.txt");
    let sjis: &[u8] = include_bytes!("../tests/corpus/ja/shift_jis.txt");
    vec![
        Workload {
            name: "short-utf8-russian",
            data: ru_utf8.to_vec(),
        },
        Workload {
            name: "short-koi8-r",
            data: koi8r.to_vec(),
        },
        Workload {
            name: "short-big5",
            data: big5.to_vec(),
        },
        Workload {
            name: "short-shift-jis",
            data: sjis.to_vec(),
        },
    ]
}

// ---------------------------------------------------------------------------
// Measurement helpers
// ---------------------------------------------------------------------------

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Run `f` `runs` times, return the median duration in seconds.
/// `runs` is auto-shrunk for slow operations via `budget_hint`.
fn measure(runs: usize, mut f: impl FnMut()) -> f64 {
    // Warmup (also triggers lazy prober init outside the measurement).
    for _ in 0..(runs.min(3)) {
        f();
    }
    let mut times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        f();
        times.push(t.elapsed().as_secs_f64());
    }
    median(&mut times)
}

fn throughput_line(name: &str, mode: &str, bytes: usize, secs: f64) {
    let mbs = bytes as f64 / secs / (1024.0 * 1024.0);
    println!(
        "{name:<22} {mode:<18} {:>9.3} KiB  {mbs:>9.1} MB/s",
        bytes as f64 / 1024.0
    );
}

fn per_op_line(name: &str, mode: &str, runs: usize, secs: f64) {
    // `measure` already returns the median duration of a single run.
    let ns = secs * 1e9;
    println!("{name:<22} {mode:<18} {runs:>11}x  {ns:>9.1} ns/op");
}

// ---------------------------------------------------------------------------
// Detection modes
// ---------------------------------------------------------------------------

fn run_whole(data: &[u8]) {
    let _ = black_box(detect(data));
}

fn run_chunked(data: &[u8], chunk: usize) {
    let mut d = Detector::new();
    for c in data.chunks(chunk.max(1)) {
        d.feed(c);
    }
    d.finish();
    let _ = black_box(d.best());
}

fn run_oneshot_encoding(data: &[u8]) {
    let _ = black_box(detect_encoding(data));
}

/// Accumulator that keeps optimized builds from eliding the work
/// inside timed closures: results flow into `black_box` at the end.
struct Sink(f32);
impl Sink {
    fn new() -> Self {
        Sink(black_box(0.0))
    }
    fn add(&mut self, c: f32) {
        self.0 += c;
    }
    fn flush(&self) {
        black_box(self.0);
    }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

fn main() {
    if !enabled() {
        eprintln!("benchmarks skipped (run with `cargo bench` or BENCH=1)");
        return;
    }

    println!("== Whole-buffer detection (one-shot, cargo benches/timings.rs) ==\n");
    let mut rows: Vec<(String, f64, usize)> = Vec::new();
    for w in workloads() {
        // Size ladder: 64 KiB, 1 MiB (or full size when smaller).
        for target in [64 << 10, 1 << 20] {
            let data: Vec<u8> = if w.data.len() >= target {
                w.data[..target].to_vec()
            } else {
                rep(&w.data, target)
            };
            let runs = if data.len() > 1 << 20 { 9 } else { 25 };
            let secs = measure(runs, || run_whole(&data));
            throughput_line(w.name, "whole 64KiB/1MiB", data.len(), secs);
            rows.push((format!("{}-{}", w.name, data.len()), secs, data.len()));
        }
        // Full-size run for the big workloads.
        if w.data.len() > 1 << 20 {
            let secs = measure(7, || run_whole(&w.data));
            throughput_line(w.name, "whole full-size", w.data.len(), secs);
        }
    }

    println!("\n== Large-buffer detection (2 MiB) ==\n");
    let ru_utf8: &[u8] = include_bytes!("../tests/corpus/ru/utf-8.txt");
    let big = rep(ru_utf8, 2 << 20);
    let secs = measure(9, || run_whole(&big));
    throughput_line("utf8-russian", "whole 2MiB", big.len(), secs);
    let secs = measure(9, || run_oneshot_encoding(&big));
    throughput_line("utf8-russian", "detect_encoding", big.len(), secs);
    let secs = measure(5, || {
        run_whole(&rep(
            &[include_bytes!("../tests/corpus/zh/utf-8.txt") as &[u8]].concat(),
            8 << 20,
        ))
    });
    throughput_line("utf8-cjk", "whole 8MiB", 8 << 20, secs);

    println!("\n== Incremental detection, 1 MiB utf8-russian ==\n");
    let data = rep(ru_utf8, 1 << 20);
    for chunk in [65536, 4096, 64, 1] {
        let runs = if chunk == 1 { 7 } else { 15 };
        let secs = measure(runs, || run_chunked(&data, chunk));
        throughput_line("utf8-russian", &format!("chunks {chunk}"), data.len(), secs);
    }

    println!("\n== Incremental detection, 1 MiB ascii-prose ==\n");
    let ascii = rep(
        b"the quick brown fox jumps over the lazy dog. Pack my box with \
          five dozen liquor jugs. How vexingly quick daft zebras jump! ",
        1 << 20,
    );
    for chunk in [65536, 4096, 64, 1] {
        let runs = if chunk == 1 { 7 } else { 15 };
        let secs = measure(runs, || run_chunked(&ascii, chunk));
        throughput_line("ascii-prose", &format!("chunks {chunk}"), ascii.len(), secs);
    }

    println!("\n== Short documents (whole corpus files, one-shot) ==\n");
    for w in short_workloads() {
        let secs = measure(200, || run_whole(&w.data));
        throughput_line(w.name, "whole short", w.data.len(), secs);
    }

    println!("\n== Detector lifecycle ==\n");
    let sample = &rep(ru_utf8, 8 << 10)[..];
    let mut sink = Sink::new();
    let secs = measure(100_000, || {
        let mut d = Detector::new();
        d.feed(sample);
        d.finish();
        sink.add(d.best().map(|c| c.confidence).unwrap_or(0.0));
    });
    sink.flush();
    per_op_line("detector", "create+feed8K+finish", 100_000, secs);
    let secs = measure(2_000_000, || {
        let d = Detector::new();
        black_box(&d);
    });
    per_op_line("detector", "create only", 2_000_000, secs);
    let mut sink = Sink::new();
    let secs = measure(50_000, || {
        let mut d = Detector::new();
        for _ in 0..10 {
            d.feed(sample);
            d.finish();
            sink.add(d.best().map(|c| c.confidence).unwrap_or(0.0));
            d.reset();
        }
    });
    sink.flush();
    per_op_line("detector", "reuse x10 (reset)", 50_000, secs / 10.0);

    println!("\n== Candidate enumeration ==\n");
    let mut d = Detector::new();
    d.feed(sample);
    d.finish();
    let n_cand = d.n_candidates();
    let mut sink = Sink::new();
    let secs = measure(1_000_000, || {
        for i in 0..black_box(n_cand) {
            sink.add(d.candidates()[i].confidence);
        }
    });
    sink.flush();
    per_op_line(
        "candidates",
        &format!("enumerate {n_cand}"),
        1_000_000,
        secs,
    );

    println!("\nDone.");
}
