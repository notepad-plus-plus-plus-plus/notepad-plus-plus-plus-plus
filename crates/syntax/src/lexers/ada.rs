//! Lexer for Ada 95.
//!
//! Port of Lexilla's `lexers/LexAda.cxx`: comments, string and character
//! contexts with EOL error styles, `<<label>>` markers with validity
//! checks, Ada numbers (based literals `16#FF#`, underscores, exponents)
//! with illegal-value detection, identifier validity rules (no double
//! underscores, no trailing underscore) and keyword recognition driving
//! the `apostropheStartsAttribute` state carried per line.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_ascii_char, is_upper_or_lower_case, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ADA_WORD_LIST_DESC: &[&str] = &["Keywords"];

/// Colourise the context up to `chEnd` or end of line (`ColouriseContext`).
fn colourise_context(sc: &mut StyleContext<'_>, ch_end: u8, state_eol: i32) {
    while !sc.at_line_end && !sc.matches_char(ch_end) {
        sc.forward();
    }

    if !sc.at_line_end {
        sc.forward_set_state(SCE_ADA_DEFAULT);
    } else {
        sc.change_state(state_eol);
    }
}

fn colourise_character(sc: &mut StyleContext<'_>, apostrophe_starts_attribute: &mut bool) {
    *apostrophe_starts_attribute = true;

    sc.set_state(SCE_ADA_CHARACTER);

    // Skip the apostrophe and one more character (so that '' is shown as non-terminated and '''
    // is handled correctly)
    sc.forward();
    sc.forward();

    colourise_context(sc, b'\'', SCE_ADA_CHARACTEREOL);
}

fn colourise_comment(sc: &mut StyleContext<'_>) {
    sc.set_state(SCE_ADA_COMMENTLINE);

    while !sc.at_line_end {
        sc.forward();
    }
}

fn colourise_delimiter(sc: &mut StyleContext<'_>, apostrophe_starts_attribute: &mut bool) {
    *apostrophe_starts_attribute = sc.matches_char(b')');
    sc.set_state(SCE_ADA_DELIMITER);
    sc.forward_set_state(SCE_ADA_DEFAULT);
}

fn colourise_label(
    sc: &mut StyleContext<'_>,
    keywords: &WordList,
    apostrophe_starts_attribute: &mut bool,
) {
    *apostrophe_starts_attribute = false;

    sc.set_state(SCE_ADA_LABEL);

    // Skip "<<"
    sc.forward();
    sc.forward();

    let mut identifier = SmallWord::default();

    while !sc.at_line_end && !is_separator_or_delimiter_character(sc.ch) {
        identifier.push(make_lower_case_byte(sc.ch as u8));
        sc.forward();
    }

    // Skip ">>"
    if sc.matches2(b'>', b'>') {
        sc.forward();
        sc.forward();
    } else {
        sc.change_state(SCE_ADA_ILLEGAL);
    }

    // If the name is an invalid identifier or a keyword, then make it invalid label
    if !is_valid_identifier(identifier.as_slice()) || keywords.in_list(identifier.as_slice()) {
        sc.change_state(SCE_ADA_ILLEGAL);
    }

    sc.set_state(SCE_ADA_DEFAULT);
}

/// A word accumulated byte-by-byte: the common (<= 64 byte) word lives
/// inline like the reference's SSO `std::string`; longer words spill to
/// the heap with identical observable behaviour.
struct SmallWord {
    buf: [u8; 64],
    len: usize,
    heap: Vec<u8>,
}

impl Default for SmallWord {
    fn default() -> Self {
        Self {
            buf: [0; 64],
            len: 0,
            heap: Vec::new(),
        }
    }
}

impl SmallWord {
    fn push(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
        } else {
            if self.heap.is_empty() {
                self.heap.extend_from_slice(&self.buf);
            }
            self.heap.push(b);
        }
        self.len += 1;
    }

    fn as_slice(&self) -> &[u8] {
        if self.heap.is_empty() {
            &self.buf[..self.len]
        } else {
            &self.heap
        }
    }
}

fn colourise_number(sc: &mut StyleContext<'_>, apostrophe_starts_attribute: &mut bool) {
    *apostrophe_starts_attribute = true;

    let mut number = SmallWord::default();
    sc.set_state(SCE_ADA_NUMBER);

    // Get all characters up to a delimiter or a separator, including points, but excluding
    // double points (ranges).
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

    if !is_valid_number(number.as_slice()) {
        sc.change_state(SCE_ADA_ILLEGAL);
    }

    sc.set_state(SCE_ADA_DEFAULT);
}

fn colourise_string(sc: &mut StyleContext<'_>, apostrophe_starts_attribute: &mut bool) {
    *apostrophe_starts_attribute = true;

    sc.set_state(SCE_ADA_STRING);
    sc.forward();

    colourise_context(sc, b'"', SCE_ADA_STRINGEOL);
}

fn colourise_white_space(sc: &mut StyleContext<'_>) {
    sc.set_state(SCE_ADA_DEFAULT);
    sc.forward_set_state(SCE_ADA_DEFAULT);
}

fn colourise_word(
    sc: &mut StyleContext<'_>,
    keywords: &WordList,
    apostrophe_starts_attribute: &mut bool,
) {
    *apostrophe_starts_attribute = true;
    sc.set_state(SCE_ADA_IDENTIFIER);

    let mut word = SmallWord::default();

    while !sc.at_line_end && !is_separator_or_delimiter_character(sc.ch) {
        word.push(make_lower_case_byte(sc.ch as u8));
        sc.forward();
    }

    if !is_valid_identifier(word.as_slice()) {
        sc.change_state(SCE_ADA_ILLEGAL);
    } else if keywords.in_list(word.as_slice()) {
        sc.change_state(SCE_ADA_WORD);

        if word.as_slice() != b"all" {
            *apostrophe_starts_attribute = false;
        }
    }

    sc.set_state(SCE_ADA_DEFAULT);
}

fn is_delimiter_character(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        b'&' as i32,
        b'\'' as i32,
        b'(' as i32,
        b')' as i32,
        b'*' as i32,
        b'+' as i32,
        b',' as i32,
        b'-' as i32,
        b'.' as i32,
        b'/' as i32,
        b':' as i32,
        b';' as i32,
        b'<' as i32,
        b'=' as i32,
        b'>' as i32,
        b'|' as i32
    )
}

fn is_separator_or_delimiter_character(ch: i32) -> bool {
    is_a_space(ch) || is_delimiter_character(ch)
}

fn is_valid_identifier(identifier: &[u8]) -> bool {
    // First character can't be '_', so initialize the flag to true
    let mut last_was_underscore = true;

    let length = identifier.len();

    // Zero-length identifiers are not valid (these can occur inside labels)
    if length == 0 {
        return false;
    }

    // Check for valid character at the start
    if !is_word_start_character(i32::from(identifier[0])) {
        return false;
    }

    // Check for only valid characters and no double underscores
    for &b in identifier.iter() {
        if !is_word_character(i32::from(b)) || (b == b'_' && last_was_underscore) {
            return false;
        }
        last_was_underscore = b == b'_';
    }

    // Check for underscore at the end
    if last_was_underscore {
        return false;
    }

    // All checks passed
    true
}

fn is_valid_number(number: &[u8]) -> bool {
    let hash_pos = number.iter().position(|&b| b == b'#');
    let mut seen_dot = false;

    let mut i = 0usize;
    let length = number.len();

    if length == 0 {
        return false; // Just in case
    }

    if hash_pos.is_none() {
        // Decimal number
        let mut can_be_special = false;

        while i < length {
            if number[i] == b'_' {
                if !can_be_special {
                    return false;
                }
                can_be_special = false;
            } else if number[i] == b'.' {
                if !can_be_special || seen_dot {
                    return false;
                }
                can_be_special = false;
                seen_dot = true;
            } else if is_a_digit(i32::from(number[i])) {
                can_be_special = true;
            } else {
                break;
            }
            i += 1;
        }

        if !can_be_special {
            return false;
        }
    } else {
        // Based number
        let mut can_be_special = false;
        let mut base = 0;

        // Parse base
        while i < length {
            let ch = number[i];
            if ch == b'_' {
                if !can_be_special {
                    return false;
                }
                can_be_special = false;
            } else if is_a_digit(i32::from(ch)) {
                base = base * 10 + (ch - b'0') as i32;
                if base > 16 {
                    return false;
                }
                can_be_special = true;
            } else if ch == b'#' && can_be_special {
                break;
            } else {
                return false;
            }
            i += 1;
        }

        if base < 2 {
            return false;
        }
        if i == length {
            return false;
        }

        i += 1; // Skip over '#'

        // Parse number
        can_be_special = false;

        while i < length {
            let ch = make_lower_case_byte(number[i]) as i32;

            if ch == i32::from(b'_') {
                if !can_be_special {
                    return false;
                }
                can_be_special = false;
            } else if ch == i32::from(b'.') {
                if !can_be_special || seen_dot {
                    return false;
                }
                can_be_special = false;
                seen_dot = true;
            } else if is_a_digit(ch) {
                if ch - i32::from(b'0') >= base {
                    return false;
                }
                can_be_special = true;
            } else if (ch >= i32::from(b'a')) && (ch <= i32::from(b'f')) {
                if ch - i32::from(b'a') + 10 >= base {
                    return false;
                }
                can_be_special = true;
            } else if ch == i32::from(b'#') && can_be_special {
                break;
            } else {
                return false;
            }
            i += 1;
        }

        if i == length {
            return false;
        }

        i += 1;
    }

    // Exponent (optional)
    if i < length {
        if number[i] != b'e' && number[i] != b'E' {
            return false;
        }

        i += 1; // Move past 'E'

        if i == length {
            return false;
        }

        if number[i] == b'+' {
            i += 1;
        } else if number[i] == b'-' {
            if seen_dot {
                i += 1;
            } else {
                return false; // Integer literals should not have negative exponents
            }
        }

        if i == length {
            return false;
        }

        let mut can_be_special = false;

        while i < length {
            if number[i] == b'_' {
                if !can_be_special {
                    return false;
                }
                can_be_special = false;
            } else if is_a_digit(i32::from(number[i])) {
                can_be_special = true;
            } else {
                return false;
            }
            i += 1;
        }

        if !can_be_special {
            return false;
        }
    }

    // if i == length, number was parsed successfully.
    i == length
}

fn is_word_character(ch: i32) -> bool {
    is_word_start_character(ch) || is_a_digit(ch)
}

fn is_word_start_character(ch: i32) -> bool {
    (is_ascii_char(ch) && is_upper_or_lower_case(ch)) || ch == (b'_' as i32)
}

pub struct LexerAda {
    keywords: WordList,
}

impl Default for LexerAda {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAda {
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
        }
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if n == 0 && self.keywords.set(wl, false) {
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
                sc.set_state(SCE_ADA_DEFAULT);
            }

            // Comments
            if sc.matches2(b'-', b'-') {
                colourise_comment(&mut sc);
            // Strings
            } else if sc.matches_char(b'"') {
                colourise_string(&mut sc, &mut apostrophe_starts_attribute);
            // Characters
            } else if sc.matches_char(b'\'') && !apostrophe_starts_attribute {
                colourise_character(&mut sc, &mut apostrophe_starts_attribute);
            // Labels
            } else if sc.matches2(b'<', b'<') {
                colourise_label(&mut sc, &self.keywords, &mut apostrophe_starts_attribute);
            // Whitespace
            } else if is_a_space(sc.ch) {
                colourise_white_space(&mut sc);
            // Delimiters
            } else if is_delimiter_character(sc.ch) {
                colourise_delimiter(&mut sc, &mut apostrophe_starts_attribute);
            // Numbers
            } else if is_a_digit(sc.ch) || sc.ch == b'#' as i32 {
                colourise_number(&mut sc, &mut apostrophe_starts_attribute);
            // Keywords or identifiers
            } else {
                colourise_word(&mut sc, &self.keywords, &mut apostrophe_starts_attribute);
            }
        }

        sc.complete();
    }
}

impl Lexer5 for LexerAda {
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
        crate::option_set::join_word_list_descriptions(ADA_WORD_LIST_DESC)
    }

    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream lmAda registers no folder.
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

    // Upstream lmAda registers no folder; Fold is a no-op.

    fn get_name(&mut self) -> String {
        "ada".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ADA
    }
}

/// Module descriptor for the `ada` lexer.
pub static LM_ADA: LexerModule = LexerModule {
    language: SCLEX_ADA,
    language_name: "ada",
    word_list_descriptions: Some(ADA_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerAda::new()),
};
