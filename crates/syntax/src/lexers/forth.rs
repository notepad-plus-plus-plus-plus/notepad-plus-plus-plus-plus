//! Lexer for FORTH.
//!
//! Port of Lexilla's `lexers/LexForth.cxx`: six keyword slots (control,
//! keywords, definition words, prewords, string words), `\` line and
//! `( ... )` multiline comments, hex/binary/decimal numbers (`$1F`, `%1010`),
//! `: definition` highlighting with trailing `;`, `{locale}` blocks, and
//! number-to-keyword reclassification (e.g. `2DUP`).

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{is_a_hex_digit, is_a_space, is_alpha_numeric, is_ascii_char};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::join_word_list_descriptions;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const FORTH_WORD_LISTS: &[&str] = &[
    "control keywords",
    "keywords",
    "definition words",
    "prewords with one argument",
    "prewords with two arguments",
    "string definition keywords",
];

// Upstream lmForth registers no lexical class table.
const LEXICAL_CLASSES: &[LexicalClass] = &[];

fn is_a_word_start(ch: i32) -> bool {
    (ch < 0x80)
        && (is_alpha_numeric(ch)
            // symbolic standard words and word prefixes (https://forth-standard.org/standard/core)
            || crate::AnyOf!(
                ch,
                i32::from(b'!'),
                i32::from(b'#'),
                i32::from(b'\''),
                i32::from(b'('),
                i32::from(b'*'),
                i32::from(b'+'),
                i32::from(b','),
                i32::from(b'-'),
                i32::from(b'.'),
                i32::from(b'/'),
                i32::from(b'<'),
                i32::from(b'='),
                i32::from(b'>'),
                i32::from(b'?'),
                i32::from(b'@'),
                i32::from(b'['),
                i32::from(b'\\'),
                i32::from(b']'),
                i32::from(b'_')
            ))
}

fn is_a_num_char(ch: i32) -> bool {
    (ch < 0x80)
        && (is_a_hex_digit(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'e')
            || ch == i32::from(b'E'))
}

fn is_a_space_char(ch: i32) -> bool {
    (ch < 0x80) && is_a_space(ch)
}

pub struct LexerForth {
    keywordlists: Vec<WordList>,
}

impl Default for LexerForth {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerForth {
    pub fn new() -> Self {
        Self {
            keywordlists: (0..6).map(|_| WordList::new(false)).collect(),
        }
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if (n as usize) < self.keywordlists.len() && self.keywordlists[n as usize].set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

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
            // Determine if the current state should terminate.
            if sc.state == SCE_FORTH_COMMENT {
                if sc.match_line_end() {
                    sc.set_state(SCE_FORTH_DEFAULT);
                }
            } else if sc.state == SCE_FORTH_COMMENT_ML {
                if sc.ch == i32::from(b')') {
                    sc.forward_set_state(SCE_FORTH_DEFAULT);
                }
            } else if sc.state == SCE_FORTH_IDENTIFIER || sc.state == SCE_FORTH_NUMBER {
                // handle numbers here too, because what we thought was a number might
                // turn out to be a keyword e.g. 2DUP
                if is_a_space_char(sc.ch) {
                    let mut buf = [0u8; 100];
                    sc.get_current_lowered(&mut buf);
                    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    let mut new_state = if sc.state == SCE_FORTH_NUMBER {
                        SCE_FORTH_NUMBER
                    } else {
                        SCE_FORTH_DEFAULT
                    };
                    if self.keywordlists[0].in_list(&buf[..len]) {
                        sc.change_state(SCE_FORTH_CONTROL);
                    } else if self.keywordlists[1].in_list(&buf[..len]) {
                        sc.change_state(SCE_FORTH_KEYWORD);
                    } else if self.keywordlists[2].in_list(&buf[..len]) {
                        sc.change_state(SCE_FORTH_DEFWORD);
                    } else if self.keywordlists[3].in_list(&buf[..len]) {
                        sc.change_state(SCE_FORTH_PREWORD1);
                    } else if self.keywordlists[4].in_list(&buf[..len]) {
                        sc.change_state(SCE_FORTH_PREWORD2);
                    } else if self.keywordlists[5].in_list(&buf[..len]) {
                        sc.change_state(SCE_FORTH_STRING);
                        new_state = SCE_FORTH_STRING;
                    }
                    sc.set_state(new_state);
                }
                if sc.state == SCE_FORTH_NUMBER {
                    if is_a_space_char(sc.ch) {
                        sc.set_state(SCE_FORTH_DEFAULT);
                    } else if !is_a_num_char(sc.ch) {
                        sc.change_state(SCE_FORTH_IDENTIFIER);
                    }
                }
            } else if sc.state == SCE_FORTH_STRING {
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_FORTH_DEFAULT);
                }
            } else if sc.state == SCE_FORTH_LOCALE {
                if sc.ch == i32::from(b'}') {
                    sc.forward_set_state(SCE_FORTH_DEFAULT);
                }
            } else if sc.state == SCE_FORTH_DEFWORD {
                if is_a_space_char(sc.ch) {
                    sc.set_state(SCE_FORTH_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_FORTH_DEFAULT {
                if sc.ch == i32::from(b'\\')
                    && (sc.at_line_start || is_a_space_char(sc.ch_prev))
                    && is_a_space_char(sc.ch_next)
                {
                    sc.set_state(SCE_FORTH_COMMENT);
                } else if sc.ch == i32::from(b'(')
                    && (sc.at_line_start || is_a_space_char(sc.ch_prev))
                    && (sc.match_line_end() || is_a_space_char(sc.ch_next))
                {
                    sc.set_state(SCE_FORTH_COMMENT_ML);
                } else if sc.ch == i32::from(b'$')
                    && is_ascii_char(sc.ch_next)
                    && is_a_hex_digit(sc.ch_next)
                {
                    // number starting with $ is a hex number
                    sc.set_state(SCE_FORTH_NUMBER);
                    while sc.more() && is_ascii_char(sc.ch_next) && is_a_hex_digit(sc.ch_next) {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'%')
                    && is_ascii_char(sc.ch_next)
                    && (sc.ch_next == i32::from(b'0') || sc.ch_next == i32::from(b'1'))
                {
                    // number starting with % is binary
                    sc.set_state(SCE_FORTH_NUMBER);
                    while sc.more()
                        && is_ascii_char(sc.ch_next)
                        && (sc.ch_next == i32::from(b'0') || sc.ch_next == i32::from(b'1'))
                    {
                        sc.forward();
                    }
                } else if is_ascii_char(sc.ch)
                    && (is_a_hex_digit(sc.ch)
                        || ((sc.ch == i32::from(b'.') || sc.ch == i32::from(b'-'))
                            && is_ascii_char(sc.ch_next)
                            && is_a_hex_digit(sc.ch_next)))
                {
                    sc.set_state(SCE_FORTH_NUMBER);
                } else if is_a_word_start(sc.ch) {
                    sc.set_state(SCE_FORTH_IDENTIFIER);
                } else if sc.ch == i32::from(b'{') {
                    sc.set_state(SCE_FORTH_LOCALE);
                } else if sc.ch == i32::from(b':')
                    && is_ascii_char(sc.ch_next)
                    && is_a_space(sc.ch_next)
                {
                    // highlight word definitions e.g.  : GCD ( n n -- n ) ..... ;
                    //                                  ^ ^^^
                    sc.set_state(SCE_FORTH_DEFWORD);
                    while sc.more() && is_ascii_char(sc.ch_next) && is_a_space(sc.ch_next) {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b';')
                    && (sc.at_line_start || is_a_space_char(sc.ch_prev))
                    && (sc.match_line_end() || is_a_space_char(sc.ch_next))
                {
                    // mark the ';' that ends a word
                    sc.set_state(SCE_FORTH_DEFWORD);
                    sc.forward_set_state(SCE_FORTH_DEFAULT);
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerForth {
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
        join_word_list_descriptions(FORTH_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        self.word_list_set(n, wl)
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.colourise(start_pos, length_doc, init_style, doc)
    }

    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream lmForth registers a no-op folder.
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "forth".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_FORTH
    }
}

/// Module descriptor for the `forth` lexer.
pub static LM_FORTH: LexerModule = LexerModule {
    language: SCLEX_FORTH,
    language_name: "forth",
    word_list_descriptions: Some(FORTH_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerForth::new()),
};
