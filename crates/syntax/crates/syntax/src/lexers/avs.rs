//! Lexer for AviSynth.
//!
//! Port of Lexilla's `lexers/LexAVS.cxx`: six keyword lists, nested
//! `/* */` and `[* *]` block comments tracked through per-line state,
//! `#` line comments, `"""` triple-quoted strings, numbers (loose sign /
//! multiple-dot handling), and block-comment plus brace folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_upper_or_lower_case, isoperator, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const AVS_WORD_LIST_DESC: &[&str] = &[
    "Keywords",
    "Filters",
    "Plugins",
    "Functions",
    "Clip properties",
    "User defined functions",
];

/// `IsAWordChar`.
fn is_a_word_char_avs(ch: i32) -> bool {
    is_ascii_char_avs(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

fn is_ascii_char_avs(ch: i32) -> bool {
    (0..0x80).contains(&ch)
}

/// `IsAWordStart` (note: unlike most lexers this accepts nearly anything
/// that is not a listed separator).
fn is_a_word_start_avs(ch: i32) -> bool {
    is_upper_or_lower_case(ch)
        || (ch != i32::from(b' ')
            && ch != i32::from(b'\n')
            && ch != i32::from(b'(')
            && ch != i32::from(b'.')
            && ch != i32::from(b','))
}

/// `IsANumberChar`.
fn is_a_number_char(ch: i32) -> bool {
    is_ascii_char_avs(ch)
        && (is_a_digit(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'-')
            || ch == i32::from(b'+'))
}

pub struct LexerAvs {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAvs {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAvs {
    pub fn new() -> Self {
        Self {
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    fn classify(&self, s: &[u8], sc: &mut StyleContext<'_>) {
        if self.keywords[0].in_list(s) {
            sc.change_state(SCE_AVS_KEYWORD);
        } else if self.keywords[1].in_list(s) {
            sc.change_state(SCE_AVS_FILTER);
        } else if self.keywords[2].in_list(s) {
            sc.change_state(SCE_AVS_PLUGIN);
        } else if self.keywords[3].in_list(s) {
            sc.change_state(SCE_AVS_FUNCTION);
        } else if self.keywords[4].in_list(s) {
            sc.change_state(SCE_AVS_CLIPPROP);
        } else if self.keywords[5].in_list(s) {
            sc.change_state(SCE_AVS_USERDFN);
        }
    }

    /// `ColouriseAvsDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut current_line = styler.get_line(start_pos as isize);
        // Initialize the block comment nesting level, if we are inside such a comment.
        let mut block_comment_level = 0;
        let mut init_style = init_style_in;
        if init_style == SCE_AVS_COMMENTBLOCK || init_style == SCE_AVS_COMMENTBLOCKN {
            block_comment_level = styler.get_line_state(current_line - 1);
        }

        // Do not leak onto next line
        if init_style == SCE_AVS_COMMENTLINE {
            init_style = SCE_AVS_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                current_line = sc.styler.get_line(sc.current_pos as isize);
                if sc.state == SCE_AVS_COMMENTBLOCK || sc.state == SCE_AVS_COMMENTBLOCKN {
                    // Inside a block comment, we set the line state
                    sc.styler.set_line_state(current_line, block_comment_level);
                } else {
                    // Reset the line state
                    sc.styler.set_line_state(current_line, 0);
                }
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_AVS_OPERATOR {
                sc.set_state(SCE_AVS_DEFAULT);
            } else if sc.state == SCE_AVS_NUMBER {
                // We stop the number definition on non-numerical non-dot non-sign char
                if !is_a_number_char(sc.ch) {
                    sc.set_state(SCE_AVS_DEFAULT);
                }
            } else if sc.state == SCE_AVS_IDENTIFIER {
                if !is_a_word_char_avs(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    self.classify(&s[..len], &mut sc);
                    sc.set_state(SCE_AVS_DEFAULT);
                }
            } else if sc.state == SCE_AVS_COMMENTBLOCK {
                if sc.matches2(b'/', b'*') {
                    block_comment_level += 1;
                    sc.forward();
                } else if sc.matches2(b'*', b'/') && block_comment_level > 0 {
                    block_comment_level -= 1;
                    sc.forward();
                    if block_comment_level == 0 {
                        sc.forward_set_state(SCE_AVS_DEFAULT);
                    }
                }
            } else if sc.state == SCE_AVS_COMMENTBLOCKN {
                if sc.matches2(b'[', b'*') {
                    block_comment_level += 1;
                    sc.forward();
                } else if sc.matches2(b'*', b']') && block_comment_level > 0 {
                    block_comment_level -= 1;
                    sc.forward();
                    if block_comment_level == 0 {
                        sc.forward_set_state(SCE_AVS_DEFAULT);
                    }
                }
            } else if sc.state == SCE_AVS_COMMENTLINE {
                if sc.at_line_end {
                    sc.forward_set_state(SCE_AVS_DEFAULT);
                }
            } else if sc.state == SCE_AVS_STRING {
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_AVS_DEFAULT);
                }
            } else if sc.state == SCE_AVS_TRIPLESTRING {
                if sc.matches(b"\"\"\"") {
                    sc.forward();
                    sc.forward();
                    sc.forward_set_state(SCE_AVS_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_AVS_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_AVS_NUMBER);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b',') && is_a_digit(sc.ch_next))
                {
                    sc.forward();
                    sc.set_state(SCE_AVS_NUMBER);
                } else if sc.matches2(b'/', b'*') {
                    block_comment_level = 1;
                    sc.set_state(SCE_AVS_COMMENTBLOCK);
                    // Eat the * so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.matches2(b'[', b'*') {
                    block_comment_level = 1;
                    sc.set_state(SCE_AVS_COMMENTBLOCKN);
                    // Eat the * so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_AVS_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    if sc.matches(b"\"\"\"") {
                        sc.set_state(SCE_AVS_TRIPLESTRING);
                    } else {
                        sc.set_state(SCE_AVS_STRING);
                    }
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_AVS_OPERATOR);
                } else if is_a_word_start_avs(sc.ch) {
                    sc.set_state(SCE_AVS_IDENTIFIER);
                }
            }

            sc.forward();
        }

        // End of file: complete any pending changeState
        if sc.state == SCE_AVS_IDENTIFIER {
            if !is_a_word_char_avs(sc.ch) {
                let mut s = [0u8; 100];
                sc.get_current_lowered(&mut s);
                let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                self.classify(&s[..len], &mut sc);
                sc.set_state(SCE_AVS_DEFAULT);
            }
        }

        sc.complete();
    }

    /// `FoldAvsDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;

        for i in start_pos as isize..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if fold_comment && style == SCE_AVS_COMMENTBLOCK {
                if style_prev != SCE_AVS_COMMENTBLOCK {
                    level_current += 1;
                } else if style_next != SCE_AVS_COMMENTBLOCK && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_current -= 1;
                }
            }

            if fold_comment && style == SCE_AVS_COMMENTBLOCKN {
                if style_prev != SCE_AVS_COMMENTBLOCKN {
                    level_current += 1;
                } else if style_next != SCE_AVS_COMMENTBLOCKN && !at_eol {
                    level_current -= 1;
                }
            }

            if style == SCE_AVS_OPERATOR {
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

impl Lexer5 for LexerAvs {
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
        crate::option_set::join_word_list_descriptions(AVS_WORD_LIST_DESC)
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
        "avs".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_AVS
    }
}

/// Module descriptor for the `avs` lexer.
pub static LM_AVS: LexerModule = LexerModule {
    language: SCLEX_AVS,
    language_name: "avs",
    word_list_descriptions: Some(AVS_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerAvs::new()),
};

// Reference helper kept for include parity (whitespace test used by fold).
const _: fn(i32) -> bool = is_a_space;
