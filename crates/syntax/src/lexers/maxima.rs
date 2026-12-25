//! Lexer for Maxima.
//!
//! Port of Lexilla's `lexers/LexMaxima.cxx`: a hand-written raw-index
//! scanner — `/* */` comments (with the backtrack to the comment start
//! when resuming), operators, `$`/`;` command endings, numbers with
//! exponent signs, strings, and keyword classification where a word
//! followed by an open parenthesis is a command. The reference registers
//! no word lists and no folder.

#![allow(clippy::while_let_loop, clippy::manual_range_contains)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_ascii_char, is_lower_case, is_upper_case, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};

/// `isMaximaoperator`.
fn is_maxima_operator(ch: u8) -> bool {
    crate::AnyOf!(
        i32::from(ch),
        i32::from(b'\''),
        i32::from(b'`'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'!'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'^'),
        i32::from(b','),
        i32::from(b':'),
        i32::from(b'+'),
        i32::from(b'-')
    )
}

pub struct LexerMaxima;

impl Default for LexerMaxima {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMaxima {
    pub fn new() -> Self {
        Self
    }

    /// `ColouriseMaximaDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        last_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let length_doc = start_pos as isize + length;
        styler.start_segment(start_pos);

        let mut i = start_pos as isize;

        // If we are in the middle of a comment we go back to its start
        // before highlighting
        if last_style == SCE_MAXIMA_COMMENT {
            while i > 0
                && !((styler.safe_get_char_at(i + 1, b'\0') == b'*')
                    && (styler.safe_get_char_at(i, b'\0') == b'/'))
            {
                i -= 1;
            }
        }

        while i < length_doc {
            let mut ch = styler.safe_get_char_at(i, b'\0');
            let mut ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if styler.is_lead_byte(ch) {
                i += 1;
                continue;
            }

            // Handle comments.
            // Comments start with /* and end with */
            if ch == b'/' && ch_next == b'*' {
                i += 2;

                ch_next = styler.safe_get_char_at(i, b'\0');
                while i < length_doc {
                    ch = ch_next;
                    ch_next = styler.safe_get_char_at(i + 1, b'\0');
                    if ch == b'*' && ch_next == b'/' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                if i > length_doc {
                    i = length_doc;
                }
                i -= 1;
                styler.colour_to(i as usize, SCE_MAXIMA_COMMENT);
                i += 1;
                continue;
            }

            // Handle Operators
            if is_maxima_operator(ch) {
                styler.colour_to(i as usize, SCE_MAXIMA_OPERATOR);
                i += 1;
                continue;
            }

            // Handle command endings.
            if ch == b'$' || ch == b';' {
                styler.colour_to(i as usize, SCE_MAXIMA_COMMANDENDING);
                i += 1;
                continue;
            }

            // Handle numbers. Numbers always begin with a digit.
            if is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch)) {
                i += 1;
                while i < length_doc {
                    ch = ch_next;
                    ch_next = styler.safe_get_char_at(i + 1, b'\0');

                    if ch == b'.' {
                        i += 1;
                        continue;
                    }

                    // A "e" or similar can be followed by a "+" or a "-"
                    if (ch == b'e' || ch == b'b' || ch == b'g' || ch == b'f')
                        && (ch_next == b'+' || ch_next == b'-')
                    {
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b'\0');
                        i += 1;
                        continue;
                    }

                    if !is_ascii_char(i32::from(ch))
                        || !(is_a_digit(i32::from(ch))
                            || is_lower_case(i32::from(ch))
                            || is_upper_case(i32::from(ch)))
                    {
                        i -= 1;
                        break;
                    }
                    i += 1;
                }
                styler.colour_to(i as usize, SCE_MAXIMA_NUMBER);
                i += 1;
                continue;
            }

            // Handle strings
            if ch == b'"' {
                i += 1;
                while i < length_doc {
                    ch = ch_next;
                    ch_next = styler.safe_get_char_at(i + 1, b'\0');
                    if ch == b'\\' {
                        i += 1;
                    } else if ch == b'"' {
                        break;
                    }
                    i += 1;
                }
                styler.colour_to(i as usize, SCE_MAXIMA_STRING);
                i += 1;
                continue;
            }

            // Handle keywords. Maxima treats Non-ASCII chars as ordinary letters.
            if !is_ascii_char(i32::from(ch)) || is_upper_or_lower_case(i32::from(ch)) || ch == b'_'
            {
                let mut cmd = [0u8; 100];
                let mut cmdidx = 0usize;
                cmd[cmdidx] = ch;
                cmdidx += 1;
                i += 1;
                while i < length_doc {
                    ch = ch_next;
                    ch_next = styler.safe_get_char_at(i + 1, b'\0');
                    if ch == b'\\' {
                        if cmdidx < 99 {
                            cmd[cmdidx] = ch;
                            cmdidx += 1;
                        }
                        i += 1;
                        if cmdidx < 99 {
                            cmd[cmdidx] = ch;
                            cmdidx += 1;
                        }
                        i += 1;
                        continue;
                    }
                    if is_maxima_operator(ch)
                        || (is_ascii_char(i32::from(ch))
                            && !is_upper_or_lower_case(i32::from(ch))
                            && !is_a_digit(i32::from(ch))
                            && ch != b'_')
                    {
                        i -= 1;
                        break;
                    }
                    if cmdidx < 99 {
                        cmd[cmdidx] = ch;
                        cmdidx += 1;
                    }
                    i += 1;
                }

                let len = cmd
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(cmdidx)
                    .min(cmdidx);
                let word = String::from_utf8_lossy(&cmd[..len]).into_owned();

                // A few known keywords
                if word == "if"
                    || word == "then"
                    || word == "else"
                    || word == "thru"
                    || word == "for"
                    || word == "while"
                    || word == "do"
                {
                    styler.colour_to(i as usize, SCE_MAXIMA_COMMAND);
                    i += 1;
                    continue;
                }

                // All other keywords are functions if they are followed
                // by an opening parenthesis
                let mut next_nonwhitespace = b' ';
                let mut o = i + 1;
                while o < length_doc {
                    next_nonwhitespace = styler.safe_get_char_at(o, b'\0');
                    if !is_ascii_char(i32::from(next_nonwhitespace))
                        || !isspacechar(i32::from(next_nonwhitespace))
                    {
                        break;
                    }
                    o += 1;
                }
                if next_nonwhitespace == b'(' {
                    styler.colour_to(i as usize, SCE_MAXIMA_COMMAND);
                } else {
                    styler.colour_to(i as usize, SCE_MAXIMA_VARIABLE);
                }
                i += 1;
                continue;
            }

            styler.colour_to((i - 1) as usize, SCE_MAXIMA_UNKNOWN);
            i += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerMaxima {
    fn property_names(&mut self) -> String {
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
        String::new()
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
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
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder.
    }

    fn get_name(&mut self) -> String {
        "maxima".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MAXIMA
    }
}

/// Module descriptor for the `maxima` lexer.
pub static LM_MAXIMA: LexerModule = LexerModule {
    language: SCLEX_MAXIMA,
    language_name: "maxima",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerMaxima::new()),
};
