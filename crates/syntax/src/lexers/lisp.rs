//! Lexer for Lisp.
//!
//! Port of Lexilla's `lexers/LexLisp.cxx`: two keyword slots, `;` line
//! comments, `#| ... |#` multi-line comments, `#` macro dispatch (radix
//! macros `#o/#x/#b` with digit validation, `#\character`, `#'quote`,
//! symbols `#:name`), quoted `'symbols`, strings with `\"` escapes,
//! `*special*`/`+special+` variables, numbers, and operator-based folding
//! over `()`/`[]`/`{}`.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_a_digit_in_base, is_alpha_numeric, is_ascii_char, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPositionU;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::join_word_list_descriptions;
use crate::prop_set::PropSet;
use crate::word_list::WordList;

// The reference defines these three styles locally in LexLisp.cxx.
const SCE_LISP_CHARACTER: i32 = 29;
const SCE_LISP_MACRO: i32 = 30;
const SCE_LISP_MACRO_DISPATCH: i32 = 31;

const LISP_WORD_LIST_DESC: &[&str] = &["Functions and special operators", "Keywords"];

const LEXICAL_CLASSES: &[LexicalClass] = &[];

fn is_lispoperator(ch: i32) -> bool {
    if is_ascii_char(ch) && is_alpha_numeric(ch) {
        return false;
    }
    if ch == i32::from(b'\'')
        || ch == i32::from(b'`')
        || ch == i32::from(b'(')
        || ch == i32::from(b')')
        || ch == i32::from(b'[')
        || ch == i32::from(b']')
        || ch == i32::from(b'{')
        || ch == i32::from(b'}')
    {
        return true;
    }
    false
}

fn is_lispwordstart(ch: i32) -> bool {
    is_ascii_char(ch)
        && ch != i32::from(b';')
        && !isspacechar(ch)
        && !is_lispoperator(ch)
        && ch != i32::from(b'\n')
        && ch != i32::from(b'\r')
        && ch != i32::from(b'"')
}

fn classify_word_lisp(
    start: SciPositionU,
    end: SciPositionU,
    keywords: &WordList,
    keywords_kw: &WordList,
    styler: &mut LexAccessor<'_>,
) {
    let mut s = Vec::new();
    let mut digit_flag = true;
    let mut i: usize = 0;
    while (i < end - start + 1) && (i < 99) {
        let b = styler.char_at((start + i as SciPositionU) as isize);
        s.push(b);
        if !is_a_digit(i32::from(b)) && b != b'.' {
            digit_flag = false;
        }
        i += 1;
    }
    let mut ch_attr = SCE_LISP_IDENTIFIER;

    if digit_flag {
        ch_attr = SCE_LISP_NUMBER;
    } else if keywords.in_list(&s) {
        ch_attr = SCE_LISP_KEYWORD;
    } else if keywords_kw.in_list(&s) {
        ch_attr = SCE_LISP_KEYWORD_KW;
    } else if !s.is_empty()
        && ((s[0] == b'*' && s[s.len() - 1] == b'*') || (s[0] == b'+' && s[s.len() - 1] == b'+'))
    {
        ch_attr = SCE_LISP_SPECIAL;
    }
    styler.colour_to(end, ch_attr);
}

pub struct LexerLisp {
    keywordlists: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerLisp {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerLisp {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            keywordlists: (0..2).map(|_| WordList::new(false)).collect(),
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
        let mut styler = LexAccessor::new(doc);
        let keywords = &self.keywordlists[0];
        let keywords_kw = &self.keywordlists[1];

        styler.start_at(start_pos);

        let mut state = init_style;
        let mut radix: i32 = -1;
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;
        styler.start_segment(start_pos);
        let mut i = start_pos as isize;
        while i < length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);

            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, 0);
                i += 2;
                continue;
            }

            if state == SCE_LISP_DEFAULT {
                if ch == b'#' {
                    styler.colour_to((i - 1) as usize, state);
                    radix = -1;
                    state = SCE_LISP_MACRO_DISPATCH;
                } else if ch == b':' && is_lispwordstart(i32::from(ch_next)) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_LISP_SYMBOL;
                } else if is_lispwordstart(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_LISP_IDENTIFIER;
                } else if ch == b';' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_LISP_COMMENT;
                } else if is_lispoperator(i32::from(ch)) || ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_LISP_OPERATOR);
                    if ch == b'\'' && is_lispwordstart(i32::from(ch_next)) {
                        state = SCE_LISP_SYMBOL;
                    }
                } else if ch == b'"' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_LISP_STRING;
                }
            } else if state == SCE_LISP_IDENTIFIER || state == SCE_LISP_SYMBOL {
                if !is_lispwordstart(i32::from(ch)) {
                    if state == SCE_LISP_IDENTIFIER {
                        classify_word_lisp(
                            styler.get_start_segment() as SciPositionU,
                            (i - 1) as SciPositionU,
                            keywords,
                            keywords_kw,
                            &mut styler,
                        );
                    } else {
                        styler.colour_to((i - 1) as usize, state);
                    }
                    state = SCE_LISP_DEFAULT;
                }
                if is_lispoperator(i32::from(ch)) || ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_LISP_OPERATOR);
                    if ch == b'\'' && is_lispwordstart(i32::from(ch_next)) {
                        state = SCE_LISP_SYMBOL;
                    }
                }
            } else if state == SCE_LISP_MACRO_DISPATCH {
                if !(is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch))) {
                    if ch != b'r' && ch != b'R' && (i - styler.get_start_segment() as isize) > 1 {
                        state = SCE_LISP_DEFAULT;
                    } else {
                        match ch {
                            b'|' => state = SCE_LISP_MULTI_COMMENT,
                            b'o' | b'O' => {
                                radix = 8;
                                state = SCE_LISP_MACRO;
                            }
                            b'x' | b'X' => {
                                radix = 16;
                                state = SCE_LISP_MACRO;
                            }
                            b'b' | b'B' => {
                                radix = 2;
                                state = SCE_LISP_MACRO;
                            }
                            b'\\' => state = SCE_LISP_CHARACTER,
                            b':' | b'-' | b'+' => state = SCE_LISP_MACRO,
                            b'\'' => {
                                if is_lispwordstart(i32::from(ch_next)) {
                                    state = SCE_LISP_SPECIAL;
                                } else {
                                    styler.colour_to((i - 1) as usize, SCE_LISP_DEFAULT);
                                    styler.colour_to(i as usize, SCE_LISP_OPERATOR);
                                    state = SCE_LISP_DEFAULT;
                                }
                            }
                            _ => {
                                if is_lispoperator(i32::from(ch)) {
                                    styler.colour_to((i - 1) as usize, SCE_LISP_DEFAULT);
                                    styler.colour_to(i as usize, SCE_LISP_OPERATOR);
                                }
                                state = SCE_LISP_DEFAULT;
                            }
                        }
                    }
                }
            } else if state == SCE_LISP_MACRO {
                if is_lispwordstart(i32::from(ch))
                    && (radix == -1 || is_a_digit_in_base(i32::from(ch), radix))
                {
                    state = SCE_LISP_SPECIAL;
                } else {
                    state = SCE_LISP_DEFAULT;
                }
            } else if state == SCE_LISP_CHARACTER {
                if is_lispoperator(i32::from(ch)) {
                    styler.colour_to(i as usize, SCE_LISP_SPECIAL);
                    state = SCE_LISP_DEFAULT;
                } else if is_lispwordstart(i32::from(ch)) {
                    styler.colour_to(i as usize, SCE_LISP_SPECIAL);
                    state = SCE_LISP_SPECIAL;
                } else {
                    state = SCE_LISP_DEFAULT;
                }
            } else if state == SCE_LISP_SPECIAL {
                if !is_lispwordstart(i32::from(ch))
                    || (radix != -1 && !is_a_digit_in_base(i32::from(ch), radix))
                {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_LISP_DEFAULT;
                }
                if is_lispoperator(i32::from(ch)) || ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_LISP_OPERATOR);
                    if ch == b'\'' && is_lispwordstart(i32::from(ch_next)) {
                        state = SCE_LISP_SYMBOL;
                    }
                }
            } else {
                if state == SCE_LISP_COMMENT {
                    if at_eol {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_LISP_DEFAULT;
                    }
                } else if state == SCE_LISP_MULTI_COMMENT {
                    if ch == b'|' && ch_next == b'#' {
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                        styler.colour_to(i as usize, state);
                        state = SCE_LISP_DEFAULT;
                    }
                } else if state == SCE_LISP_STRING {
                    if ch == b'\\' {
                        if ch_next == b'"' || ch_next == b'\'' || ch_next == b'\\' {
                            i += 1;
                            ch_next = styler.safe_get_char_at(i + 1, 0);
                        }
                    } else if ch == b'"' {
                        styler.colour_to(i as usize, state);
                        state = SCE_LISP_DEFAULT;
                    }
                }
            }

            i += 1;
        }
        styler.colour_to((length_doc - 1) as usize, state);
        styler.flush();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let length_doc: SciPositionU = start_pos as SciPositionU + length as SciPositionU;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = styler.style_at(start_pos as isize);
        let mut i = start_pos as isize;
        while i < length_doc as isize {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            let style = style_next;
            style_next = styler.style_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if style == SCE_LISP_OPERATOR as u8 {
                if ch == b'(' || ch == b'[' || ch == b'{' {
                    level_current += 1;
                } else if ch == b')' || ch == b']' || ch == b'}' {
                    level_current -= 1;
                }
            }
            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 {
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
        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerLisp {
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
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        join_word_list_descriptions(LISP_WORD_LIST_DESC)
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
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc)
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn get_name(&mut self) -> String {
        "lisp".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_LISP
    }
}

/// Module descriptor for the `lisp` lexer.
pub static LM_LISP: LexerModule = LexerModule {
    language: SCLEX_LISP,
    language_name: "lisp",
    word_list_descriptions: Some(LISP_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerLisp::new()),
};
