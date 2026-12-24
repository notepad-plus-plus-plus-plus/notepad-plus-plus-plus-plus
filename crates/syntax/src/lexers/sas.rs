//! Lexer for SAS.
//!
//! Port of Lexilla's `lexers/LexSAS.cxx`: four keyword lists, `*` comments
//! (only before any non-comment character on the line) ended by `;`,
//! `/* */` and `//` comment forms, `%macro` classification, strings and
//! numbers. The reference's folder is ported faithfully, including its
//! upstream quirk of matching braces against `SCE_R_OPERATOR` (style 8),
//! a copy-paste from the R lexer: SAS never styles anything as style 8,
//! so its fold points never trigger and only level bookkeeping runs.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::character_set::{is_a_digit, is_alpha_numeric, isoperator, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// The reference declares only three word list descriptions while the
/// colouriser reads a fourth list (statements).
const SAS_WORD_LIST_DESC: &[&str] = &["Language Keywords", "Macro Keywords", "Types"];

const NUM_SAS_WORD_LISTS: usize = 4;

pub struct LexerSas {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerSas {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSas {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_SAS_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseSASDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        // setWordStart: alpha, '_' and >= 0x80 (case-insensitive membership).
        let is_word_start = |ch: i32| {
            (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
                || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
                || ch == i32::from(b'_')
                || ch >= 0x80
        };
        // setWord: alphanumeric, '.', '_' and >= 0x80.
        let is_word = |ch: i32| {
            is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_') || ch >= 0x80
        };

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut line_has_non_comment_char = false;
        while sc.more() {
            if sc.at_line_start {
                line_has_non_comment_char = false;
            }

            // Determine if the current state should terminate.
            match sc.state {
                SCE_SAS_OPERATOR => {
                    sc.set_state(SCE_SAS_DEFAULT);
                }
                SCE_SAS_NUMBER => {
                    // We accept almost anything because of hex. and number suffixes
                    if !is_word(sc.ch) {
                        sc.set_state(SCE_SAS_DEFAULT);
                    }
                }
                SCE_SAS_MACRO => {
                    if !is_word(sc.ch) || sc.ch == i32::from(b'.') {
                        let mut s = [0u8; 1000];
                        sc.get_current_lowered(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        let word = String::from_utf8_lossy(&s[..len]).into_owned();
                        if self.keywords[0].in_list_str(&word) {
                            sc.change_state(SCE_SAS_MACRO_KEYWORD);
                        } else if self.keywords[1].in_list_str(&word) {
                            sc.change_state(SCE_SAS_BLOCK_KEYWORD);
                        } else if self.keywords[2].in_list_str(&word) {
                            sc.change_state(SCE_SAS_MACRO_FUNCTION);
                        }
                        sc.set_state(SCE_SAS_DEFAULT);
                    }
                }
                SCE_SAS_IDENTIFIER => {
                    if !is_word(sc.ch) || sc.ch == i32::from(b'.') {
                        let mut s = [0u8; 1000];
                        sc.get_current_lowered(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        if self.keywords[3].in_list(&s[..len]) {
                            sc.change_state(SCE_SAS_STATEMENT);
                        } else if self.keywords[1].in_list(&s[..len]) {
                            sc.change_state(SCE_SAS_BLOCK_KEYWORD);
                        }
                        sc.set_state(SCE_SAS_DEFAULT);
                    }
                }
                SCE_SAS_COMMENTBLOCK => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_SAS_DEFAULT);
                    }
                }
                SCE_SAS_COMMENT | SCE_SAS_COMMENTLINE => {
                    if sc.matches_char(b';') {
                        sc.forward();
                        sc.set_state(SCE_SAS_DEFAULT);
                    }
                }
                SCE_SAS_STRING => {
                    if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_SAS_DEFAULT);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_SAS_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_SAS_NUMBER);
                } else if is_word_start(sc.ch) {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_SAS_IDENTIFIER);
                } else if sc.matches_char(b'*') && !line_has_non_comment_char {
                    sc.set_state(SCE_SAS_COMMENT);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_SAS_COMMENTBLOCK);
                    // Eat the * so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_SAS_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_SAS_STRING);
                } else if sc.ch == i32::from(b'%') {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_SAS_MACRO);
                } else if isoperator(sc.ch) {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_SAS_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldSASDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 0) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        for i in start_pos as isize..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            // The reference matches braces against SCE_R_OPERATOR (style 8),
            // which SAS never styles; kept for behavioural parity.
            if style == SCE_R_OPERATOR {
                if ch == b'{' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }
            if at_eol {
                let level_use = if fold_at_else {
                    level_min_current
                } else {
                    level_current
                };
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_current = level_next;
                level_min_current = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerSas {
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
        crate::option_set::join_word_list_descriptions(SAS_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < NUM_SAS_WORD_LISTS {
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        "sas".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SAS
    }
}

/// Module descriptor for the `sas` lexer.
pub static LM_SAS: LexerModule = LexerModule {
    language: SCLEX_SAS,
    language_name: "sas",
    word_list_descriptions: Some(SAS_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerSas::new()),
};
