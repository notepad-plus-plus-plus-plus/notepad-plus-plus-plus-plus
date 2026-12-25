//! Lexer for 68k assembly.
//!
//! Port of Lexilla's `lexers/LexA68k.cxx`: styles reset at every line
//! start, `;` comments whose uppercase words classify against the alert
//! list with `\<doxygen>` keyword detection, `\`-prefixed local labels
//! including the `\\@label` macro-local form, `%`/`$` binary/hex
//! numbers, both string quotes with terminal-quote inclusion, `\n`
//! macro arguments, and two-char `<<`/`>>` operators.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const A68K_WORD_LISTS: &[&str] = &[
    "CPU instructions",
    "Registers",
    "Directives",
    "Extended instructions",
    "Comment special words",
    "Doxygen keywords",
];

/// `IsIdentifierStart`.
fn is_identifier_start(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || (ch == i32::from(b'_')) || (ch == i32::from(b'\\'))
}

/// `IsIdentifierChar`.
fn is_identifier_char(ch: i32) -> bool {
    is_alpha_numeric(ch)
        || (ch == i32::from(b'_'))
        || (ch == i32::from(b'@'))
        || (ch == i32::from(b':'))
        || (ch == i32::from(b'.'))
}

/// `GetOperatorType` result values.
const NO_OPERATOR: i32 = 0;
const OPERATOR_1CHAR: i32 = 1;
const OPERATOR_2CHAR: i32 = 2;

/// `GetOperatorType`.
fn get_operator_type(ch1: i32, ch2: i32) -> i32 {
    if ch1 == i32::from(b'+')
        || ch1 == i32::from(b'-')
        || ch1 == i32::from(b'*')
        || ch1 == i32::from(b'/')
        || ch1 == i32::from(b'#')
        || ch1 == i32::from(b'(')
        || ch1 == i32::from(b')')
        || ch1 == i32::from(b'~')
        || ch1 == i32::from(b'&')
        || ch1 == i32::from(b'|')
        || ch1 == i32::from(b',')
    {
        OPERATOR_1CHAR
    } else if (ch1 == ch2) && (ch1 == i32::from(b'<') || ch1 == i32::from(b'>')) {
        OPERATOR_2CHAR
    } else {
        NO_OPERATOR
    }
}

/// `IsBin`.
fn is_bin(ch: i32) -> bool {
    (ch == i32::from(b'0')) || (ch == i32::from(b'1'))
}

/// `IsDoxygenChar`.
fn is_doxygen_char(ch: i32) -> bool {
    is_upper_or_lower_case(ch)
        || (ch == i32::from(b'$'))
        || (ch == i32::from(b'['))
        || (ch == i32::from(b']'))
        || (ch == i32::from(b'{'))
        || (ch == i32::from(b'}'))
}

pub struct LexerA68k {
    keywords: Vec<WordList>,
}

impl Default for LexerA68k {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerA68k {
    pub fn new() -> Self {
        Self {
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseA68kDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Used to buffer a string to compare it against keyword lists.
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // A style always terminates at the end of a line.
            if sc.at_line_start {
                sc.set_state(SCE_A68K_DEFAULT);
            }

            // If we are not in "default style", check if the style
            // continues. In this case, we just have to loop.
            if sc.state != SCE_A68K_DEFAULT {
                let continues = ((sc.state == SCE_A68K_NUMBER_DEC) && is_a_digit(sc.ch))
                    || ((sc.state == SCE_A68K_NUMBER_BIN) && is_bin(sc.ch))
                    || ((sc.state == SCE_A68K_NUMBER_HEX) && is_a_hex_digit(sc.ch))
                    || ((sc.state == SCE_A68K_MACRO_ARG) && is_a_digit(sc.ch))
                    || ((sc.state == SCE_A68K_STRING1) && (sc.ch != i32::from(b'\'')))
                    || ((sc.state == SCE_A68K_STRING2) && (sc.ch != i32::from(b'"')))
                    || ((sc.state == SCE_A68K_MACRO_DECLARATION) && is_identifier_char(sc.ch))
                    || ((sc.state == SCE_A68K_IDENTIFIER) && is_identifier_char(sc.ch))
                    || ((sc.state == SCE_A68K_LABEL) && is_identifier_char(sc.ch))
                    || ((sc.state == SCE_A68K_COMMENT_DOXYGEN) && is_doxygen_char(sc.ch))
                    || ((sc.state == SCE_A68K_COMMENT_SPECIAL) && is_upper_or_lower_case(sc.ch))
                    || ((sc.state == SCE_A68K_COMMENT)
                        && !is_upper_or_lower_case(sc.ch)
                        && (sc.ch != i32::from(b'\\')));
                if continues {
                    sc.forward();
                    continue;
                }

                // Check if the current state terminates.
                // Strings: include terminal ' or " by skipping it.
                if (sc.state == SCE_A68K_STRING1) || (sc.state == SCE_A68K_STRING2) {
                    sc.forward();
                } else if (sc.state == SCE_A68K_MACRO_DECLARATION)
                    && (sc.ch_prev == i32::from(b':'))
                {
                    // If a macro declaration was terminated with ':', it was
                    // a label.
                    sc.change_state(SCE_A68K_LABEL);
                } else if sc.state == SCE_A68K_COMMENT_DOXYGEN {
                    // If it wasn't a Doxygen keyword, change to normal comment
                    let buffer = sc.get_current_string(crate::style_context::Transform::None);
                    if !self.keywords[5].in_list(&buffer) {
                        sc.change_state(SCE_A68K_COMMENT);
                    }
                    sc.set_state(SCE_A68K_COMMENT);
                    sc.forward();
                    continue;
                } else if sc.state == SCE_A68K_COMMENT_SPECIAL {
                    // If it wasn't an Alert, change to normal comment
                    let buffer = sc.get_current_string(crate::style_context::Transform::None);
                    if !self.keywords[4].in_list(&buffer) {
                        sc.change_state(SCE_A68K_COMMENT);
                    }
                    // Reset style to normal comment, or to Doxygen keyword if
                    // it begins with '\'
                    if sc.ch == i32::from(b'\\') {
                        sc.set_state(SCE_A68K_COMMENT_DOXYGEN);
                    } else {
                        sc.set_state(SCE_A68K_COMMENT);
                    }
                    sc.forward();
                    continue;
                } else if sc.state == SCE_A68K_COMMENT {
                    // If we are in a comment, it's a Doxygen keyword or an Alert
                    if sc.ch == i32::from(b'\\') {
                        sc.set_state(SCE_A68K_COMMENT_DOXYGEN);
                    } else {
                        sc.set_state(SCE_A68K_COMMENT_SPECIAL);
                    }
                    sc.forward();
                    continue;
                } else if (sc.state == SCE_A68K_IDENTIFIER) && !is_identifier_char(sc.ch) {
                    // End of an identifier: colourise if it was a keyword.
                    let buffer = sc.get_current_string(crate::style_context::Transform::Lower);
                    if self.keywords[0].in_list(&buffer) {
                        sc.change_state(SCE_A68K_CPUINSTRUCTION);
                    } else if self.keywords[3].in_list(&buffer) {
                        sc.change_state(SCE_A68K_EXTINSTRUCTION);
                    } else if self.keywords[1].in_list(&buffer) {
                        sc.change_state(SCE_A68K_REGISTER);
                    } else if self.keywords[2].in_list(&buffer) {
                        sc.change_state(SCE_A68K_DIRECTIVE);
                    }
                }

                // All special contexts are now handled. Come back to default.
                sc.set_state(SCE_A68K_DEFAULT);
            }

            // Check if we must enter a new state.
            // Something which begins at the beginning of a line, and with
            // '\' + an identifier start char is a local label.
            if sc.at_line_start
                && (sc.ch < 0x80)
                && is_identifier_start(sc.ch_next)
                && (sc.ch == i32::from(b'\\'))
            {
                sc.set_state(SCE_A68K_LABEL);
            }

            // '\\@' + identifier start: macro local label.
            if sc.at_line_start
                && (sc.ch < 0x80)
                && (sc.ch == i32::from(b'\\'))
                && (sc.ch_next == i32::from(b'\\'))
            {
                sc.forward_by(2);
                if (sc.ch == i32::from(b'@')) && is_identifier_start(sc.ch_next) {
                    sc.change_state(SCE_A68K_LABEL);
                    sc.set_state(SCE_A68K_LABEL);
                }
            }

            // Label and macro identifiers start at the beginning of a line.
            if sc.at_line_start && (sc.ch < 0x80) && is_identifier_start(sc.ch) {
                sc.set_state(SCE_A68K_MACRO_DECLARATION);
            } else if (sc.ch < 0x80) && (sc.ch == i32::from(b';')) {
                // Alert in a comment; toggled to normal comment if it doesn't
                // match an alert word.
                sc.set_state(SCE_A68K_COMMENT);
            } else if (sc.ch < 0x80) && is_a_digit(sc.ch) {
                // Decimal numbers have no prefix.
                sc.set_state(SCE_A68K_NUMBER_DEC);
            } else if (sc.ch < 0x80) && (sc.ch == i32::from(b'%')) {
                // Binary numbers are prefixed with '%'
                sc.set_state(SCE_A68K_NUMBER_BIN);
            } else if (sc.ch < 0x80) && (sc.ch == i32::from(b'$')) {
                // Hexadecimal numbers are prefixed with '$'
                sc.set_state(SCE_A68K_NUMBER_HEX);
            } else if (sc.ch < 0x80) && (sc.ch == i32::from(b'\'')) {
                // String (single-quoted)
                sc.set_state(SCE_A68K_STRING1);
            } else if (sc.ch < 0x80) && (sc.ch == i32::from(b'"')) {
                // String (double-quoted)
                sc.set_state(SCE_A68K_STRING2);
            } else if (sc.ch < 0x80) && (sc.ch == i32::from(b'\\')) && (is_a_digit(sc.ch_next)) {
                // Replacement symbols in macro are prefixed with '\'
                sc.set_state(SCE_A68K_MACRO_ARG);
            } else if (sc.ch < 0x80) && is_identifier_start(sc.ch) {
                // An identifier: constant, label, etc...
                sc.set_state(SCE_A68K_IDENTIFIER);
            } else {
                // Check if current char is an operator
                let op_type = if sc.ch < 0x80 {
                    get_operator_type(sc.ch, sc.ch_next)
                } else {
                    NO_OPERATOR
                };
                if op_type != NO_OPERATOR {
                    sc.set_state(SCE_A68K_OPERATOR);
                    if op_type == OPERATOR_2CHAR {
                        // Check if the operator is 2 bytes long (>> or <<)
                        sc.forward_set_state(SCE_A68K_OPERATOR);
                    }
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerA68k {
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
        crate::option_set::join_word_list_descriptions(A68K_WORD_LISTS)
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
        "a68k".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_A68K
    }
}

/// Module descriptor for the `a68k` lexer.
pub static LM_A68K: LexerModule = LexerModule {
    language: SCLEX_A68K,
    language_name: "a68k",
    word_list_descriptions: Some(A68K_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerA68k::new()),
};

// Keep the helper referenced for parity with the C++ include set.
const _: fn(i32) -> bool = is_ascii_char;
