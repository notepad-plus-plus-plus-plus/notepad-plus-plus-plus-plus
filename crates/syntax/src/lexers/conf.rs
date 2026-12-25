//! Lexer for Apache-style configuration files.
//!
//! Port of Lexilla's `lexers/LexConf.cxx`: a hand-written `ColourTo`
//! state machine with `#` comments, `.ext` extension sections, strings
//! with backslash-escape awareness, directive/parameter keyword lists,
//! IP detection for dotted numbers, and the `i--` push-back for word and
//! number classification.

#![allow(clippy::manual_range_contains, clippy::while_let_loop)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, is_punctuation, is_upper_or_lower_case,
    isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::word_list::WordList;

const CONF_WORD_LIST_DESC: &[&str] = &["Directives", "Parameters"];

pub struct LexerConf {
    keywords: Vec<WordList>,
}

impl Default for LexerConf {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerConf {
    pub fn new() -> Self {
        Self {
            keywords: (0..2).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseConfDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut state = SCE_CONF_DEFAULT;
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;
        let mut word_start = start_pos as isize;

        // go through all provided text segment
        // using the hand-written state machine
        styler.start_at(start_pos);
        styler.start_segment(start_pos);
        let mut i = start_pos as isize;
        while i < length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b'\0');
                i += 1;
                continue;
            }
            match state {
                SCE_CONF_DEFAULT => {
                    if ch == b'\n' || ch == b'\r' || ch == b'\t' || ch == b' ' {
                        // whitespace is simply ignored here...
                        styler.colour_to(i as usize, SCE_CONF_DEFAULT);
                    } else if ch == b'#' {
                        // signals the start of a comment...
                        state = SCE_CONF_COMMENT;
                        styler.colour_to(i as usize, SCE_CONF_COMMENT);
                    } else if ch == b'.' {
                        // signals the start of a file...
                        state = SCE_CONF_EXTENSION;
                        styler.colour_to(i as usize, SCE_CONF_EXTENSION);
                    } else if ch == b'"' {
                        state = SCE_CONF_STRING;
                        styler.colour_to(i as usize, SCE_CONF_STRING);
                    } else if is_ascii_char(i32::from(ch)) && is_punctuation(i32::from(ch)) {
                        // signals an operator...
                        // no state jump necessary for this simple case...
                        styler.colour_to(i as usize, SCE_CONF_OPERATOR);
                    } else if is_ascii_char(i32::from(ch)) && is_upper_or_lower_case(i32::from(ch))
                    {
                        // signals the start of an identifier
                        state = SCE_CONF_IDENTIFIER;
                        word_start = i;
                    } else if is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch)) {
                        // signals the start of a number
                        state = SCE_CONF_NUMBER;
                        word_start = i;
                    } else {
                        // style it the default style..
                        styler.colour_to(i as usize, SCE_CONF_DEFAULT);
                    }
                }

                SCE_CONF_COMMENT => {
                    // if we find a newline here, we simply go to default
                    // state, else continue to work on it...
                    if ch == b'\n' || ch == b'\r' {
                        state = SCE_CONF_DEFAULT;
                    } else {
                        styler.colour_to(i as usize, SCE_CONF_COMMENT);
                    }
                }

                SCE_CONF_EXTENSION => {
                    // if we find a non-alphanumeric char, we simply go to
                    // default state, else we're still dealing with an
                    // extension...
                    if (is_ascii_char(i32::from(ch)) && is_alpha_numeric(i32::from(ch)))
                        || ch == b'_'
                        || ch == b'-'
                        || ch == b'$'
                        || ch == b'/'
                        || ch == b'.'
                        || ch == b'*'
                    {
                        styler.colour_to(i as usize, SCE_CONF_EXTENSION);
                    } else {
                        state = SCE_CONF_DEFAULT;
                        ch_next = ch;
                        i -= 1;
                    }
                }

                SCE_CONF_STRING => {
                    // if we find the end of a string char, we simply go to
                    // default state, else we're still dealing with a string
                    if (ch == b'"' && styler.safe_get_char_at(i - 1, b'\0') != b'\\')
                        || ch == b'\n'
                        || ch == b'\r'
                    {
                        state = SCE_CONF_DEFAULT;
                    }
                    styler.colour_to(i as usize, SCE_CONF_STRING);
                }

                SCE_CONF_IDENTIFIER => {
                    // stay in CONF_IDENTIFIER state until we find a
                    // non-alphanumeric
                    if (is_ascii_char(i32::from(ch)) && is_alpha_numeric(i32::from(ch)))
                        || ch == b'_'
                        || ch == b'-'
                        || ch == b'/'
                        || ch == b'$'
                        || ch == b'.'
                        || ch == b'*'
                    {
                        // the reference just appends to the heap buffer
                    } else {
                        state = SCE_CONF_DEFAULT;
                        // reconstruct the buffered word [word_start, i)
                        let buffer = styler.get_range_lowered(word_start, i);

                        // check if the buffer contains a keyword, and
                        // highlight it if it is a keyword
                        if self.keywords[0].in_list(&buffer) {
                            styler.colour_to((i - 1) as usize, SCE_CONF_DIRECTIVE);
                        } else if self.keywords[1].in_list(&buffer) {
                            styler.colour_to((i - 1) as usize, SCE_CONF_PARAMETER);
                        } else if buffer.contains(&b'/') || buffer.contains(&b'.') {
                            styler.colour_to((i - 1) as usize, SCE_CONF_EXTENSION);
                        } else {
                            styler.colour_to((i - 1) as usize, SCE_CONF_DEFAULT);
                        }

                        // push back the faulty character
                        ch_next = ch;
                        i -= 1;
                    }
                }

                SCE_CONF_NUMBER => {
                    // stay in CONF_NUMBER state until we find a non-numeric
                    if (is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch))) || ch == b'.' {
                        // accumulate into the (virtual) buffer
                    } else {
                        state = SCE_CONF_DEFAULT;
                        let buffer = styler.get_range(word_start, i);

                        // Colourize here...
                        if buffer.contains(&b'.') {
                            // it is an IP address...
                            styler.colour_to((i - 1) as usize, SCE_CONF_IP);
                        } else {
                            // normal number
                            styler.colour_to((i - 1) as usize, SCE_CONF_NUMBER);
                        }

                        // push back a character
                        ch_next = ch;
                        i -= 1;
                    }
                }

                _ => {}
            }
            i += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerConf {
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
        crate::option_set::join_word_list_descriptions(CONF_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < self.keywords.len() && self.keywords[n as usize].set(wl, false) {
            first_modification = 0;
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
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for the conf lexer.
    }

    fn get_name(&mut self) -> String {
        "conf".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_CONF
    }
}

/// Module descriptor for the `conf` lexer.
pub static LM_CONF: LexerModule = LexerModule {
    language: SCLEX_CONF,
    language_name: "conf",
    word_list_descriptions: Some(CONF_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerConf::new()),
};

// Reference helper kept for include parity (whitespace class of the doc).
const _: fn(i32) -> bool = isspacechar;
