//! Lexer for the Lout document formatting language.
//!
//! Port of Lexilla's `lexers/LexLout.cxx`: `#` comments, strings with
//! escapes, numbers, identifiers classified by the `@`-leading rule
//! (predefined identifiers vs word4) and first-word-in-line keywords,
//! operators classified against the delimiter list, and `@Begin`/`@End`
//! plus brace folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::manual_range_contains
)]

use crate::character_set::{
    is_a_digit, is_a_space, is_ascii_char, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const LOUT_WORD_LIST_DESC: &[&str] = &[
    "Predefined identifiers",
    "Predefined delimiters",
    "Predefined keywords",
];

/// `IsAWordChar`.
fn is_a_word_char_lout(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_upper_or_lower_case(ch) || ch == i32::from(b'@') || ch == i32::from(b'_'))
}

/// `IsAnOther`.
fn is_an_other(ch: i32) -> bool {
    is_ascii_char(ch)
        && crate::AnyOf!(
            ch,
            i32::from(b'{'),
            i32::from(b'}'),
            i32::from(b'!'),
            i32::from(b'$'),
            i32::from(b'%'),
            i32::from(b'&'),
            i32::from(b'\''),
            i32::from(b'('),
            i32::from(b')'),
            i32::from(b'*'),
            i32::from(b'+'),
            i32::from(b','),
            i32::from(b'-'),
            i32::from(b'.'),
            i32::from(b'/'),
            i32::from(b':'),
            i32::from(b';'),
            i32::from(b'<'),
            i32::from(b'='),
            i32::from(b'>'),
            i32::from(b'?'),
            i32::from(b'['),
            i32::from(b']'),
            i32::from(b'^'),
            i32::from(b'`'),
            i32::from(b'|'),
            i32::from(b'~')
        )
}

pub struct LexerLout {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerLout {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerLout {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseLoutDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let mut visible_chars = 0;
        let mut first_word_in_line = 0;
        let mut leading_at_sign = 0;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_start && sc.state == SCE_LOUT_STRING {
                // Prevent SCE_LOUT_STRINGEOL from leaking back to previous line
                sc.set_state(SCE_LOUT_STRING);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_LOUT_COMMENT {
                if sc.at_line_end {
                    sc.set_state(SCE_LOUT_DEFAULT);
                    visible_chars = 0;
                }
            } else if sc.state == SCE_LOUT_NUMBER {
                if !is_a_digit(sc.ch) && sc.ch != i32::from(b'.') {
                    sc.set_state(SCE_LOUT_DEFAULT);
                }
            } else if sc.state == SCE_LOUT_STRING {
                if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\\') {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_LOUT_DEFAULT);
                } else if sc.at_line_end {
                    sc.change_state(SCE_LOUT_STRINGEOL);
                    sc.forward_set_state(SCE_LOUT_DEFAULT);
                    visible_chars = 0;
                }
            } else if sc.state == SCE_LOUT_IDENTIFIER {
                if !is_a_word_char_lout(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    let word = String::from_utf8_lossy(&s[..len]).into_owned();

                    if leading_at_sign != 0 {
                        if self.keywords[0].in_list_str(&word) {
                            sc.change_state(SCE_LOUT_WORD);
                        } else {
                            sc.change_state(SCE_LOUT_WORD4);
                        }
                    } else if first_word_in_line != 0 && self.keywords[2].in_list_str(&word) {
                        sc.change_state(SCE_LOUT_WORD3);
                    }
                    sc.set_state(SCE_LOUT_DEFAULT);
                }
            } else if sc.state == SCE_LOUT_OPERATOR {
                if !is_an_other(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());

                    if self.keywords[1].in_list(&s[..len]) {
                        sc.change_state(SCE_LOUT_WORD2);
                    }
                    sc.set_state(SCE_LOUT_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_LOUT_DEFAULT {
                if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_LOUT_COMMENT);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_LOUT_STRING);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_LOUT_NUMBER);
                } else if is_a_word_char_lout(sc.ch) {
                    first_word_in_line = i32::from(visible_chars == 0);
                    leading_at_sign = i32::from(sc.ch == i32::from(b'@'));
                    sc.set_state(SCE_LOUT_IDENTIFIER);
                } else if is_an_other(sc.ch) {
                    sc.set_state(SCE_LOUT_OPERATOR);
                }
            }

            if sc.at_line_end {
                // Reset states to begining of colourise so no surprises
                // if different sets of lines lexed.
                visible_chars = 0;
            }
            if !is_a_space(sc.ch) {
                visible_chars += 1;
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldLoutDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut s = [0u8; 10];

        for i in start_pos as isize..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if style == SCE_LOUT_WORD {
                if ch == b'@' {
                    for j in 0..8usize {
                        if !is_a_word_char_lout(i32::from(styler.char_at(i + j as isize))) {
                            break;
                        }
                        s[j] = styler.char_at(i + j as isize);
                        s[j + 1] = 0;
                    }
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    if &s[..len] == b"@Begin" {
                        level_current += 1;
                    } else if &s[..len] == b"@End" {
                        level_current -= 1;
                    }
                }
            } else if style == SCE_LOUT_OPERATOR {
                if ch == b'{' {
                    level_current += 1;
                } else if ch == b'}' {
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
        }
        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerLout {
    fn property_names(&mut self) -> String {
        // The reference lexer reads raw properties without an OptionSet.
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
        crate::option_set::join_word_list_descriptions(LOUT_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < self.keywords.len() && self.keywords[n as usize].set(wl, false) {
            first_modification = 0;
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold(start_pos, length_doc, doc);
    }

    fn get_name(&mut self) -> String {
        "lout".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_LOUT
    }
}

/// Module descriptor for the `lout` lexer.
pub static LM_LOUT: LexerModule = LexerModule {
    language: SCLEX_LOUT,
    language_name: "lout",
    word_list_descriptions: Some(LOUT_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerLout::new()),
};
