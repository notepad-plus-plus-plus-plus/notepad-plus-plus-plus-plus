//! Lexer for KIX-Scripts (KiXtart).
//!
//! Port of Lexilla's `lexers/LexKix.cxx`: `;` line comments and `/* */`
//! block comments, both quote kinds, `@macro` classification against the
//! third keyword list, `$variables`, keywords/functions lists, numbers
//! (including `.`/`&` starts) and operators. The reference registers the
//! module without word-list descriptions, so like upstream every word
//! list slot stays accepted while only the first three are consulted.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_alpha_numeric};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots even when the
/// module declares no descriptions.
const NUM_KIX_WORD_LISTS: usize = 9;

/// `IsAWordChar` (extended to accept accented characters).
fn is_a_word_char_kix(ch: i32) -> bool {
    ch >= 0x80 || is_alpha_numeric(ch) || ch == i32::from(b'_')
}

/// `IsOperator`.
fn is_kix_operator(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'+'),
        i32::from(b'-'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'&'),
        i32::from(b'|'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'=')
    )
}

pub struct LexerKix {
    keywords: Vec<WordList>,
}

impl Default for LexerKix {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerKix {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_KIX_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
        }
    }

    /// `ColouriseKixDoc`.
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
            if sc.state == SCE_KIX_COMMENT {
                if sc.at_line_end {
                    sc.set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_COMMENTSTREAM {
                if sc.ch == i32::from(b'/') && sc.ch_prev == i32::from(b'*') {
                    sc.forward_set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_STRING1 {
                // This is a doubles quotes string
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_STRING2 {
                // This is a single quote string
                if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_NUMBER {
                if !is_a_digit(sc.ch) {
                    sc.set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_VAR {
                if !is_a_word_char_kix(sc.ch) {
                    sc.set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_MACRO {
                if !is_a_word_char_kix(sc.ch) && !is_a_digit(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    // `&s[1]`: the macro body after '@'
                    let body = if len > 1 { &s[1..len] } else { &[][..] };
                    if !self.keywords[2].in_list(body) {
                        sc.change_state(SCE_KIX_DEFAULT);
                    }
                    sc.set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_OPERATOR {
                if !is_kix_operator(sc.ch) {
                    sc.set_state(SCE_KIX_DEFAULT);
                }
            } else if sc.state == SCE_KIX_IDENTIFIER {
                if !is_a_word_char_kix(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());

                    if self.keywords[0].in_list(&s[..len]) {
                        sc.change_state(SCE_KIX_KEYWORD);
                    } else if self.keywords[1].in_list(&s[..len]) {
                        sc.change_state(SCE_KIX_FUNCTIONS);
                    }
                    sc.set_state(SCE_KIX_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_KIX_DEFAULT {
                if sc.ch == i32::from(b';') {
                    sc.set_state(SCE_KIX_COMMENT);
                } else if sc.ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                    sc.set_state(SCE_KIX_COMMENTSTREAM);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_KIX_STRING1);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_KIX_STRING2);
                } else if sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_KIX_VAR);
                } else if sc.ch == i32::from(b'@') {
                    sc.set_state(SCE_KIX_MACRO);
                } else if is_a_digit(sc.ch)
                    || ((sc.ch == i32::from(b'.') || sc.ch == i32::from(b'&'))
                        && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_KIX_NUMBER);
                } else if is_kix_operator(sc.ch) {
                    sc.set_state(SCE_KIX_OPERATOR);
                } else if is_a_word_char_kix(sc.ch) {
                    sc.set_state(SCE_KIX_IDENTIFIER);
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerKix {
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
        // The reference module declares no word list descriptions.
        String::new()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_KIX_WORD_LISTS {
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

    // Upstream registers no folder for the kix lexer.

    fn get_name(&mut self) -> String {
        "kix".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_KIX
    }
}

/// Module descriptor for the `kix` lexer.
pub static LM_KIX: LexerModule = LexerModule {
    language: SCLEX_KIX,
    language_name: "kix",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerKix::new()),
};
