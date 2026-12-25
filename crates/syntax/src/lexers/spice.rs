//! Lexer for Spice (circuit description).
//!
//! Port of Lexilla's `lexers/LexSpice.cxx`: three keyword lists, `*` and
//! `*~` comment lines, delimiter styling, numbers with exponent-sign
//! handling, keyword classification with lower-cased matching, and the
//! apostrophe-starts-attribute line state for incremental lexing.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_a_space, is_ascii_char, make_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const SPICE_WORD_LIST_DESC: &[&str] = &["Keywords", "Keywords2", "Keywords3"];

/// `IsDelimiterCharacter`.
fn is_delimiter_character(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'&'),
        i32::from(b'\''),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'*'),
        i32::from(b'+'),
        i32::from(b','),
        i32::from(b'-'),
        i32::from(b'.'),
        i32::from(b'/'),
        i32::from(b':'),
        i32::from(b';'),
        i32::from(b'<'),
        i32::from(b'='),
        i32::from(b'>'),
        i32::from(b'|')
    )
}

/// `IsSeparatorOrDelimiterCharacter`.
fn is_separator_or_delimiter_character(ch: i32) -> bool {
    is_a_space(ch) || is_delimiter_character(ch)
}

pub struct LexerSpice {
    keywords: Vec<WordList>,
}

impl Default for LexerSpice {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSpice {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseComment`.
    fn colourise_comment(sc: &mut StyleContext<'_>) {
        sc.set_state(SCE_SPICE_COMMENTLINE);
        while !sc.at_line_end {
            sc.forward();
        }
    }

    /// `ColouriseDelimiter`.
    fn colourise_delimiter(sc: &mut StyleContext<'_>, apostrophe_starts_attribute: &mut bool) {
        *apostrophe_starts_attribute = sc.matches_char(b')');
        sc.set_state(SCE_SPICE_DELIMITER);
        sc.forward_set_state(SCE_SPICE_DEFAULT);
    }

    /// `ColouriseNumber`.
    fn colourise_number(sc: &mut StyleContext<'_>, apostrophe_starts_attribute: &mut bool) {
        *apostrophe_starts_attribute = true;
        let mut number = Vec::new();
        sc.set_state(SCE_SPICE_NUMBER);
        // Get all characters up to a delimiter or a separator, including
        // points, but excluding double points (ranges).
        while !is_separator_or_delimiter_character(sc.ch)
            || (sc.ch == i32::from(b'.') && sc.ch_next != i32::from(b'.'))
        {
            number.push(sc.ch as u8);
            sc.forward();
        }
        // Special case: exponent with sign
        if (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))
            && (sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
        {
            number.push(sc.ch as u8);
            sc.forward();
            while !is_separator_or_delimiter_character(sc.ch) {
                number.push(sc.ch as u8);
                sc.forward();
            }
        }
        sc.set_state(SCE_SPICE_DEFAULT);
    }

    /// `ColouriseWhiteSpace`.
    fn colourise_white_space(sc: &mut StyleContext<'_>) {
        sc.set_state(SCE_SPICE_DEFAULT);
        sc.forward_set_state(SCE_SPICE_DEFAULT);
    }

    /// `ColouriseWord`.
    fn colourise_word(
        &mut self,
        sc: &mut StyleContext<'_>,
        apostrophe_starts_attribute: &mut bool,
    ) {
        *apostrophe_starts_attribute = true;
        sc.set_state(SCE_SPICE_IDENTIFIER);
        let mut word = Vec::new();
        while !sc.at_line_end && !is_separator_or_delimiter_character(sc.ch) {
            word.push(make_lower_case(sc.ch) as u8);
            sc.forward();
        }
        if self.keywords[0].in_list(&word) {
            sc.change_state(SCE_SPICE_KEYWORD);
            if word != b"all" {
                *apostrophe_starts_attribute = false;
            }
        } else if self.keywords[1].in_list(&word) {
            sc.change_state(SCE_SPICE_KEYWORD2);
            if word != b"all" {
                *apostrophe_starts_attribute = false;
            }
        } else if self.keywords[2].in_list(&word) {
            sc.change_state(SCE_SPICE_KEYWORD3);
            if word != b"all" {
                *apostrophe_starts_attribute = false;
            }
        }
        sc.set_state(SCE_SPICE_DEFAULT);
    }

    /// `ColouriseDocument`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut line_current = styler.get_line(start_pos as isize);
        let mut apostrophe_starts_attribute = (styler.get_line_state(line_current) & 1) != 0;
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        while sc.more() {
            if sc.at_line_end {
                // Go to the next line
                sc.forward();
                line_current += 1;
                // Remember the line state for future incremental lexing
                sc.styler
                    .set_line_state(line_current, i32::from(apostrophe_starts_attribute));
                // Don't continue any styles on the next line
                sc.set_state(SCE_SPICE_DEFAULT);
            }
            // Comments
            if (sc.matches_char(b'*') && sc.at_line_start) || sc.matches2(b'*', b'~') {
                Self::colourise_comment(&mut sc);
            // Whitespace
            } else if is_a_space(sc.ch) {
                Self::colourise_white_space(&mut sc);
            // Delimiters
            } else if is_delimiter_character(sc.ch) {
                Self::colourise_delimiter(&mut sc, &mut apostrophe_starts_attribute);
            // Numbers
            } else if is_a_digit(sc.ch) || sc.ch == i32::from(b'#') {
                Self::colourise_number(&mut sc, &mut apostrophe_starts_attribute);
            // Keywords or identifiers
            } else {
                self.colourise_word(&mut sc, &mut apostrophe_starts_attribute);
            }
        }
        sc.complete();
    }
}

impl Lexer5 for LexerSpice {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for this lexer.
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

    fn property_set(&mut self, _key: &str, _val: &[u8]) -> isize {
        -1
    }

    fn property_get(&mut self, _key: &str) -> Vec<u8> {
        Vec::new()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(SPICE_WORD_LIST_DESC)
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

    // Upstream registers no folder for the spice lexer.

    fn get_name(&mut self) -> String {
        "spice".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SPICE
    }
}

/// Module descriptor for the `spice` lexer.
pub static LM_SPICE: LexerModule = LexerModule {
    language: SCLEX_SPICE,
    language_name: "spice",
    word_list_descriptions: Some(SPICE_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerSpice::new()),
};

// Keep is_ascii_char available for parity with the reference include set.
const _: fn(i32) -> bool = is_ascii_char;
