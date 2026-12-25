//! Phase-5 bake-off driver for the EncodeDetect engine.
//!
//! Reads every input file, runs three detector configurations and
//! prints one JSON line per file:
//!
//! ```json
//! {"file":"...","bytes":521,
//!  "compat":{"top":[{"e":"WINDOWS-1251","c":0.99},...],"ns":41000},
//!  "modern":{...},
//!  "modern_bomless":{...}}
//! ```
//!
//! The three configurations: compat (the frozen bit-exact reference
//! behaviour), modern (the improved default), and modern with the
//! opt-in BOM-less UTF-16/32 heuristic (informational: it is not part
//! of the default bake-off scoring, it exists to document that the
//! BOM-less manifest samples become detectable when the flag is set).
//!
//! `--repeat=N` (default 5) repeats each detection and reports the
//! median wall time of feed+finish+candidates.

use encode_detect::Detector;
use std::io::Write;
use std::time::Instant;

enum Config {
    Compat,
    Modern,
    ModernBomless,
}

fn make(cfg: &Config) -> Detector {
    match cfg {
        Config::Compat => Detector::new(),
        Config::Modern => Detector::modern(),
        Config::ModernBomless => {
            let mut d = Detector::modern();
            d.set_bomless_utf16_32(true);
            d
        }
    }
}

/// One timed run: (median nanoseconds, ranked top-3 (name, confidence)).
fn run(data: &[u8], cfg: &Config, repeat: usize) -> (u64, Vec<(String, f32)>) {
    let mut times: Vec<u64> = Vec::with_capacity(repeat);
    let mut top: Vec<(String, f32)> = Vec::new();
    for _ in 0..repeat.max(1) {
        let t = Instant::now();
        let mut det = make(cfg);
        det.feed(data);
        det.finish();
        let cands = det.candidates();
        let ns = t.elapsed().as_nanos() as u64;
        times.push(ns);
        top = cands
            .iter()
            .take(3)
            .map(|c| (c.encoding.name().to_string(), c.confidence))
            .collect();
    }
    times.sort_unstable();
    let median = times[times.len() / 2];
    (median, top)
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn mode_json(name: &str, ns: u64, top: &[(String, f32)]) -> String {
    let cands: Vec<String> = top
        .iter()
        .map(|(e, c)| format!("{{\"e\":\"{}\",\"c\":{:.6}}}", json_escape(e), c))
        .collect();
    format!(
        "\"{}\":{{\"top\":[{}],\"ns\":{}}}",
        name,
        cands.join(","),
        ns
    )
}

fn main() {
    let mut repeat = 5usize;
    let mut files: Vec<String> = Vec::new();
    for arg in std::env::args().skip(1) {
        if let Some(v) = arg.strip_prefix("--repeat=") {
            repeat = v.parse().unwrap_or_else(|_| {
                eprintln!("detect-bench-driver: bad --repeat {v:?}");
                std::process::exit(2);
            });
        } else {
            files.push(arg);
        }
    }
    if files.is_empty() {
        eprintln!("usage: detect-bench-driver [--repeat=N] FILE...");
        std::process::exit(2);
    }

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for f in &files {
        let data = std::fs::read(f).unwrap_or_else(|e| {
            eprintln!("detect-bench-driver: read {f}: {e}");
            std::process::exit(1);
        });
        let (ns_c, top_c) = run(&data, &Config::Compat, repeat);
        let (ns_m, top_m) = run(&data, &Config::Modern, repeat);
        let (ns_b, top_b) = run(&data, &Config::ModernBomless, repeat);
        let line = format!(
            "{{\"file\":\"{}\",\"bytes\":{},{},{},{}}}\n",
            json_escape(f),
            data.len(),
            mode_json("compat", ns_c, &top_c),
            mode_json("modern", ns_m, &top_m),
            mode_json("modern_bomless", ns_b, &top_b),
        );
        out.write_all(line.as_bytes())
            .unwrap_or_else(|e| panic!("write: {e}"));
    }
}
