//! Lexer for MSC Nastran DMAP.
//!
//! Port of Lexilla's `lexers/LexDMAP.cxx` (based on the Fortran lexer):
//! data after column 72 and `$` comments are ignored, case-insensitive
//! keyword classification across three lists, doubled-quote string
//! escapes, and keyword-driven folding (`do while`/`then` vs
//! `else if`/`enddo`/`endif`).

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, isoperator, isspacechar, iswordchar,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const DMAP_WORD_LIST_DESC: &[&str] = &[
    "Primary keywords and identifiers",
    "Intrinsic functions",
    "Extended and user defined functions",
];

/// `IsAWordChar`.
fn is_a_word_char_dmap(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'%'))
}

/// `IsAWordStart`.
fn is_a_word_start_dmap(ch: i32) -> bool {
    is_ascii_char(ch) && is_alpha_numeric(ch)
}

/// `classifyFoldPointDMAP`.
fn classify_fold_point_dmap(s: &str, prev_word: &str) -> i32 {
    if (prev_word == "else" && s == "if") || s == "enddo" || s == "endif" {
        -1
    } else if (prev_word == "do" && s == "while") || s == "then" {
        1
    } else {
        0
    }
}

pub struct LexerDmap {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerDmap {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerDmap {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseDMAPDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut start_pos = start_pos as isize;
        let end_pos = start_pos + length;

        // Backtrack to the nearest keyword.
        while start_pos > 1 && i32::from(styler.style_at(start_pos)) != SCE_DMAP_WORD {
            start_pos -= 1;
        }
        start_pos = styler.line_start(styler.get_line(start_pos));
        let init_style = if start_pos > 0 {
            i32::from(styler.style_at(start_pos - 1))
        } else {
            SCE_DMAP_DEFAULT
        };

        let mut sc = StyleContext::new(start_pos as usize, end_pos - start_pos, init_style, styler);

        let mut pos_line_start = 0isize;
        while sc.more() {
            // Remember the start position of the line.
            if sc.at_line_start {
                pos_line_start = sc.current_pos as isize;
                sc.set_state(SCE_DMAP_DEFAULT);
            }

            // Handle data appearing after column 72; it is ignored.
            let to_line_start = sc.current_pos as isize - pos_line_start;
            if to_line_start >= 72 || sc.ch == i32::from(b'$') {
                sc.set_state(SCE_DMAP_COMMENT);
                while !sc.at_line_end && sc.more() {
                    sc.forward(); // Until line end
                }
                sc.forward(); // The C++ `continue` lands on the loop increment.
                continue;
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_DMAP_OPERATOR {
                sc.set_state(SCE_DMAP_DEFAULT);
            } else if sc.state == SCE_DMAP_NUMBER {
                if !(is_a_word_char_dmap(sc.ch)
                    || sc.ch == i32::from(b'\'')
                    || sc.ch == i32::from(b'"')
                    || sc.ch == i32::from(b'.'))
                {
                    sc.set_state(SCE_DMAP_DEFAULT);
                }
            } else if sc.state == SCE_DMAP_IDENTIFIER {
                if !is_a_word_char_dmap(sc.ch) || (sc.ch == i32::from(b'%')) {
                    let s = sc.get_current_string(crate::style_context::Transform::Lower);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_DMAP_WORD);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_DMAP_WORD2);
                    } else if self.keywords[2].in_list(&s) {
                        sc.change_state(SCE_DMAP_WORD3);
                    }
                    sc.set_state(SCE_DMAP_DEFAULT);
                }
            } else if sc.state == SCE_DMAP_COMMENT {
                if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_DMAP_DEFAULT);
                }
            } else if sc.state == SCE_DMAP_STRING1 {
                if sc.ch == i32::from(b'\'') {
                    if sc.ch_next == i32::from(b'\'') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_DMAP_DEFAULT);
                    }
                } else if sc.at_line_end {
                    sc.change_state(SCE_DMAP_STRINGEOL);
                    sc.forward_set_state(SCE_DMAP_DEFAULT);
                }
            } else if sc.state == SCE_DMAP_STRING2 {
                if sc.at_line_end {
                    sc.change_state(SCE_DMAP_STRINGEOL);
                    sc.forward_set_state(SCE_DMAP_DEFAULT);
                } else if sc.ch == i32::from(b'"') {
                    if sc.ch_next == i32::from(b'"') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_DMAP_DEFAULT);
                    }
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_DMAP_DEFAULT {
                if sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_DMAP_COMMENT);
                } else if is_a_digit(sc.ch)
                    || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    || (sc.ch == i32::from(b'-') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_F_NUMBER);
                } else if is_a_word_start_dmap(sc.ch) {
                    sc.set_state(SCE_DMAP_IDENTIFIER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_DMAP_STRING2);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_DMAP_STRING1);
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_DMAP_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldDMAPDoc`.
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

            if (style_prev == SCE_DMAP_DEFAULT
                || style_prev == SCE_DMAP_OPERATOR
                || style_prev == SCE_DMAP_COMMENT)
                && (style == SCE_DMAP_WORD)
            {
                // Store last word and label start point.
                last_start = i;
            }

            if style == SCE_DMAP_WORD {
                if iswordchar(i32::from(ch)) && !iswordchar(i32::from(ch_next)) {
                    let mut s = String::new();
                    let mut k = 0usize;
                    while k < 31 && (k as isize) < i - last_start + 1 {
                        s.push(
                            make_lower_case_byte(styler.char_at(last_start + k as isize)) as char,
                        );
                        k += 1;
                    }
                    level_current += classify_fold_point_dmap(&s, &prev_word);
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

impl Lexer5 for LexerDmap {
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
        crate::option_set::join_word_list_descriptions(DMAP_WORD_LIST_DESC)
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
        "DMAP".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_DMAP
    }
}

/// Module descriptor for the `DMAP` lexer.
pub static LM_DMAP: LexerModule = LexerModule {
    language: SCLEX_DMAP,
    language_name: "DMAP",
    word_list_descriptions: Some(DMAP_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerDmap::new()),
};
