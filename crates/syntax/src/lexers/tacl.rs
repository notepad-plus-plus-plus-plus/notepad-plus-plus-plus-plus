//! Lexer for TACL (Tandem Advanced Command Language).
//!
//! Port of Lexilla's `lexers/LexTACL.cxx`: raw-Access colouriser using
//! the C-family styles, `{` and `{*` comments, `==` line comments,
//! `?`-preprocessor lines with backslash continuation, `#`/`|`/`^`/`_`
//! identifier decorations, the `comment` keyword takeover, `asm`
//! blocks styled as regex, and `[`/`]` bracket folding with the
//! `?section` restart rule.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, isoperator, isspacechar, iswordchar, iswordstart, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const TACL_WORD_LISTS: &[&str] = &["Builtins", "Labels", "Commands"];

/// `isTACLoperator`.
fn is_tacl_operator(ch: u8) -> bool {
    ch == b'\'' || isoperator(i32::from(ch))
}

/// `isTACLwordchar`.
fn is_tacl_word_char(ch: u8) -> bool {
    ch == b'#' || ch == b'^' || ch == b'|' || ch == b'_' || iswordchar(i32::from(ch))
}

/// `isTACLwordstart`.
fn is_tacl_word_start(ch: u8) -> bool {
    ch == b'#' || ch == b'|' || ch == b'_' || iswordstart(i32::from(ch))
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_C_COMMENT
        || style == SCE_C_COMMENTDOC
        || style == SCE_C_COMMENTDOCKEYWORD
        || style == SCE_C_COMMENTDOCKEYWORDERROR
}

/// `ColourTo` with the asm override.
fn colour_to_tacl(styler: &mut LexAccessor<'_>, end: isize, attr: i32, b_in_asm: bool) {
    if b_in_asm
        && (attr == SCE_C_OPERATOR
            || attr == SCE_C_NUMBER
            || attr == SCE_C_DEFAULT
            || attr == SCE_C_WORD
            || attr == SCE_C_IDENTIFIER)
    {
        styler.colour_to(end as usize, SCE_C_REGEX);
    } else {
        styler.colour_to(end as usize, attr);
    }
}

/// `getRange` (lower-cased).
fn get_range_tacl(styler: &mut LexAccessor<'_>, start: isize, end: isize) -> String {
    let mut s = String::new();
    let mut i = 0isize;
    while i < end - start + 1 && i < 99 {
        s.push(make_lower_case_byte(styler.char_at(start + i)) as char);
        i += 1;
    }
    s
}

/// `classifyFoldPointTAL`.
fn classify_fold_point_tacl(s: &str) -> i32 {
    let first = s.as_bytes().first().copied().unwrap_or(0);
    if !(is_a_digit(i32::from(first)) || first == b'.') {
        if s == "begin" || s == "block" {
            return 1;
        } else if s == "end" {
            return -1;
        }
    }
    0
}

pub struct LexerTacl {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerTacl {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTacl {
    pub fn new() -> Self {
        Self {
            // The reference colouriser reads keyword list 2 (nonreserved
            // keywords) even though the descriptor only lists two sets.
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `classifyWordTACL`.
    fn classify_word_tacl(
        &mut self,
        styler: &mut LexAccessor<'_>,
        start: isize,
        end: isize,
        b_in_asm: bool,
    ) -> i32 {
        let mut ret = 0;

        let s = get_range_tacl(styler, start, end);
        let first = s.as_bytes().first().copied().unwrap_or(0);

        let mut ch_attr = SCE_C_IDENTIFIER;
        if is_a_digit(i32::from(first)) || (first == b'.') {
            ch_attr = SCE_C_NUMBER;
        } else {
            if first == b'#' || self.keywords[0].in_list_str(&s) {
                ch_attr = SCE_C_WORD;

                if s == "asm" {
                    ret = 2;
                } else if s == "end" {
                    ret = -1;
                }
            } else if first == b'|' || self.keywords[1].in_list_str(&s) {
                ch_attr = SCE_C_WORD2;
            } else if self.keywords[2].in_list_str(&s) {
                ch_attr = SCE_C_UUID;
            } else if s == "comment" {
                ch_attr = SCE_C_COMMENTLINE;
                ret = 3;
            }
        }
        colour_to_tacl(styler, end, ch_attr, b_in_asm && ret != -1);
        ret
    }

    /// `ColouriseTACLDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let mut state = init_style;
        if state == SCE_C_CHARACTER {
            // Does not leak onto next line
            state = SCE_C_DEFAULT;
        }
        let mut ch_prev = b' ';
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;

        let mut b_in_class_definition;

        let mut current_line = styler.get_line(start_pos as isize);
        if current_line > 0 {
            styler.set_line_state(current_line, styler.get_line_state(current_line - 1));
            b_in_class_definition = styler.get_line_state(current_line) == 1;
        } else {
            styler.set_line_state(current_line, 0);
            b_in_class_definition = false;
        }

        let mut b_in_asm = state == SCE_C_REGEX;
        if b_in_asm {
            state = SCE_C_DEFAULT;
        }

        styler.start_segment(start_pos);
        let mut visible_chars = 0;
        let mut i = start_pos as isize;
        while i < length_doc {
            let ch = ch_next;

            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if (ch == b'\r' && ch_next != b'\n') || (ch == b'\n') {
                // End of line
                if state == SCE_C_CHARACTER {
                    colour_to_tacl(&mut styler, i, state, b_in_asm);
                    state = SCE_C_DEFAULT;
                }
                visible_chars = 0;
                current_line += 1;
                styler.set_line_state(current_line, i32::from(b_in_class_definition));
            }

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b'\0');
                ch_prev = b' ';
                i += 2;
                continue;
            }

            if state == SCE_C_DEFAULT {
                if is_tacl_word_start(ch) {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_IDENTIFIER;
                } else if ch == b'{' {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_COMMENT;
                } else if ch == b'{' && ch_next == b'*' {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_COMMENTDOC;
                } else if ch == b'=' && ch_next == b'=' {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_COMMENTLINE;
                } else if ch == b'"' {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_STRING;
                } else if ch == b'?' && visible_chars == 0 {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_PREPROCESSOR;
                } else if is_tacl_operator(ch) {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    colour_to_tacl(&mut styler, i, SCE_C_OPERATOR, b_in_asm);
                }
            } else if state == SCE_C_IDENTIFIER {
                if !is_tacl_word_char(ch) {
                    let seg_start = styler.get_start_segment() as isize;
                    let l_state_change =
                        self.classify_word_tacl(&mut styler, seg_start, i - 1, b_in_asm);

                    if l_state_change == 1 {
                        styler.set_line_state(current_line, 1);
                        b_in_class_definition = true;
                    } else if l_state_change == 2 {
                        b_in_asm = true;
                    } else if l_state_change == -1 {
                        styler.set_line_state(current_line, 0);
                        b_in_class_definition = false;
                        b_in_asm = false;
                    }

                    if l_state_change == 3 {
                        state = SCE_C_COMMENTLINE;
                    } else {
                        state = SCE_C_DEFAULT;
                        ch_next = styler.safe_get_char_at(i + 1, b'\0');
                        if ch == b'{' {
                            state = SCE_C_COMMENT;
                        } else if ch == b'{' && ch_next == b'*' {
                            colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                            state = SCE_C_COMMENTDOC;
                        } else if ch == b'=' && ch_next == b'=' {
                            state = SCE_C_COMMENTLINE;
                        } else if ch == b'"' {
                            state = SCE_C_STRING;
                        } else if is_tacl_operator(ch) {
                            colour_to_tacl(&mut styler, i, SCE_C_OPERATOR, b_in_asm);
                        }
                    }
                }
            } else if state == SCE_C_PREPROCESSOR {
                if (ch == b'\r' || ch == b'\n') && !(ch_prev == b'\\' || ch_prev == b'\r') {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_DEFAULT;
                }
            } else if state == SCE_C_COMMENT {
                if ch == b'}' || (ch == b'\r' || ch == b'\n') {
                    colour_to_tacl(&mut styler, i, state, b_in_asm);
                    state = SCE_C_DEFAULT;
                }
            } else if state == SCE_C_COMMENTDOC {
                if ch == b'}' || (ch == b'\r' || ch == b'\n') {
                    if (i > styler.get_start_segment() as isize + 2)
                        || ((init_style == SCE_C_COMMENTDOC)
                            && (styler.get_start_segment() as isize) == (start_pos as isize))
                    {
                        colour_to_tacl(&mut styler, i, state, b_in_asm);
                        state = SCE_C_DEFAULT;
                    }
                }
            } else if state == SCE_C_COMMENTLINE {
                if ch == b'\r' || ch == b'\n' {
                    colour_to_tacl(&mut styler, i - 1, state, b_in_asm);
                    state = SCE_C_DEFAULT;
                }
            } else if state == SCE_C_STRING {
                if ch == b'"' || ch == b'\r' || ch == b'\n' {
                    colour_to_tacl(&mut styler, i, state, b_in_asm);
                    state = SCE_C_DEFAULT;
                }
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            ch_prev = ch;
            i += 1;
        }
        // Process to end of document
        if state == SCE_C_IDENTIFIER {
            let seg_start = styler.get_start_segment() as isize;
            self.classify_word_tacl(&mut styler, seg_start, length_doc - 1, b_in_asm);
        } else {
            colour_to_tacl(&mut styler, length_doc - 1, state, b_in_asm);
        }
        styler.flush();
    }

    /// `FoldTALDoc`.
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
        let mut section = false;

        let mut last_start = 0isize;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if style_prev == SCE_C_DEFAULT && (style == SCE_C_WORD || style == SCE_C_PREPROCESSOR) {
                // Store last word start point.
                last_start = i;
            }

            if style_prev == SCE_C_WORD || style_prev == SCE_C_PREPROCESSOR {
                if is_tacl_word_char(ch) && !is_tacl_word_char(ch_next) {
                    let s = get_range_tacl(&mut styler, last_start, i);
                    if style_prev == SCE_C_PREPROCESSOR && s == "?section" {
                        section = true;
                        level_current = 1;
                        level_prev = 0;
                    } else if style_prev == SCE_C_WORD {
                        level_current += classify_fold_point_tacl(&s);
                    }
                }
            }

            if style == SCE_C_OPERATOR {
                if ch == b'[' {
                    level_current += 1;
                } else if ch == b']' {
                    level_current -= 1;
                }
            }

            if fold_comment && (style == SCE_C_COMMENTLINE) {
                if (ch == b'/') && (ch_next == b'/') {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b'\0');
                    if ch_next2 == b'{' {
                        level_current += 1;
                    } else if ch_next2 == b'}' {
                        level_current -= 1;
                    }
                }
            }

            if fold_preprocessor && (style == SCE_C_PREPROCESSOR) {
                if ch == b'{' && ch_next == b'$' {
                    let mut j = i + 2; // skip {$
                    while j < end_pos
                        && crate::character_set::is_a_space_or_tab(i32::from(
                            styler.safe_get_char_at(j, b'\0'),
                        ))
                    {
                        j += 1;
                    }
                    if styler.matches(j, b"region") || styler.matches(j, b"if") {
                        level_current += 1;
                    } else if styler.matches(j, b"end") {
                        level_current -= 1;
                    }
                }
            }

            if fold_comment && is_stream_comment_style(style) {
                if !is_stream_comment_style(style_prev) {
                    level_current += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next
                    // character may be unstyled.
                    level_current -= 1;
                }
            }

            if at_eol {
                let mut lev = level_prev | SC_FOLDLEVELBASE;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev || section) && (visible_chars > 0) {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
                section = false;
            }

            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        // Fill in the real level of the next line
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerTacl {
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
        crate::option_set::join_word_list_descriptions(TACL_WORD_LISTS)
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
        "TACL".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TACL
    }
}

/// Module descriptor for the `TACL` lexer.
pub static LM_TACL: LexerModule = LexerModule {
    language: SCLEX_TACL,
    language_name: "TACL",
    word_list_descriptions: Some(TACL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerTacl::new()),
};
