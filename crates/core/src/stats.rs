//! Document statistics computed in one streaming pass.
//!
//! [`document_stats`] counts the lines, words, characters, and
//! non-whitespace characters of the engine document the way an editor's
//! status bar wants them: walking the document's lines once, keeping only
//! a handful of counters live, and never materializing the text.
//!
//! # Counting rules
//!
//! - **Lines** follow the same rules as [`crate::LineEndingCensus`]: LF,
//!   CRLF, and CR all count as line breaks (never double-counted), a
//!   trailing terminator adds no extra empty line, and an empty document has
//!   zero lines — so `"a\nb\n"` is 2 lines, `"a\n"` is 1, and `""` is 0.
//! - **Words** are maximal runs of non-whitespace characters, separated by
//!   any [`char::is_whitespace`] character — spaces, tabs, newlines, and
//!   Unicode whitespace such as NBSP or ideographic space. The rule to keep
//!   in mind: scripts that do not use spaces between words, like CJK text,
//!   count as one word per run, so `"日本語の文章"` is a single word. This
//!   is the same convention most editors use for the word count.
//! - **Characters** is the engine document's character count
//!   ([`crate::char_count`]), line terminators included, matching what the
//!   editor's cursor positions measure.
//! - **Non-whitespace characters** excludes every
//!   [`char::is_whitespace`](char::is_whitespace) character, terminators
//!   included.

use crate::EngineDocument;
use crate::line_ending::CensusScanner;
use crate::text::LineIter;

/// Counts of a document's lines, words, and characters.
///
/// All counters are produced by one streaming pass over the document's
/// lines; see the [module documentation](self) for the exact counting rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DocumentStats {
    /// Number of lines, per the [`crate::LineEndingCensus`] counting rules.
    pub lines: usize,
    /// Number of whitespace-separated word runs. CJK text without spaces
    /// counts as one word per run.
    pub words: usize,
    /// Total character count, line terminators included.
    pub chars: usize,
    /// Character count excluding Unicode whitespace (terminators included
    /// in the exclusion).
    pub chars_no_whitespace: usize,
}

/// Computes [`DocumentStats`] for `text` in one pass over its lines.
///
/// The pass keeps only fixed-size counters alive — a line-ending scanner, a
/// word-run flag, and tallies — so memory stays bounded no matter how large
/// the document is.
pub fn document_stats(text: &EngineDocument) -> DocumentStats {
    let mut scanner = CensusScanner::new();
    let mut words = 0usize;
    let mut chars_no_whitespace = 0usize;
    let mut in_word = false;
    let mut chars = 0usize;
    for (content, terminator) in LineIter::new(text) {
        // The scanner is byte-based and counts line breaks exactly like the
        // document census, CRLF pairs across line boundaries included.
        scanner.push_chunk(&content);
        for ch in content.chars() {
            chars += 1;
            if ch.is_whitespace() {
                in_word = false;
            } else {
                chars_no_whitespace += 1;
                if !in_word {
                    words += 1;
                    in_word = true;
                }
            }
        }
        if let Some(style) = terminator {
            let ending = style.as_str();
            scanner.push_chunk(ending);
            chars += ending.chars().count();
            // A terminator is whitespace: it ends any open word run, the
            // way the single character stream did.
            in_word = false;
        }
    }
    DocumentStats {
        lines: scanner.finish().lines as usize,
        words,
        chars,
        chars_no_whitespace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats_of(text: &str) -> DocumentStats {
        document_stats(&crate::text::from_str(text))
    }

    #[test]
    fn line_counts_follow_the_census_rules() {
        assert_eq!(stats_of("a\nb\n").lines, 2);
        assert_eq!(stats_of("a\n").lines, 1);
        assert_eq!(stats_of("").lines, 0);
        assert_eq!(stats_of("a").lines, 1);
        assert_eq!(stats_of("\n").lines, 1);
        assert_eq!(stats_of("a\r\nb\rc\n").lines, 3);
    }

    #[test]
    fn word_counts_are_whitespace_separated_runs() {
        let stats = stats_of("  hello   world\tagain \n");
        assert_eq!(stats.words, 3);
        assert_eq!(stats.chars_no_whitespace, 15);
        assert_eq!(stats.lines, 1);
        assert_eq!(stats_of("").words, 0);
        assert_eq!(stats_of("   \n\t\n").words, 0);
        // A word continues across a line break only if there is no
        // whitespace between the characters — there never is, since breaks
        // are whitespace.
        assert_eq!(stats_of("one\ntwo").words, 2);
    }

    #[test]
    fn unicode_whitespace_separates_words() {
        // NBSP and tab are separators, just like plain spaces.
        let stats = stats_of("a\u{A0}b\tc\nd");
        assert_eq!(stats.words, 4);
        assert_eq!(stats.chars_no_whitespace, 4);
        assert_eq!(stats.lines, 2);
        assert_eq!(stats.chars, 7);
    }

    #[test]
    fn cjk_text_without_spaces_is_one_word_per_run() {
        // The documented rule: no separators in the text, so the whole run
        // is one word; a single space splits it in two.
        assert_eq!(stats_of("日本語の文章").words, 1);
        assert_eq!(stats_of("日本語 東京\n").words, 2);
        assert_eq!(stats_of("日本語 東京\n").chars_no_whitespace, 5);
        assert_eq!(stats_of("日本語 東京\n").chars, 7);
    }

    #[test]
    fn char_counts_are_consistent() {
        let text = "alpha beta\r\ngamma\t日本語 \n \n";
        let stats = document_stats(&crate::text::from_str(text));
        let whitespace = text.chars().filter(|ch| ch.is_whitespace()).count();
        assert_eq!(stats.chars, text.chars().count());
        assert_eq!(
            stats.chars,
            crate::text::char_count(&crate::text::from_str(text))
        );
        assert_eq!(
            stats.chars,
            stats.chars_no_whitespace + whitespace,
            "chars = non-whitespace + whitespace"
        );
    }

    #[test]
    fn mixed_terminator_documents_count_exactly() {
        let stats = stats_of("a\r\nb\nc\rd\n");
        assert_eq!(
            stats,
            DocumentStats {
                lines: 4,
                words: 4,
                chars: 9,
                chars_no_whitespace: 4,
            }
        );
    }

    #[test]
    fn large_document_stats_match_a_recount() {
        // 30k generated lines: every third line is blank, every fourth word
        // repeats — the counters must still match a plain String recount.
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
        let roped = crate::text::from_str(&source);
        assert!(
            roped.len() > 8 * 1024,
            "the input spans several engine segments"
        );
        let stats = document_stats(&roped);

        assert_eq!(stats.lines, 30_000);
        // Words: 20k non-blank lines, every fourth of them carrying two.
        assert_eq!(stats.words, 20_000 + 20_000 / 4);
        assert_eq!(stats.chars, crate::text::char_count(&roped));
        assert_eq!(stats.chars_no_whitespace, {
            let plain: usize = source.chars().filter(|ch| !ch.is_whitespace()).count();
            plain
        });
        // Cross-check against blank_ops: stripping every blank line must
        // leave exactly the non-blank lines, one line each.
        let stripped = crate::blank_ops::remove_blank_lines(&roped);
        assert_eq!(document_stats(&stripped).lines, 20_000);
    }
}
