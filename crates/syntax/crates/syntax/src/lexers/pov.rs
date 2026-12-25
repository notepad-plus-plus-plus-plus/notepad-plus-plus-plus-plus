//! Lexer for POV-Ray SDL.
//!
//! Port of Lexilla's `lexers/LexPOV.cxx`: eight keyword lists (directives
//! validated against the first list, bad directives styled), nested
//! `/* */` block comments tracked per line, `//` line comments with
//! `//{`/`//}` explicit fold points, strings capped at 256 characters
//! with compound escape counting, identifiers starting only with letters,
//! and directive/brace/comment folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space_or_tab, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
    isoperator, isspacechar, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const POV_WORD_LIST_DESC: &[&str] = &[
    "Language directives",
    "Objects & CSG & Appearance",
    "Types & Modifiers & Items",
    "Predefined Identifiers",
    "Predefined Functions",
    "User defined 1",
    "User defined 2",
    "User defined 3",
];

/// `IsAWordChar`.
fn is_a_word_char_pov(ch: i32) -> bool {
    ch < 0x80 && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsAWordStart`.
fn is_a_word_start_pov(ch: i32) -> bool {
    ch < 0x80 && is_upper_or_lower_case(ch)
}

/// `IsANumberChar`.
fn is_a_number_char_pov(ch: i32) -> bool {
    ch < 0x80
        && (is_a_digit(ch)
            || make_lower_case(ch) == i32::from(b'e')
            || ch == i32::from(b'.')
            || ch == i32::from(b'-')
            || ch == i32::from(b'+'))
}

pub struct LexerPov {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerPov {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPov {
    pub fn new() -> Self {
        Self {
            keywords: (0..8).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColourisePovDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut current_line = styler.get_line(start_pos as isize);
        // Initialize the block comment /* */ nesting level, if we are inside such a comment.
        let mut block_comment_level = 0;
        let mut init_style = init_style_in;
        if init_style == SCE_POV_COMMENT {
            block_comment_level = styler.get_line_state(current_line - 1);
        }

        // Do not leak onto next line
        if init_style == SCE_POV_STRINGEOL || init_style == SCE_POV_COMMENTLINE {
            init_style = SCE_POV_DEFAULT;
        }

        let mut string_len: i16 = 0;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                current_line = sc.styler.get_line(sc.current_pos as isize);
                if sc.state == SCE_POV_COMMENT {
                    // Inside a block comment, we set the line state
                    sc.styler.set_line_state(current_line, block_comment_level);
                } else {
                    // Reset the line state
                    sc.styler.set_line_state(current_line, 0);
                }
            }

            if sc.at_line_start && sc.state == SCE_POV_STRING {
                // Prevent SCE_POV_STRINGEOL from leaking back to previous line
                sc.set_state(SCE_POV_STRING);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_POV_OPERATOR {
                sc.set_state(SCE_POV_DEFAULT);
            } else if sc.state == SCE_POV_NUMBER {
                // We stop the number definition on non-numerical non-dot non-eE non-sign char
                if !is_a_number_char_pov(sc.ch) {
                    sc.set_state(SCE_POV_DEFAULT);
                }
            } else if sc.state == SCE_POV_IDENTIFIER {
                if !is_a_word_char_pov(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    if self.keywords[1].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD2);
                    } else if self.keywords[2].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD3);
                    } else if self.keywords[3].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD4);
                    } else if self.keywords[4].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD5);
                    } else if self.keywords[5].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD6);
                    } else if self.keywords[6].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD7);
                    } else if self.keywords[7].in_list(&s[..len]) {
                        sc.change_state(SCE_POV_WORD8);
                    }
                    sc.set_state(SCE_POV_DEFAULT);
                }
            } else if sc.state == SCE_POV_DIRECTIVE {
                if !is_a_word_char_pov(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    // Skip # and whitespace between # and directive word
                    let mut p = 0usize;
                    loop {
                        p += 1;
                        if !(s.get(p).is_some_and(|&b| b == b' ' || b == b'\t')) {
                            break;
                        }
                    }
                    let word = &s[p.min(len)..len];
                    if !self.keywords[0].in_list(word) {
                        sc.change_state(SCE_POV_BADDIRECTIVE);
                    }
                    sc.set_state(SCE_POV_DEFAULT);
                }
            } else if sc.state == SCE_POV_COMMENT {
                if sc.matches2(b'/', b'*') {
                    block_comment_level += 1;
                    sc.forward();
                } else if sc.matches2(b'*', b'/') && block_comment_level > 0 {
                    block_comment_level -= 1;
                    sc.forward();
                    if block_comment_level == 0 {
                        sc.forward_set_state(SCE_POV_DEFAULT);
                    }
                }
            } else if sc.state == SCE_POV_COMMENTLINE {
                if sc.at_line_end {
                    sc.forward_set_state(SCE_POV_DEFAULT);
                }
            } else if sc.state == SCE_POV_STRING {
                if sc.ch == i32::from(b'\\') {
                    string_len += 1;
                    if crate::AnyOf!(
                        sc.ch_next,
                        i32::from(b'a'),
                        i32::from(b'b'),
                        i32::from(b'f'),
                        i32::from(b'n'),
                        i32::from(b'r'),
                        i32::from(b't'),
                        i32::from(b'u'),
                        i32::from(b'v'),
                        i32::from(b'0'),
                        i32::from(b'\''),
                        i32::from(b'"')
                    ) {
                        // Compound characters are counted as one.
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_POV_DEFAULT);
                } else if sc.at_line_end {
                    sc.change_state(SCE_POV_STRINGEOL);
                    sc.forward_set_state(SCE_POV_DEFAULT);
                } else {
                    string_len += 1;
                }
                if string_len > 256 {
                    // Strings are limited to 256 chars
                    sc.set_state(SCE_POV_STRINGEOL);
                }
            } else if sc.state == SCE_POV_STRINGEOL {
                if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\\') {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    // The reference uses SCE_C_DEFAULT here (the same
                    // numeric value as SCE_POV_DEFAULT).
                    sc.forward_set_state(SCE_C_DEFAULT);
                } else if sc.at_line_end {
                    sc.forward_set_state(SCE_POV_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_POV_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_POV_NUMBER);
                } else if is_a_word_start_pov(sc.ch) {
                    sc.set_state(SCE_POV_IDENTIFIER);
                } else if sc.matches2(b'/', b'*') {
                    block_comment_level = 1;
                    sc.set_state(SCE_POV_COMMENT);
                    // Eat the * so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_POV_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_POV_STRING);
                    string_len = 0;
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_POV_DIRECTIVE);
                    // Skip whitespace between # and directive word
                    loop {
                        sc.forward();
                        if !((sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_POV_DEFAULT);
                    }
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_POV_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldPovDoc`.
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
        let fold_directive = self.props.get_int("fold.directive", 0) != 0;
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
            if fold_comment && style == SCE_POV_COMMENT {
                if style_prev != SCE_POV_COMMENT {
                    level_current += 1;
                } else if style_next != SCE_POV_COMMENT && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_current -= 1;
                }
            }
            if fold_comment && style == SCE_POV_COMMENTLINE {
                if ch == b'/' && ch_next == b'/' {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b'\0');
                    if ch_next2 == b'{' {
                        level_current += 1;
                    } else if ch_next2 == b'}' {
                        level_current -= 1;
                    }
                }
            }
            if fold_directive && style == SCE_POV_DIRECTIVE && ch == b'#' {
                let mut j = i + 1;
                while j < end_pos && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b'\0')))
                {
                    j += 1;
                }
            }
            if style == SCE_POV_OPERATOR {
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

impl Lexer5 for LexerPov {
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
        crate::option_set::join_word_list_descriptions(POV_WORD_LIST_DESC)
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
        "pov".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_POV
    }
}

/// Module descriptor for the `pov` lexer.
pub static LM_POV: LexerModule = LexerModule {
    language: SCLEX_POV,
    language_name: "pov",
    word_list_descriptions: Some(POV_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerPov::new()),
};

// Reference helper kept for include parity.
const _: fn(i32) -> bool = is_ascii_char;
