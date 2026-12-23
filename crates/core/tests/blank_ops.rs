//! Integration tests for the public blank-operation API.
//!
//! Everything goes through `npp_core`'s public interface: the four blank
//! operations, and — for verifying terminator state — a
//! [`Document`] built with [`Document::from_rope`], whose
//! [`LineEndingCensus`] counts lines exactly the way the operations pair
//! them.

use npp_core::{
    EngineDocument, collapse_blank_lines, remove_blank_lines, trim_all_whitespace,
    trim_leading_whitespace,
};

fn rope(text: &str) -> EngineDocument {
    npp_core::from_str(text)
}

fn text_of(roped: &EngineDocument) -> String {
    npp_core::to_string(roped)
}

/// Counts terminators through the public document API, like a caller would.
fn lines_of(roped: &EngineDocument) -> u64 {
    npp_core::line_ending_census(roped).lines
}

#[test]
fn trimming_works_on_every_terminator_style() {
    let cases = [
        ("lf", "  a \nb\t\n  end  \n", "a \nb\t\nend  \n"),
        (
            "crlf",
            "  a \r\nb\t\r\n  end  \r\n",
            "a \r\nb\t\r\nend  \r\n",
        ),
        ("cr", "  a \rb\t\r  end  \r", "a \rb\t\rend  \r"),
        (
            "mixed",
            "  a \r\nb\t\n  c \r\n  end  ",
            "a \r\nb\t\nc \r\nend  ",
        ),
    ];
    for (label, input, expected) in cases {
        let led = trim_leading_whitespace(&rope(input));
        assert_eq!(text_of(&led), expected, "trim_leading for {label}");
        assert_eq!(
            lines_of(&led),
            lines_of(&rope(input)),
            "trim_leading keeps every terminator for {label}"
        );
        assert_eq!(
            text_of(&trim_leading_whitespace(&led)),
            text_of(&led),
            "trim_leading idempotent for {label}"
        );
    }
}

#[test]
fn trim_all_strips_both_ends_but_keeps_blank_lines() {
    assert_eq!(
        text_of(&trim_all_whitespace(&rope(
            "  a \n\tb\t\r  c \r\n   \n  end  "
        ))),
        "a\nb\rc\r\n\nend"
    );
    // Mixed styles survive untouched, and blank lines stay in place.
    let trimmed = trim_all_whitespace(&rope("a\r\n\n  b  \n \r\n"));
    assert_eq!(text_of(&trimmed), "a\r\n\nb\n\r\n");
    assert_eq!(text_of(&trim_all_whitespace(&trimmed)), text_of(&trimmed));
}

#[test]
fn remove_blank_lines_on_lf_crlf_cr_and_mixed_documents() {
    // LF: the required case and its terminator-less variants.
    assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n\n"))), "a\n");
    assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n\nb"))), "a\nb");
    assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n"))), "a\n");
    assert_eq!(text_of(&remove_blank_lines(&rope("a\n\nb\n\n"))), "a\nb\n");

    // CRLF.
    assert_eq!(
        text_of(&remove_blank_lines(&rope("a\r\n\r\n\r\nb\r\n"))),
        "a\r\nb\r\n"
    );
    // CR.
    assert_eq!(text_of(&remove_blank_lines(&rope("a\r\r\rb\r"))), "a\rb\r");
    // Mixed: each survivor keeps its own style, removed lines take theirs.
    assert_eq!(
        text_of(&remove_blank_lines(&rope("a\r\n\nb\r\nc\n"))),
        "a\r\nb\r\nc\n"
    );
    // A blank final line without a terminator goes away entirely; the real
    // line's separator survives.
    assert_eq!(text_of(&remove_blank_lines(&rope("a\nb\n "))), "a\nb\n");

    // Idempotent everywhere.
    for (label, input, _) in [
        ("lf", "a\n\n\nb\n  \n", "x"),
        ("crlf", "a\r\n\r\nb\r\n", "x"),
        ("cr", "a\r\r\r\r b\r", "x"),
        ("mixed", "a\r\n\nb\r \n\n", "x"),
    ] {
        let stripped = remove_blank_lines(&rope(input));
        assert_eq!(
            text_of(&remove_blank_lines(&stripped)),
            text_of(&stripped),
            "idempotent for {label}"
        );
    }
}

#[test]
fn collapse_blank_lines_keeps_one_empty_line_per_run() {
    assert_eq!(
        text_of(&collapse_blank_lines(&rope("a\n\n\n\nb\n"))),
        "a\n\nb\n"
    );
    assert_eq!(text_of(&collapse_blank_lines(&rope("a\n\n\n"))), "a\n\n");
    // Isolated blank lines stay.
    assert_eq!(
        text_of(&collapse_blank_lines(&rope("a\n\nb\n\n"))),
        "a\n\nb\n\n"
    );
    // CRLF document collapses with CRLF.
    assert_eq!(
        text_of(&collapse_blank_lines(&rope("a\r\n\r\n\r\nb\r\n"))),
        "a\r\n\r\nb\r\n"
    );
    // CR document collapses with CR.
    assert_eq!(
        text_of(&collapse_blank_lines(&rope("a\r\r\r\rb\r"))),
        "a\r\rb\r"
    );
}

#[test]
fn collapse_keeps_the_run_first_terminator_style_in_mixed_documents() {
    // The run starts LF-terminated and ends CRLF-terminated; the collapsed
    // line keeps the run's first style, LF.
    assert_eq!(
        text_of(&collapse_blank_lines(&rope("a\n\n\r\nb\n"))),
        "a\n\nb\n"
    );
    // And the reverse: a CRLF-first run stays CRLF.
    assert_eq!(
        text_of(&collapse_blank_lines(&rope("a\r\n\n\nb\n"))),
        "a\r\n\nb\n"
    );
    // Collapsing is idempotent on mixed documents.
    let collapsed = collapse_blank_lines(&rope("a\n\n\r\n\n\nb\r\n"));
    assert_eq!(
        text_of(&collapse_blank_lines(&collapsed)),
        text_of(&collapsed)
    );
}

#[test]
fn blank_operations_handle_empty_and_all_blank_documents() {
    let empty = EngineDocument::new();
    assert_eq!(npp_core::char_count(&trim_leading_whitespace(&empty)), 0);
    assert_eq!(npp_core::char_count(&trim_all_whitespace(&empty)), 0);
    assert_eq!(npp_core::char_count(&remove_blank_lines(&empty)), 0);
    assert_eq!(npp_core::char_count(&collapse_blank_lines(&empty)), 0);

    let all_blank = rope(" \n\t\n  \r\n \n");
    assert_eq!(npp_core::char_count(&remove_blank_lines(&all_blank)), 0);
    // The whole document is one blank run, so collapsing leaves a single
    // empty line with the run's first style (LF).
    assert_eq!(text_of(&collapse_blank_lines(&all_blank)), "\n");

    // An unterminated single line is not blank and passes through.
    let line = rope("  only line  ");
    assert_eq!(text_of(&trim_all_whitespace(&line)), "only line");
    assert_eq!(text_of(&remove_blank_lines(&line)), "  only line  ");
    assert_eq!(text_of(&collapse_blank_lines(&line)), "  only line  ");
}

#[test]
fn cjk_content_is_untouched_by_blank_operations() {
    let sample = "日本語\n\n東京\r\n\n";
    assert_eq!(
        text_of(&remove_blank_lines(&rope(sample))),
        "日本語\n東京\r\n"
    );
    assert_eq!(
        text_of(&collapse_blank_lines(&rope(sample))),
        "日本語\n\n東京\r\n\n"
    );
    assert_eq!(text_of(&trim_all_whitespace(&rope(sample))), sample);
    assert_eq!(text_of(&trim_leading_whitespace(&rope(sample))), sample);
}

#[test]
fn large_document_stays_bounded_end_to_end() {
    // ~30k lines generated here, spanning many rope chunks: blank-line runs
    // (CRLF+LF), isolated whitespace-only lines, plain and padded content.
    // Every operation must hold its invariants.
    let mut source = String::new();
    for index in 0..30_000 {
        match index % 6 {
            0 => source.push_str("\r\n"),
            1 => source.push('\n'),
            2 => source.push_str(&format!("line {}\n", index)),
            3 => source.push_str("   \n"),
            4 => source.push_str(&format!("  padded {}\n", index)),
            _ => source.push_str(&format!("word {}\n", index)),
        }
    }
    let input = rope(&source);
    assert!(
        input.len() > 8 * 1024,
        "the input spans several engine segments"
    );
    assert_eq!(lines_of(&input), 30_000);

    // Removing blanks leaves the 15k content lines, terminator intact.
    let stripped = remove_blank_lines(&input);
    assert_eq!(lines_of(&stripped), 15_000);
    assert!(text_of(&stripped).ends_with('\n'));
    assert_eq!(text_of(&remove_blank_lines(&stripped)), text_of(&stripped));

    // Collapsing merges the paired blank runs (5k of them) but keeps the
    // isolated whitespace-only lines.
    let collapsed = collapse_blank_lines(&input);
    assert_eq!(lines_of(&collapsed), 25_000);
    assert_eq!(
        text_of(&collapse_blank_lines(&collapsed)),
        text_of(&collapsed)
    );

    // Trimming keeps the line count and satisfies its own contract.
    let led = trim_leading_whitespace(&input);
    assert_eq!(lines_of(&led), lines_of(&input));
    let all = trim_all_whitespace(&led);
    assert_eq!(lines_of(&all), lines_of(&input));
    for line in text_of(&all).lines() {
        assert_eq!(line.trim_matches([' ', '\t']), line);
    }
}
