//! First-party BibTeX verification.
//!
//! The `bib` lexer has no C++ reference oracle: upstream's colouriser
//! segfaults on every `name = value` line (an `IsAlphaNumeric` helper that
//! recurses into itself) and reads a fold level one line past the document
//! end (its own harness aborts). The expected outputs committed under
//! `tests/upstream-examples/bib/` are therefore hand-verified: the
//! entry/comment/brace paths were cross-checked byte-for-byte against the
//! compiled reference through the clamped harness, and the value paths
//! (which the reference cannot execute at all) were derived from the
//! documented algorithm and reviewed run by run.
//!
//! `regenerate_corpus_when_asked` regenerates those expected files for
//! maintainers:
//!
//! ```text
//! BIB_CORPUS_REGEN=1 cargo test -p notepadrust-syntax --test bibtex
//! ```
//!
//! Review the diff before committing; the formatter functions are copied
//! from `tests/upstream_examples.rs` and must stay in sync with it.

use std::fs;

use notepadrust_syntax::document::Document;
use notepadrust_syntax::test_support::TestDocument;

const KEYWORDS: &[u8] = b"article book booklet conference inbook incollection inproceedings manual mastersthesis misc phdthesis proceedings techreport unpublished string url";

fn corpus_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("upstream-examples")
        .join("bib")
}

fn lex_document(text: &[u8]) -> TestDocument {
    let mut lexer = notepadrust_syntax::create_lexer("bib").expect("bib lexer");
    lexer.word_list_set(0, KEYWORDS);
    lexer.property_set("fold", b"1");
    lexer.property_set("fold.compact", b"1");
    let mut doc = TestDocument::new();
    doc.set(text);
    lexer.lex(0, doc.length(), 0, &mut doc);
    lexer.fold(0, doc.length(), 0, &mut doc);
    doc
}

// Copied from tests/upstream_examples.rs (kept in sync).
fn marked_document(doc: &TestDocument) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev_style: i16 = -1;
    for pos in 0..doc.length() {
        let style_now = i16::from(doc.style_at(pos));
        if style_now != prev_style {
            out.extend_from_slice(format!("{{{}}}", style_now as u8).as_bytes());
            prev_style = style_now;
        }
        let mut ch = [0u8];
        doc.get_char_range(&mut ch, pos);
        out.push(ch[0]);
    }
    out
}

// Copied from tests/upstream_examples.rs (kept in sync).
fn print_level(out: &mut Vec<u8>, level: i32) {
    let level_now = level & 0xFFF;
    let level_next = level >> 16;
    let level_flags = (level >> 12) & 0xF;
    let fold_symbol = if level & 0x2000 != 0 {
        '+'
    } else if level_now > 0x400 {
        '|'
    } else {
        ' '
    };
    out.extend_from_slice(
        format!(" {level_flags:x} {level_now:3x} {level_next:3x} {fold_symbol} ").as_bytes(),
    );
}

// Copied from tests/upstream_examples.rs (kept in sync).
fn folded_document(doc: &mut TestDocument) -> Vec<u8> {
    let mut out = Vec::new();
    let mut line_prev: isize = -1;
    let mut ch = 0u8;
    for pos in 0..doc.length() {
        let line_now = doc.line_from_position(pos);
        if line_prev < line_now {
            print_level(&mut out, doc.get_level(line_now));
            line_prev = line_now;
        }
        let mut buf = [0u8];
        doc.get_char_range(&mut buf, pos);
        ch = buf[0];
        out.push(ch);
    }
    if ch == b'\n' {
        // Extra empty line
        print_level(&mut out, doc.get_level(line_prev + 1));
    }
    out
}

#[test]
fn regenerate_corpus_when_asked() {
    if std::env::var("BIB_CORPUS_REGEN").is_err() {
        return;
    }
    let dir = corpus_dir();
    for name in ["basic.bib", "novalues.bib", "cornercases.bib"] {
        let text = fs::read(dir.join(name)).expect("read corpus document");
        let mut doc = lex_document(&text);
        let styled = marked_document(&doc);
        let folded = folded_document(&mut doc);
        fs::write(dir.join(format!("{name}.styled")), &styled).expect("write styled");
        fs::write(dir.join(format!("{name}.folded")), &folded).expect("write folded");
        let styled_len = styled.len();
        let folded_len = folded.len();
        println!("regenerated {name}.styled ({styled_len}B) and {name}.folded ({folded_len}B)");
    }
}

#[test]
fn value_branches_reach_every_state() {
    // Every SCE_BIBTEX_* state is reachable without crashing across the
    // corpus; upstream's reference cannot execute any of the value shapes
    // at all.
    let mut seen = [false; 7];
    for name in ["basic.bib", "novalues.bib", "cornercases.bib"] {
        let text = fs::read(corpus_dir().join(name)).expect("corpus doc");
        let doc = lex_document(&text);
        for pos in 0..doc.length() {
            seen[doc.style_at(pos) as usize] = true;
        }
    }
    for (style, was_seen) in seen.iter().enumerate() {
        assert!(was_seen, "corpus never reaches SCE_BIBTEX state {style}");
    }
}
