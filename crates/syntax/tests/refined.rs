//! Refined-mode dual tests (roadmap Phase 3, `docs/compatibility.md`).
//!
//! Every activated ledger row ships with a pair: the classic side must
//! equal the pinned reference bytes, the refined side must show the
//! documented improvement. These tests are the refined halves plus the
//! in-file classic halves of each pair; the differential corpus covers
//! the rest of the classic surface.

use notepadrust_syntax::constants::*;
use notepadrust_syntax::document::Document;
use notepadrust_syntax::lexer_module::Lexer5;
use notepadrust_syntax::test_support::TestDocument;

fn styles_of(lexer: &mut dyn Lexer5, text: &[u8]) -> Vec<u8> {
    let mut doc = TestDocument::new();
    doc.set(text);
    lexer.lex(0, doc.length(), 0, &mut doc);
    doc.styles_text().to_vec()
}

#[test]
fn refined_creation_covers_the_catalogue() {
    // Every catalogue name resolves in refined mode; aliases resolve
    // to their underlying lexer.
    let cat = notepadrust_syntax::catalogue();
    assert!(cat.count() >= 139);
    for index in 0..cat.count() {
        let name = cat.name(index);
        let mut lexer = notepadrust_syntax::create_lexer_refined(name)
            .unwrap_or_else(|| panic!("no refined lexer for {name}"));
        let created = lexer.get_name();
        let mut classic = notepadrust_syntax::create_lexer(name).unwrap();
        assert_eq!(
            created,
            classic.get_name(),
            "refined creation must resolve the same lexer for {name}"
        );
    }
}

#[test]
fn refined_aliases_resolve_with_language_defaults() {
    // L5: "go" resolves to the cpp lexer with the Go digit separator
    // (`_`, upstream Issue #401) applied as an ordinary (observable,
    // overridable) property.
    let mut go = notepadrust_syntax::create_lexer_refined("go")
        .expect("the go alias resolves in refined mode");
    assert_eq!(go.get_name(), "cpp");
    assert_eq!(go.property_get("lexer.cpp.digit.separator"), b"_".to_vec());

    // The alias default is exactly the property a host would set.
    let mut host_set = notepadrust_syntax::create_lexer("cpp").unwrap();
    host_set.property_set("lexer.cpp.digit.separator", b"_");
    let go_doc = b"x = 1_000_000;\n";
    assert_eq!(
        styles_of(go.as_mut(), go_doc),
        styles_of(host_set.as_mut(), go_doc),
        "the alias default must equal the explicit property"
    );

    // The classic default is the C++-correct `'`, wrong for Go: the
    // literal breaks at the underscores. (Property values are only
    // stored when explicitly set — the reference contract — so the
    // unset classic default reads back empty.)
    let mut classic = notepadrust_syntax::create_lexer("cpp").unwrap();
    let styles = styles_of(classic.as_mut(), go_doc);
    let number_spans: Vec<usize> = go_doc
        .iter()
        .enumerate()
        .filter(|(i, _)| styles[*i] as i32 == SCE_C_NUMBER)
        .map(|(i, _)| i)
        .collect();
    let literal: Vec<usize> = (4..13).collect(); // "1_000_000"
    assert!(
        number_spans != literal,
        "classic default must not style the whole Go literal as one number"
    );
    assert_eq!(
        classic.property_get("lexer.cpp.digit.separator"),
        Vec::<u8>::new(),
        "an unset property reads back empty (reference storage behaviour)"
    );
}

#[test]
fn refined_go_literal_is_one_number() {
    let mut go = notepadrust_syntax::create_lexer_refined("go").unwrap();
    let doc = b"n := 1_000_000;\n";
    let styles = styles_of(go.as_mut(), doc);
    // "1_000_000" occupies bytes 5..=13: all NUMBER.
    for (offset, style) in styles.iter().enumerate().take(14).skip(5) {
        assert_eq!(
            i32::from(*style),
            SCE_C_NUMBER,
            "byte {offset} of 1_000_000 must be number-styled in refined go"
        );
    }
}

#[test]
fn tcmd_line_buffer_grows_in_refined_mode() {
    // L4 (line clamp, the proven-observable class): the reference cuts
    // lines at 16,384 bytes and the tail falls out of the comment; the
    // differential fixture pins those bytes. The fixture is committed,
    // so the classic half of the pair is asserted here directly.
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tcmd_longline.txt");
    let expected = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tcmd_longline.expected");
    let text = std::fs::read(&fixtures).expect("fixture text");

    // Classic: byte-exact with the committed reference oracle.
    let mut classic = notepadrust_syntax::create_lexer("tcmd").unwrap();
    let classic_styles = styles_of(classic.as_mut(), &text);
    let oracle = parse_expected(&std::fs::read_to_string(&expected).unwrap());
    assert_eq!(classic_styles.len(), oracle.len());
    assert_eq!(
        classic_styles
            .iter()
            .map(|b| i32::from(*b))
            .collect::<Vec<_>>(),
        oracle,
        "classic tcmd must equal the pinned oracle bytes"
    );

    // The clamp is observable in classic: line 3 is `rem ...` and its
    // tail past 16,383 bytes of the line falls back to DEFAULT (the
    // line buffer cuts at `LINE_BUFFER_SIZE - 1`).
    let line3 = text
        .windows(4)
        .position(|w| w == b"rem ")
        .expect("the rem line exists");
    let line3_end = line3 + text[line3..].iter().position(|&b| b == b'\n').unwrap();
    let cut = line3 + 16_383;
    assert_eq!(classic_styles[cut] as i32, SCE_TCMD_DEFAULT);
    assert_eq!(classic_styles[cut - 1] as i32, SCE_TCMD_COMMENT);

    // Refined: the whole comment line (newline included) stays a
    // comment.
    let mut refined = notepadrust_syntax::create_lexer_refined("tcmd").unwrap();
    let refined_styles = styles_of(refined.as_mut(), &text);
    for (i, style) in refined_styles
        .iter()
        .enumerate()
        .take(line3_end + 1)
        .skip(line3)
    {
        assert_eq!(
            i32::from(*style),
            SCE_TCMD_COMMENT,
            "refined tcmd must style the whole rem line as comment (byte {i})"
        );
    }
    // And the refined output genuinely diverges past the cut.
    assert_ne!(classic_styles[cut], refined_styles[cut]);
}

#[test]
fn cpp_style_names_activate_in_refined_mode() {
    // L6: the reference's own TODO — no names for inactive styles and
    // sub-styles. Classic keeps it; refined names them after the base
    // style with the `inactive ` prefix (the convention the port's
    // `tags_of_style` already uses).
    let mut classic = notepadrust_syntax::create_lexer("cpp").unwrap();
    assert_eq!(classic.name_of_style(SCE_C_COMMENT + 0x40), "");
    assert_eq!(classic.description_of_style(SCE_C_COMMENT + 0x40), "");

    let mut refined = notepadrust_syntax::create_lexer_refined("cpp").unwrap();
    assert_eq!(
        refined.name_of_style(SCE_C_COMMENT + 0x40),
        "inactive SCE_C_COMMENT"
    );
    assert_eq!(
        refined.description_of_style(SCE_C_COMMENT + 0x40),
        "inactive SCE_C_COMMENT"
    );

    // Sub-styles: allocate on the identifier base, then the sub-style
    // numbers name after the base style (with the inactive variant).
    let sub_first = refined.allocate_sub_styles(SCE_C_IDENTIFIER, 2);
    assert!(sub_first >= 0, "sub-style allocation succeeds");
    assert_eq!(
        refined.name_of_style(sub_first),
        "SCE_C_IDENTIFIER",
        "the sub-style names after the base style"
    );
    assert_eq!(
        refined.name_of_style(sub_first + 0x40),
        "inactive SCE_C_IDENTIFIER"
    );
    // Classic still answers empty for the same numbers.
    let mut classic2 = notepadrust_syntax::create_lexer("cpp").unwrap();
    let classic_sub_first = classic2.allocate_sub_styles(SCE_C_IDENTIFIER, 2);
    assert!(classic_sub_first >= 0, "allocation works in classic too");
    assert_eq!(classic2.name_of_style(classic_sub_first), "");
    assert_eq!(classic2.name_of_style(classic_sub_first + 0x40), "");
}

#[test]
fn strict_property_diagnostics_in_refined_mode() {
    // The reference silently accepts unknown property names. Refined
    // reports them through the diagnostics surface; classic records
    // nothing (and both return -1, the reference contract).
    let mut refined = notepadrust_syntax::create_lexer_refined("cpp").unwrap();
    assert_eq!(refined.property_set("lexer.cpp.not.a.property", b"1"), -1);
    assert_eq!(refined.property_set("also.unknown", b"x"), -1);
    let reported = refined.unknown_properties();
    assert_eq!(
        reported,
        vec![
            "lexer.cpp.not.a.property".to_string(),
            "also.unknown".to_string()
        ],
        "refined records unknown names in order"
    );

    // Known properties are not reported.
    let mut refined2 = notepadrust_syntax::create_lexer_refined("cpp").unwrap();
    refined2.property_set("fold", b"1");
    assert!(
        refined2.unknown_properties().is_empty(),
        "known names are not diagnostics"
    );

    // Classic never records (the default surface reports empty).
    let mut classic = notepadrust_syntax::create_lexer("cpp").unwrap();
    assert_eq!(classic.property_set("lexer.cpp.not.a.property", b"1"), -1);
    assert!(
        classic.unknown_properties().is_empty(),
        "classic keeps the reference's silent behaviour"
    );

    // Lexers that have not adopted the surface report empty in both
    // modes.
    let mut bash_refined = notepadrust_syntax::create_lexer_refined("bash").unwrap();
    assert!(bash_refined.unknown_properties().is_empty());
}

#[test]
fn refined_mode_leaves_parity_lexers_untouched() {
    // A lexer without refined divergences is observably identical in
    // both modes (the erlang/visualprolog/tads3/au3 boundary fixtures
    // pin why the word-buffer clamps are not divergences).
    let text = b"#!/bin/bash\nfor f in *.txt; do\n  echo \"$f\"\ndone\n";
    let classic = styles_of(
        notepadrust_syntax::create_lexer("bash").unwrap().as_mut(),
        text,
    );
    let refined = styles_of(
        notepadrust_syntax::create_lexer_refined("bash")
            .unwrap()
            .as_mut(),
        text,
    );
    assert_eq!(classic, refined);
}

/// Parse the committed style line of a fixture `.expected` file.
fn parse_expected(content: &str) -> Vec<i32> {
    for line in content.lines() {
        if line.contains(',') && !line.starts_with("styles") && !line.starts_with("fold") {
            return line
                .split(',')
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().parse::<i32>().expect("style number"))
                .collect();
        }
    }
    panic!("no style line in fixture expected file");
}
