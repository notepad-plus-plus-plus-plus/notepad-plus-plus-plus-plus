//! First-party corpus: documents and hand-verified expected outputs for
//! lexers that have no reference oracle (`bib`, Phase 1).
//!
//! The reference BibTeX colouriser crashes on every input that reaches a
//! parameter value (its local `IsAlphaNumeric` calls itself — measured:
//! stack overflow, SIGSEGV) and reads fold levels two lines past the
//! document end on every input (measured: `std::out_of_range` in its own
//! harness; only clamped hosts survive). No differential oracle can
//! exist for it, so the evidence bar is this corpus: documents covering
//! the documented behaviour, expected styles and levels verified by hand
//! against the algorithm (see
//! `firstparty-examples/bib/VERIFICATION.md` for the per-document
//! reasoning), asserted three ways:
//!
//! - **Whole document**: the styles and fold levels must equal the
//!   committed expectations byte for byte.
//! - **Per-line restart** (the TestLexers discipline): restarting the
//!   lexer at each line, seeded with the style byte before it, must
//!   converge to the same document state. The colouriser's back-scan
//!   rewinds every restart to the enclosing `@` (or the document
//!   start), so every corpus document converges — the only exempt
//!   document is the empty document (no line to lex, the per-line
//!   harness never invokes the lexer).
//! - **CRLF/LF equivalence** (the standing stability invariant): the
//!   styles of the `\r` of a `\r\n` pair equal the styles of the `\n`
//!   at the corresponding LF positions, and the fold levels are equal.

use std::fs;
use std::path::{Path, PathBuf};

use notepadrust_syntax::constants::*;
use notepadrust_syntax::document::Document;
use notepadrust_syntax::lexer_module::Lexer5;
use notepadrust_syntax::test_support::TestDocument;

/// The standard BibTeX entry names, from the reference `LexBibTeX.cxx`
/// comment list (article … url), as a host would install them in
/// word-list slot 0.
const BIBTEX_ENTRY_NAMES: &[u8] =
    b"article book booklet conference inbook incollection inproceedings manual mastersth \
      misc phdthesis proceedings techreport unpublished string url";

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("firstparty-examples")
        .join("bib")
}

struct Expected {
    styles: Vec<i32>,
    levels: Vec<i32>,
}

fn parse_expected(text: &str) -> Expected {
    let mut styles: Option<Vec<i32>> = None;
    let mut levels: Option<Vec<i32>> = None;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(count) = line.strip_prefix("styles:") {
            let count: usize = count.trim().parse().expect("styles count");
            let parsed = if count == 0 {
                Vec::new()
            } else {
                let values = lines.next().expect("styles values");
                parse_ints(values, count)
            };
            styles = Some(parsed);
        } else if let Some(count) = line.strip_prefix("levels:") {
            let count: usize = count.trim().parse().expect("levels count");
            let parsed = if count == 0 {
                Vec::new()
            } else {
                let values = lines.next().expect("levels values");
                parse_ints(values, count)
            };
            levels = Some(parsed);
        }
    }
    Expected {
        styles: styles.expect("styles section"),
        levels: levels.expect("levels section"),
    }
}

fn parse_ints(values: &str, count: usize) -> Vec<i32> {
    let parsed: Vec<i32> = values
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().parse().expect("integer"))
        .collect();
    assert_eq!(parsed.len(), count, "value count");
    parsed
}

fn documents() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(corpus_dir())
        .expect("firstparty corpus")
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "bib"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no corpus documents found");
    paths
}

fn fresh_lexer() -> Box<dyn Lexer5> {
    let mut lexer = notepadrust_syntax::create_lexer("bib").expect("bib in catalogue");
    assert_eq!(lexer.word_list_set(0, BIBTEX_ENTRY_NAMES), 0);
    lexer
}

fn run_whole(text: &[u8]) -> (Vec<u8>, Vec<i32>) {
    let mut lexer = fresh_lexer();
    let mut doc = TestDocument::new();
    doc.set(text);
    lexer.lex(0, doc.length(), 0, &mut doc);
    lexer.fold(0, doc.length(), 0, &mut doc);
    let styles = (0..doc.length()).map(|p| doc.style_at(p)).collect();
    let levels = (0..=doc.max_line()).map(|l| doc.get_level(l)).collect();
    (styles, levels)
}

fn run_per_line(text: &[u8]) -> (Vec<u8>, Vec<i32>) {
    let mut lexer = fresh_lexer();
    let mut doc = TestDocument::new();
    doc.set(text);
    // TestLexers-style: restart each line, seeded with the style byte
    // before the line start.
    let mut start = 0usize;
    let length = doc.length() as usize;
    while start < length {
        let line = doc.line_from_position(start as isize) as usize;
        let next_start = doc.line_start((line + 1) as isize) as usize;
        let end = if next_start > start {
            next_start
        } else {
            length
        };
        let style_start = if start > 0 {
            i32::from(doc.style_at(start as isize - 1))
        } else {
            0
        };
        lexer.lex(start, (end - start) as isize, style_start, &mut doc);
        lexer.fold(start, (end - start) as isize, style_start, &mut doc);
        start = end;
    }
    let styles = (0..doc.length()).map(|p| doc.style_at(p)).collect();
    let levels = (0..=doc.max_line()).map(|l| doc.get_level(l)).collect();
    (styles, levels)
}

#[test]
fn bib_is_in_the_catalogue_with_reference_identity() {
    // Catalogue position: the reference registers `bib` between
    // `batch` and `blitzbasic`.
    let cat = notepadrust_syntax::catalogue();
    let index = cat
        .modules()
        .iter()
        .position(|m| m.language_name == "bib")
        .expect("bib registered");
    assert_eq!(cat.name(index.saturating_sub(1)), "batch");
    assert_eq!(cat.name(index + 1), "blitzbasic");
    let module = cat.modules()[index];
    assert_eq!(module.language, SCLEX_BIBTEX);
    assert_eq!(SCLEX_BIBTEX, 116);
    // Style metadata: the reference snapshot records no LexicalClass
    // array and one word list, "Entry Names".
    assert!(module.lex_classes.is_empty());
    assert_eq!(module.num_word_lists(), 1);
    assert_eq!(module.word_list_description(0), "Entry Names");
    let mut lexer = fresh_lexer();
    assert_eq!(lexer.get_identifier(), SCLEX_BIBTEX);
    assert_eq!(lexer.get_name(), "bib");
    assert_eq!(lexer.describe_word_list_sets(), "Entry Names");
    // No OptionSet in the reference lexer: PropertyNames is empty and
    // PropertyType answers the boolean default for anything.
    assert_eq!(lexer.property_names(), "");
    assert_eq!(lexer.property_type("fold.compact"), SC_TYPE_BOOLEAN);
    assert_eq!(lexer.describe_property("fold.compact"), "");
    // The property surface is the PropSet bag: every property is stored
    // and reported (0 when the stored value changed, -1 when not).
    assert_eq!(lexer.property_set("fold.compact", b"0"), 0);
    assert_eq!(lexer.property_get("fold.compact"), b"0");
    assert_eq!(lexer.property_set("fold.compact", b"0"), -1);
    assert_eq!(lexer.property_set("anything", b"x"), 0);
    assert_eq!(lexer.property_get("anything"), b"x");
}

#[test]
fn whole_document_matches_the_hand_verified_expectations() {
    for path in documents() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let expected = parse_expected(
            &fs::read_to_string(expected_of(&path)).unwrap_or_else(|e| panic!("{name}: {e}")),
        );
        let (styles, levels) = run_whole(&text);
        assert_eq!(
            styles.len(),
            expected.styles.len(),
            "{name}: style count differs from the committed expectation"
        );
        for (pos, (got, want)) in styles.iter().zip(&expected.styles).enumerate() {
            assert_eq!(i32::from(*got), *want, "{name}: style at byte {pos}");
        }
        assert_eq!(
            levels.len(),
            expected.levels.len(),
            "{name}: level count differs from the committed expectation"
        );
        for (line, (got, want)) in levels.iter().zip(&expected.levels).enumerate() {
            assert_eq!(got, want, "{name}: fold level of line {line}");
        }
    }
}

#[test]
fn per_line_restart_converges_to_the_whole_document_result() {
    for path in documents() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        if text.is_empty() {
            // The empty document has no line to lex: the per-line
            // harness never invokes the lexer, so its document state is
            // the untouched default (see VERIFICATION.md).
            continue;
        }
        let whole = run_whole(&text);
        let per_line = run_per_line(&text);
        assert_eq!(
            per_line.0, whole.0,
            "{name}: per-line restart diverged in styles"
        );
        assert_eq!(
            per_line.1, whole.1,
            "{name}: per-line restart diverged in fold levels"
        );
    }
}

#[test]
fn crlf_line_ends_are_style_and_level_equivalent() {
    for path in documents() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let lf = fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let crlf: Vec<u8> = lf
            .iter()
            .flat_map(|&b| {
                if b == b'\n' {
                    vec![b'\r', b'\n']
                } else {
                    vec![b]
                }
            })
            .collect();
        let (lf_styles, lf_levels) = run_whole(&lf);
        let (crlf_styles, crlf_levels) = run_whole(&crlf);
        assert_eq!(
            crlf_levels, lf_levels,
            "{name}: fold levels differ between \\n and \\r\\n line ends"
        );
        // Walk both documents together: an inserted \r must carry the
        // same style as the \n it precedes; every other byte must carry
        // the same style as its LF counterpart.
        let mut li = 0usize;
        let mut ci = 0usize;
        while li < lf.len() {
            if lf[li] == b'\n' {
                while ci < crlf.len() && crlf[ci] == b'\r' {
                    assert_eq!(
                        crlf_styles[ci], lf_styles[li],
                        "{name}: \\r of a \\r\\n pair styled differently from its \\n"
                    );
                    ci += 1;
                }
            }
            assert_eq!(
                crlf_styles[ci], lf_styles[li],
                "{name}: style of byte {li} differs between line-ending shapes"
            );
            li += 1;
            ci += 1;
        }
    }
}

#[test]
fn reference_verified_corners() {
    // The two corners verified against the compiled reference itself on
    // a clamped host (a real Scintilla host clamps out-of-range fold
    // access the same way; see VERIFICATION.md):
    // - the empty document leaves line 0 at base | white-flag (5120);
    // - a plain document without any `@` writes base levels (1024) for
    //   content lines and 5120 for the implicit final line.
    let (empty_styles, empty_levels) = run_whole(b"");
    assert!(empty_styles.is_empty());
    assert_eq!(empty_levels, vec![0x400 | SC_FOLDLEVELWHITEFLAG]);

    let (styles, levels) = run_whole(b"hello\n");
    assert!(styles.iter().all(|&s| s == SCE_BIBTEX_DEFAULT as u8));
    assert_eq!(levels, vec![0x400, 0x400 | SC_FOLDLEVELWHITEFLAG]);
}

#[test]
fn the_reference_crash_inputs_are_defined_here() {
    // The inputs that crash the reference colouriser (any parameterised
    // entry — stack overflow through the self-recursive IsAlphaNumeric)
    // produce defined output here; the corpus covers them
    // (`entries.bib`, `params.bib`, ...), and one representative case
    // is asserted directly.
    let (styles, _) = run_whole(b"@article{k, author = {X}}\n");
    // Byte map: 0..8 "@article" (ENTRY), 8 '{' (DEFAULT), 9 'k' (KEY),
    // 10 ',' (DEFAULT), 11..19 " author " (PARAMETER, through the space
    // before '='), 19 '=' (DEFAULT), 20..24 " {X}" (VALUE: from the byte
    // after '=' through the brace the value scan consumes), 24 '}' of
    // the entry (DEFAULT — the scan decrements the fold level and ends
    // the entry), 25 '\n' (DEFAULT).
    let expected = [
        (0usize, SCE_BIBTEX_ENTRY),
        (7, SCE_BIBTEX_ENTRY),
        (8, SCE_BIBTEX_DEFAULT),
        (9, SCE_BIBTEX_KEY),
        (10, SCE_BIBTEX_DEFAULT),
        (11, SCE_BIBTEX_PARAMETER),
        (17, SCE_BIBTEX_PARAMETER),
        (18, SCE_BIBTEX_PARAMETER),
        (19, SCE_BIBTEX_DEFAULT),
        (20, SCE_BIBTEX_VALUE),
        (21, SCE_BIBTEX_VALUE),
        (22, SCE_BIBTEX_VALUE),
        (23, SCE_BIBTEX_VALUE),
        (24, SCE_BIBTEX_DEFAULT),
        (25, SCE_BIBTEX_DEFAULT),
    ];
    for (pos, want) in expected {
        assert_eq!(
            i32::from(styles[pos]),
            want,
            "style of byte {pos} in the crash-input representative"
        );
    }
}

fn expected_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap().to_os_string();
    name = {
        let mut s = name.into_string().unwrap();
        s.truncate(s.len() - ".bib".len());
        s.push_str(".expected");
        s.into()
    };
    path.with_file_name(name)
}
