//! Lexer for ESCRIPT.
//!
//! Port of Lexilla's `lexers/LexEScript.cxx`: three keyword lists
//! (optionally case-sensitive via `escript.case.sensitive`), generic
//! backslash line continuation, `/* */` and `//` comments, strings with
//! `"`/`\` escapes, brace vs operator characters, and word3-driven
//! folding plus `//{` / `//}` explicit fold markers in line comments.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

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

const ESCRIPT_WORD_LIST_DESC: &[&str] = &[
    "Primary keywords and identifiers",
    "Intrinsic functions",
    "Extended and user defined functions",
];

/// `IsAWordChar`.
fn is_a_word_char_ascript(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_'))
}

/// `IsAWordStart`.
fn is_a_word_start_ascript(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `classifyFoldPointESCRIPT`.
fn classify_fold_point_ascript(s: &str, prev_word: &str) -> i32 {
    if prev_word == "end" {
        return 0;
    }
    if (prev_word == "else" && s == "if") || s == "elseif" {
        return -1;
    }

    if s == "for"
        || s == "foreach"
        || s == "program"
        || s == "function"
        || s == "while"
        || s == "case"
        || s == "if"
    {
        1
    } else if s == "endfor"
        || s == "endforeach"
        || s == "endprogram"
        || s == "endfunction"
        || s == "endwhile"
        || s == "endcase"
        || s == "endif"
    {
        -1
    } else {
        0
    }
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_ESCRIPT_COMMENT
        || style == SCE_ESCRIPT_COMMENTDOC
        || style == SCE_ESCRIPT_COMMENTLINE
}

pub struct LexerEscript {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerEscript {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerEscript {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseESCRIPTDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let case_sensitive = self.props.get_int("escript.case.sensitive", 0) != 0;

        while sc.more() {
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
            if sc.state == SCE_ESCRIPT_OPERATOR || sc.state == SCE_ESCRIPT_BRACE {
                sc.set_state(SCE_ESCRIPT_DEFAULT);
            } else if sc.state == SCE_ESCRIPT_NUMBER {
                if !is_a_digit(sc.ch) || sc.ch != i32::from(b'.') {
                    sc.set_state(SCE_ESCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_ESCRIPT_IDENTIFIER {
                if !is_a_word_char_ascript(sc.ch) || (sc.ch == i32::from(b'.')) {
                    let s = if case_sensitive {
                        sc.get_current_string(crate::style_context::Transform::None)
                    } else {
                        sc.get_current_string(crate::style_context::Transform::Lower)
                    };

                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_ESCRIPT_WORD);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_ESCRIPT_WORD2);
                    } else if self.keywords[2].in_list(&s) {
                        sc.change_state(SCE_ESCRIPT_WORD3);
                    }
                    sc.set_state(SCE_ESCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_ESCRIPT_COMMENT {
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    sc.forward_set_state(SCE_ESCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_ESCRIPT_COMMENTDOC {
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    sc.forward_set_state(SCE_ESCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_ESCRIPT_COMMENTLINE {
                if sc.at_line_end {
                    sc.set_state(SCE_ESCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_ESCRIPT_STRING {
                if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\\') {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_ESCRIPT_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_ESCRIPT_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_ESCRIPT_NUMBER);
                } else if is_a_word_start_ascript(sc.ch) || (sc.ch == i32::from(b'#')) {
                    sc.set_state(SCE_ESCRIPT_IDENTIFIER);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_ESCRIPT_COMMENT);
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_ESCRIPT_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_ESCRIPT_STRING);
                } else if sc.ch == i32::from(b'+')
                    || sc.ch == i32::from(b'-')
                    || sc.ch == i32::from(b'*')
                    || sc.ch == i32::from(b'/')
                    || sc.ch == i32::from(b'=')
                    || sc.ch == i32::from(b'<')
                    || sc.ch == i32::from(b'>')
                    || sc.ch == i32::from(b'&')
                    || sc.ch == i32::from(b'|')
                    || sc.ch == i32::from(b'!')
                    || sc.ch == i32::from(b'?')
                    || sc.ch == i32::from(b':')
                {
                    sc.set_state(SCE_ESCRIPT_OPERATOR);
                } else if sc.ch == i32::from(b'{') || sc.ch == i32::from(b'}') {
                    sc.set_state(SCE_ESCRIPT_BRACE);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldESCRIPTDoc`.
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
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_comment = true;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;

        let mut last_start = 0isize;
        let mut prev_word = String::new();

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if fold_comment && is_stream_comment_style(style) {
                if !is_stream_comment_style(style_prev) {
                    level_current += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next character
                    // may be unstyled.
                    level_current -= 1;
                }
            }

            if fold_comment && style == SCE_ESCRIPT_COMMENTLINE {
                if ch == b'/' && ch_next == b'/' {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b'\0');
                    if ch_next2 == b'{' {
                        level_current += 1;
                    } else if ch_next2 == b'}' {
                        level_current -= 1;
                    }
                }
            }

            if style_prev == SCE_ESCRIPT_DEFAULT && style == SCE_ESCRIPT_WORD3 {
                // Store last word start point.
                last_start = i;
            }

            if style == SCE_ESCRIPT_WORD3 {
                if crate::character_set::iswordchar(i32::from(ch))
                    && !crate::character_set::iswordchar(i32::from(ch_next))
                {
                    let mut s = String::new();
                    let mut j = 0isize;
                    while j < 31 && j < i - last_start + 1 {
                        s.push(make_lower_case_byte(styler.char_at(last_start + j)) as char);
                        j += 1;
                    }
                    level_current += classify_fold_point_ascript(&s, &prev_word);
                    prev_word = s;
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
                prev_word.clear();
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

impl Lexer5 for LexerEscript {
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
        crate::option_set::join_word_list_descriptions(ESCRIPT_WORD_LIST_DESC)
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
        "escript".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ESCRIPT
    }
}

/// Module descriptor for the `escript` lexer.
pub static LM_ESCRIPT: LexerModule = LexerModule {
    language: SCLEX_ESCRIPT,
    language_name: "escript",
    word_list_descriptions: Some(ESCRIPT_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerEscript::new()),
};
