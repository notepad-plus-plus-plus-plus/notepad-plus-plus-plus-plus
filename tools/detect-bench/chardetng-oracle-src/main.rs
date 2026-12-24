//! chardetng oracle wrapper for the Phase-5 bake-off
//! (tools/build-chardetng-oracle.sh compiles this out-of-tree).
//!
//! Reads every input file, feeds it to chardetng in the unsupervised
//! posture that matches the bake-off protocol — ISO-2022-JP detection
//! allowed, UTF-8 allowed, no TLD prior — and prints one JSON line per
//! file with the guess and the median wall time of a full
//! construct+feed+guess cycle:
//!
//! ```json
//! {"file":"...","guess":"UTF-8","ns":21000}
//! ```

use std::io::Write;
use std::time::Instant;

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

fn main() {
    let mut repeat = 5usize;
    let mut files: Vec<String> = Vec::new();
    for arg in std::env::args().skip(1) {
        if let Some(v) = arg.strip_prefix("--repeat=") {
            repeat = v.parse().unwrap_or_else(|_| {
                eprintln!("chardetng-oracle: bad --repeat {v:?}");
                std::process::exit(2);
            });
        } else {
            files.push(arg);
        }
    }
    if files.is_empty() {
        eprintln!("usage: chardetng-oracle [--repeat=N] FILE...");
        std::process::exit(2);
    }

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for f in &files {
        let data = std::fs::read(f).unwrap_or_else(|e| {
            eprintln!("chardetng-oracle: read {f}: {e}");
            std::process::exit(1);
        });
        let mut times: Vec<u64> = Vec::with_capacity(repeat);
        let mut guess = "";
        for _ in 0..repeat.max(1) {
            let t = Instant::now();
            let mut det = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
            det.feed(&data, true);
            let enc = det.guess(None, chardetng::Utf8Detection::Allow);
            guess = enc.name();
            times.push(t.elapsed().as_nanos() as u64);
        }
        times.sort_unstable();
        let line = format!(
            "{{\"file\":\"{}\",\"guess\":\"{}\",\"ns\":{}}}\n",
            json_escape(f),
            json_escape(guess),
            times[times.len() / 2],
        );
        out.write_all(line.as_bytes())
            .unwrap_or_else(|e| panic!("write: {e}"));
    }
}
