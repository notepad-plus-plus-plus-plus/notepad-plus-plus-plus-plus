//! Lexer for Specman E.
//!
//! Port of Lexilla's `lexers/LexSpecman.cxx`: four keyword lists,
//! `//` and `--` comments with the `//!`/`--!` bang variant,
//! `'<`/`'>` HDL path delimiters, `'` signals, `"` strings with
//! EOL takeover, `$n` regular-expression tags, `#`-only preprocessor
//! lines with whitespace skipping, and brace folding with
//! `//{`/`--{` comment fold markers and `fold.at.else`.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_ascii_char, isoperator, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const SPECMAN_WORD_LISTS: &[&str] = &[
    "Primary keywords and identifiers",
    "Secondary keywords and identifiers",
    "Sequence keywords and identifiers",
    "User defined keywords and identifiers",
    "Unused",
];

/// `IsAWordChar`.
fn is_a_word_char_sn(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'_')
            || ch == i32::from(b'\''))
}

/// `IsANumberChar`.
fn is_a_number_char_sn(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'\''))
}

/// `IsAWordStart`.
fn is_a_word_start_sn(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'`'))
}

pub struct LexerSpecman {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerSpecman {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSpecman {
    pub fn new() -> Self {
        Self {
            keywords: (0..4).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseSpecmanDoc` (case-sensitive variant is registered).
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        // Do not leak onto next line
        let mut init_style = init_style_in;
        if init_style == SCE_SN_STRINGEOL {
            init_style = SCE_SN_CODE;
        }

        let mut visible_chars = 0;

        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_start && sc.state == SCE_SN_STRING {
                // Prevent SCE_SN_STRINGEOL from leaking back to previous line
                sc.set_state(SCE_SN_STRING);
            }

            // Handle line continuation generically.
            if sc.ch == i32::from(b'\\') {
                if sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r') {
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        sc.forward();
                    }
                    sc.forward();
                    continue;
                }
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_SN_OPERATOR {
                sc.set_state(SCE_SN_CODE);
            } else if sc.state == SCE_SN_NUMBER {
                if !is_a_number_char_sn(sc.ch) {
                    sc.set_state(SCE_SN_CODE);
                }
            } else if sc.state == SCE_SN_IDENTIFIER {
                if !is_a_word_char_sn(sc.ch) || (sc.ch == i32::from(b'.')) {
                    let s = sc.get_current_string(crate::style_context::Transform::None);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_SN_WORD);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_SN_WORD2);
                    } else if self.keywords[2].in_list(&s) {
                        sc.change_state(SCE_SN_WORD3);
                    } else if self.keywords[3].in_list(&s) {
                        sc.change_state(SCE_SN_USER);
                    }
                    sc.set_state(SCE_SN_CODE);
                }
            } else if sc.state == SCE_SN_PREPROCESSOR {
                if is_a_space(sc.ch) {
                    sc.set_state(SCE_SN_CODE);
                }
            } else if sc.state == SCE_SN_DEFAULT {
                if sc.matches2(b'<', b'\'') {
                    sc.forward();
                    sc.forward_set_state(SCE_SN_CODE);
                }
            } else if sc.state == SCE_SN_COMMENTLINE || sc.state == SCE_SN_COMMENTLINEBANG {
                if sc.at_line_end {
                    sc.set_state(SCE_SN_CODE);
                    visible_chars = 0;
                }
            } else if sc.state == SCE_SN_STRING {
                if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"')
                        || sc.ch_next == i32::from(b'\'')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_SN_CODE);
                } else if sc.at_line_end {
                    sc.change_state(SCE_SN_STRINGEOL);
                    sc.forward_set_state(SCE_SN_CODE);
                    visible_chars = 0;
                }
            } else if sc.state == SCE_SN_SIGNAL {
                if sc.at_line_end {
                    sc.change_state(SCE_SN_STRINGEOL);
                    sc.forward_set_state(SCE_SN_CODE);
                    visible_chars = 0;
                } else if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"')
                        || sc.ch_next == i32::from(b'\'')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_SN_CODE);
                }
            } else if sc.state == SCE_SN_REGEXTAG {
                if !is_a_digit(sc.ch) {
                    sc.set_state(SCE_SN_CODE);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_SN_CODE {
                if sc.ch == i32::from(b'$') && is_a_digit(sc.ch_next) {
                    sc.set_state(SCE_SN_REGEXTAG);
                    sc.forward();
                } else if is_a_digit(sc.ch) {
                    sc.set_state(SCE_SN_NUMBER);
                } else if is_a_word_start_sn(sc.ch) {
                    sc.set_state(SCE_SN_IDENTIFIER);
                } else if sc.matches2(b'\'', b'>') {
                    sc.set_state(SCE_SN_DEFAULT);
                    sc.forward(); // Eat the > so it isn't used for the end of the comment
                } else if sc.matches2(b'/', b'/') {
                    if sc.matches(b"//!") {
                        // Nice to have a different comment style
                        sc.set_state(SCE_SN_COMMENTLINEBANG);
                    } else {
                        sc.set_state(SCE_SN_COMMENTLINE);
                    }
                } else if sc.matches2(b'-', b'-') {
                    if sc.matches(b"--!") {
                        // Nice to have a different comment style
                        sc.set_state(SCE_SN_COMMENTLINEBANG);
                    } else {
                        sc.set_state(SCE_SN_COMMENTLINE);
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_SN_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_SN_SIGNAL);
                } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                    // Preprocessor commands are alone on their line
                    sc.set_state(SCE_SN_PREPROCESSOR);
                    // Skip whitespace between # and preprocessor word
                    loop {
                        sc.forward();
                        if !((sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_SN_CODE);
                    }
                } else if isoperator(sc.ch) || sc.ch == i32::from(b'@') {
                    sc.set_state(SCE_SN_OPERATOR);
                }
            }

            if sc.at_line_end {
                // Reset states to beginning of colourise so no surprises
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

    /// `FoldNoBoxSpecmanDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 0) != 0;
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
        let mut style;
        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if fold_comment && (style == SCE_SN_COMMENTLINE) {
                if (ch == b'/' && ch_next == b'/') || (ch == b'-' && ch_next == b'-') {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b'\0');
                    if ch_next2 == b'{' {
                        level_next += 1;
                    } else if ch_next2 == b'}' {
                        level_next -= 1;
                    }
                }
            }
            if style == SCE_SN_OPERATOR {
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
                let mut lev = level_use | level_next << 16;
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
            i += 1;
        }
    }
}

impl Lexer5 for LexerSpecman {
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
        crate::option_set::join_word_list_descriptions(SPECMAN_WORD_LISTS)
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
        "specman".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SPECMAN
    }
}

/// Module descriptor for the `specman` lexer.
pub static LM_SPECMAN: LexerModule = LexerModule {
    language: SCLEX_SPECMAN,
    language_name: "specman",
    word_list_descriptions: Some(SPECMAN_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerSpecman::new()),
};
