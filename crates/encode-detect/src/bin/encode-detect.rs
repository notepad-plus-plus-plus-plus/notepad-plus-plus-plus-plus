//! `encode-detect` — command-line encoding detection. The interface and
//! output formats follow the well-known `uchardet` tool so it can be
//! used as a drop-in in scripts and test harnesses.
//!
//! Usage: encode-detect [-V|--verbose] [-l|--language] [-w|--weight LANG:WEIGHT]
//!                 [--modern] [--bomless-utf16-32] [--tld XX]
//!                 [--allow NAME,NAME...] [--deny NAME,NAME...]
//!                 [-v|--version] [-h|--help] [--chunk-size N] [FILE...]
//!
//! Without options prints the detected encoding of candidate 0 per file
//! ("unknown" when nothing was detected). `--verbose` prints the whole
//! candidate list in upstream's format. `--weight` re-ranks candidates by
//! language (`*` sets the default weight), like upstream. When more than
//! one FILE is given, each result is prefixed with "FILE: ", like
//! upstream. Reads stdin when no file is given.
//!
//! `--chunk-size` is an EncodeDetect extension used for differential testing;
//! upstream always reads in 64 KiB blocks (the default here too).
//!
//! `--modern` and `--bomless-utf16-32` are EncodeDetect extensions arming
//! Modern mode (strict UTF-8 validation, tie-breaks, richer candidates,
//! `Method` provenance in the verbose list) and its opt-in BOM-less
//! UTF-16/32 heuristic.
//!
//! `--tld`, `--allow` and `--deny` arm Modern mode with hints: the TLD
//! prior (two-letter country-code TLD) and the encoding filter (names are
//! the iconv spellings or any WHATWG label, e.g. `KOI8-R`, `utf-8`).

use std::io::Read;

const BUFFER_SIZE: usize = 65536;

struct Weights {
    /// (language, weight) pairs; language "*" sets the default weight.
    entries: Vec<(String, f32)>,
}

impl Weights {
    fn apply(&self, detector: &mut encode_detect::Detector) {
        for (lang, w) in &self.entries {
            if lang == "*" {
                detector.set_default_weight(*w);
            } else {
                detector.weigh_language(lang, *w);
            }
        }
    }
}

/// The command-line options shared by every input file.
struct Options {
    verbose: bool,
    show_lang: bool,
    chunk: usize,
    weights: Weights,
    modern: bool,
    bomless: bool,
    hints: Option<encode_detect::Hints>,
}

fn detect_file(path: Option<&str>, opts: &Options) -> i32 {
    let mut detector = if let Some(hints) = &opts.hints {
        // Any hint arms Modern mode with them applied.
        encode_detect::Detector::modern_with_hints(hints)
    } else if opts.modern {
        encode_detect::Detector::modern()
    } else {
        encode_detect::Detector::new()
    };
    if opts.bomless {
        detector.set_bomless_utf16_32(true);
    }
    opts.weights.apply(&mut detector);
    let mut buffer = vec![0u8; opts.chunk.max(1)];
    let mut failed = false;

    let mut feed = |reader: &mut dyn Read| {
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    detector.feed(&buffer[..n]);
                }
                Err(e) => {
                    if let Some(p) = path {
                        eprintln!("encode-detect: {p}: {e}");
                    } else {
                        eprintln!("encode-detect: {e}");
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
                eprintln!("encode-detect: {p}: {e}");
                return 1;
            }
        },
        None => feed(&mut std::io::stdin()),
    }
    if failed {
        return 1;
    }

    detector.finish();

    if opts.verbose {
        println!();
        for cand in detector.candidates() {
            let enc = cand.encoding.name();
            let conf = cand.confidence;
            // Modern mode adds the provenance column; the compat output
            // stays byte-identical to the reference tool.
            let method = if opts.modern || opts.hints.is_some() {
                format!(", {:?}", cand.method)
            } else {
                String::new()
            };
            match cand.language {
                Some(lang) => println!("\t{enc} / {lang} ({conf:.6}{method})"),
                None => println!("\t{enc} ({conf:.6}{method})"),
            }
        }
    } else if opts.show_lang {
        match detector.best().and_then(|c| c.language) {
            Some(lang) if !lang.is_empty() => println!("{lang}"),
            _ => println!("unknown"),
        }
    } else {
        match detector.best().map(|c| c.encoding) {
            Some(enc) => println!("{}", enc.name()),
            None => println!("unknown"),
        }
    }
    0
}

fn parse_weights(spec: &str) -> Result<Weights, String> {
    let mut entries = Vec::new();
    for pair in spec.split(',') {
        let Some((lang, w)) = pair.split_once(':') else {
            return Err("-w format is lang1:weight1,lang2:weight2...".to_string());
        };
        let w: f32 = w
            .parse()
            .map_err(|_| "-w format is lang1:weight1,lang2:weight2...".to_string())?;
        entries.push((lang.to_string(), w));
    }
    Ok(Weights { entries })
}

/// Resolves one encoding name (the iconv spelling or any WHATWG label).
fn parse_encoding(name: &str) -> Result<encode_detect::Encoding, String> {
    if let Some(e) = encode_detect::Encoding::from_name(name.trim()) {
        return Ok(e);
    }
    encode_detect::Encoding::for_label(name.trim().as_bytes())
        .ok_or_else(|| format!("unknown encoding name: {name:?}"))
}

fn parse_encoding_list(spec: &str) -> Result<Vec<encode_detect::Encoding>, String> {
    let mut out = Vec::new();
    for name in spec.split(',') {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        out.push(parse_encoding(name)?);
    }
    if out.is_empty() {
        return Err("empty encoding list".to_string());
    }
    Ok(out)
}

fn show_version() {
    println!();
    println!("encode-detect Command Line Tool (EncodeDetect)");
    println!("Version {}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Detect the character encoding of files.");
    println!("Bug Report: https://github.com/notepadrust/EncodeDetect/issues");
    println!();
}

fn show_usage() {
    println!();
    println!("encode-detect Command Line Tool");
    println!("Version {}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Usage:");
    println!(" encode-detect [Options] [File]...");
    println!();
    println!("Options:");
    println!(" -v, --version         Print version and build information.");
    println!(" -h, --help            Print this help.");
    println!(
        " -l, --language        Print the detected language (as ISO 639-1 code) rather than encoding."
    );
    println!(" -V, --verbose         Show all candidates and their confidence value.");
    println!(" -w, --weight          Tweak language weights.");
    println!("     --modern          Arm Modern mode (strict UTF-8 validation, tie-breaks,");
    println!("                        richer candidates, method provenance in --verbose).");
    println!("     --bomless-utf16-32 With --modern: also run the BOM-less UTF-16/32 heuristic.");
    println!("     --tld XX          Two-letter country-code TLD prior (implies --modern).");
    println!(
        "     --allow NAMES      Allow only these encodings, comma-separated (implies --modern)."
    );
    println!("     --deny NAMES       Deny these encodings, comma-separated (implies --modern).");
    println!("     --chunk-size N    Feed the detector in N-byte chunks (differential testing).");
    println!();
}

fn main() {
    let mut verbose = false;
    let mut show_lang = false;
    let mut chunk = BUFFER_SIZE;
    let mut modern = false;
    let mut bomless = false;
    let mut files: Vec<String> = Vec::new();
    let mut weights = Weights {
        entries: Vec::new(),
    };
    let mut hints = encode_detect::Hints::new();
    let mut hinted = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let arg = arg.as_str();
        // --weight=... and -wlang:weight forms, like upstream.
        if let Some(spec) = arg.strip_prefix("--weight=") {
            match parse_weights(spec) {
                Ok(w) => weights = w,
                Err(msg) => {
                    println!("{msg}");
                    std::process::exit(1);
                }
            }
            continue;
        }
        if let Some(spec) = arg.strip_prefix("-w").filter(|s| !s.is_empty()) {
            match parse_weights(spec) {
                Ok(w) => weights = w,
                Err(msg) => {
                    println!("{msg}");
                    std::process::exit(1);
                }
            }
            continue;
        }
        if let Some(spec) = arg.strip_prefix("--tld=") {
            hints.tld(spec.trim().to_ascii_lowercase().as_bytes());
            hinted = true;
            continue;
        }
        if let Some(spec) = arg.strip_prefix("--allow=") {
            match parse_encoding_list(spec) {
                Ok(list) => {
                    hints.allow(&list);
                }
                Err(msg) => {
                    eprintln!("encode-detect: --allow: {msg}");
                    std::process::exit(2);
                }
            }
            hinted = true;
            continue;
        }
        if let Some(spec) = arg.strip_prefix("--deny=") {
            match parse_encoding_list(spec) {
                Ok(list) => {
                    hints.deny(&list);
                }
                Err(msg) => {
                    eprintln!("encode-detect: --deny: {msg}");
                    std::process::exit(2);
                }
            }
            hinted = true;
            continue;
        }
        match arg {
            "-V" | "--verbose" => verbose = true,
            "-l" | "--language" => show_lang = true,
            "--modern" => modern = true,
            "--bomless-utf16-32" => {
                modern = true; // the heuristic is a Modern-mode stage
                bomless = true;
            }
            "--tld" => match args.next() {
                Some(t) => {
                    hints.tld(t.trim().to_ascii_lowercase().as_bytes());
                    hinted = true;
                }
                None => {
                    eprintln!("encode-detect: --tld requires a TLD");
                    std::process::exit(2);
                }
            },
            "--allow" => match args.next().map(|s| parse_encoding_list(&s)) {
                Some(Ok(list)) => {
                    hints.allow(&list);
                    hinted = true;
                }
                _ => {
                    eprintln!("encode-detect: --allow requires an encoding list");
                    std::process::exit(2);
                }
            },
            "--deny" => match args.next().map(|s| parse_encoding_list(&s)) {
                Some(Ok(list)) => {
                    hints.deny(&list);
                    hinted = true;
                }
                _ => {
                    eprintln!("encode-detect: --deny requires an encoding list");
                    std::process::exit(2);
                }
            },
            "-v" | "--version" => {
                show_version();
                return;
            }
            "-h" | "--help" => {
                show_usage();
                return;
            }
            "-w" | "--weight" => match args.next().map(|s| parse_weights(&s)) {
                Some(Ok(w)) => weights = w,
                _ => {
                    println!("-w format is lang1:weight1,lang2:weight2...");
                    std::process::exit(1);
                }
            },
            "--chunk-size" => match args.next().and_then(|v| v.parse::<usize>().ok()) {
                Some(n) => chunk = n,
                None => {
                    eprintln!("encode-detect: --chunk-size requires a number");
                    std::process::exit(2);
                }
            },
            "--" => {
                // Everything after -- is a file.
                for f in args.by_ref() {
                    files.push(f);
                }
            }
            _ => files.push(arg.to_string()),
        }
    }

    let multiple = files.len() > 1;
    let mut rc = 0;
    let opts = Options {
        verbose,
        show_lang,
        chunk,
        weights,
        modern,
        bomless,
        hints: hinted.then_some(hints),
    };
    if files.is_empty() {
        rc = detect_file(None, &opts);
    } else {
        for f in &files {
            if multiple {
                print!("{f}: ");
            }
            rc |= detect_file(Some(f), &opts);
        }
    }
    std::process::exit(rc);
}
