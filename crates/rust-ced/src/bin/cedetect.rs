//! `cedetect` — command-line encoding detection, mirroring the upstream
//! `uchardet` tool's output formats for differential testing.
//!
//! Usage: cedetect [-V|--verbose] [-l|--language] [FILE...]
//!
//! Without options prints the detected encoding of candidate 0 per file
//! ("unknown" when nothing was detected). `--verbose` prints the whole
//! candidate list in upstream's format. Reads stdin when no file is given.

use std::io::Read;

const BUFFER_SIZE: usize = 65536;

fn detect_file(path: Option<&str>, verbose: bool, show_lang: bool, chunk: usize) -> i32 {
    let mut detector = rust_ced::Detector::new();
    let mut buffer = vec![0u8; chunk.max(1)];
    let mut failed = false;

    let mut feed = |reader: &mut dyn Read| {
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => detector.handle_data(&buffer[..n]),
                Err(e) => {
                    if let Some(p) = path {
                        eprintln!("cedetect: {p}: {e}");
                    } else {
                        eprintln!("cedetect: {e}");
                    }
                    failed = true;
                    break;
                }
            }
        }
    };

    match path {
        Some(p) => match std::fs::File::open(p) {
            Ok(mut f) => feed(&mut f),
            Err(e) => {
                eprintln!("cedetect: {p}: {e}");
                return 1;
            }
        },
        None => feed(&mut std::io::stdin()),
    }
    if failed {
        return 1;
    }

    detector.data_end();

    if verbose {
        println!();
        for i in 0..detector.n_candidates() {
            let enc = detector.encoding(i);
            let conf = detector.confidence(i);
            match detector.language(i) {
                Some(lang) => println!("\t{enc} / {lang} ({conf:.6})"),
                None => println!("\t{enc} ({conf:.6})"),
            }
        }
    } else if show_lang {
        match detector.language(0) {
            Some(lang) if !lang.is_empty() => println!("{lang}"),
            _ => println!("unknown"),
        }
    } else {
        let cs = detector.charset();
        if cs.is_empty() {
            println!("unknown");
        } else {
            println!("{cs}");
        }
    }
    0
}

fn main() {
    let mut verbose = false;
    let mut show_lang = false;
    let mut chunk = BUFFER_SIZE;
    let mut files: Vec<String> = Vec::new();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-V" | "--verbose" => verbose = true,
            "-l" | "--language" => show_lang = true,
            "--chunk-size" => match args.next().and_then(|v| v.parse::<usize>().ok()) {
                Some(n) => chunk = n,
                None => {
                    eprintln!("cedetect: --chunk-size requires a number");
                    std::process::exit(2);
                }
            },
            "-h" | "--help" => {
                println!(
                    "Usage: cedetect [-V|--verbose] [-l|--language] [--chunk-size N] [FILE...]"
                );
                println!("Detect the character encoding of each FILE (stdin by default).");
                println!(
                    "--chunk-size feeds the detector in N-byte chunks (differential testing)."
                );
                return;
            }
            _ => files.push(arg),
        }
    }

    let mut rc = 0;
    if files.is_empty() {
        rc = detect_file(None, verbose, show_lang, chunk);
    } else {
        for f in &files {
            rc |= detect_file(Some(f), verbose, show_lang, chunk);
        }
    }
    std::process::exit(rc);
}
