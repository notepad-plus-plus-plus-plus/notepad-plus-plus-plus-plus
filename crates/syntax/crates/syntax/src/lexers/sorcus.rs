//! Lexer for SORCUS installation files.
//!
//! Port of Lexilla's `lexers/LexSorcus.cxx`: three keyword lists,
//! `;`/`'` comments, numbers that exclude digits preceded by `M`
//! (macro-parameters), identifiers that include such `M<n>` digits,
//! `"` strings with EOL error, `=` as the only operator.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_upper_or_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const SORCUS_WORD_LISTS: &[&str] = &["Command", "Parameter", "Constant"];

/// `IsSWordStart`.
fn is_s_word_start(ch: i32, prev_ch: i32) -> bool {
    is_upper_or_lower_case(ch)
        || (ch == i32::from(b'_'))
        || (is_a_digit(ch) && prev_ch == i32::from(b'M'))
}

/// `IsSorcusNumber`.
fn is_sorcus_number(ch: i32, prev_ch: i32) -> bool {
    is_a_digit(ch) && prev_ch != i32::from(b'M')
}

/// `IsSorcusOperator`.
fn is_sorcus_operator(ch: i32) -> bool {
    ch == i32::from(b'=')
}

pub struct LexerSorcus {
    keywords: Vec<WordList>,
}

impl Default for LexerSorcus {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSorcus {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseSorcusDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        // Do not leak onto next line
        let mut init_style = init_style_in;
        if init_style == SCE_SORCUS_STRINGEOL {
            init_style = SCE_SORCUS_DEFAULT;
        }

        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // Prevent SCE_SORCUS_STRINGEOL from leaking back to previous line
            if sc.at_line_start && (sc.state == SCE_SORCUS_STRING) {
                sc.set_state(SCE_SORCUS_STRING);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_SORCUS_OPERATOR {
                if !is_sorcus_operator(sc.ch) {
                    sc.set_state(SCE_SORCUS_DEFAULT);
                }
            } else if sc.state == SCE_SORCUS_NUMBER {
                if !is_sorcus_number(sc.ch, sc.ch_prev) {
                    sc.set_state(SCE_SORCUS_DEFAULT);
                }
            } else if sc.state == SCE_SORCUS_IDENTIFIER {
                if !is_s_word_start(sc.ch, sc.ch_prev) {
                    let s = sc.get_current_string(crate::style_context::Transform::None);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_SORCUS_COMMAND);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_SORCUS_PARAMETER);
                    } else if self.keywords[2].in_list(&s) {
                        sc.change_state(SCE_SORCUS_CONSTANT);
                    }
                    sc.set_state(SCE_SORCUS_DEFAULT);
                }
            } else if sc.state == SCE_SORCUS_COMMENTLINE {
                if sc.at_line_end {
                    sc.set_state(SCE_SORCUS_DEFAULT);
                }
            } else if sc.state == SCE_SORCUS_STRING {
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_SORCUS_DEFAULT);
                } else if sc.at_line_end {
                    sc.change_state(SCE_SORCUS_STRINGEOL);
                    sc.forward_set_state(SCE_SORCUS_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_SORCUS_DEFAULT {
                if (sc.ch == i32::from(b';')) || (sc.ch == i32::from(b'\'')) {
                    sc.set_state(SCE_SORCUS_COMMENTLINE);
                } else if is_s_word_start(sc.ch, sc.ch_prev) {
                    sc.set_state(SCE_SORCUS_IDENTIFIER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_SORCUS_STRING);
                } else if is_sorcus_operator(sc.ch) {
                    sc.set_state(SCE_SORCUS_OPERATOR);
                } else if is_sorcus_number(sc.ch, sc.ch_prev) {
                    sc.set_state(SCE_SORCUS_NUMBER);
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerSorcus {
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
        crate::option_set::join_word_list_descriptions(SORCUS_WORD_LISTS)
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
        "sorcins".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SORCUS
    }
}

/// Module descriptor for the `sorcins` lexer.
pub static LM_SORC: LexerModule = LexerModule {
    language: SCLEX_SORCUS,
    language_name: "sorcins",
    word_list_descriptions: Some(SORCUS_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerSorcus::new()),
};
