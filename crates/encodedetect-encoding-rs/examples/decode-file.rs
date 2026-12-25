//! The roadmap's example workflow, end to end: file bytes → `detect()`
//! → typed `Encoding` → bridge → decode → display.
//!
//! ```sh
//! cargo run -p encode-detect-encoding-rs --example decode-file -- path/to/file
//! ```
//!
//! Detection is EncodeDetect's; conversion is encoding_rs's (the
//! WHATWG decode semantics — a BOM overrides the detection, malformed
//! input becomes U+FFFD and is reported).

use encode_detect_encoding_rs::{decode, to_encoding_rs};

fn main() {
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_else(|| "decode-file".into());
    let path = match args.next() {
        Some(path) => path,
        None => {
            eprintln!("usage: {program:?} <file>");
            eprintln!("  detects the file's encoding (EncodeDetect), decodes it");
            eprintln!("  (encoding_rs, WHATWG semantics), and prints the text");
            std::process::exit(2);
        }
    };
    if args.next().is_some() {
        eprintln!("usage: {program:?} <file>");
        std::process::exit(2);
    }

    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("error reading {path:?}: {err}");
            std::process::exit(1);
        }
    };

    // 1. Detection is the engine's.
    let detected = match encode_detect::detect_encoding(&bytes) {
        Some(encoding) => encoding,
        None => {
            eprintln!("no answer for {path:?}");
            std::process::exit(1);
        }
    };

    // 2. The bridge converts the answer to the WHATWG world.
    let target = match to_encoding_rs(detected) {
        Some(target) => target,
        None => {
            eprintln!(
                "detected {}, which the WHATWG Encoding Standard does not \
                 define — no encoding_rs decoder exists for it",
                detected.name()
            );
            std::process::exit(3);
        }
    };

    // 3. Conversion is encoding_rs's.
    let (text, actual, had_errors) = decode(detected, &bytes).expect("mapped above");

    println!("detected: {}", detected.name());
    println!("bridged to: {}", target.name());
    println!(
        "decoded as: {}{}",
        actual.name(),
        if had_errors {
            " (malformed input replaced)"
        } else {
            ""
        }
    );
    println!();
    println!("{text}");
}
