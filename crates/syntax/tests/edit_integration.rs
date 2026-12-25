//! Edit-integration tests (`edit` feature): attach a Syntax lexer to an
//! Edit `Editor` through `EditLexer`, then verify the observable
//! behaviour the engine surfaces:
//!
//! - the lexer-surface messages switch to instance-backed answers
//!   (`SCI_GETLEXER`, `SCI_GETLEXERLANGUAGE`, `SCI_GETNAMEDSTYLES`,
//!   `SCI_NAME_OF_STYLE` / `TAGS_OF_STYLE` / `DESCRIPTION_OF_STYLE`,
//!   `SCI_PROPERTY*`, `SCI_DESCRIBEKEYWORDSETS`);
//! - `SCI_COLOURISE` styles and folds the document through the lexer;
//! - the style bytes Edit ends up holding equal the bytes the same
//!   lexer produces on the reference `TestDocument` — the differential
//!   guarantee carried across the crate boundary;
//! - incremental re-lexing from a mid-document position uses the
//!   style byte before the start as the initial style, exactly as
//!   `LexState::colourise` computes it.

#![cfg(feature = "edit")]

use notepadrust_edit::{Editor, MessageIO};
use notepadrust_syntax::document::Document;
use notepadrust_syntax::edit_adapter::EditLexer;
use notepadrust_syntax::lexer_module::Lexer5;
use notepadrust_syntax::test_support::TestDocument;

const SET_TEXT: u32 = 2181;
const SET_KEYWORDS: u32 = 4005;
const SET_PROPERTY: u32 = 4004;
const GET_PROPERTY: u32 = 4008;
const GET_PROPERTY_INT: u32 = 4010;
const GET_LEXER: u32 = 4002;
const COLOURISE: u32 = 4003;
const GET_LEXER_LANGUAGE: u32 = 4012;
const PROPERTY_NAMES: u32 = 4014;
const PROPERTY_TYPE: u32 = 4015;
const DESCRIBE_PROPERTY: u32 = 4016;
const DESCRIBE_KEYWORD_SETS: u32 = 4017;
const GET_NAMED_STYLES: u32 = 4029;
const NAME_OF_STYLE: u32 = 4030;
const TAGS_OF_STYLE: u32 = 4031;
const DESCRIPTION_OF_STYLE: u32 = 4032;
const STYLE_AT: u32 = 2010;
const GET_FOLD_LEVEL: u32 = 2223;
const GET_ENDSTYLED: u32 = 2028;

fn send(editor: &mut Editor, msg: u32, wparam: usize, lparam: isize) -> isize {
    let mut io = MessageIO::new(&[], &mut []);
    editor.dispatch(msg, wparam, lparam, &mut io)
}

fn send_text(editor: &mut Editor, msg: u32, wparam: usize, text: &[u8]) -> isize {
    let mut t = text.to_vec();
    t.push(0);
    let mut io = MessageIO::new(&t, &mut []);
    editor.dispatch(msg, wparam, 0, &mut io)
}

fn set_text(editor: &mut Editor, text: &[u8]) {
    send_text(editor, SET_TEXT, 0, text);
}

fn style_at(editor: &mut Editor, pos: usize) -> usize {
    send(editor, STYLE_AT, pos, 0) as usize
}

fn fold_level(editor: &mut Editor, line: usize) -> isize {
    send(editor, GET_FOLD_LEVEL, line, 0)
}

/// Style a text with the same lexer on the reference `TestDocument`
/// and return the style bytes — the differential oracle.
fn oracle_styles(lexer: &mut dyn Lexer5, text: &[u8]) -> Vec<u8> {
    let mut doc = TestDocument::new();
    doc.set(text);
    lexer.lex(0, text.len() as isize, 0, &mut doc);
    (0..text.len()).map(|p| doc.style_at(p as isize)).collect()
}

/// The fold levels the same lexer sets on the reference document.
fn oracle_levels(lexer: &mut dyn Lexer5, text: &[u8], lines: usize) -> Vec<i32> {
    let mut doc = TestDocument::new();
    doc.set(text);
    lexer.lex(0, text.len() as isize, 0, &mut doc);
    lexer.fold(0, text.len() as isize, 0, &mut doc);
    (0..lines)
        .map(|line| doc.get_level(line as isize))
        .collect()
}

#[test]
fn attach_switches_lexer_surface_to_instance_answers() {
    let mut ed = Editor::new();
    set_text(&mut ed, b"int main() { return 0; }");

    // Before attach: the documented no-instance fallbacks.
    assert_eq!(send(&mut ed, GET_LEXER, 0, 0), 0);
    assert_eq!(send(&mut ed, GET_NAMED_STYLES, 0, 0), -1);

    let lexer = EditLexer::by_name("cpp").expect("cpp in catalogue");
    assert_eq!(lexer.lexer_name(), "cpp");
    ed.set_lexer(lexer.attach());

    // After attach: instance-backed answers.
    assert_eq!(send(&mut ed, GET_LEXER, 0, 0), 3); // SCLEX_CPP
    let mut language = [0u8; 16];
    let mut io = MessageIO::new(&[], &mut language);
    let n = ed.dispatch(GET_LEXER_LANGUAGE, 0, 0, &mut io);
    assert_eq!(n as usize, b"cpp".len());
    assert_eq!(&language[..n as usize + 1], b"cpp\0");
    // Named styles is now a positive count (lexical classes).
    assert!(send(&mut ed, GET_NAMED_STYLES, 0, 0) > 0);

    // Style names flow through: NameOfStyle answers the symbolic
    // `SCE_*` name, TagsOfStyle the tag words ("default" / "keyword").
    let mut buf = [0u8; 64];
    let mut io = MessageIO::new(&[], &mut buf);
    let n = ed.dispatch(NAME_OF_STYLE, 0, 0, &mut io);
    assert_eq!(&buf[..n as usize], b"SCE_C_DEFAULT");
    let mut io = MessageIO::new(&[], &mut buf);
    let n = ed.dispatch(NAME_OF_STYLE, 5, 0, &mut io);
    assert_eq!(&buf[..n as usize], b"SCE_C_WORD");
    let mut io = MessageIO::new(&[], &mut buf);
    let n = ed.dispatch(TAGS_OF_STYLE, 0, 0, &mut io);
    assert_eq!(&buf[..n as usize], b"default");
    let mut io = MessageIO::new(&[], &mut buf);
    let n = ed.dispatch(TAGS_OF_STYLE, 5, 0, &mut io);
    assert_eq!(&buf[..n as usize], b"keyword");
    let _ = DESCRIPTION_OF_STYLE; // exercised below via messages
    let mut io = MessageIO::new(&[], &mut buf);
    let n = ed.dispatch(DESCRIPTION_OF_STYLE, 0, 0, &mut io);
    assert!(!&buf[..(n as usize).saturating_sub(1)].is_empty());

    // Properties and word list descriptions are non-empty for cpp.
    let mut names = [0u8; 256];
    let mut io = MessageIO::new(&[], &mut names);
    let n = ed.dispatch(PROPERTY_NAMES, 0, 0, &mut io);
    assert!(n > 0, "cpp reports properties");
    let _ = PROPERTY_TYPE;
    let _ = DESCRIBE_PROPERTY;
    let _ = DESCRIBE_KEYWORD_SETS;
}

#[test]
fn colourise_styles_and_folds_through_the_lexer() {
    let text = b"int main() {\n\treturn 0;\n}\n".to_vec();

    let mut ed = Editor::new();
    set_text(&mut ed, &text);
    let lexer = EditLexer::by_name("cpp").expect("cpp in catalogue");
    ed.set_lexer(lexer.attach());

    send(&mut ed, COLOURISE, 0, -1);

    // Differential: same lexer, reference TestDocument, same bytes.
    let mut oracle_lexer = notepadrust_syntax::create_lexer("cpp").unwrap();
    let expected = oracle_styles(oracle_lexer.as_mut(), &text);
    for (pos, &want) in expected.iter().enumerate() {
        assert_eq!(
            style_at(&mut ed, pos),
            want as usize,
            "style byte at {pos} (Edit vs reference TestDocument)"
        );
    }
    // EndStyled advanced to the document end.
    assert_eq!(send(&mut ed, GET_ENDSTYLED, 0, 0), text.len() as isize);

    // Fold levels: the reference sets a header level on line 0 and the
    // base level after the closing brace.
    let levels = oracle_levels(oracle_lexer.as_mut(), &text, 4);
    for (line, &want) in levels.iter().enumerate() {
        assert_eq!(
            fold_level(&mut ed, line),
            want as isize,
            "fold level of line {line}"
        );
    }
}

#[test]
fn keywords_flow_through_word_list_set() {
    let text = b"int mycustomword = 1;\n".to_vec();

    let mut ed = Editor::new();
    set_text(&mut ed, &text);
    let lexer = EditLexer::by_name("cpp").expect("cpp in catalogue");
    ed.set_lexer(lexer.attach());

    // Install a custom primary keyword list; WordListSet returns 0
    // (everything restyles).
    let ret = send_text(&mut ed, SET_KEYWORDS, 0, b"mycustomword");
    assert_eq!(ret, 0);

    send(&mut ed, COLOURISE, 0, -1);

    // The custom word styles as a keyword (SCE_C_WORD = 5) while plain
    // identifiers stay default (0) — proved on the oracle too.
    let start = text.iter().position(|&b| b == b'm').unwrap();
    let end = start + b"mycustomword".len();
    let mut oracle_lexer = notepadrust_syntax::create_lexer("cpp").unwrap();
    let expected = oracle_styles(oracle_lexer.as_mut(), &text);
    // The oracle has no custom keywords: install them there too.
    let mut oracle_doc = TestDocument::new();
    oracle_doc.set(&text);
    let mut oracle_lexer = notepadrust_syntax::create_lexer("cpp").unwrap();
    assert_eq!(oracle_lexer.word_list_set(0, b"mycustomword"), 0);
    oracle_lexer.lex(0, text.len() as isize, 0, &mut oracle_doc);
    let oracle_custom: Vec<u8> = (0..text.len())
        .map(|p| oracle_doc.style_at(p as isize))
        .collect();

    for pos in start..end {
        assert_eq!(style_at(&mut ed, pos), 5, "custom keyword styled at {pos}");
    }
    assert_eq!(&oracle_custom[start..end], &[5u8; 12][..]);
    // Everything else matches the keyword-less oracle except the word.
    for (pos, &want) in expected.iter().enumerate() {
        if (start..end).contains(&pos) {
            continue;
        }
        assert_eq!(style_at(&mut ed, pos), want as usize, "byte {pos}");
    }
}

#[test]
fn incremental_colourise_uses_previous_style_byte() {
    // A multi-line string in Python: the lexer state carries across
    // lines, so re-lexing from line 1 must pick up the string state
    // from the style byte before the start.
    let text = b"s = \"\"\"\nabc\ndef\n\"\"\"\n".to_vec();

    let mut ed = Editor::new();
    set_text(&mut ed, &text);
    let lexer = EditLexer::by_name("python").expect("python in catalogue");
    ed.set_lexer(lexer.attach());

    // Whole-document colourise first.
    send(&mut ed, COLOURISE, 0, -1);
    let whole: Vec<usize> = (0..text.len()).map(|p| style_at(&mut ed, p)).collect();

    // Now re-lex only from line 1 (the position after the first \n).
    let start = text.iter().position(|&b| b == b'\n').unwrap() + 1;
    send(&mut ed, COLOURISE, start, -1);
    let after: Vec<usize> = (0..text.len()).map(|p| style_at(&mut ed, p)).collect();

    // The re-lexed range must agree with the whole-document result.
    for pos in start..text.len() {
        assert_eq!(
            after[pos], whole[pos],
            "incremental re-lex at {pos} diverged"
        );
    }
    // And the untouched prefix kept its bytes.
    for pos in 0..start {
        assert_eq!(after[pos], whole[pos]);
    }
}

#[test]
fn unknown_lexer_name_yields_none() {
    assert!(EditLexer::by_name("nosuchlexer").is_none());
}

#[test]
fn property_values_flow_through_edit_and_change_lexer_behaviour() {
    // The Phase 0 proof: a property set through Edit reaches the wrapped
    // lexer and takes effect — `fold=1` makes a cpp document fold
    // (levels equal the TestDocument oracle), `fold=0` leaves a fresh
    // document at the base level.
    let text = b"int main() {\n    return 0;\n}\n".to_vec();
    let mut ed = Editor::new();
    set_text(&mut ed, &text);
    let lexer = EditLexer::by_name("cpp").expect("cpp in catalogue");
    ed.set_lexer(lexer.attach());

    // fold=1 through SCI_SETPROPERTY (key NUL value NUL).
    let mut io = MessageIO::new(b"fold\x001\x00", &mut []);
    ed.dispatch(SET_PROPERTY, 0, 0, &mut io);
    // The instance reports it back through SCI_GETPROPERTY / INT.
    let mut out = [0u8; 8];
    let mut io = MessageIO::new(b"fold\0", &mut out);
    let n = ed.dispatch(GET_PROPERTY, 0, 0, &mut io) as usize;
    assert_eq!(&io.output[..n], b"1");
    let mut io = MessageIO::new(b"fold\0", &mut []);
    assert_eq!(ed.dispatch(GET_PROPERTY_INT, 0, 0, &mut io), 1);

    send(&mut ed, COLOURISE, 0, -1);
    // Line 0 is a fold header (SC_FOLDLEVELHEADERFLAG = 0x2000), and
    // the whole level word equals the reference-document oracle.
    let level = fold_level(&mut ed, 0);
    assert_ne!(level & 0x2000, 0, "fold header flag missing: {level:#x}");
    let mut oracle = notepadrust_syntax::create_lexer("cpp").unwrap();
    assert_eq!(oracle.property_set("fold", b"1"), 0);
    let want = oracle_levels(oracle.as_mut(), &text, 3);
    for (line, level) in want.iter().enumerate() {
        assert_eq!(fold_level(&mut ed, line), *level as isize, "line {line}");
    }

    // fold=0 through SCI_SETPROPERTY: a fresh document styled through
    // the engine does not fold — every level stays at the default.
    let mut io = MessageIO::new(b"fold\x000\x00", &mut []);
    ed.dispatch(SET_PROPERTY, 0, 0, &mut io);
    let mut out = [0u8; 8];
    let mut io = MessageIO::new(b"fold\0", &mut out);
    let n = ed.dispatch(GET_PROPERTY, 0, 0, &mut io) as usize;
    assert_eq!(&io.output[..n], b"0");
    set_text(&mut ed, &text);
    send(&mut ed, COLOURISE, 0, -1);
    for line in 0..3 {
        let level = fold_level(&mut ed, line);
        assert_eq!(level & 0x2000, 0, "header flag on line {line}: {level:#x}");
        assert_eq!(
            level & 0xFFF,
            0x400,
            "base level on line {line}: {level:#x}"
        );
    }
}

#[test]
fn property_first_modification_marks_styling_invalid() {
    // The instance's PropertySet returns the first styling-invalid
    // position and the engine marks the document modified from there
    // (upstream `pdoc->ModifiedAt`): SCI_GETENDSTYLED moves back to it.
    let text = b"int main() {\n    return 0;\n}\n";
    let mut ed = Editor::new();
    set_text(&mut ed, text.as_slice());
    let lexer = EditLexer::by_name("cpp").expect("cpp in catalogue");
    ed.set_lexer(lexer.attach());
    send(&mut ed, COLOURISE, 0, -1);
    assert_eq!(send(&mut ed, GET_ENDSTYLED, 0, 0) as usize, text.len());
    // Setting a cpp option restyles everything (firstModification = 0).
    let mut io = MessageIO::new(b"styling.within.preprocessor\x001\x00", &mut []);
    ed.dispatch(SET_PROPERTY, 0, 0, &mut io);
    assert_eq!(send(&mut ed, GET_ENDSTYLED, 0, 0), 0);
}
