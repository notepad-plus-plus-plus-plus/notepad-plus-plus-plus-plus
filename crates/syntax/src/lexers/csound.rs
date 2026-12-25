//! Lexer for Csound (Orchestra & Score).
//!
//! Port of Lexilla's `lexers/LexCsound.cxx`: three keyword lists with
//! p/a/k/i/g rate-variable classification by leading letter, `;` line
//! comments, numbers, operators, and `instr`/`endin` instrument folding
//! driven by opcode-styled words.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_alpha_numeric, is_ascii_char, isspacechar, iswordchar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const CSOUND_WORD_LIST_DESC: &[&str] = &["Opcodes", "Header Statements", "User keywords"];

/// `IsAWordChar`.
fn is_a_word_char_csound(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'_')
            || ch == i32::from(b'?'))
}

/// `IsAWordStart`.
fn is_a_word_start_csound(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'_')
            || ch == i32::from(b'.')
            || ch == i32::from(b'%')
            || ch == i32::from(b'@')
            || ch == i32::from(b'$')
            || ch == i32::from(b'?'))
}

/// `IsCsoundOperator` ('.' left out as it is used to make up numbers).
fn is_csound_operator(ch: i32) -> bool {
    if is_ascii_char(ch) && is_alpha_numeric(ch) {
        return false;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'='),
        i32::from(b'^'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'<'),
        i32::from(b'&'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'|'),
        i32::from(b'~'),
        i32::from(b'%'),
        i32::from(b':')
    )
}

pub struct LexerCsound {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerCsound {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCsound {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseCsoundDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        // Do not leak onto next line
        let mut init_style = init_style_in;
        if init_style == SCE_CSOUND_STRINGEOL {
            init_style = SCE_CSOUND_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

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
            if sc.state == SCE_CSOUND_OPERATOR {
                if !is_csound_operator(sc.ch) {
                    sc.set_state(SCE_CSOUND_DEFAULT);
                }
            } else if sc.state == SCE_CSOUND_NUMBER {
                if !is_a_word_char_csound(sc.ch) {
                    sc.set_state(SCE_CSOUND_DEFAULT);
                }
            } else if sc.state == SCE_CSOUND_IDENTIFIER {
                if !is_a_word_char_csound(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());

                    if self.keywords[0].in_list(&s[..len]) {
                        sc.change_state(SCE_CSOUND_OPCODE);
                    } else if self.keywords[1].in_list(&s[..len]) {
                        sc.change_state(SCE_CSOUND_HEADERSTMT);
                    } else if self.keywords[2].in_list(&s[..len]) {
                        sc.change_state(SCE_CSOUND_USERKEYWORD);
                    } else if s[0] == b'p' {
                        sc.change_state(SCE_CSOUND_PARAM);
                    } else if s[0] == b'a' {
                        sc.change_state(SCE_CSOUND_ARATE_VAR);
                    } else if s[0] == b'k' {
                        sc.change_state(SCE_CSOUND_KRATE_VAR);
                    } else if s[0] == b'i' {
                        // covers both i-rate variables and i-statements
                        sc.change_state(SCE_CSOUND_IRATE_VAR);
                    } else if s[0] == b'g' {
                        sc.change_state(SCE_CSOUND_GLOBAL_VAR);
                    }
                    sc.set_state(SCE_CSOUND_DEFAULT);
                }
            } else if sc.state == SCE_CSOUND_COMMENT {
                if sc.at_line_end {
                    sc.set_state(SCE_CSOUND_DEFAULT);
                }
            } else if sc.state == SCE_CSOUND_ARATE_VAR
                || sc.state == SCE_CSOUND_KRATE_VAR
                || sc.state == SCE_CSOUND_IRATE_VAR
            {
                if !is_a_word_char_csound(sc.ch) {
                    sc.set_state(SCE_CSOUND_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_CSOUND_DEFAULT {
                if sc.ch == i32::from(b';') {
                    sc.set_state(SCE_CSOUND_COMMENT);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_CSOUND_NUMBER);
                } else if is_a_word_start_csound(sc.ch) {
                    sc.set_state(SCE_CSOUND_IDENTIFIER);
                } else if is_csound_operator(sc.ch) {
                    sc.set_state(SCE_CSOUND_OPERATOR);
                } else if sc.ch == i32::from(b'p') {
                    sc.set_state(SCE_CSOUND_PARAM);
                } else if sc.ch == i32::from(b'a') {
                    sc.set_state(SCE_CSOUND_ARATE_VAR);
                } else if sc.ch == i32::from(b'k') {
                    sc.set_state(SCE_CSOUND_KRATE_VAR);
                } else if sc.ch == i32::from(b'i') {
                    // covers both i-rate variables and i-statements
                    sc.set_state(SCE_CSOUND_IRATE_VAR);
                } else if sc.ch == i32::from(b'g') {
                    sc.set_state(SCE_CSOUND_GLOBAL_VAR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldCsoundInstruments`.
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
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_prev = 0;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        for i in start_pos as isize..length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if style_prev != SCE_CSOUND_OPCODE && style == SCE_CSOUND_OPCODE {
                let mut s = [0u8; 20];
                let mut j = 0usize;
                while j < s.len() - 1 && iswordchar(i32::from(styler.char_at(i + j as isize))) {
                    s[j] = styler.char_at(i + j as isize);
                    j += 1;
                }
                s[j] = 0;
                let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                if &s[..len] == b"instr" {
                    level_current += 1;
                }
                if &s[..len] == b"endin" {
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
            style_prev = style;
        }
        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerCsound {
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
        crate::option_set::join_word_list_descriptions(CSOUND_WORD_LIST_DESC)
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
        "csound".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_CSOUND
    }
}

/// Module descriptor for the `csound` lexer.
pub static LM_CSOUND: LexerModule = LexerModule {
    language: SCLEX_CSOUND,
    language_name: "csound",
    word_list_descriptions: Some(CSOUND_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerCsound::new()),
};
