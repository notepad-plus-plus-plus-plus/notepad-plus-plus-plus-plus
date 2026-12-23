//! Integration tests for the public text transformation API.
//!
//! Everything here goes through `npp_core`'s public interface only: the
//! transformation functions, [`LineEnding`], and — for verifying
//! terminator state — a [`Document`] built with [`Document::from_rope`],
//! whose [`LineEndingCensus`] counts lines exactly the way the
//! transformations pair them.

use npp_core::{
    EngineDocument, LineEnding, LineEndingCensus, SortMode, SortOptions, SortOrder,
    convert_line_endings, remove_duplicate_lines, sort_lines, to_lower, to_upper,
    trim_trailing_whitespace,
};

fn rope(text: &str) -> EngineDocument {
    npp_core::from_str(text)
}

fn text_of(roped: &EngineDocument) -> String {
    npp_core::to_string(roped)
}

/// Counts terminators through the public document API, like a caller would.
fn census(roped: &EngineDocument) -> LineEndingCensus {
    npp_core::line_ending_census(roped)
}

#[test]
fn case_mapping_is_idempotent_and_preserves_terminators() {
    let sample = "mİxed ẞ Case\nße\r\nﬁx\r日本\n";
    let original = census(&rope(sample));

    let upper = to_upper(&rope(sample));
    assert_eq!(census(&upper), original);
    assert_eq!(text_of(&to_upper(&upper)), text_of(&upper));

    let lower = to_lower(&rope(sample));
    assert_eq!(census(&lower), original);
    assert_eq!(text_of(&to_lower(&lower)), text_of(&lower));
}

#[test]
fn case_mapping_handles_length_changing_characters() {
    // ß → SS, ﬁ → FI: one character becomes two.
    assert_eq!(text_of(&to_upper(&rope("grüße ﬁle\n"))), "GRÜSSE FILE\n");
    // İ → i + combining dot above; ẞ → ß.
    assert_eq!(text_of(&to_lower(&rope("İ\nẞ\n"))), "i\u{307}\nß\n");

    let upper = to_upper(&rope("ß\n"));
    assert_eq!(
        npp_core::char_count(&upper),
        3,
        "one line break plus S and S"
    );
    // Reloading the result as a document still sees one line per original.
    assert_eq!(census(&upper).lines, 1);
}

#[test]
fn cjk_and_combining_characters_survive_every_operation() {
    let sample = "東京\r\ne\u{301}cole\n日本語\n";
    let original = census(&rope(sample));

    assert_eq!(
        text_of(&to_upper(&rope(sample))),
        "東京\r\nE\u{301}COLE\n日本語\n",
        "no mapping for CJK; case mapping is per character, so the \
         combining mark stays a separate, unsplit character"
    );
    assert_eq!(census(&to_upper(&rope(sample))), original);
    // 'e' (U+0065) < 日 (U+65E5) < 東 (U+6771). Terminators travel with
    // their lines, so the CRLF ends up on the 東京 line wherever it sorts
    // to; the document still ends with a terminator.
    assert_eq!(
        text_of(&sort_lines(&rope(sample), &SortOptions::default())),
        "e\u{301}cole\n日本語\n東京\r\n"
    );
    assert_eq!(
        census(&sort_lines(&rope(sample), &SortOptions::default())),
        original
    );
}

#[test]
fn trailing_whitespace_is_trimmed_for_every_terminator_style() {
    // LF, CRLF, CR, and mixed documents, each with trailing spaces/tabs on
    // every line and an unterminated final line.
    let cases = [
        ("lf", "a  \nb\t\nend  \n", "a\nb\nend\n"),
        ("crlf", "a  \r\nb\t\r\nend  \r\n", "a\r\nb\r\nend\r\n"),
        ("cr", "a  \rb\t\rend  \r", "a\rb\rend\r"),
        ("mixed", "a  \r\nb\t\n  c \r\nend  ", "a\r\nb\n  c\r\nend"),
    ];
    for (label, input, expected) in cases {
        let original = census(&rope(input));
        let trimmed = trim_trailing_whitespace(&rope(input));
        assert_eq!(text_of(&trimmed), expected, "case {label}");
        assert_eq!(census(&trimmed), original, "terminators kept for {label}");
        assert_eq!(
            text_of(&trim_trailing_whitespace(&trimmed)),
            text_of(&trimmed),
            "idempotent for {label}"
        );
    }
}

#[test]
fn convert_line_endings_is_verified_through_the_census() {
    let mixed = rope("a\r\nb\nc\rd\n");
    let original = census(&mixed);
    assert_eq!(
        original,
        LineEndingCensus {
            lf: 2,
            crlf: 1,
            cr: 1,
            lines: 4
        }
    );

    for (target, style_count) in [
        (LineEnding::Lf, (4, 0, 0)),
        (LineEnding::Crlf, (0, 4, 0)),
        (LineEnding::Cr, (0, 0, 4)),
    ] {
        let converted = convert_line_endings(&mixed, target);
        let result = census(&converted);
        assert_eq!(result.lf, style_count.0);
        assert_eq!(result.crlf, style_count.1);
        assert_eq!(result.cr, style_count.2);
        assert_eq!(result.lines, original.lines);
        // Conversion to the same target again changes nothing.
        assert_eq!(
            text_of(&convert_line_endings(&converted, target)),
            text_of(&converted)
        );
    }

    // Converting the CRLF form back to LF yields uniformly LF text with the
    // unterminated tail still unterminated (a mixed document's original
    // style mix is intentionally not recoverable).
    let open = rope("a\r\nb\nc\rd");
    let crlf = convert_line_endings(&open, LineEnding::Crlf);
    assert_eq!(
        text_of(&convert_line_endings(&crlf, LineEnding::Lf)),
        "a\nb\nc\nd"
    );
    assert_eq!(census(&crlf).lines, 4);
    assert_eq!(
        census(&convert_line_endings(&crlf, LineEnding::Lf)).lines,
        4
    );
}

#[test]
fn sort_lines_is_stable_and_keeps_the_final_terminator_state() {
    let options = SortOptions {
        case_insensitive: true,
        ..SortOptions::default()
    };
    // Fold-equal pairs keep their source order; the unterminated final line
    // stays unterminated.
    assert_eq!(
        text_of(&sort_lines(&rope("b\nA\na\nB"), &options)),
        "A\na\nb\nB"
    );
    assert_eq!(census(&sort_lines(&rope("b\nA\na\nB"), &options)).lines, 4);

    assert_eq!(
        text_of(&sort_lines(&rope("b\na\nc\n"), &SortOptions::default())),
        "a\nb\nc\n"
    );
    assert_eq!(
        text_of(&sort_lines(
            &rope("b\na\nc\n"),
            &SortOptions {
                order: SortOrder::Descending,
                ..SortOptions::default()
            }
        )),
        "c\nb\na\n"
    );
    // Sorting twice changes nothing further.
    let sorted = sort_lines(&rope("pear\napple\nfig\n"), &SortOptions::default());
    assert_eq!(
        text_of(&sort_lines(&sorted, &SortOptions::default())),
        text_of(&sorted)
    );
}

#[test]
fn sort_lines_removes_duplicates_under_the_chosen_case_sensitivity() {
    let options = SortOptions {
        case_insensitive: true,
        remove_duplicates: true,
        ..SortOptions::default()
    };
    assert_eq!(
        text_of(&sort_lines(
            &rope("apple\nApple\nbanana\nAPPLE\napple\n"),
            &options
        )),
        "apple\nbanana\n"
    );

    let sensitive = SortOptions {
        remove_duplicates: true,
        ..SortOptions::default()
    };
    // Case-sensitive ASCII order puts APPLE before Apple before apple.
    assert_eq!(
        text_of(&sort_lines(
            &rope("apple\nApple\nbanana\nAPPLE\napple\n"),
            &sensitive
        )),
        "APPLE\nApple\napple\nbanana\n"
    );
}

#[test]
fn remove_duplicate_lines_keeps_first_occurrences_in_order() {
    assert_eq!(
        text_of(&remove_duplicate_lines(&rope("b\na\nb\na\nc\n"), false)),
        "b\na\nc\n"
    );
    assert_eq!(
        text_of(&remove_duplicate_lines(&rope("a\na\nb\na\na\n"), true)),
        "a\nb\na\n"
    );
    // Non-adjacent repeats survive consecutive-only deduplication, and the
    // unterminated final line stays unterminated.
    assert_eq!(
        text_of(&remove_duplicate_lines(&rope("a\nb\na"), true)),
        "a\nb\na"
    );
    assert_eq!(text_of(&remove_duplicate_lines(&rope("x\nx"), true)), "x");
    assert_eq!(
        text_of(&remove_duplicate_lines(&rope("x\nx\n"), false)),
        "x\n"
    );

    let deduped = remove_duplicate_lines(&rope("b\na\nb\na\nc\n"), false);
    assert_eq!(
        text_of(&remove_duplicate_lines(&deduped, false)),
        text_of(&deduped)
    );
}

#[test]
fn empty_documents_and_unterminated_single_lines_are_preserved() {
    let empty = EngineDocument::new();
    assert_eq!(npp_core::char_count(&to_upper(&empty)), 0);
    assert_eq!(npp_core::char_count(&to_lower(&empty)), 0);
    assert_eq!(npp_core::char_count(&trim_trailing_whitespace(&empty)), 0);
    assert_eq!(
        npp_core::char_count(&sort_lines(&empty, &SortOptions::default())),
        0
    );
    assert_eq!(
        npp_core::char_count(&remove_duplicate_lines(&empty, false)),
        0
    );
    assert_eq!(
        npp_core::char_count(&remove_duplicate_lines(&empty, true)),
        0
    );
    assert_eq!(
        npp_core::char_count(&convert_line_endings(&empty, LineEnding::Crlf)),
        0
    );

    let line = rope("only line");
    let upper = to_upper(&line);
    assert_eq!(text_of(&upper), "ONLY LINE");
    assert_eq!(census(&upper).lines, 1);
    assert_eq!(census(&upper).total_endings(), 0);
    assert_eq!(text_of(&trim_trailing_whitespace(&line)), "only line");
    assert_eq!(
        text_of(&sort_lines(&line, &SortOptions::default())),
        "only line"
    );
    assert_eq!(text_of(&remove_duplicate_lines(&line, false)), "only line");
    assert_eq!(
        text_of(&convert_line_endings(&line, LineEnding::Crlf)),
        "only line"
    );
}

#[test]
fn sort_options_document_their_defaults() {
    assert_eq!(
        SortOptions::default(),
        SortOptions {
            order: SortOrder::Ascending,
            mode: SortMode::Lexicographic,
            case_insensitive: false,
            remove_duplicates: false,
            seed: 0,
        }
    );
    assert_eq!(SortOrder::default(), SortOrder::Ascending);
}

#[test]
fn moderately_large_document_is_processed_end_to_end() {
    // ~20k lines generated here — no fixtures committed. Words cycle so
    // sorting does real work; every fifth line repeats for dedup; every
    // seventh line carries trailing spaces; the mix includes CRLF and CR.
    let words = ["alpha", "beta", "gamma", "delta", "日本", "zeta"];
    let mut source = String::new();
    for index in 0..20_000 {
        let line = format!("{}{}{}", words[index % words.len()], index, {
            // Trailing blanks on every seventh line.
            if index % 7 == 0 { "   " } else { "" }
        });
        let terminator = match index % 3 {
            0 => "\r\n",
            1 => "\r",
            _ => "\n",
        };
        source.push_str(&line);
        source.push_str(terminator);
        // Every twenty-fifth line is repeated verbatim, so deduplication
        // has something to collapse.
        if index % 25 == 0 {
            source.push_str(&line);
            source.push_str(terminator);
        }
    }
    let input = rope(&source);
    assert!(
        input.len() > 8 * 1024,
        "the input spans several engine segments"
    );
    let original_lines = census(&input).lines;
    // 20k unique lines plus 800 verbatim repeats.
    assert_eq!(original_lines, 20_000 + 20_000 / 25);

    // Lowercase then trim: no uppercase ASCII and no trailing blanks.
    let lowered = to_lower(&input);
    assert!(!text_of(&lowered).contains(['A', 'Z']));
    let trimmed = trim_trailing_whitespace(&lowered);
    for line in text_of(&trimmed).lines() {
        let stripped = line.trim_end_matches([' ', '\t']);
        assert_eq!(stripped, line, "line {line:?} still had trailing blanks");
    }

    // Everything converts to CRLF, one terminator per line.
    let converted = convert_line_endings(&trimmed, LineEnding::Crlf);
    let converted_census = census(&converted);
    assert_eq!(converted_census.crlf, 20_000 + 20_000 / 25);
    assert_eq!(converted_census.lf, 0);
    assert_eq!(converted_census.cr, 0);
    assert_eq!(converted_census.lines, 20_000 + 20_000 / 25);

    // Sorted ascending; re-sorting is a no-op.
    let sorted = sort_lines(&converted, &SortOptions::default());
    let lines: Vec<String> = text_of(&sorted).split("\r\n").map(str::to_string).collect();
    let content_lines = 20_000 + 20_000 / 25;
    assert_eq!(
        lines.len(),
        content_lines + 1,
        "all lines plus one empty split tail"
    );
    assert_eq!(lines.last().map(String::as_str), Some(""));
    for pair in lines[..content_lines].windows(2) {
        assert!(
            pair[0].as_str() <= pair[1].as_str(),
            "adjacent lines out of order: {:?} then {:?}",
            pair[0],
            pair[1]
        );
    }
    assert_eq!(
        text_of(&sort_lines(&sorted, &SortOptions::default())),
        text_of(&sorted)
    );

    // Global dedup collapses the verbatim repeats (20k unique lines remain)
    // and is idempotent; the document still ends with a terminator.
    let deduped = remove_duplicate_lines(&sorted, false);
    assert!(npp_core::char_count(&deduped) < npp_core::char_count(&sorted));
    assert_eq!(census(&deduped).crlf, 20_000);
    assert_eq!(
        text_of(&remove_duplicate_lines(&deduped, false)),
        text_of(&deduped)
    );
    assert!(text_of(&deduped).ends_with("\r\n"));
}
