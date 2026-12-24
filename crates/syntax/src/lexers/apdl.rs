//! Lexer for ANSYS APDL.
//!
//! Port of Lexilla's `lexers/LexAPDL.cxx`: `!` line and `!!` block
//! comments, strings that keep track of the opening quote kind,
//! six keyword lists (processors/commands/slash commands/star
//! commands/arguments/functions), `*`/`/` command introducers, and
//! token-based folding on `*if`/`*do`/`*dowhile` vs `*endif`/`*enddo`
//! with whitespace-tolerant token scanning.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_a_graphic, is_alpha_numeric, is_ascii_char};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const APDL_WORD_LIST_DESC: &[&str] = &[
    "processors",
    "commands",
    "slashommands",
    "starcommands",
    "arguments",
    "functions",
];

/// `IsAWordChar`.
fn is_a_word_char_apdl(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsAnOperator`.
fn is_an_operator_apdl(ch: i32) -> bool {
    // '.' left out as it is used to make up numbers
    crate::AnyOf!(
        ch,
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'='),
        i32::from(b'^'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'<'),
        i32::from(b'&'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'|'),
        i32::from(b'~'),
        i32::from(b'$'),
        i32::from(b':'),
        i32::from(b'%')
    )
}

/// The reference `character_classification` table:
/// 1 - whitespace, 2 - operator, 4 - identifier, 8 - decimal digit,
/// 16 - hex digit, 32 - bin digit.
const APDL_CHAR_CLASS: [i32; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    1, 2, 0, 2, 2, 2, 2, 2, 2, 2, 6, 2, 2, 2, 10, 6, //
    60, 60, 28, 28, 28, 28, 28, 28, 28, 28, 2, 2, 2, 2, 2, 2, //
    2, 20, 20, 20, 20, 20, 20, 4, 4, 4, 4, 4, 4, 4, 4, 4, //
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 2, 2, 2, 4, //
    2, 20, 20, 20, 20, 20, 20, 4, 4, 4, 4, 4, 4, 4, 4, 4, //
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 2, 2, 2, 0, //
];

/// `IsSpace` from the classification table.
fn is_apdl_space(c: u8) -> bool {
    is_ascii_char(i32::from(c)) && (APDL_CHAR_CLASS[c as usize] & 1) != 0
}

/// `IsIdentifier` from the classification table.
fn is_apdl_identifier(c: u8) -> bool {
    is_ascii_char(i32::from(c)) && (APDL_CHAR_CLASS[c as usize] & 4) != 0
}

/// `LowerCase`.
fn lower_case(c: u8) -> u8 {
    c.to_ascii_lowercase()
}

/// `CheckAPDLFoldPoint`.
fn check_apdl_fold_point(token: &[u8], level: &mut i32) -> i32 {
    if token == b"*if" || token == b"*do" || token == b"*dowhile" {
        *level |= SC_FOLDLEVELHEADERFLAG;
        return 1;
    }
    if token == b"*endif" || token == b"*enddo" {
        return -1;
    }
    0
}

pub struct LexerApdl {
    keywords: Vec<WordList>,
    props: PropSet,
    /// Opening quote of the current string (C++ `stringStart`).
    string_start: u8,
}

impl Default for LexerApdl {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerApdl {
    pub fn new() -> Self {
        Self {
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
            string_start: b' ',
        }
    }

    /// `ColouriseAPDLDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        // Do not leak onto next line.
        let init_style = SCE_APDL_DEFAULT;
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // Determine if the current state should terminate.
            if sc.state == SCE_APDL_NUMBER {
                if !(is_a_digit(sc.ch)
                    || sc.ch == i32::from(b'.')
                    || (sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                    || ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                        && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))))
                {
                    sc.set_state(SCE_APDL_DEFAULT);
                }
            } else if sc.state == SCE_APDL_COMMENT {
                if sc.at_line_end {
                    sc.set_state(SCE_APDL_DEFAULT);
                }
            } else if sc.state == SCE_APDL_COMMENTBLOCK {
                if sc.at_line_end {
                    if sc.ch == i32::from(b'\r') {
                        sc.forward();
                    }
                    sc.forward_set_state(SCE_APDL_DEFAULT);
                }
            } else if sc.state == SCE_APDL_STRING {
                if sc.at_line_end {
                    sc.set_state(SCE_APDL_DEFAULT);
                } else if (sc.ch == i32::from(b'\'') && self.string_start == b'\'')
                    || (sc.ch == i32::from(b'"') && self.string_start == b'"')
                {
                    sc.forward_set_state(SCE_APDL_DEFAULT);
                }
            } else if sc.state == SCE_APDL_WORD {
                if !is_a_word_char_apdl(sc.ch) {
                    let s = sc.get_current_string(crate::style_context::Transform::Lower);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_APDL_PROCESSOR);
                    } else if self.keywords[2].in_list(&s) {
                        sc.change_state(SCE_APDL_SLASHCOMMAND);
                    } else if self.keywords[3].in_list(&s) {
                        sc.change_state(SCE_APDL_STARCOMMAND);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_APDL_COMMAND);
                    } else if self.keywords[4].in_list(&s) {
                        sc.change_state(SCE_APDL_ARGUMENT);
                    } else if self.keywords[5].in_list(&s) {
                        sc.change_state(SCE_APDL_FUNCTION);
                    }
                    sc.set_state(SCE_APDL_DEFAULT);
                }
            } else if sc.state == SCE_APDL_OPERATOR {
                if !is_an_operator_apdl(sc.ch) {
                    sc.set_state(SCE_APDL_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_APDL_DEFAULT {
                if sc.ch == i32::from(b'!') && sc.ch_next == i32::from(b'!') {
                    sc.set_state(SCE_APDL_COMMENTBLOCK);
                } else if sc.ch == i32::from(b'!') {
                    sc.set_state(SCE_APDL_COMMENT);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_APDL_NUMBER);
                } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                    self.string_start = sc.ch as u8;
                    sc.set_state(SCE_APDL_STRING);
                } else if is_a_word_char_apdl(sc.ch)
                    || ((sc.ch == i32::from(b'*') || sc.ch == i32::from(b'/'))
                        && !is_a_graphic(sc.ch_prev))
                {
                    sc.set_state(SCE_APDL_WORD);
                } else if is_an_operator_apdl(sc.ch) {
                    sc.set_state(SCE_APDL_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldAPDLDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;

        let mut line = styler.get_line(start_pos as isize);
        let mut level = styler.level_at(line);
        let mut go = 0;
        let mut done = false;
        let end_pos = start_pos as isize + length;
        let mut word = [0u8; 256];
        let mut wordlen = 0usize;

        // Scan for tokens at the start of the line (they may include
        // whitespace, for tokens like "End Function".
        let mut i = start_pos as isize;
        while i < end_pos {
            let c = styler.safe_get_char_at(i, b'\0');
            if !done && go == 0 {
                if wordlen != 0 {
                    // Are we scanning a token already?
                    word[wordlen] = lower_case(c);
                    if !is_apdl_identifier(c) {
                        // Done with token.
                        go = check_apdl_fold_point(&word[..wordlen], &mut level);
                        if go == 0 {
                            // Treat any whitespace as single blank, for
                            // things like "End   Function".
                            if is_apdl_space(c) && is_apdl_identifier(word[wordlen - 1]) {
                                word[wordlen] = b' ';
                                if wordlen < 255 {
                                    wordlen += 1;
                                }
                            } else {
                                // Done with this line.
                                done = true;
                            }
                        }
                    } else if wordlen < 255 {
                        wordlen += 1;
                    }
                } else {
                    // Start scanning at first non-whitespace character.
                    if !is_apdl_space(c) {
                        if is_apdl_identifier(c) {
                            word[0] = lower_case(c);
                            wordlen = 1;
                        } else {
                            // Done with this line.
                            done = true;
                        }
                    }
                }
            }
            if c == b'\n' {
                // Line end.
                if !done && wordlen == 0 && fold_compact {
                    // Line was only space.
                    level |= SC_FOLDLEVELWHITEFLAG;
                }
                if level != styler.level_at(line) {
                    styler.set_level(line, level);
                }
                level += go;
                line += 1;
                // Reset state.
                wordlen = 0;
                level &= !SC_FOLDLEVELHEADERFLAG;
                level &= !SC_FOLDLEVELWHITEFLAG;
                go = 0;
                done = false;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerApdl {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(APDL_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < self.keywords.len() {
            if self.keywords[n as usize].set(wl, false) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.colourise(start_pos, length_doc, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        "apdl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_APDL
    }
}

/// Module descriptor for the `apdl` lexer.
pub static LM_APDL: LexerModule = LexerModule {
    language: SCLEX_APDL,
    language_name: "apdl",
    word_list_descriptions: Some(APDL_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerApdl::new()),
};
