//! Lexer for the MMIX Assembler Language.
//!
//! Port of Lexilla's `lexers/LexMMIXAL.cxx`: leading-whitespace analysis
//! (`@i` includes, labels, comment fallback for non-word first
//! characters), opcode pre/valid/unknown classification, references with
//! the `:` base-prefix skip, registers, `$` register and `#` hex operand
//! forms, strings and char literals with line-end fallbacks.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_a_space, is_alpha_numeric, is_ascii_char,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const MMIXAL_WORD_LIST_DESC: &[&str] =
    &["Operation Codes", "Special Register", "Predefined Symbols"];

/// `IsAWordChar`.
fn is_a_word_char_mmixal(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b':') || ch == i32::from(b'_'))
}

/// `isMMIXALOperator`.
fn is_mmixal_operator(ch: i32) -> bool {
    if is_ascii_char(ch) && is_alpha_numeric(ch) {
        return false;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'+'),
        i32::from(b'-'),
        i32::from(b'|'),
        i32::from(b'^'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'%'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'&'),
        i32::from(b'~'),
        i32::from(b'$'),
        i32::from(b','),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'['),
        i32::from(b']')
    )
}

pub struct LexerMmixal {
    keywords: Vec<WordList>,
}

impl Default for LexerMmixal {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMmixal {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseMMIXALDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // No EOL continuation
            if sc.at_line_start {
                if sc.ch == i32::from(b'@') && sc.ch_next == i32::from(b'i') {
                    sc.set_state(SCE_MMIXAL_INCLUDE);
                } else {
                    sc.set_state(SCE_MMIXAL_LEADWS);
                }
            }

            // Check if first non whitespace character in line is alphanumeric
            if sc.state == SCE_MMIXAL_LEADWS && !is_a_space(sc.ch) {
                // LEADWS
                if !is_a_word_char_mmixal(sc.ch) {
                    sc.set_state(SCE_MMIXAL_COMMENT);
                } else if sc.at_line_start {
                    sc.set_state(SCE_MMIXAL_LABEL);
                } else {
                    sc.set_state(SCE_MMIXAL_OPCODE_PRE);
                }
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_MMIXAL_OPERATOR {
                // OPERATOR
                sc.set_state(SCE_MMIXAL_OPERANDS);
            } else if sc.state == SCE_MMIXAL_NUMBER {
                // NUMBER
                if !is_a_digit(sc.ch) {
                    if is_a_word_char_mmixal(sc.ch) {
                        sc.change_state(SCE_MMIXAL_REF);
                        sc.set_state(SCE_MMIXAL_REF);
                    } else {
                        sc.set_state(SCE_MMIXAL_OPERANDS);
                    }
                }
            } else if sc.state == SCE_MMIXAL_LABEL {
                // LABEL
                if !is_a_word_char_mmixal(sc.ch) {
                    sc.set_state(SCE_MMIXAL_OPCODE_PRE);
                }
            } else if sc.state == SCE_MMIXAL_REF {
                // REF
                if !is_a_word_char_mmixal(sc.ch) {
                    let mut s0 = [0u8; 100];
                    sc.get_current(&mut s0);
                    let len = s0.iter().position(|&b| b == 0).unwrap_or(s0.len());
                    // ignore base prefix for match
                    let word: &[u8] = if len > 0 && s0[0] == b':' {
                        &s0[1..len]
                    } else {
                        &s0[..len]
                    };
                    if self.keywords[1].in_list(word) {
                        sc.change_state(SCE_MMIXAL_REGISTER);
                    } else if self.keywords[2].in_list(word) {
                        sc.change_state(SCE_MMIXAL_SYMBOL);
                    }
                    sc.set_state(SCE_MMIXAL_OPERANDS);
                }
            } else if sc.state == SCE_MMIXAL_OPCODE_PRE {
                // OPCODE_PRE
                if !is_a_space(sc.ch) {
                    sc.set_state(SCE_MMIXAL_OPCODE);
                }
            } else if sc.state == SCE_MMIXAL_OPCODE {
                // OPCODE
                if !is_a_word_char_mmixal(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    if self.keywords[0].in_list(&s[..len]) {
                        sc.change_state(SCE_MMIXAL_OPCODE_VALID);
                    } else {
                        sc.change_state(SCE_MMIXAL_OPCODE_UNKNOWN);
                    }
                    sc.set_state(SCE_MMIXAL_OPCODE_POST);
                }
            } else if sc.state == SCE_MMIXAL_STRING {
                // STRING
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_MMIXAL_OPERANDS);
                } else if sc.at_line_end {
                    sc.forward_set_state(SCE_MMIXAL_OPERANDS);
                }
            } else if sc.state == SCE_MMIXAL_CHAR {
                // CHAR
                if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_MMIXAL_OPERANDS);
                } else if sc.at_line_end {
                    sc.forward_set_state(SCE_MMIXAL_OPERANDS);
                }
            } else if sc.state == SCE_MMIXAL_REGISTER {
                // REGISTER
                if !is_a_digit(sc.ch) {
                    sc.set_state(SCE_MMIXAL_OPERANDS);
                }
            } else if sc.state == SCE_MMIXAL_HEX {
                // HEX
                if !is_a_hex_digit(sc.ch) {
                    sc.set_state(SCE_MMIXAL_OPERANDS);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_MMIXAL_OPCODE_POST || sc.state == SCE_MMIXAL_OPERANDS {
                // OPCODE_POST / OPERANDS
                if sc.state == SCE_MMIXAL_OPERANDS && is_a_space(sc.ch) {
                    sc.set_state(SCE_MMIXAL_COMMENT);
                } else if is_a_digit(sc.ch) {
                    sc.set_state(SCE_MMIXAL_NUMBER);
                } else if is_a_word_char_mmixal(sc.ch) || sc.matches_char(b'@') {
                    sc.set_state(SCE_MMIXAL_REF);
                } else if sc.matches_char(b'"') {
                    sc.set_state(SCE_MMIXAL_STRING);
                } else if sc.matches_char(b'\'') {
                    sc.set_state(SCE_MMIXAL_CHAR);
                } else if sc.matches_char(b'$') {
                    sc.set_state(SCE_MMIXAL_REGISTER);
                } else if sc.matches_char(b'#') {
                    sc.set_state(SCE_MMIXAL_HEX);
                } else if is_mmixal_operator(sc.ch) {
                    sc.set_state(SCE_MMIXAL_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerMmixal {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for this lexer.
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

    fn property_set(&mut self, _key: &str, _val: &[u8]) -> isize {
        -1
    }

    fn property_get(&mut self, _key: &str) -> Vec<u8> {
        Vec::new()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(MMIXAL_WORD_LIST_DESC)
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

    // Upstream registers no folder for the mmixal lexer.

    fn get_name(&mut self) -> String {
        "mmixal".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MMIXAL
    }
}

/// Module descriptor for the `mmixal` lexer.
pub static LM_MMIXAL: LexerModule = LexerModule {
    language: SCLEX_MMIXAL,
    language_name: "mmixal",
    word_list_descriptions: Some(MMIXAL_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerMmixal::new()),
};
