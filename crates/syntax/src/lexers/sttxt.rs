//! Lexer for IEC 6-1-31-3 Structured Text (fcST).
//!
//! Port of Lexilla's `lexers/LexSTTXT.cxx`: six keyword lists, `(* *)`
//! and `//` comments, `{pragma}` blocks, both string kinds with `$`
//! before the closing quote suppressing termination, `#`-started
//! numbers that fall through to hex-number and date/time forms, and
//! keyword/`VAR`-section folding with comment-line runs, pragma runs
//! and stream-comment tracking.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space_or_tab, is_alpha_numeric, is_ascii_char, isspacechar, make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const STTXT_WORD_LISTS: &[&str] = &[
    "Keywords",
    "Types",
    "Functions",
    "FB",
    "Local_Var",
    "Local_Pragma",
];

/// `setWord` = alphaNum + `_` + non-ASCII.
fn is_sttxt_word(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))) || !is_ascii_char(ch)
}

/// `setWordStart` = alpha + `_` + non-ASCII.
fn is_sttxt_word_start(ch: i32) -> bool {
    (is_ascii_char(ch)
        && (crate::character_set::is_upper_or_lower_case(ch) || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

/// `setNumber` = digits + `_.eE`.
fn is_sttxt_number(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_a_digit(ch)
            || crate::AnyOf!(
                ch,
                i32::from(b'_'),
                i32::from(b'.'),
                i32::from(b'e'),
                i32::from(b'E')
            ))
}

/// `setHexNumber` = digits + `_abcdefABCDEF`.
fn is_sttxt_hex_number(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_a_digit(ch) || crate::character_set::is_a_hex_digit(ch) || ch == i32::from(b'_'))
}

/// `setOperator`.
fn is_sttxt_operator(ch: i32) -> bool {
    is_ascii_char(ch)
        && crate::AnyOf!(
            ch,
            i32::from(b','),
            i32::from(b'.'),
            i32::from(b'+'),
            i32::from(b'-'),
            i32::from(b'*'),
            i32::from(b'/'),
            i32::from(b':'),
            i32::from(b';'),
            i32::from(b'<'),
            i32::from(b'='),
            i32::from(b'>'),
            i32::from(b'['),
            i32::from(b']'),
            i32::from(b'('),
            i32::from(b')'),
            i32::from(b'%'),
            i32::from(b'&')
        )
}

/// `setDataTime` = digits + `_.-:dmshDMSH`.
fn is_sttxt_datatime(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_a_digit(ch)
            || crate::AnyOf!(
                ch,
                i32::from(b'_'),
                i32::from(b'.'),
                i32::from(b'-'),
                i32::from(b':'),
                i32::from(b'd'),
                i32::from(b'm'),
                i32::from(b's'),
                i32::from(b'h'),
                i32::from(b'D'),
                i32::from(b'M'),
                i32::from(b'S'),
                i32::from(b'H')
            ))
}

pub struct LexerSttxt {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerSttxt {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSttxt {
    pub fn new() -> Self {
        Self {
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ClassifySTTXTWord`.
    fn classify_word(&mut self, sc: &mut StyleContext<'_>) {
        let s = sc.get_current_string(crate::style_context::Transform::Lower);
        if self.keywords[0].in_list(&s) {
            sc.change_state(SCE_STTXT_KEYWORD);
        } else if self.keywords[1].in_list(&s) {
            sc.change_state(SCE_STTXT_TYPE);
        } else if self.keywords[2].in_list(&s) {
            sc.change_state(SCE_STTXT_FUNCTION);
        } else if self.keywords[3].in_list(&s) {
            sc.change_state(SCE_STTXT_FB);
        } else if self.keywords[4].in_list(&s) {
            sc.change_state(SCE_STTXT_VARS);
        } else if self.keywords[5].in_list(&s) {
            sc.change_state(SCE_STTXT_PRAGMAS);
        }
        sc.set_state(SCE_STTXT_DEFAULT);
    }

    /// `ColouriseSTTXTDoc`.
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
            if sc.at_line_start && sc.state != SCE_STTXT_COMMENT {
                sc.set_state(SCE_STTXT_DEFAULT);
            }

            match sc.state {
                SCE_STTXT_NUMBER => {
                    if !is_sttxt_number(sc.ch) {
                        sc.set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_HEXNUMBER => {
                    if is_sttxt_hex_number(sc.ch) {
                        sc.forward();
                        continue;
                    } else if is_sttxt_datatime(sc.ch) {
                        sc.change_state(SCE_STTXT_DATETIME);
                    } else if is_sttxt_word(sc.ch) {
                        sc.change_state(SCE_STTXT_DEFAULT);
                    } else {
                        sc.set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_DATETIME => {
                    if is_sttxt_datatime(sc.ch) {
                        sc.forward();
                        continue;
                    } else if is_sttxt_word(sc.ch) {
                        sc.change_state(SCE_STTXT_DEFAULT);
                    } else {
                        sc.set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_OPERATOR => {
                    sc.set_state(SCE_STTXT_DEFAULT);
                }
                SCE_STTXT_PRAGMA => {
                    if sc.ch == i32::from(b'}') {
                        sc.forward_set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_COMMENT => {
                    if sc.matches2(b'*', b')') {
                        sc.forward();
                        sc.forward_set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_STRING1 => {
                    if sc.at_line_end {
                        sc.set_state(SCE_STTXT_STRINGEOL);
                    } else if sc.ch == i32::from(b'\'') && sc.ch_prev != i32::from(b'$') {
                        sc.forward_set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_STRING2 => {
                    if sc.at_line_end {
                        sc.set_state(SCE_STTXT_STRINGEOL);
                    } else if sc.ch == i32::from(b'"') && sc.ch_prev != i32::from(b'$') {
                        sc.forward_set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_CHARACTER => {
                    if is_sttxt_hex_number(sc.ch) {
                        sc.set_state(SCE_STTXT_HEXNUMBER);
                    } else if is_sttxt_datatime(sc.ch) {
                        sc.set_state(SCE_STTXT_DATETIME);
                    } else {
                        sc.set_state(SCE_STTXT_DEFAULT);
                    }
                }
                SCE_STTXT_IDENTIFIER => {
                    if !is_sttxt_word(sc.ch) {
                        self.classify_word(&mut sc);
                    }
                }
                _ => {}
            }

            if sc.state == SCE_STTXT_DEFAULT {
                if is_a_digit(sc.ch) {
                    sc.set_state(SCE_STTXT_NUMBER);
                } else if is_sttxt_word_start(sc.ch) {
                    sc.set_state(SCE_STTXT_IDENTIFIER);
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_STTXT_COMMENTLINE);
                } else if sc.matches2(b'(', b'*') {
                    sc.set_state(SCE_STTXT_COMMENT);
                } else if sc.ch == i32::from(b'{') {
                    sc.set_state(SCE_STTXT_PRAGMA);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_STTXT_STRING1);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_STTXT_STRING2);
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_STTXT_CHARACTER);
                } else if is_sttxt_operator(sc.ch) {
                    sc.set_state(SCE_STTXT_OPERATOR);
                }
            }

            sc.forward();
        }

        if sc.state == SCE_STTXT_IDENTIFIER && is_sttxt_word(sc.ch_prev) {
            self.classify_word(&mut sc);
        }

        sc.complete();
    }

    /// `IsCommentLine`.
    fn is_comment_line(styler: &mut LexAccessor<'_>, line: isize, type_: bool) -> bool {
        let pos = styler.line_start(line);
        let eol_pos = styler.line_start(line + 1) - 1;

        let mut i = pos;
        while i < eol_pos {
            let ch = styler.char_at(i);
            let ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style = i32::from(styler.style_at(i));

            if type_ {
                if ch == b'/' && ch_next == b'/' && style == SCE_STTXT_COMMENTLINE {
                    return true;
                }
            } else if ch == b'(' && ch_next == b'*' && style == SCE_STTXT_COMMENT {
                break;
            }

            if !is_a_space_or_tab(i32::from(ch)) {
                return false;
            }
            i += 1;
        }

        let mut i = eol_pos - 2;
        while i > pos {
            let ch = styler.char_at(i);
            let ch_prev = styler.safe_get_char_at(i - 1, b'\0');
            let style = i32::from(styler.style_at(i));

            if ch == b')' && ch_prev == b'*' && style == SCE_STTXT_COMMENT {
                return true;
            }
            if !is_a_space_or_tab(i32::from(ch)) {
                return false;
            }
            i -= 1;
        }

        false
    }

    /// `IsPragmaLine`.
    fn is_pragma_line(styler: &mut LexAccessor<'_>, line: isize) -> bool {
        let pos = styler.line_start(line);
        let eol_pos = styler.line_start(line + 1) - 1;

        let mut i = pos;
        while i < eol_pos {
            let ch = styler.char_at(i);
            let style = i32::from(styler.style_at(i));

            if ch == b'{' && style == SCE_STTXT_PRAGMA {
                return true;
            } else if !is_a_space_or_tab(i32::from(ch)) {
                return false;
            }
            i += 1;
        }
        false
    }

    /// `GetRangeUpper`.
    fn get_range_upper(styler: &mut LexAccessor<'_>, start: isize, end: isize) -> String {
        let mut s = String::new();
        let mut i = 0isize;
        while i < end - start + 1 && i < 255 {
            s.push(make_upper_case(i32::from(styler.char_at(start + i))) as u8 as char);
            i += 1;
        }
        s
    }

    /// `ClassifySTTXTWordFoldPoint` — Table C.2 keywords.
    fn classify_word_fold_point(level_current: &mut i32, s: &str) {
        if matches!(
            s,
            "ACTION"
                | "CASE"
                | "CONFIGURATION"
                | "FOR"
                | "FUNCTION"
                | "FUNCTION_BLOCK"
                | "IF"
                | "INITIAL_STEP"
                | "REPEAT"
                | "RESOURCE"
                | "STEP"
                | "STRUCT"
                | "TRANSITION"
                | "TYPE"
                | "VAR"
                | "VAR_INPUT"
                | "VAR_OUTPUT"
                | "VAR_IN_OUT"
                | "VAR_TEMP"
                | "VAR_EXTERNAL"
                | "VAR_ACCESS"
                | "VAR_CONFIG"
                | "VAR_GLOBAL"
                | "WHILE"
        ) {
            *level_current += 1;
        } else if matches!(
            s,
            "END_ACTION"
                | "END_CASE"
                | "END_CONFIGURATION"
                | "END_FOR"
                | "END_FUNCTION"
                | "END_FUNCTION_BLOCK"
                | "END_IF"
                | "END_REPEAT"
                | "END_RESOURCE"
                | "END_STEP"
                | "END_STRUCT"
                | "END_TRANSITION"
                | "END_TYPE"
                | "END_VAR"
                | "END_WHILE"
        ) {
            *level_current -= 1;
            if *level_current < SC_FOLDLEVELBASE {
                *level_current = SC_FOLDLEVELBASE;
            }
        }
    }

    /// `FoldSTTXTDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        let mut styler = LexAccessor::new(doc);
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_preprocessor = self.props.get_int("fold.preprocessor", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;
        let mut last_start = 0isize;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if fold_comment && style == SCE_STTXT_COMMENT {
                if style_prev != SCE_STTXT_COMMENT {
                    level_current += 1;
                } else if style_next != SCE_STTXT_COMMENT && !at_eol {
                    level_current -= 1;
                }
            }
            if fold_comment
                && at_eol
                && (Self::is_comment_line(&mut styler, line_current, false)
                    || Self::is_comment_line(&mut styler, line_current, true))
            {
                if !Self::is_comment_line(&mut styler, line_current - 1, true)
                    && Self::is_comment_line(&mut styler, line_current + 1, true)
                {
                    level_current += 1;
                }
                if Self::is_comment_line(&mut styler, line_current - 1, true)
                    && !Self::is_comment_line(&mut styler, line_current + 1, true)
                {
                    level_current -= 1;
                }
                if !Self::is_comment_line(&mut styler, line_current - 1, false)
                    && Self::is_comment_line(&mut styler, line_current + 1, false)
                {
                    level_current += 1;
                }
                if Self::is_comment_line(&mut styler, line_current - 1, false)
                    && !Self::is_comment_line(&mut styler, line_current + 1, false)
                {
                    level_current -= 1;
                }
            }
            if fold_preprocessor && at_eol && Self::is_pragma_line(&mut styler, line_current) {
                if !Self::is_pragma_line(&mut styler, line_current - 1)
                    && Self::is_pragma_line(&mut styler, line_current + 1)
                {
                    level_current += 1;
                } else if Self::is_pragma_line(&mut styler, line_current - 1)
                    && !Self::is_pragma_line(&mut styler, line_current + 1)
                {
                    level_current -= 1;
                }
            }
            if style_prev != SCE_STTXT_KEYWORD && style == SCE_STTXT_KEYWORD {
                last_start = i;
            }
            if style_prev == SCE_STTXT_KEYWORD {
                if is_sttxt_word(i32::from(ch)) && !is_sttxt_word(i32::from(ch_next)) {
                    let s = Self::get_range_upper(&mut styler, last_start, i);
                    Self::classify_word_fold_point(&mut level_current, &s);
                }
            }
            if !crate::character_set::is_a_space(i32::from(ch)) {
                visible_chars += 1;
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

            // If we didn't reach the EOL in previous loop, store line level.
            let mut lev = level_prev;
            if visible_chars == 0 && fold_compact {
                lev |= SC_FOLDLEVELWHITEFLAG;
            }
            styler.set_level(line_current, lev);

            i += 1;
        }
    }
}

impl Lexer5 for LexerSttxt {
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
        crate::option_set::join_word_list_descriptions(STTXT_WORD_LISTS)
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
        "fcST".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_STTXT
    }
}

/// Module descriptor for the `fcST` lexer.
pub static LM_STTXT: LexerModule = LexerModule {
    language: SCLEX_STTXT,
    language_name: "fcST",
    word_list_descriptions: Some(STTXT_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerSttxt::new()),
};

// Keep helper referenced for parity with the reference include set.
const _: fn(i32) -> bool = isspacechar;
