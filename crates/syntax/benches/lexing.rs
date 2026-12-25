//! Lexing and folding throughput benchmarks.
//!
//! `cargo bench -p notepadrust-syntax [-- <args>]`
//!
//! Arguments:
//!
//! - a positional substring — only run cases whose id contains it
//! - `--list` — print the case ids and exit
//! - `--quick` — shorter runs (about 0.3 ms per batch, 3 batches); for CI
//!   smoke runs where precision matters less
//! - `--json` — one JSON object per line instead of the human table
//! - `--fixtures` — append the differential-fixture corpus (one benchmark
//!   case per `tests/fixtures/manifest.json` entry) to the corpus cases;
//!   the head-to-head driver (`tools/head_to_head.py`) runs the same
//!   documents through the compiled C++ reference (`tools/reference_bench.cpp`)
//!   with the same methodology, so the two outputs are directly comparable
//! - `--dump-cases` — print the corpus case table as JSON and exit (the
//!   head-to-head driver uses it to feed the C++ side)
//! - `--bench` — ignored (Cargo passes it when running via `cargo bench`)
//!
//! The harness is deliberately dependency-free: batches are timed with
//! `std::time::Instant` and the median batch is reported. Every case lexes a
//! document from the vendored upstream corpus (`tests/upstream-examples/`),
//! so the inputs are the same bytes the byte-exactness tests verify, and no
//! benchmark data has to be maintained separately. Three metrics are
//! measured per case:
//!
//! - `lex whole` — [`Lexer5::lex`] over the whole document, the cost of a
//!   full re-colourise.
//! - `fold whole` — [`Lexer5::fold`] over the whole document, with the
//!   `fold` option enabled like a host that turns folding on. A dash means
//!   the `Fold` method is a no-op for that lexer: hypertext computes its
//!   fold levels inline during `lex` (so its folding cost is included in
//!   the lex numbers), and markdown/errorlist define no folder at all.
//! - `relex 5 lines` — `lex` of a five-line window starting at a
//!   mid-document line boundary with the initial style taken from the
//!   character before the window, exactly as a host restarts incremental
//!   lexing after an edit. The share column shows this cost relative to the
//!   full-document pass, which is the incremental-processing win. Note that
//!   the cpp lexer's restart cost includes rebuilding the preprocessor
//!   define table from the define history below the restart line, exactly
//!   as the reference does; define-heavy documents (the `@1m` tiled
//!   `AllStyles.cxx` repeats one `#define` per region) pay proportionally.
//!
//! Cases suffixed `@1m` are the same documents tiled to about 1 MiB to
//! exercise large-document behaviour beyond the CPU caches. Setting up the
//! document (`TestDocument::set`) is not part of any measurement; the timed
//! operations are the lexer calls alone.

use std::cmp::Ordering;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use notepadrust_syntax::document::Document;
use notepadrust_syntax::lexer_module::Lexer5;
use notepadrust_syntax::test_support::TestDocument;

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Lines of context re-lexed by the incremental metric.
const WINDOW_LINES: usize = 5;

/// A benchmark case: a corpus document, the lexer that owns it, and a
/// representative keyword configuration (self-authored keyword lists of the
/// language; the corpus properties are configuration, not benchmark input,
/// and keyword-list size is what shapes lookup cost).
struct Case {
    id: &'static str,
    language: &'static str,
    file: &'static str,
    /// Word lists 0..8; empty entries are left unset.
    keywords: [&'static str; 8],
    /// Extra lexer properties (`key`, `value`) applied after folding is
    /// enabled, for options a host must set for the folder to run.
    props: &'static [(&'static str, &'static str)],
}

const CASES: &[Case] = &[
    Case {
        id: "cpp/AllStyles.cxx",
        language: "cpp",
        file: "cpp/AllStyles.cxx",
        keywords: [
            "alignas alignof and auto bool break case catch char class const constexpr continue \
             decltype default delete do double dynamic_cast else enum explicit export extern \
             false float for friend goto if inline int long mutable namespace new noexcept not \
             nullptr operator or override private protected public register return short signed \
             sizeof static static_assert static_cast struct switch template this throw true try \
             typedef typeid typename union unsigned using virtual void volatile while",
            "size_t std string vector map set",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "python/AllStyles.py",
        language: "python",
        file: "python/AllStyles.py",
        keywords: [
            "and as assert async await break class continue def del elif else except False \
             finally for from global if import in is lambda None nonlocal not or pass raise \
             return True try while with yield",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "hypertext/mako.html",
        language: "hypertext",
        file: "hypertext/mako.html",
        keywords: [
            "a abbr address area article aside audio b base bdi bdo blockquote body br button \
             canvas caption cite code col colgroup data datalist dd del details dfn dialog div \
             dl dt em embed fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 head \
             header hr html i iframe img input ins kbd label legend li link main map mark menu \
             meta meter nav noscript object ol optgroup option output p param picture pre \
             progress q rp rt ruby s samp script section select small source span strong style \
             sub summary sup table tbody td template textarea tfoot th thead time title tr \
             track u ul var video wbr",
            "async await break case catch class const continue debugger default delete do else \
             export extends finally for function if import in instanceof let new return static \
             super switch this throw try typeof var void while with yield",
            "dim sub function if then else end while wend for next do loop select case const set \
             nothing redim preserve",
            "",
            "",
            "",
            "",
            "",
        ],
        // The HTML folder is disabled unless `fold.html` is set, like a host
        // that turns on tag folding.
        props: &[("fold.html", "1")],
    },
    Case {
        id: "bash/199Numbers.bsh",
        language: "bash",
        file: "bash/199Numbers.bsh",
        keywords: [
            "case cat do done echo elif else esac exit export fi find for function if in local \
             print printf pwd read readonly return set setopt shift source then trap until use \
             while",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "rust/Issue268.rs",
        language: "rust",
        file: "rust/Issue268.rs",
        keywords: [
            "as async await break const continue crate dyn else enum extern false fn for if impl \
             in let loop match mod move mut pub ref return self Self static struct super trait \
             true type unsafe use where while",
            "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize String \
             Vec Option Result Box",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "sql/AllStyles.sql",
        language: "sql",
        file: "sql/AllStyles.sql",
        keywords: [
            "add all alter and any as asc authorization backup begin between break browse bulk \
             by cascade case check checkpoint close clustered column commit compute constraint \
             continue create cross current cursor database deallocate declare default delete \
             deny desc disk distinct distributed drop dump else end errlvl escape except exec \
             execute exists exit fetch file for foreign from full function goto grant group \
             having holdlock identity if in index inner insert intersect into is join key \
             kill left like load merge nocheck nonclustered not null nullif off offsets on open \
             option or order outer over percent precision primary print proc procedure public \
             raiserror read reconfigure references restore restrict return revoke rollback \
             rowcount rule save schema select session_user set setuser shutdown some statistics \
             table top tran transaction trigger truncate try union unique unpivot update use \
             user values varying view waitfor when where while with",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "yaml/x.yaml",
        language: "yaml",
        file: "yaml/x.yaml",
        keywords: ["true false yes no on off null", "", "", "", "", "", "", ""],
        props: &[],
    },
    Case {
        id: "markdown/AllStyles.md",
        language: "markdown",
        file: "markdown/AllStyles.md",
        keywords: ["", "", "", "", "", "", "", ""],
        props: &[],
    },
    Case {
        id: "perl/perl-test-sub-prototypes.pl",
        language: "perl",
        file: "perl/perl-test-sub-prototypes.pl",
        keywords: [
            "and cmp do else elsif eq foreach for ge gt if last le lt my ne next not or our \
             package redo ref require return sub unless until use while xor",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "fortran/test_fortran_folding.f90",
        language: "fortran",
        file: "fortran/test_fortran_folding.f90",
        keywords: [
            "allocate assignment backspace call case character close common complex contains \
             continue cycle data deallocate default dimension do else end enddo endfile endif \
             entry exit external file for format function goto if implicit include inout \
             inquire integer intent interface intrinsic logical module none nullify open only \
             operator optional out parameter pause print private procedure program public real \
             recursive result return rewind save select stop subroutine target then to type use \
             where while",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "vb/AllStyles.vb",
        language: "vb",
        file: "vb/AllStyles.vb",
        keywords: [
            "as boolean byref byval call case const dim do double each else elseif end erase \
             error event exit false for friend function get global goto if in input integer is \
             len let lock long loop me mod module new next not nothing object on option or \
             preserve print private public raiseevent redim resume return select set single \
             static stop string sub then to true type unlock until variant wend while with",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
    Case {
        id: "errorlist/AllStyles.err",
        language: "errorlist",
        file: "errorlist/AllStyles.err",
        keywords: ["", "", "", "", "", "", "", ""],
        props: &[],
    },
    Case {
        id: "raku/x.p6",
        language: "raku",
        file: "raku/x.p6",
        keywords: [
            "and but cmp default do does done down eq eager elsif else enum for gather ge given \
             gt has if infix hyper infix if last le leave leg lt loop method mod multi my ne next \
             no not null only or orelse package post pre proto regex repeat require return \
             returns rule say self set sink so sub submethod supers take token try unit unless \
             until use when while where with without xor",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        props: &[],
    },
];

/// The same documents tiled to about 1 MiB: whole-document numbers beyond
/// the CPU caches, and the incremental metric on a large file.
const TILED_CASES: &[&str] = &[
    "cpp/AllStyles.cxx",
    "hypertext/mako.html",
    "python/AllStyles.py",
    "bash/199Numbers.bsh",
];
const TILED_TARGET: usize = 1024 * 1024;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("upstream-examples")
}

fn read_corpus(file: &str) -> Vec<u8> {
    let mut text = fs::read(corpus_dir().join(file))
        .unwrap_or_else(|e| panic!("read corpus document {file}: {e}"));
    if text.starts_with(BOM) {
        text.drain(..BOM.len());
    }
    text
}

/// Repeat `text` (on line boundaries) until at least `target` bytes.
fn tile_to(text: &[u8], target: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target + text.len() + 1);
    while out.len() < target {
        if !out.is_empty() && out.last() != Some(&b'\n') {
            out.push(b'\n');
        }
        out.extend_from_slice(text);
    }
    out
}

fn setup_lexer(case: &Case) -> Box<dyn Lexer5> {
    let mut lexer = notepadrust_syntax::create_lexer(case.language)
        .unwrap_or_else(|| panic!("no lexer {}", case.language));
    for (n, keywords) in case.keywords.iter().enumerate() {
        if !keywords.is_empty() {
            assert_eq!(
                lexer.word_list_set(n as i32, keywords.as_bytes()),
                0,
                "word list {n} rejected for {}",
                case.id
            );
        }
    }
    // Fold like a host that turns folding on; without it most folders return
    // immediately and the fold metric would time a no-op. 0 means applied,
    // -1 means already at that value; both leave folding enabled.
    let result = lexer.property_set("fold", b"1");
    assert!(
        result == 0 || result == -1,
        "fold rejected for {}: {result}",
        case.id
    );
    for (key, value) in case.props {
        let result = lexer.property_set(key, value.as_bytes());
        assert!(
            result == 0 || result == -1,
            "property {key} rejected for {}: {result}",
            case.id
        );
    }
    lexer
}

/// Time `op` in batches and return the median nanoseconds per iteration.
/// Batches are sized for ~`target` so timer overhead stays amortised, and a
/// warm-up pass estimates the per-iteration cost first.
fn measure_median_ns(target: Duration, batches: u32, mut op: impl FnMut()) -> f64 {
    let mut warm = Duration::ZERO;
    let mut runs = 0u32;
    while warm < target / 4 && runs < 32 {
        let t = Instant::now();
        op();
        warm += t.elapsed();
        runs += 1;
    }
    let estimate_ns = warm.as_secs_f64() * 1e9 / f64::from(runs.max(1));
    let batch = ((target.as_secs_f64() * 1e9) / estimate_ns.max(1.0)).clamp(1.0, 20_000.0) as u32;

    let mut samples = Vec::with_capacity(batches as usize);
    for _ in 0..batches {
        let t = Instant::now();
        for _ in 0..batch {
            op();
        }
        samples.push(t.elapsed().as_secs_f64() * 1e9 / f64::from(batch));
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    samples[samples.len() / 2]
}

struct Metrics {
    bytes: usize,
    lex_ns: f64,
    fold_ns: f64,
    /// The re-lex window cost, or `None` when the document was too short
    /// for a representative window (fewer than 12 lines).
    window_ns: Option<f64>,
}

impl Metrics {
    fn mb_per_s(bytes: usize, ns: f64) -> f64 {
        bytes as f64 / 1.048_576e6 / (ns / 1e9)
    }

    /// The incremental window's cost as a share of the full pass (per cent).
    fn window_share(&self) -> Option<f64> {
        self.window_ns.map(|w| 100.0 * w / self.lex_ns)
    }
}

/// The shared measurement core of every case: whole-document `lex`, whole
/// document `fold` with folding enabled, and a mid-document 5-line restart
/// window seeded with the style of the character before it. The document
/// must already be fully styled (a warm-up pass has run).
///
/// `require_window` asserts a window exists (the corpus cases are large
/// enough); fixture documents below 12 lines skip the window instead and
/// report `None`, the same rule `tools/reference_bench.cpp` applies so the
/// head-to-head numbers line up.
fn measure_metrics(
    lexer: &mut dyn Lexer5,
    doc: &mut TestDocument,
    quick: bool,
    require_window: bool,
) -> Metrics {
    let (target, batches) = if quick {
        (Duration::from_micros(300), 3)
    } else {
        (Duration::from_millis(2), 5)
    };

    let lex_ns = measure_median_ns(target, batches, || {
        lexer.lex(0, doc.length(), 0, doc);
    });
    let fold_ns = measure_median_ns(target, batches, || {
        lexer.fold(0, doc.length(), 0, doc);
    });

    // Restart lexing mid-document like a host does after an edit: from a
    // line boundary, with the style of the character before the window.
    let last_line = doc.line_from_position(doc.length());
    let window_line = last_line / 2;
    let start = doc.line_start(window_line).max(0) as usize;
    let end = (doc.line_start(window_line + WINDOW_LINES as isize)).min(doc.length());
    let window_ns = if require_window {
        assert!(
            start > 0 && end as usize > start,
            "document too short for a window"
        );
        Some(measure_and_window(
            lexer,
            doc,
            start,
            end,
            init_style_of(doc, start),
            target,
            batches,
        ))
    } else if last_line >= 11 && start > 0 && end as usize > start {
        Some(measure_and_window(
            lexer,
            doc,
            start,
            end,
            init_style_of(doc, start),
            target,
            batches,
        ))
    } else {
        None
    };

    Metrics {
        bytes: doc.length() as usize,
        lex_ns,
        fold_ns,
        window_ns,
    }
}

fn init_style_of(doc: &TestDocument, start: usize) -> i32 {
    i32::from(doc.style_at(start as isize - 1))
}

fn measure_and_window(
    lexer: &mut dyn Lexer5,
    doc: &mut TestDocument,
    start: usize,
    end: isize,
    init_style: i32,
    target: Duration,
    batches: u32,
) -> f64 {
    let window_len = end - start as isize;
    measure_median_ns(target, batches, || {
        lexer.lex(start, window_len, init_style, doc);
    })
}

fn run_case(case: &Case, text: &[u8], quick: bool) -> Metrics {
    let mut lexer = setup_lexer(case);
    let mut doc = TestDocument::new();
    doc.set(text);
    // One full pass so line states and fold levels are populated before any
    // measurement, exactly like a document that has been open for a while.
    lexer.lex(0, doc.length(), 0, &mut doc);
    lexer.fold(0, doc.length(), 0, &mut doc);
    assert_eq!(doc.styles_text().len(), text.len(), "style byte count");

    let metrics = measure_metrics(lexer.as_mut(), &mut doc, quick, true);
    Metrics {
        bytes: text.len(),
        ..metrics
    }
}

/// One differential fixture as a benchmark case: the same text, word lists
/// and properties the byte-exactness tests verify, driven identically.
#[derive(serde::Deserialize)]
struct FixtureEntry {
    lexer: String,
    name: String,
    keywords: Vec<String>,
    props: String,
    text_file: String,
    #[allow(dead_code)]
    expected_file: String,
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

fn run_fixture_case(entry: &FixtureEntry, quick: bool) -> Metrics {
    let text = fs::read(fixtures_dir().join(&entry.text_file))
        .unwrap_or_else(|e| panic!("fixture {}: {}", entry.name, e));

    let mut lexer = notepadrust_syntax::create_lexer(&entry.lexer)
        .unwrap_or_else(|| panic!("no lexer {}", entry.lexer));
    for (n, kw) in entry.keywords.iter().take(8).enumerate() {
        if kw != "-" {
            // 0 means the list changed, -1 means it was already that
            // value (first-party lexers ship non-empty defaults — the
            // same accepted contract as the differential harness).
            let result = lexer.word_list_set(n as i32, kw.as_bytes());
            assert!(
                result == 0 || result == -1,
                "word list {n} rejected for fixture {}",
                entry.name
            );
        }
    }
    // Fold like a host that turns folding on for every head-to-head case,
    // matching tools/reference_bench.cpp.
    lexer.property_set("fold", b"1");
    if entry.props != "-" {
        for pair in entry.props.split(';') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = pair.split_once('=').expect("prop pair");
            lexer.property_set(key, value.as_bytes());
        }
    }

    let mut doc = TestDocument::new();
    doc.set(&text);
    lexer.lex(0, doc.length(), 0, &mut doc);
    lexer.fold(0, doc.length(), 0, &mut doc);

    measure_metrics(lexer.as_mut(), &mut doc, quick, false)
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = args.iter().any(|a| a == "--list");
    let json = args.iter().any(|a| a == "--json");
    let quick = args.iter().any(|a| a == "--quick");
    // `--fixtures` appends the differential-fixture corpus (one benchmark
    // case per manifest entry) to the corpus cases: the head-to-head driver
    // runs the same documents through the compiled C++ reference.
    let fixtures = args.iter().any(|a| a == "--fixtures");
    // `--no-tiled` drops the `@1m` tiled variants: external comparison
    // tooling runs only the committed documents.
    let no_tiled = args.iter().any(|a| a == "--no-tiled");
    // `--dump-cases` prints the corpus case table as JSON (id, language,
    // file, word lists, properties) and exits, so external tooling can
    // drive the same cases through another engine.
    let dump_cases = args.iter().any(|a| a == "--dump-cases");
    let filter = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_default();

    if dump_cases {
        for case in CASES.iter().filter(|c| c.id.contains(&filter)) {
            let keywords: Vec<String> = case
                .keywords
                .iter()
                .map(|k| serde_json::to_string(k).unwrap())
                .collect();
            let props: Vec<String> = case
                .props
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{{\"key\":{},\"value\":{}}}",
                        serde_json::to_string(k).unwrap(),
                        serde_json::to_string(v).unwrap()
                    )
                })
                .collect();
            println!(
                "{{\"case\":{},\"lexer\":{},\"file\":{},\"keywords\":[{}],\"props\":[{}]}}",
                serde_json::to_string(case.id).unwrap(),
                serde_json::to_string(case.language).unwrap(),
                serde_json::to_string(case.file).unwrap(),
                keywords.join(","),
                props.join(",")
            );
        }
        return;
    }

    let mut jobs: Vec<(&Case, Option<usize>)> = CASES
        .iter()
        .map(|c| (c, None))
        .chain(if no_tiled {
            Vec::new().into_iter()
        } else {
            TILED_CASES
                .iter()
                .map(|id| {
                    (
                        CASES
                            .iter()
                            .find(|c| c.id == *id)
                            .unwrap_or_else(|| panic!("tiled case {id} not in CASES")),
                        Some(TILED_TARGET),
                    )
                })
                .collect::<Vec<_>>()
                .into_iter()
        })
        .filter(|(c, _)| c.id.contains(&filter))
        .collect();
    jobs.sort_by_key(|(c, t)| (t.is_some(), c.id));

    let mut fixture_jobs: Vec<FixtureEntry> = Vec::new();
    if fixtures {
        let manifest = fs::read_to_string(fixtures_dir().join("manifest.json")).expect("manifest");
        fixture_jobs = serde_json::from_str(&manifest).expect("parse manifest");
        // First-party `extended` lexers (dockerfile) live outside the
        // reference catalogue and the C ABI: without the feature their
        // fixtures are absent from the catalogue and bench only under
        // `--features extended` (the reference-comparison corpus never
        // includes them — the reference has no such lexer).
        fixture_jobs.retain(|e| notepadrust_syntax::create_lexer(&e.lexer).is_some());
        if !filter.is_empty() {
            fixture_jobs.retain(|e| {
                format!("fixtures/{}", e.text_file).contains(&filter) || e.lexer.contains(&filter)
            });
        }
        fixture_jobs.sort_by(|a, b| a.text_file.cmp(&b.text_file));
    }

    if list {
        for (c, tiled) in &jobs {
            if tiled.is_some() {
                println!("{}@1m ({})", c.id, c.language);
            } else {
                println!("{} ({})", c.id, c.language);
            }
        }
        for e in &fixture_jobs {
            println!("fixtures/{} ({})", e.text_file, e.lexer);
        }
        return;
    }

    if !json {
        println!(
            "Syntax lexer benchmarks (median of batches; {})\n",
            if quick { "quick mode" } else { "full mode" }
        );
        println!(
            "{:<32} {:>9}  {:>10} {:>8}  {:>10} {:>8}  {:>10} {:>8}",
            "case", "bytes", "lex µs", "MB/s", "fold µs", "MB/s", "relex 5l", "vs full"
        );
    }

    let mut results: Vec<(String, String, Metrics)> = Vec::new();
    for (case, tiled) in &jobs {
        let text = match tiled {
            Some(target) => tile_to(&read_corpus(case.file), *target),
            None => read_corpus(case.file),
        };
        let id = match tiled {
            Some(_) => format!("{}@1m", case.id),
            None => case.id.to_string(),
        };
        let metrics = run_case(case, &text, quick);
        emit_case(&id, case.language, &metrics, json);
        results.push((id, case.language.to_string(), metrics));
    }

    for entry in &fixture_jobs {
        let metrics = run_fixture_case(entry, quick);
        let id = format!("fixtures/{}", entry.text_file);
        emit_case(&id, &entry.lexer, &metrics, json);
        results.push((id, entry.lexer.clone(), metrics));
    }

    if !json && !results.is_empty() {
        let total_bytes: u64 = results.iter().map(|(_, _, m)| m.bytes as u64).sum();
        let lex_ns: f64 = results.iter().map(|(_, _, m)| m.lex_ns).sum();
        println!(
            "\naggregate whole-document lexing: {:.1} MB/s (weighted over {} cases)",
            total_bytes as f64 / 1.048_576e6 / (lex_ns / 1e9),
            results.len()
        );
    }
}

/// Print one case's metrics as a JSON line (the schema shared with
/// `tools/reference_bench.cpp`) or as a human-table row.
fn emit_case(id: &str, language: &str, metrics: &Metrics, json: bool) {
    // A `Fold` call under 100 ns did no work: hypertext folds inline
    // during `lex`, and markdown/errorlist define no folder. Report
    // nothing rather than a bogus throughput.
    let folds = metrics.fold_ns >= 100.0;
    if json {
        let fold_ns = if folds {
            format!("{:.1}", metrics.fold_ns)
        } else {
            "null".to_string()
        };
        let fold_mbps = if folds {
            format!("{:.1}", Metrics::mb_per_s(metrics.bytes, metrics.fold_ns))
        } else {
            "null".to_string()
        };
        let window_ns = match metrics.window_ns {
            Some(w) => format!("{w:.1}"),
            None => "null".to_string(),
        };
        let share = match metrics.window_share() {
            Some(s) => format!("{s:.2}"),
            None => "null".to_string(),
        };
        println!(
            "{{\"case\":\"{}\",\"lexer\":\"{}\",\"bytes\":{},\"lex_ns\":{:.1},\
             \"lex_mbps\":{:.1},\"fold_ns\":{},\"fold_mbps\":{},\
             \"relex_window_ns\":{},\"relex_share_pct\":{}}}",
            id,
            language,
            metrics.bytes,
            metrics.lex_ns,
            Metrics::mb_per_s(metrics.bytes, metrics.lex_ns),
            fold_ns,
            fold_mbps,
            window_ns,
            share
        );
    } else {
        let fold_us = if folds {
            format!("{:>10.1}", metrics.fold_ns / 1e3)
        } else {
            format!("{:>10}", "-")
        };
        let fold_mbps = if folds {
            format!("{:>8.1}", Metrics::mb_per_s(metrics.bytes, metrics.fold_ns))
        } else {
            format!("{:>8}", "-")
        };
        let window_us = match metrics.window_ns {
            Some(w) => format!("{:>10.1}", w / 1e3),
            None => format!("{:>10}", "-"),
        };
        let share = match metrics.window_share() {
            Some(s) => format!("{:>6.1}%", s),
            None => format!("{:>7}", "-"),
        };
        println!(
            "{:<32} {:>9}  {:>10.1} {:>8.1}  {} {}  {} {}",
            id,
            thousands(metrics.bytes),
            metrics.lex_ns / 1e3,
            Metrics::mb_per_s(metrics.bytes, metrics.lex_ns),
            fold_us,
            fold_mbps,
            window_us,
            share
        );
    }
}
