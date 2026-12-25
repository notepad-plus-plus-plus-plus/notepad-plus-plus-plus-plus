//! Lexer for the Avenue scripting language (ArcView).
//!
//! Port of Lexilla's `lexers/LexAVE.cxx`: six keyword lists classified
//! from lower-cased identifiers, `'` line comments, `#` enumeration
//! tokens, strings that do not leak onto the next line, and
//! keyword/brace/paren folding driven by `then`/`for`/`while` vs
//! `end`/`elseif` and `{`/`(`/`}`/`)` operators.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, isspacechar, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const AVE_WORD_LIST_DESC: &[&str] = &[
    "Keywords and identifiers",
    "Keywords2",
    "Keywords3",
    "Keywords4",
    "Keywords5",
    "Keywords6",
];

/// `IsAWordChar`.
fn is_a_word_char_ave(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_'))
}

/// `IsEnumChar`.
fn is_enum_char(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsANumberChar`.
fn is_a_number_char_ave(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'.'))
}

/// `IsAWordStart`.
fn is_a_word_start_ave(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `isAveOperator`.
fn is_ave_operator(ch: i32) -> bool {
    if is_ascii_char(ch) && is_alpha_numeric(ch) {
        return false;
    }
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
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b';'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'.')
    )
}

pub struct LexerAve {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAve {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAve {
    pub fn new() -> Self {
        Self {
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseAveDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let mut init_style = init_style_in;
        let styler = LexAccessor::new(doc);

        // Do not leak onto next line
        if init_style == SCE_AVE_STRINGEOL {
            init_style = SCE_AVE_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                let current_line = sc.styler.get_line(sc.current_pos as isize);
                sc.styler.set_line_state(current_line, 0);
            }
            if sc.at_line_start && (sc.state == SCE_AVE_STRING) {
                // Prevent SCE_AVE_STRINGEOL from leaking back to previous line
                sc.set_state(SCE_AVE_STRING);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_AVE_OPERATOR {
                sc.set_state(SCE_AVE_DEFAULT);
            } else if sc.state == SCE_AVE_NUMBER {
                if !is_a_number_char_ave(sc.ch) {
                    sc.set_state(SCE_AVE_DEFAULT);
                }
            } else if sc.state == SCE_AVE_ENUM {
                if !is_enum_char(sc.ch) {
                    sc.set_state(SCE_AVE_DEFAULT);
                }
            } else if sc.state == SCE_AVE_IDENTIFIER {
                if !is_a_word_char_ave(sc.ch) || (sc.ch == i32::from(b'.')) {
                    let s = sc.get_current_string(crate::style_context::Transform::Lower);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_AVE_WORD);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_AVE_WORD2);
                    } else if self.keywords[2].in_list(&s) {
                        sc.change_state(SCE_AVE_WORD3);
                    } else if self.keywords[3].in_list(&s) {
                        sc.change_state(SCE_AVE_WORD4);
                    } else if self.keywords[4].in_list(&s) {
                        sc.change_state(SCE_AVE_WORD5);
                    } else if self.keywords[5].in_list(&s) {
                        sc.change_state(SCE_AVE_WORD6);
                    }
                    sc.set_state(SCE_AVE_DEFAULT);
                }
            } else if sc.state == SCE_AVE_COMMENT {
                if sc.at_line_end {
                    sc.set_state(SCE_AVE_DEFAULT);
                }
            } else if sc.state == SCE_AVE_STRING {
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_AVE_DEFAULT);
                } else if sc.at_line_end {
                    sc.change_state(SCE_AVE_STRINGEOL);
                    sc.forward_set_state(SCE_AVE_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_AVE_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_AVE_NUMBER);
                } else if is_a_word_start_ave(sc.ch) {
                    sc.set_state(SCE_AVE_IDENTIFIER);
                } else if sc.matches_char(b'"') {
                    sc.set_state(SCE_AVE_STRING);
                } else if sc.matches_char(b'\'') {
                    sc.set_state(SCE_AVE_COMMENT);
                    sc.forward();
                } else if is_ave_operator(sc.ch) {
                    sc.set_state(SCE_AVE_OPERATOR);
                } else if sc.matches_char(b'#') {
                    sc.set_state(SCE_AVE_ENUM);
                    sc.forward();
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldAveDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = make_lower_case_byte(styler.char_at(start_pos as isize));
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut s = [0u8; 10];

        let mut i = start_pos as isize;
        while i < length_doc {
            let ch = make_lower_case_byte(ch_next);
            ch_next = make_lower_case_byte(styler.safe_get_char_at(i + 1, b'\0'));
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if style == SCE_AVE_WORD {
                if ch == b't' || ch == b'f' || ch == b'w' || ch == b'e' {
                    for j in 0..6usize {
                        if !crate::character_set::iswordchar(i32::from(
                            styler.safe_get_char_at(i + j as isize, b'\0'),
                        )) {
                            break;
                        }
                        s[j] = make_lower_case_byte(styler.safe_get_char_at(i + j as isize, b'\0'));
                        s[j + 1] = 0;
                    }

                    let word: Vec<u8> = s.iter().copied().take_while(|&c| c != 0).collect();
                    if word == b"then" || word == b"for" || word == b"while" {
                        level_current += 1;
                    }
                    if word == b"end" || word == b"elseif" {
                        // Normally "elseif" and "then" will be on the same line
                        // and will cancel each other out.
                        level_current -= 1;
                    }
                }
            } else if style == SCE_AVE_OPERATOR {
                if ch == b'{' || ch == b'(' {
                    level_current += 1;
                } else if ch == b'}' || ch == b')' {
                    level_current -= 1;
                }
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later.
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerAve {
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
        // The reference module declares no word list descriptions.
        String::new()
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
        "ave".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_AVE
    }
}

/// Module descriptor for the `ave` lexer.
pub static LM_AVE: LexerModule = LexerModule {
    language: SCLEX_AVE,
    language_name: "ave",
    word_list_descriptions: Some(AVE_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerAve::new()),
};
