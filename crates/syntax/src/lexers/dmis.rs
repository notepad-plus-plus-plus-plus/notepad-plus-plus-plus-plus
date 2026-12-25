//! Lexer for DMIS (Dimensional Measuring Interface Standard).
//!
//! Port of Lexilla's `lexers/LexDMIS.cxx`: `$$` comments, `'` strings,
//! numbers with signs and exponents, `(label)` forms suppressed after
//! `IF` major words through the per-line `isIFLine` flag, upper-cased
//! keyword classification against major/minor and unsupported word
//! lists, and folding from the start/end keyword lists with comment
//! and string positions excluded.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_ascii_char, make_upper_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const DMIS_WORD_LISTS: &[&str] = &[
    "DMIS Major Words",
    "DMIS Minor Words",
    "Unsupported DMIS Major Words",
    "Unsupported DMIS Minor Words",
    "Keywords for code folding start",
    "Corresponding keywords for code folding end",
];

const MAX_STR_LEN: usize = 100;

/// `setDMISNumber` = digits plus `.-+eE`.
fn is_dmis_number_char(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_a_digit(ch)
            || crate::AnyOf!(
                ch,
                i32::from(b'.'),
                i32::from(b'-'),
                i32::from(b'+'),
                i32::from(b'e'),
                i32::from(b'E')
            ))
}

/// `setDMISWordStart` = alpha plus `-234` and non-ASCII.
fn is_dmis_word_start(ch: i32) -> bool {
    (is_ascii_char(ch)
        && (crate::character_set::is_upper_or_lower_case(ch)
            || crate::AnyOf!(
                ch,
                i32::from(b'-'),
                i32::from(b'2'),
                i32::from(b'3'),
                i32::from(b'4')
            )))
        || !is_ascii_char(ch)
}

/// `setDMISWord` = alpha.
fn is_dmis_word_char(ch: i32) -> bool {
    is_ascii_char(ch) && crate::character_set::is_upper_or_lower_case(ch)
}

pub struct LexerDmis {
    major_words: WordList,
    minor_words: WordList,
    unsupported_major: WordList,
    unsupported_minor: WordList,
    code_folding_start: WordList,
    code_folding_end: WordList,
}

impl Default for LexerDmis {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerDmis {
    pub fn new() -> Self {
        Self {
            major_words: WordList::new(false),
            minor_words: WordList::new(false),
            unsupported_major: WordList::new(false),
            unsupported_minor: WordList::new(false),
            code_folding_start: WordList::new(false),
            code_folding_end: WordList::new(false),
        }
    }

    /// `LexerDMIS::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut is_if_line = false;

        while sc.more() {
            if sc.at_line_end {
                is_if_line = false;
            }

            match sc.state {
                SCE_DMIS_DEFAULT => {
                    if sc.matches2(b'$', b'$') {
                        sc.set_state(SCE_DMIS_COMMENT);
                        sc.forward();
                    }
                    if sc.matches_char(b'\'') {
                        sc.set_state(SCE_DMIS_STRING);
                    }
                    if is_a_digit(sc.ch)
                        || ((sc.matches_char(b'-') || sc.matches_char(b'+'))
                            && is_a_digit(sc.ch_next))
                    {
                        sc.set_state(SCE_DMIS_NUMBER);
                        sc.forward();
                        continue;
                    }
                    if is_dmis_word_start(sc.ch) {
                        sc.set_state(SCE_DMIS_KEYWORD);
                    }
                    if sc.matches_char(b'(') && (!is_if_line) {
                        sc.set_state(SCE_DMIS_LABEL);
                    }
                }
                SCE_DMIS_COMMENT => {
                    if sc.at_line_end {
                        sc.set_state(SCE_DMIS_DEFAULT);
                    }
                }
                SCE_DMIS_STRING => {
                    if sc.matches_char(b'\'') {
                        sc.set_state(SCE_DMIS_DEFAULT);
                    }
                }
                SCE_DMIS_NUMBER => {
                    if !is_dmis_number_char(sc.ch) {
                        sc.set_state(SCE_DMIS_DEFAULT);
                    }
                }
                SCE_DMIS_KEYWORD => {
                    if !is_dmis_word_char(sc.ch) {
                        let s = sc.get_current_string(crate::style_context::Transform::None);
                        let tmp_str: Vec<u8> = s
                            .iter()
                            .copied()
                            .take(MAX_STR_LEN - 1)
                            .map(|b| make_upper_case(i32::from(b)) as u8)
                            .collect();

                        if self.minor_words.in_list(&tmp_str) {
                            sc.change_state(SCE_DMIS_MINORWORD);
                        }
                        if self.major_words.in_list(&tmp_str) {
                            is_if_line = tmp_str == b"IF";
                            sc.change_state(SCE_DMIS_MAJORWORD);
                        }
                        if self.unsupported_major.in_list(&tmp_str) {
                            sc.change_state(SCE_DMIS_UNSUPPORTED_MAJOR);
                        }
                        if self.unsupported_minor.in_list(&tmp_str) {
                            sc.change_state(SCE_DMIS_UNSUPPORTED_MINOR);
                        }

                        if sc.matches_char(b'(') && (!is_if_line) {
                            sc.set_state(SCE_DMIS_LABEL);
                        } else {
                            sc.set_state(SCE_DMIS_DEFAULT);
                        }
                    }
                }
                SCE_DMIS_LABEL if sc.matches_char(b')') => {
                    sc.set_state(SCE_DMIS_DEFAULT);
                }
                _ => {}
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `LexerDMIS::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut str_pos = 0usize;
        let mut fold_word_possible = false;
        let mut tmp_str = [0u8; MAX_STR_LEN];

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if str_pos >= MAX_STR_LEN - 1 {
                str_pos = MAX_STR_LEN - 1;
            }

            let style = i32::from(styler.style_at(i));
            let no_fold_pos = style == SCE_DMIS_COMMENT || style == SCE_DMIS_STRING;

            if fold_word_possible {
                if is_dmis_word_char(i32::from(ch)) {
                    if str_pos < MAX_STR_LEN - 1 {
                        tmp_str[str_pos] = ch;
                        str_pos += 1;
                    }
                } else {
                    // Upper-case the collected word (no-op: we compare in the
                    // same form the fold lists are given).
                    let word: Vec<u8> = tmp_str[..str_pos]
                        .iter()
                        .copied()
                        .map(|b| make_upper_case(i32::from(b)) as u8)
                        .collect();
                    if self.code_folding_start.in_list(&word) && (!no_fold_pos) {
                        level_current += 1;
                    }
                    if self.code_folding_end.in_list(&word) && (!no_fold_pos) {
                        level_current -= 1;
                    }
                    tmp_str = [0u8; MAX_STR_LEN];
                    str_pos = 0;
                    fold_word_possible = false;
                }
            } else if is_dmis_word_char(i32::from(ch)) {
                if str_pos < MAX_STR_LEN - 1 {
                    tmp_str[str_pos] = ch;
                    str_pos += 1;
                }
                fold_word_possible = true;
            }

            if at_eol || (i == end_pos - 1) {
                let mut lev = level_prev;

                if level_current > level_prev {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerDmis {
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

    fn property_set(&mut self, _key: &str, _val: &[u8]) -> isize {
        -1
    }

    fn property_get(&mut self, _key: &str) -> Vec<u8> {
        Vec::new()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(DMIS_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let target: Option<&mut WordList> = match n {
            0 => Some(&mut self.major_words),
            1 => Some(&mut self.minor_words),
            2 => Some(&mut self.unsupported_major),
            3 => Some(&mut self.unsupported_minor),
            4 => Some(&mut self.code_folding_start),
            5 => Some(&mut self.code_folding_end),
            _ => None,
        };
        match target {
            Some(list) => {
                list.clear();
                list.set(wl, false);
                0
            }
            None => -1,
        }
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
        "DMIS".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_DMIS
    }
}

/// Module descriptor for the `DMIS` lexer.
pub static LM_DMIS: LexerModule = LexerModule {
    language: SCLEX_DMIS,
    language_name: "DMIS",
    word_list_descriptions: Some(DMIS_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerDmis::new()),
};
