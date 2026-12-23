//! Integration tests for in-buffer search and replace.
//!
//! All documents are generated in-memory as engine documents; no fixtures are committed.
//! Test-side `to_string()` materialization is used only to build expected
//! values — the production code never materializes the whole rope.

use std::ops::Range;

use notepadrust_edit::Document as EngineDocument;
use npp_search::{
    BufferMatch, BufferQuery, SearchError, SearchMode, find_in_buffer, replace_in_buffer,
};

/// Builds a rope from a literal document.
fn rope(text: &str) -> EngineDocument {
    let mut document = EngineDocument::new();
    document
        .insert_bytes(0, text.as_bytes())
        .expect("valid UTF-8");
    document
}

/// Literal-mode query with all other settings default.
fn literal(pattern: &str) -> BufferQuery {
    BufferQuery {
        pattern: pattern.to_owned(),
        ..BufferQuery::default()
    }
}

/// Regex-mode query with all other settings default.
fn regex(pattern: &str) -> BufferQuery {
    BufferQuery {
        pattern: pattern.to_owned(),
        mode: SearchMode::Regex,
        ..BufferQuery::default()
    }
}

/// (line number, char range) summary of matches, for assertions.
fn located(matches: &[BufferMatch]) -> Vec<(u64, Range<usize>)> {
    matches
        .iter()
        .map(|m| (m.line_number, m.char_range.clone()))
        .collect()
}

/// Runs a replacement, returning the new rope and the replacement count.
fn run_replace(
    text: &EngineDocument,
    query: &BufferQuery,
    replacement: &str,
    max_matches: Option<usize>,
) -> (String, u64) {
    let result = replace_in_buffer(text, query, replacement, max_matches).expect("valid query");
    (result.text, result.replacements)
}

// ---------------------------------------------------------------------------
// 1. Literal and regex modes with line numbers and char ranges
// ---------------------------------------------------------------------------

#[test]
fn literal_mode_reports_lines_and_char_ranges() {
    let text = rope("foo bar foo\nbaz foo\n");
    let matches = find_in_buffer(&text, &literal("foo"), None).expect("valid query");
    assert_eq!(
        located(&matches),
        vec![(1, 0..3), (1, 8..11), (2, 16..19)],
        "matches in document order with 1-based line numbers"
    );
}

#[test]
fn regex_mode_finds_and_never_spans_lines() {
    // "f.o" has multiple matches on line 1 ("foo" and "f_o"); the trailing f
    // of line 1 and the o of line 2 must not combine across the break.
    let text = rope("foo f_o f\no bar\nfoo\n");
    let matches = find_in_buffer(&text, &regex("f.o"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 0..3), (1, 4..7), (3, 16..19)]);

    // \s* cannot cross a line break, but works within a line.
    let text = rope("foo\nbar\nfoo bar\n");
    let matches = find_in_buffer(&text, &regex(r"foo\s*bar"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(3, 8..15)]);

    // A literal pattern containing a real newline never matches.
    let text = rope("foo\nbar\n");
    assert!(
        find_in_buffer(&text, &literal("foo\nbar"), None)
            .expect("valid query")
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// 2. Case sensitivity and whole-word matching
// ---------------------------------------------------------------------------

#[test]
fn case_sensitivity_flags_are_honoured() {
    let text = rope("Hello hello HELLO\n");
    let matches = find_in_buffer(&text, &literal("hello"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 0..5), (1, 6..11), (1, 12..17)]);

    let query = BufferQuery {
        case_sensitive: true,
        ..literal("hello")
    };
    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 6..11)]);
}

#[test]
fn whole_word_modes_are_honoured() {
    let text = rope("bar barbaz\nbar\n");
    let matches = find_in_buffer(&text, &literal("bar"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 0..3), (1, 4..7), (2, 11..14)]);

    let query = BufferQuery {
        whole_word: true,
        ..literal("bar")
    };
    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(
        located(&matches),
        vec![(1, 0..3), (2, 11..14)],
        "barbaz must not match as a whole word"
    );
}

// ---------------------------------------------------------------------------
// 3. Replacement: capture groups and literal dollars
// ---------------------------------------------------------------------------

#[test]
fn regex_replacement_expands_capture_groups() {
    let text = rope("John Smith\nJane Doe\n");
    let (new_text, count) = run_replace(&text, &regex(r"(\w+) (\w+)"), "$2 $1", None);
    assert_eq!(count, 2);
    assert_eq!(new_text.clone(), "Smith John\nDoe Jane\n");

    // $0 is the whole match.
    let text = rope("abbb x ab\n");
    let (new_text, count) = run_replace(&text, &regex(r"ab+"), "[$0]", None);
    assert_eq!(count, 2);
    assert_eq!(new_text.clone(), "[abbb] x [ab]\n");

    // $$ yields a literal dollar.
    let text = rope("aba\n");
    let (new_text, count) = run_replace(&text, &regex("a"), "$$x", None);
    assert_eq!(count, 2);
    assert_eq!(new_text.clone(), "$xb$x\n");
}

#[test]
fn literal_replacement_treats_dollar_verbatim() {
    let text = rope("pay $1 now\n");
    let (new_text, count) = run_replace(&text, &literal("$1"), "$2", None);
    assert_eq!(count, 1);
    assert_eq!(new_text.clone(), "pay $2 now\n");
}

// ---------------------------------------------------------------------------
// 4. Error handling: empty pattern and invalid regex
// ---------------------------------------------------------------------------

#[test]
fn empty_pattern_is_rejected_without_panicking() {
    let text = rope("some text\n");
    for mode in [SearchMode::Literal, SearchMode::Regex] {
        let query = BufferQuery {
            pattern: String::new(),
            mode,
            ..BufferQuery::default()
        };
        match find_in_buffer(&text, &query, None) {
            Err(SearchError::EmptyPattern) => {}
            Err(other) => panic!("expected EmptyPattern, got: {other}"),
            Ok(_) => panic!("empty pattern must not search"),
        }
        match replace_in_buffer(&text, &query, "x", None) {
            Err(SearchError::EmptyPattern) => {}
            Err(other) => panic!("expected EmptyPattern, got: {other}"),
            Ok(_) => panic!("empty pattern must not replace"),
        }
    }
}

#[test]
fn invalid_regex_is_rejected_and_literal_brackets_are_text() {
    let text = rope("has [unclosed bracket\n");
    match find_in_buffer(&text, &regex("[unclosed"), None) {
        Err(SearchError::InvalidPattern(_)) => {}
        Err(other) => panic!("expected InvalidPattern, got: {other}"),
        Ok(_) => panic!("invalid regex must not search"),
    }
    match replace_in_buffer(&text, &regex("[unclosed"), "x", None) {
        Err(SearchError::InvalidPattern(_)) => {}
        Err(other) => panic!("expected InvalidPattern, got: {other}"),
        Ok(_) => panic!("invalid regex must not replace"),
    }
    // The same text is a valid literal pattern.
    let matches = find_in_buffer(&text, &literal("[unclosed"), None).expect("valid literal");
    assert_eq!(located(&matches), vec![(1, 4..13)]);
}

// ---------------------------------------------------------------------------
// 5. max_matches truncation
// ---------------------------------------------------------------------------

#[test]
fn find_max_matches_truncates_from_the_start() {
    let text = rope("a\na\na\na\na\n");
    let query = literal("a");
    assert_eq!(
        located(&find_in_buffer(&text, &query, None).expect("valid query")),
        vec![(1, 0..1), (2, 2..3), (3, 4..5), (4, 6..7), (5, 8..9)]
    );
    assert_eq!(
        located(&find_in_buffer(&text, &query, Some(2)).expect("valid query")),
        vec![(1, 0..1), (2, 2..3)]
    );
    assert!(
        find_in_buffer(&text, &query, Some(0))
            .expect("valid query")
            .is_empty()
    );
}

#[test]
fn replace_max_matches_leaves_the_rest_untouched() {
    let text = rope("a b a b a\n");
    let query = literal("a");

    let (new_text, count) = run_replace(&text, &query, "X", Some(2));
    assert_eq!(count, 2);
    assert_eq!(new_text.clone(), "X b X b a\n");

    let (new_text, count) = run_replace(&text, &query, "X", Some(0));
    assert_eq!(count, 0);
    assert_eq!(new_text.clone(), "a b a b a\n");

    let (new_text, count) = run_replace(&text, &query, "X", None);
    assert_eq!(count, 3);
    assert_eq!(new_text.clone(), "X b X b X\n");
}

// ---------------------------------------------------------------------------
// 6. Multibyte text and char range correctness
// ---------------------------------------------------------------------------

#[test]
fn multibyte_text_reports_correct_char_ranges() {
    let text = rope("日本語のテキスト\nβeta γama\n");

    let matches = find_in_buffer(&text, &literal("テキスト"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 4..8)]);
    let matches = find_in_buffer(&text, &literal("βeta"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(2, 9..13)]);
    let matches = find_in_buffer(&text, &regex("[日本]"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 0..1), (1, 1..2)]);
    let matches = find_in_buffer(&text, &regex("テ"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 4..5)]);

    // Combining marks are separate chars: a match on "cafe" excludes the
    // following combining acute, and a pattern containing the mark matches
    // both chars.
    let marked = rope("cafe\u{0301} noir\n");
    let matches = find_in_buffer(&marked, &literal("cafe"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 0..4)]);
    let matches = find_in_buffer(&marked, &literal("noir"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 6..10)]);
    let matches = find_in_buffer(&marked, &literal("e\u{0301}"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 3..5)]);
}

#[test]
fn multibyte_replacement_keeps_surrounding_text_intact() {
    let text = rope("日本語のテキストと\n");
    let (new_text, count) = run_replace(&text, &literal("テキスト"), "文章", None);
    assert_eq!(count, 1);
    assert_eq!(new_text.clone(), "日本語の文章と\n");
    assert_eq!(
        text.slice_str(0..text.len()).unwrap(),
        "日本語のテキストと\n"
    );
}

// ---------------------------------------------------------------------------
// 7. Line endings: CRLF, LF, CR
// ---------------------------------------------------------------------------

#[test]
fn crlf_lf_and_cr_line_endings_are_handled() {
    let text = rope("one\r\ntwo\rthree\nfour");
    let matches = find_in_buffer(&text, &literal("one"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(1, 0..3)]);
    let matches = find_in_buffer(&text, &literal("two"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(2, 5..8)]);
    let matches = find_in_buffer(&text, &literal("three"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(3, 9..14)]);
    let matches = find_in_buffer(&text, &literal("four"), None).expect("valid query");
    assert_eq!(located(&matches), vec![(4, 15..19)]);

    // Line terminators themselves are never matched...
    assert!(
        find_in_buffer(&text, &literal("\r"), None)
            .expect("valid query")
            .is_empty()
    );
    assert!(
        find_in_buffer(&text, &literal("\n"), None)
            .expect("valid query")
            .is_empty()
    );

    // ... and replacement preserves the original line endings.
    let (new_text, count) = run_replace(&text, &literal("two"), "2", None);
    assert_eq!(count, 1);
    assert_eq!(new_text.clone(), "one\r\n2\rthree\nfour");
}

// ---------------------------------------------------------------------------
// 8. Replacement builds a new rope; input stays unchanged
// ---------------------------------------------------------------------------

#[test]
fn replacement_never_mutates_the_input_document() {
    let text = rope("needle one\nneedle two\n");
    let before = "needle one\nneedle two\n".to_owned();

    let (new_text, count) = run_replace(&text, &literal("needle"), "hit", None);
    assert_eq!(count, 2);
    assert_eq!(new_text.clone(), "hit one\nhit two\n");
    assert_eq!(
        text.slice_str(0..text.len()).unwrap(),
        before,
        "input unchanged"
    );
    assert_eq!(
        text.slice_str(0..text.len()).unwrap(),
        "needle one\nneedle two\n"
    );

    // Running the same replacement again is reproducible.
    let (again, count_again) = run_replace(&text, &literal("needle"), "hit", None);
    assert_eq!(count_again, 2);
    assert_eq!(again.to_string(), new_text.clone());
}

#[test]
fn replacement_matching_its_own_output_terminates() {
    // Replacing "a" with "aa" scans the original text only, so the output's
    // new "a"s are never re-scanned.
    let text = rope("aba\n");
    let (new_text, count) = run_replace(&text, &literal("a"), "aa", None);
    assert_eq!(count, 2);
    assert_eq!(new_text.clone(), "aabaa\n");
    assert_eq!(text.slice_str(0..text.len()).unwrap(), "aba\n");
}

#[test]
fn zero_width_matches_terminate_and_stay_consistent() {
    let text = rope("bab\n");
    let query = regex("a*");

    let found = find_in_buffer(&text, &query, None).expect("valid query");
    let (new_text, count) = run_replace(&text, &query, "_", None);
    assert_eq!(
        count as usize,
        found.len(),
        "replace count equals find count"
    );

    let output = new_text.clone();
    assert_eq!(output.chars().filter(|c| *c == 'b').count(), 2);
    assert_eq!(output.chars().filter(|c| *c == '_').count(), found.len());
    assert_eq!(text.slice_str(0..text.len()).unwrap(), "bab\n");
}

// ---------------------------------------------------------------------------
// 9. Large generated document
// ---------------------------------------------------------------------------

const LARGE_LINES: usize = 4000;

#[test]
fn large_generated_document_is_searched_and_replaced() {
    let contents: Vec<String> = (0..LARGE_LINES)
        .map(|i| format!("line {i} needle filler"))
        .collect();
    let joined: String = contents.iter().map(|c| format!("{c}\n")).collect();
    let text = rope(&joined);

    // Every line has exactly one match at a known char position.
    let all = find_in_buffer(&text, &literal("needle"), None).expect("valid query");
    assert_eq!(all.len(), LARGE_LINES);
    let line_start = |k: usize| -> usize {
        contents[..k]
            .iter()
            .map(|c| c.chars().count() + 1)
            .sum::<usize>()
    };
    for k in [0, 1, 1234, LARGE_LINES - 1] {
        let m = &all[k];
        assert_eq!(m.line_number, (k + 1) as u64);
        let prefix = contents[k].find("needle").expect("needle present");
        let start = line_start(k) + prefix;
        assert_eq!(m.char_range, start..start + "needle".len());
    }

    // A capped find stops early.
    let capped = find_in_buffer(&text, &literal("needle"), Some(5)).expect("valid query");
    assert_eq!(capped.len(), 5);
    assert_eq!(capped[4].line_number, 5);

    // Replace every match; the input rope stays untouched and every other
    // character is preserved.
    let (new_text, replacements) = run_replace(&text, &literal("needle"), "hit", None);
    assert_eq!(replacements, LARGE_LINES as u64);
    assert_eq!(
        text.slice_str(0..text.len()).unwrap(),
        joined,
        "input unchanged"
    );
    let expected: String = contents
        .iter()
        .map(|c| format!("{}\n", c.replace("needle", "hit")))
        .collect();
    assert_eq!(new_text.clone(), expected);
}

#[test]
fn match_byte_ranges_are_absolute_and_multibyte_safe() {
    let text = rope("日本語 needle 語\nneedle again\n日本 needle");
    let matches = find_in_buffer(&text, &literal("needle"), None).expect("valid query");
    assert_eq!(matches.len(), 3);

    // Byte offsets index the rope directly, independent of the line model.
    let (first, second, third) = (&matches[0], &matches[1], &matches[2]);
    assert_eq!(&text.slice_str(first.byte_range.clone()).unwrap(), "needle");
    assert_eq!(
        &text.slice_str(second.byte_range.clone()).unwrap(),
        "needle"
    );
    assert_eq!(&text.slice_str(third.byte_range.clone()).unwrap(), "needle");
    assert!(first.byte_range.start < second.byte_range.start);
    assert!(second.byte_range.start < third.byte_range.start);
}
