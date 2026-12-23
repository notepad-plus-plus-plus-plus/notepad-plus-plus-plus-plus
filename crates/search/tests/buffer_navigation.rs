//! Integration tests for in-buffer search navigation and counting.
//!
//! All documents are generated in-memory as engine documents; no fixtures are committed.
//! Test-side `to_string()` materialization is used only to build expected
//! values — the production code never materializes the whole rope.

use std::ops::Range;

use notepadrust_edit::Document as EngineDocument;
use npp_search::{
    BufferMatch, BufferQuery, SearchDirection, SearchError, SearchMode, count_matches,
    find_in_buffer, find_next, find_previous,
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

/// (line number, char range) summary of a match, for assertions.
fn located(m: &BufferMatch) -> (u64, Range<usize>) {
    (m.line_number, m.char_range.clone())
}

/// Unwraps a navigation result into `(line number, char range)`.
fn one(result: Result<Option<BufferMatch>, SearchError>) -> Option<(u64, Range<usize>)> {
    result.expect("valid query").map(|m| located(&m))
}

/// The number of characters in an engine document.
fn char_len(text: &EngineDocument) -> usize {
    let mut chars = 0usize;
    let len = text.len();
    let mut at = 0usize;
    while at < len {
        at += utf8_width(text.byte_at(at));
        chars += 1;
    }
    chars
}

/// The byte offset of the `count`-th character.
fn char_to_byte(text: &EngineDocument, count: usize) -> usize {
    let mut seen = 0usize;
    let len = text.len();
    let mut at = 0usize;
    while at < len && seen < count {
        at += utf8_width(text.byte_at(at));
        seen += 1;
    }
    at
}

/// The UTF-8 sequence width of a leading byte.
fn utf8_width(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// Extracts the matched text via the match's char offsets (converted to
/// byte offsets only for slicing the test rope).
fn matched_text(text: &EngineDocument, m: &BufferMatch) -> String {
    let start = char_to_byte(text, m.char_range.start);
    let end = char_to_byte(text, m.char_range.end);
    text.slice_str(start..end).unwrap()
}

// ---------------------------------------------------------------------------
// 1. find_next: match exactly at from_offset, skipping earlier matches
// ---------------------------------------------------------------------------

#[test]
fn find_next_returns_match_exactly_at_from_offset() {
    let text = rope("foo bar foo baz\n"); // matches: 0..3, 8..11
    assert_eq!(
        one(find_next(&text, &literal("foo"), 0, false)),
        Some((1, 0..3))
    );
    // A match starting exactly at the caret position counts.
    assert_eq!(
        one(find_next(&text, &literal("foo"), 8, false)),
        Some((1, 8..11))
    );
    assert_eq!(
        one(find_next(&text, &literal("foo"), 8, true)),
        Some((1, 8..11))
    );
}

#[test]
fn find_next_skips_matches_starting_before_from_offset() {
    let text = rope("foo bar foo baz\n"); // matches: 0..3, 8..11
    assert_eq!(
        one(find_next(&text, &literal("foo"), 1, false)),
        Some((1, 8..11))
    );
    assert_eq!(
        one(find_next(&text, &literal("foo"), 4, false)),
        Some((1, 8..11))
    );
    // The caret on the line break still lands on the next line's match.
    assert_eq!(
        one(find_next(&text, &literal("foo"), 3, false)),
        Some((1, 8..11))
    );
    assert_eq!(one(find_next(&text, &literal("foo"), 11, false)), None);
}

#[test]
fn find_next_wrap_toggles_reach_around_to_document_start() {
    let text = rope("foo bar foo baz\n"); // matches: 0..3, 8..11
    assert_eq!(one(find_next(&text, &literal("foo"), 9, false)), None);
    assert_eq!(
        one(find_next(&text, &literal("foo"), 9, true)),
        Some((1, 0..3))
    );

    // From the very end of the document (and beyond it): no match without
    // wrap, the first match with wrap.
    let len = char_len(&text);
    assert_eq!(one(find_next(&text, &literal("foo"), len, false)), None);
    assert_eq!(
        one(find_next(&text, &literal("foo"), len, true)),
        Some((1, 0..3))
    );
    assert_eq!(
        one(find_next(&text, &literal("foo"), len + 50, false)),
        None
    );
    assert_eq!(
        one(find_next(&text, &literal("foo"), len + 50, true)),
        Some((1, 0..3))
    );
}

// ---------------------------------------------------------------------------
// 2. find_previous: caret inside a match steps back, wrap from doc end
// ---------------------------------------------------------------------------

#[test]
fn find_previous_steps_back_out_of_the_match_at_the_caret() {
    let text = rope("foo bar foo baz\n"); // matches: 0..3, 8..11
    // Caret at the start of the second match: the match itself starts at
    // the caret, which is not *strictly* before it, so the search steps
    // back to the earlier match instead of re-finding the same one.
    assert_eq!(
        one(find_previous(&text, &literal("foo"), 8, false)),
        Some((1, 0..3))
    );
    // Between the matches.
    assert_eq!(
        one(find_previous(&text, &literal("foo"), 4, false)),
        Some((1, 0..3))
    );
    // Caret strictly inside a match: that match's start precedes the
    // caret, so it is returned (a second call from its start steps out).
    assert_eq!(
        one(find_previous(&text, &literal("foo"), 9, false)),
        Some((1, 8..11))
    );
    assert_eq!(
        one(find_previous(&text, &literal("foo"), 11, false)),
        Some((1, 8..11))
    );
    // Nothing before the first match.
    assert_eq!(one(find_previous(&text, &literal("foo"), 0, false)), None);
}

#[test]
fn find_previous_wrap_continues_from_document_end() {
    let text = rope("foo bar foo baz\n"); // matches: 0..3, 8..11
    assert_eq!(one(find_previous(&text, &literal("foo"), 0, false)), None);
    // Wrap continues from the document end: the last match in the document.
    assert_eq!(
        one(find_previous(&text, &literal("foo"), 0, true)),
        Some((1, 8..11))
    );
    // A match before the caret wins without needing the wrap.
    assert_eq!(
        one(find_previous(&text, &literal("foo"), 1, true)),
        Some((1, 0..3))
    );

    // Out-of-range offsets are clamped to the document length, where every
    // match starts before the caret.
    let len = char_len(&text);
    assert_eq!(
        one(find_previous(&text, &literal("foo"), len + 50, false)),
        Some((1, 8..11))
    );
    assert_eq!(
        one(find_previous(&text, &literal("foo"), len + 50, true)),
        Some((1, 8..11))
    );
}

// ---------------------------------------------------------------------------
// 3. count_matches equals an unlimited find_in_buffer run
// ---------------------------------------------------------------------------

#[test]
fn count_matches_equals_unlimited_find_in_buffer() {
    // Multiple matches per line.
    let text = rope("aXaXa\naXa\n");
    let query = literal("a");
    let count = count_matches(&text, &query).expect("valid query");
    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(count, matches.len());
    assert_eq!(count, 5);
    assert_eq!(matches[3].line_number, 2);

    // Regex with matches on several lines, including after the last break.
    let text = rope("mail bob@ex.com\nno one here\nalice@io\n");
    let query = regex(r"\w+@\w+");
    let count = count_matches(&text, &query).expect("valid query");
    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(count, matches.len());
    assert_eq!(count, 2);
    assert_eq!(located(&matches[1]), (3, 28..36));

    // Alternation with several hits on one line.
    let text = rope("abcba\n");
    let query = regex("a|b");
    let count = count_matches(&text, &query).expect("valid query");
    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(count, matches.len());
    assert_eq!(count, 4);
}

// ---------------------------------------------------------------------------
// 4. Regex and literal modes
// ---------------------------------------------------------------------------

#[test]
fn literal_and_regex_modes_drive_navigation_and_counting() {
    let text = rope("a.b axb ab\n"); // a.b at 0..3, axb at 4..7
    let lit = literal("a.b");
    let rx = regex("a.b");

    assert_eq!(count_matches(&text, &lit).expect("valid query"), 1);
    assert_eq!(count_matches(&text, &rx).expect("valid query"), 2);

    // From inside the first occurrence: literal mode has nothing left; the
    // regex also matches axb.
    assert_eq!(one(find_next(&text, &lit, 1, false)), None);
    assert_eq!(one(find_next(&text, &rx, 1, false)), Some((1, 4..7)));

    // Literal mode treats the dot literally, so it lands on a.b only.
    assert_eq!(one(find_previous(&text, &lit, 4, false)), Some((1, 0..3)));
}

// ---------------------------------------------------------------------------
// 5. Case sensitivity and whole-word matching
// ---------------------------------------------------------------------------

#[test]
fn case_sensitivity_and_whole_word_apply_to_navigation_and_counting() {
    let text = rope("Foo foo foobar\n"); // Foo 0..3, foo 4..7, foobar's foo 8..11

    // Default: case-insensitive, substring matches.
    let query = literal("foo");
    assert_eq!(count_matches(&text, &query).expect("valid query"), 3);
    assert_eq!(one(find_next(&text, &query, 1, false)), Some((1, 4..7)));

    // Case-sensitive: only the lowercase occurrences.
    let query = BufferQuery {
        case_sensitive: true,
        ..literal("foo")
    };
    assert_eq!(count_matches(&text, &query).expect("valid query"), 2);
    assert_eq!(one(find_next(&text, &query, 0, false)), Some((1, 4..7)));
    assert_eq!(
        one(find_previous(&text, &query, 12, false)),
        Some((1, 8..11))
    );

    // Whole word: foobar's foo is not a match.
    let query = BufferQuery {
        whole_word: true,
        ..literal("foo")
    };
    assert_eq!(count_matches(&text, &query).expect("valid query"), 2);
    assert_eq!(one(find_next(&text, &query, 1, false)), Some((1, 4..7)));
    assert_eq!(one(find_previous(&text, &query, 8, false)), Some((1, 4..7)));

    // Case-sensitive and whole word together.
    let query = BufferQuery {
        case_sensitive: true,
        whole_word: true,
        ..literal("Foo")
    };
    assert_eq!(count_matches(&text, &query).expect("valid query"), 1);
    assert_eq!(one(find_previous(&text, &query, 3, true)), Some((1, 0..3)));
}

// ---------------------------------------------------------------------------
// 6. Char offsets with CJK, astral, and combining text
// ---------------------------------------------------------------------------

#[test]
fn char_offsets_survive_cjk_astral_and_combining_text() {
    // 𠮷 (U+20BB7) and 😀 (U+1F600) are one char each but four bytes.
    let text = rope("x\u{20BB7}y\u{1F600}z\n\u{20BB7}\u{20BB7}\n");
    // Line 1: x(0) 𠮷(1) y(2) 😀(3) z(4); line 2: 𠮷(6) 𠮷(7).
    let query = literal("\u{20BB7}");
    assert_eq!(count_matches(&text, &query).expect("valid query"), 3);

    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(
        matches.iter().map(located).collect::<Vec<_>>(),
        vec![(1, 1..2), (2, 6..7), (2, 7..8)]
    );
    assert_eq!(matched_text(&text, &matches[0]), "\u{20BB7}");

    // Byte offsets would report 14..18 for the second line's first match;
    // char offsets give 6..7.
    assert_eq!(one(find_next(&text, &query, 2, false)), Some((2, 6..7)));
    assert_eq!(one(find_previous(&text, &query, 7, false)), Some((2, 6..7)));
    assert_eq!(one(find_previous(&text, &query, 6, false)), Some((1, 1..2)));
    assert_eq!(one(find_next(&text, &query, 0, true)), Some((1, 1..2)));

    // A combining acute accent occupies its own char offset.
    let text = rope("e\u{301}gal\n"); // e(0) ´(1) g(2) a(3) l(4)
    let query = literal("gal");
    let matches = find_in_buffer(&text, &query, None).expect("valid query");
    assert_eq!(
        matches.iter().map(located).collect::<Vec<_>>(),
        vec![(1, 2..5)]
    );
    assert_eq!(matched_text(&text, &matches[0]), "gal");
    assert_eq!(count_matches(&text, &query).expect("valid query"), 1);
}

// ---------------------------------------------------------------------------
// 7. Line endings: LF, CRLF, CR; matches never leak terminators
// ---------------------------------------------------------------------------

#[test]
fn matches_never_leak_line_terminators_across_lf_crlf_cr() {
    // LF: "foo\n" | "bar foo\n" — second match at 8..11.
    let lf = rope("foo\nbar foo\n");
    // CRLF: terminators take two chars; second match at 9..12.
    let crlf = rope("foo\r\nbar foo\r\n");
    // Lone CR breaks: second match at 8..11.
    let cr = rope("foo\rbar foo\r");

    for (text, (second_line, second_range), caret_on_break) in [
        (&lf, (2u64, 8usize..11), 3usize),
        (&crlf, (2, 9..12), 4),
        (&cr, (2, 8..11), 3),
    ] {
        let query = literal("foo");
        assert_eq!(count_matches(text, &query).expect("valid query"), 2);
        let matches = find_in_buffer(text, &query, None).expect("valid query");
        assert_eq!(
            matches.iter().map(located).collect::<Vec<_>>(),
            vec![(1, 0..3), (second_line, second_range.clone())]
        );
        for m in &matches {
            assert_eq!(
                matched_text(text, m),
                "foo",
                "terminators are not part of matches"
            );
        }
        // From the caret on the break: the next line's match, never a match
        // spanning the break.
        assert_eq!(
            one(find_next(text, &query, caret_on_break, false)),
            Some((second_line, second_range.clone()))
        );
        // Backwards from the second match's start: the first match.
        assert_eq!(
            one(find_previous(text, &query, second_range.start, false)),
            Some((1, 0..3))
        );
    }

    // A regex that would span the break never matches: scanning is per line.
    let query = regex(r"o\W*b");
    assert_eq!(count_matches(&lf, &query).expect("valid query"), 0);
    assert_eq!(one(find_next(&lf, &query, 0, true)), None);
}

// ---------------------------------------------------------------------------
// 8. Pattern validation on all three functions
// ---------------------------------------------------------------------------

#[test]
fn empty_and_invalid_patterns_are_rejected_by_all_three() {
    let text = rope("abc abc\n");

    let empty = literal("");
    assert!(matches!(
        find_next(&text, &empty, 0, true),
        Err(SearchError::EmptyPattern)
    ));
    assert!(matches!(
        find_previous(&text, &empty, 5, true),
        Err(SearchError::EmptyPattern)
    ));
    assert!(matches!(
        count_matches(&text, &empty),
        Err(SearchError::EmptyPattern)
    ));

    let invalid = regex("(unclosed");
    assert!(matches!(
        find_next(&text, &invalid, 0, true),
        Err(SearchError::InvalidPattern(_))
    ));
    assert!(matches!(
        find_previous(&text, &invalid, 5, false),
        Err(SearchError::InvalidPattern(_))
    ));
    assert!(matches!(
        count_matches(&text, &invalid),
        Err(SearchError::InvalidPattern(_))
    ));
}

// ---------------------------------------------------------------------------
// 9. Empty and single-line documents; offsets 0 and out of range
// ---------------------------------------------------------------------------

#[test]
fn out_of_range_offsets_and_empty_documents_never_panic() {
    let empty = rope("");
    let query = literal("x");
    assert_eq!(char_len(&empty), 0);
    assert_eq!(one(find_next(&empty, &query, 0, false)), None);
    assert_eq!(one(find_next(&empty, &query, 0, true)), None);
    assert_eq!(one(find_previous(&empty, &query, 0, false)), None);
    assert_eq!(one(find_previous(&empty, &query, 0, true)), None);
    assert_eq!(count_matches(&empty, &query).expect("valid query"), 0);
    // Offsets far beyond the (empty) document are clamped, not panicking.
    assert_eq!(one(find_next(&empty, &query, 1_000, true)), None);
    assert_eq!(one(find_previous(&empty, &query, 1_000, false)), None);
}

#[test]
fn single_line_documents_navigate_and_count() {
    let text = rope("hello world hello"); // matches: 0..5, 12..17
    let query = literal("hello");

    assert_eq!(count_matches(&text, &query).expect("valid query"), 2);
    assert_eq!(one(find_next(&text, &query, 0, false)), Some((1, 0..5)));
    assert_eq!(one(find_next(&text, &query, 5, false)), Some((1, 12..17)));
    // Caret at the second match's start steps back to the first.
    assert_eq!(
        one(find_previous(&text, &query, 12, false)),
        Some((1, 0..5))
    );
    assert_eq!(one(find_previous(&text, &query, 5, false)), Some((1, 0..5)));
    // Wrap from both ends of a single-line document.
    assert_eq!(
        one(find_previous(&text, &query, 0, true)),
        Some((1, 12..17))
    );
    assert_eq!(one(find_next(&text, &query, 12, true)), Some((1, 12..17)));

    // 'o' appears in each "hello" and once in "world".
    assert_eq!(count_matches(&text, &literal("o")).expect("valid query"), 3);
}

// ---------------------------------------------------------------------------
// 10. SearchDirection names the two navigation directions
// ---------------------------------------------------------------------------

#[test]
fn search_direction_names_both_navigation_directions() {
    let forward = SearchDirection::Forward;
    let backward = SearchDirection::Backward;
    assert_ne!(forward, backward);
    assert_eq!(forward, forward);

    // Dispatching on the direction picks the matching navigation function.
    let text = rope("abc\n");
    let result = match backward {
        SearchDirection::Forward => find_next(&text, &literal("abc"), 0, false),
        SearchDirection::Backward => find_previous(&text, &literal("abc"), 3, false),
    };
    assert_eq!(one(result), Some((1, 0..3)));
}
