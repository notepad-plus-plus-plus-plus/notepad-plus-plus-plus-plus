//! Lexer for PowerBasic.
//!
//! Port of Lexilla's `lexers/LexPB.cxx`: keyword classification with
//! the special `rem`→comment and `asm`→assembler takeovers, `%`/`$`
//! constants, `&h`/`&b`/`&o` based numbers, `#` keywords, `!` assembler
//! lines, type characters that continue keywords, and SUB/FUNCTION/
//! STATIC/MACRO folding via the uppercase matcher.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, isoperator, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const PB_WORD_LISTS: &[&str] = &["Keywords"];

/// `IsTypeCharacter`.
fn is_type_character(ch: i32) -> bool {
    ch == i32::from(b'%')
        || ch == i32::from(b'&')
        || ch == i32::from(b'@')
        || ch == i32::from(b'!')
        || ch == i32::from(b'#')
        || ch == i32::from(b'$')
        || ch == i32::from(b'?')
}

/// `IsAWordChar`.
fn is_a_word_char_pb(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_'))
}

/// `IsAWordStart`.
fn is_a_word_start_pb(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `MatchUpperCase` — uppercase comparison (a-z, A-Z and space only).
fn match_upper_case(styler: &mut LexAccessor<'_>, pos: isize, s: &str) -> bool {
    let bytes = s.as_bytes();
    for (i, &expected) in bytes.iter().enumerate() {
        let mut ch = styler.safe_get_char_at(pos + i as isize, b'\0');
        if ch > 0x60 {
            ch -= 0x20;
        }
        if expected != ch {
            return false;
        }
    }
    true
}

pub struct LexerPb {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerPb {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPb {
    pub fn new() -> Self {
        Self {
            keywords: vec![WordList::new(false)],
            props: PropSet::new(),
        }
    }

    /// `ColourisePBDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            match sc.state {
                SCE_B_OPERATOR => {
                    sc.set_state(SCE_B_DEFAULT);
                }
                SCE_B_KEYWORD => {
                    if !is_a_word_char_pb(sc.ch) {
                        if !is_type_character(sc.ch) {
                            let s = sc.get_current_string(crate::style_context::Transform::Lower);
                            if self.keywords[0].in_list(&s) {
                                if s == b"rem" {
                                    sc.change_state(SCE_B_COMMENT);
                                    if sc.at_line_end {
                                        sc.set_state(SCE_B_DEFAULT);
                                    }
                                } else if s == b"asm" {
                                    sc.change_state(SCE_B_ASM);
                                    if sc.at_line_end {
                                        sc.set_state(SCE_B_DEFAULT);
                                    }
                                } else {
                                    sc.set_state(SCE_B_DEFAULT);
                                }
                            } else {
                                sc.change_state(SCE_B_IDENTIFIER);
                                sc.set_state(SCE_B_DEFAULT);
                            }
                        }
                    }
                }
                SCE_B_NUMBER => {
                    if !is_a_word_char_pb(sc.ch) {
                        sc.set_state(SCE_B_DEFAULT);
                    }
                }
                SCE_B_STRING => {
                    if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_B_DEFAULT);
                    }
                }
                SCE_B_CONSTANT => {
                    if !is_a_word_char_pb(sc.ch) {
                        sc.set_state(SCE_B_DEFAULT);
                    }
                }
                SCE_B_COMMENT => {
                    if sc.at_line_end {
                        sc.set_state(SCE_B_DEFAULT);
                    }
                }
                SCE_B_ASM => {
                    if sc.at_line_end {
                        sc.set_state(SCE_B_DEFAULT);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered:
            if sc.state == SCE_B_DEFAULT {
                if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_B_COMMENT);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_B_STRING);
                } else if sc.ch == i32::from(b'&') && make_lower_case(sc.ch_next) == i32::from(b'h')
                {
                    sc.set_state(SCE_B_NUMBER);
                } else if sc.ch == i32::from(b'&') && make_lower_case(sc.ch_next) == i32::from(b'b')
                {
                    sc.set_state(SCE_B_NUMBER);
                } else if sc.ch == i32::from(b'&') && make_lower_case(sc.ch_next) == i32::from(b'o')
                {
                    sc.set_state(SCE_B_NUMBER);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_B_NUMBER);
                } else if is_a_word_start_pb(sc.ch) {
                    sc.set_state(SCE_B_KEYWORD);
                } else if sc.ch == i32::from(b'%') {
                    sc.set_state(SCE_B_CONSTANT);
                } else if sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_B_CONSTANT);
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_B_KEYWORD);
                } else if sc.ch == i32::from(b'!') {
                    sc.set_state(SCE_B_ASM);
                } else if isoperator(sc.ch) || (sc.ch == i32::from(b'\\')) {
                    sc.set_state(SCE_B_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldPBDoc` — toggles SUBs and FUNCTIONs (and multiline MACROs) only.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // No folding enabled, no reason to continue...
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as isize);

        let mut f_new_line = true;
        let mut f_might_be_multi_line_macro = false;
        let mut f_begin_of_comment_found = false;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if f_new_line {
                // Begin of a new line (the keywords may occur at begin of
                // line only)
                f_new_line = false;
                f_begin_of_comment_found = false;
                match ch {
                    b' ' | b'\t' => {
                        let level_use = level_current;
                        let lev = level_use | level_next << 16;
                        styler.set_level(line_current, lev);
                    }
                    b'F' | b'f' => match ch_next {
                        b'U' | b'u' => {
                            if match_upper_case(&mut styler, i, "FUNCTION") {
                                styler.set_level(
                                    line_current,
                                    (SC_FOLDLEVELBASE << 16) | SC_FOLDLEVELHEADERFLAG,
                                );
                                level_next = SC_FOLDLEVELBASE + 1;
                            }
                        }
                        _ => {}
                    },
                    b'S' | b's' => match ch_next {
                        b'U' | b'u' => {
                            if match_upper_case(&mut styler, i, "SUB") {
                                styler.set_level(
                                    line_current,
                                    (SC_FOLDLEVELBASE << 16) | SC_FOLDLEVELHEADERFLAG,
                                );
                                level_next = SC_FOLDLEVELBASE + 1;
                            }
                        }
                        b'T' | b't' => {
                            if match_upper_case(&mut styler, i, "STATIC FUNCTION") {
                                styler.set_level(
                                    line_current,
                                    (SC_FOLDLEVELBASE << 16) | SC_FOLDLEVELHEADERFLAG,
                                );
                                level_next = SC_FOLDLEVELBASE + 1;
                            } else if match_upper_case(&mut styler, i, "STATIC SUB") {
                                styler.set_level(
                                    line_current,
                                    (SC_FOLDLEVELBASE << 16) | SC_FOLDLEVELHEADERFLAG,
                                );
                                level_next = SC_FOLDLEVELBASE + 1;
                            }
                        }
                        _ => {}
                    },
                    b'C' | b'c' => match ch_next {
                        b'A' | b'a' => {
                            if match_upper_case(&mut styler, i, "CALLBACK FUNCTION") {
                                styler.set_level(
                                    line_current,
                                    (SC_FOLDLEVELBASE << 16) | SC_FOLDLEVELHEADERFLAG,
                                );
                                level_next = SC_FOLDLEVELBASE + 1;
                            }
                        }
                        _ => {}
                    },
                    b'M' | b'm' => match ch_next {
                        b'A' | b'a' => {
                            if match_upper_case(&mut styler, i, "MACRO") {
                                // Set folder level at end of line; we have to
                                // check for single line macro
                                f_might_be_multi_line_macro = true;
                            }
                        }
                        _ => {}
                    },
                    _ => {
                        let level_use = level_current;
                        let lev = level_use | level_next << 16;
                        styler.set_level(line_current, lev);
                    }
                }
            }

            match ch {
                b'=' => {
                    // To test single line macros
                    if !f_begin_of_comment_found {
                        f_might_be_multi_line_macro = false;
                    }
                }
                b'\'' => {
                    // A comment starts
                    f_begin_of_comment_found = true;
                }
                b'\n' => {
                    if f_might_be_multi_line_macro {
                        // The current line is the begin of a multi line macro
                        f_might_be_multi_line_macro = false;
                        styler.set_level(
                            line_current,
                            (SC_FOLDLEVELBASE << 16) | SC_FOLDLEVELHEADERFLAG,
                        );
                        level_next = SC_FOLDLEVELBASE + 1;
                    }
                    line_current += 1;
                    level_current = level_next;
                    f_new_line = true;
                }
                b'\r' => {
                    if ch_next != b'\n' {
                        line_current += 1;
                        level_current = level_next;
                        f_new_line = true;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerPb {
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
        crate::option_set::join_word_list_descriptions(PB_WORD_LISTS)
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
        "powerbasic".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_POWERBASIC
    }
}

/// Module descriptor for the `powerbasic` lexer.
pub static LM_PB: LexerModule = LexerModule {
    language: SCLEX_POWERBASIC,
    language_name: "powerbasic",
    word_list_descriptions: Some(PB_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerPb::new()),
};
