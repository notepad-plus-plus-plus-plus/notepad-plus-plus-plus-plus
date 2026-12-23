//! Integration tests for the public document statistics API.
//!
//! Everything goes through `npp_core`'s public interface: [`document_stats`]
//! on an engine document, with line counts cross-checked against the
//! [`LineEndingCensus`] that [`Document::from_rope`] reports.

use npp_core::{
    DocumentStats, EngineDocument, LineEndingCensus, document_stats, remove_blank_lines,
};

fn stats_of(text: &str) -> DocumentStats {
    document_stats(&npp_core::from_str(text))
}

#[test]
fn line_counts_match_the_document_census_on_every_terminator_style() {
    let cases = [
        ("a\nb\nc\n", (3, 0, 0)),
        ("a\r\nb\r\nc\r\n", (0, 3, 0)),
        ("a\rb\rc\r", (0, 0, 3)),
        ("a\r\nb\nc\rd\n", (2, 1, 1)),
    ];
    for (text, (lf, crlf, cr)) in cases {
        let roped = npp_core::from_str(text);
        let stats = document_stats(&roped);
        let census = npp_core::line_ending_census(&roped);
        assert_eq!(
            stats.lines as u64, census.lines,
            "census agrees for {text:?}"
        );
        assert_eq!(
            census,
            LineEndingCensus {
                lf,
                crlf,
                cr,
                lines: lf + crlf + cr
            }
        );
    }
    // The documented rules.
    assert_eq!(stats_of("a\nb\n").lines, 2);
    assert_eq!(stats_of("a\n").lines, 1);
    assert_eq!(stats_of("").lines, 0);
    assert_eq!(stats_of("a").lines, 1);
}

#[test]
fn words_are_unicode_whitespace_separated_runs() {
    assert_eq!(stats_of("hello world").words, 2);
    assert_eq!(stats_of("a\tb\rc\nd\n").words, 4);
    // NBSP and ideographic space separate words too.
    assert_eq!(stats_of("a\u{A0}b\u{3000}c").words, 3);
    assert_eq!(stats_of("   \n\t\r\n").words, 0);
}

#[test]
fn cjk_text_counts_one_word_per_space_separated_run() {
    // The documented rule: scripts without inter-word spaces count as one
    // word per run.
    assert_eq!(stats_of("日本語の文章です").words, 1);
    assert_eq!(stats_of("日本語 東京\n").words, 2);
    let stats = stats_of("日本語 東京\n");
    assert_eq!(stats.chars_no_whitespace, 5);
    assert_eq!(stats.chars, 7);
    assert_eq!(stats.lines, 1);
}

#[test]
fn char_counts_are_consistent() {
    let text = "alpha beta\r\ngamma\t\t日本語 \n \nend";
    let roped = npp_core::from_str(text);
    let stats = document_stats(&roped);
    let whitespace = text.chars().filter(|ch| ch.is_whitespace()).count();
    assert_eq!(stats.chars, npp_core::char_count(&roped));
    assert_eq!(stats.chars, text.chars().count());
    assert_eq!(stats.chars, stats.chars_no_whitespace + whitespace);
}

#[test]
fn empty_and_single_line_documents() {
    assert_eq!(
        document_stats(&EngineDocument::new()),
        DocumentStats {
            lines: 0,
            words: 0,
            chars: 0,
            chars_no_whitespace: 0,
        }
    );
    assert_eq!(
        stats_of("only line"),
        DocumentStats {
            lines: 1,
            words: 2,
            chars: 9,
            chars_no_whitespace: 8,
        }
    );
    // A whitespace-only document has lines but no words.
    assert_eq!(stats_of("  \n\t\n").words, 0);
    assert_eq!(stats_of("  \n\t\n").lines, 2);
}

#[test]
fn large_document_stats_match_an_independent_recount() {
    // 30k generated lines, multi-chunk: blanks every third line, repeated
    // words every fourth non-blank line.
    let mut source = String::new();
    for index in 0..30_000 {
        if index % 3 == 0 {
            source.push('\n');
        } else {
            source.push_str("word");
            source.push_str(&index.to_string());
            if index % 4 == 0 {
                source.push_str(" word");
            }
            source.push('\n');
        }
    }
    let roped = npp_core::from_str(&source);
    assert!(
        roped.len() > 8 * 1024,
        "the input spans several engine segments"
    );
    let stats = document_stats(&roped);

    assert_eq!(stats.lines, 30_000);
    assert_eq!(stats.words, 20_000 + 20_000 / 4);
    assert_eq!(stats.chars, npp_core::char_count(&roped));
    assert_eq!(stats.chars, source.chars().count());
    assert_eq!(
        stats.chars_no_whitespace,
        source.chars().filter(|ch| !ch.is_whitespace()).count()
    );

    // Cross-check with the blank operations: stripping every blank line
    // leaves exactly the non-blank lines, one word-run set per line.
    let stripped = remove_blank_lines(&roped);
    assert_eq!(document_stats(&stripped).lines, 20_000);
    assert_eq!(document_stats(&stripped).words, stats.words);
}
