//! Lexer for nnCrontab files.
//!
//! Port of Lexilla's `lexers/LexCrontab.cxx`: a hand-written `ColourTo`
//! state machine (raw indices, not `StyleContext`) covering `#(…)#` task
//! markers, `\ `-escaped and `#` comments, quoted strings with embedded
//! `%ENV%` variables, `<%…%>` environment runs, keyword/section/modifier
//! classification from the buffered word, and the `i--` push-back that
//! re-examines the character that ended a word or number.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::while_let_loop
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space_or_tab, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::word_list::WordList;

const NCRONTAB_WORD_LIST_DESC: &[&str] = &[
    "Section keywords and Forth words",
    "nnCrontab keywords",
    "Modifiers",
];

pub struct LexerNncrontab {
    keywords: Vec<WordList>,
}

impl Default for LexerNncrontab {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerNncrontab {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
        }
    }

    /// `ColouriseNncrontabDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let mut state = SCE_NNCRONTAB_DEFAULT;
        let mut word_start = start_pos as isize;
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;
        // used when highliting environment variables inside quoted string:
        let mut inside_string = false;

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
                SCE_NNCRONTAB_DEFAULT => {
                    if ch == b'\n' || ch == b'\r' || ch == b'\t' || ch == b' ' {
                        // whitespace is simply ignored here...
                        styler.colour_to(i as usize, SCE_NNCRONTAB_DEFAULT);
                    } else if ch == b'#' && styler.safe_get_char_at(i + 1, b'\0') == b'(' {
                        // signals the start of a task...
                        state = SCE_NNCRONTAB_TASK;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_TASK);
                    } else if ch == b'\\'
                        && (styler.safe_get_char_at(i + 1, b'\0') == b' '
                            || styler.safe_get_char_at(i + 1, b'\0') == b'\t')
                    {
                        // signals the start of an extended comment...
                        state = SCE_NNCRONTAB_COMMENT;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_COMMENT);
                    } else if ch == b'#' {
                        // signals the start of a plain comment...
                        state = SCE_NNCRONTAB_COMMENT;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_COMMENT);
                    } else if ch == b')' && styler.safe_get_char_at(i + 1, b'\0') == b'#' {
                        // signals the end of a task...
                        state = SCE_NNCRONTAB_TASK;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_TASK);
                    } else if ch == b'"' {
                        state = SCE_NNCRONTAB_STRING;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_STRING);
                    } else if ch == b'%' {
                        // signals environment variables
                        state = SCE_NNCRONTAB_ENVIRONMENT;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_ENVIRONMENT);
                    } else if ch == b'<' && styler.safe_get_char_at(i + 1, b'\0') == b'%' {
                        // signals environment variables
                        state = SCE_NNCRONTAB_ENVIRONMENT;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_ENVIRONMENT);
                    } else if ch == b'*' {
                        // signals an asterisk
                        // no state jump necessary for this simple case...
                        styler.colour_to(i as usize, SCE_NNCRONTAB_ASTERISK);
                    } else if (is_ascii_char(i32::from(ch))
                        && is_upper_or_lower_case(i32::from(ch)))
                        || ch == b'<'
                    {
                        // signals the start of an identifier
                        state = SCE_NNCRONTAB_IDENTIFIER;
                        word_start = i;
                    } else if is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch)) {
                        // signals the start of a number
                        state = SCE_NNCRONTAB_NUMBER;
                        word_start = i;
                    } else {
                        // style it the default style..
                        styler.colour_to(i as usize, SCE_NNCRONTAB_DEFAULT);
                    }
                }

                SCE_NNCRONTAB_COMMENT => {
                    // if we find a newline here, we simply go to default
                    // state, else continue to work on it...
                    if ch == b'\n' || ch == b'\r' {
                        state = SCE_NNCRONTAB_DEFAULT;
                    } else {
                        styler.colour_to(i as usize, SCE_NNCRONTAB_COMMENT);
                    }
                }

                SCE_NNCRONTAB_TASK => {
                    // if we find a newline here, we simply go to default
                    // state, else continue to work on it...
                    if ch == b'\n' || ch == b'\r' {
                        state = SCE_NNCRONTAB_DEFAULT;
                    } else {
                        styler.colour_to(i as usize, SCE_NNCRONTAB_TASK);
                    }
                }

                SCE_NNCRONTAB_STRING => {
                    if ch == b'%' {
                        state = SCE_NNCRONTAB_ENVIRONMENT;
                        inside_string = true;
                        styler.colour_to((i - 1) as usize, SCE_NNCRONTAB_STRING);
                        // The reference `break`s out of the switch here and
                        // falls through to the loop's `i++`; a bare
                        // `continue` in this `while` loop skips the tail
                        // `i += 1` and desynchronises `i` from the byte
                        // stream (a genuine port bug, caught by the
                        // campaign's nncrontab:4 whole-vs-per-line case).
                        // The `%` itself stays unstyled here — the
                        // ENVIRONMENT state styles it on the next pass.
                    } else {
                        // if we find the end of a string char, we simply go
                        // to default state, else we're still dealing with a
                        // string
                        if (ch == b'"' && styler.safe_get_char_at(i - 1, b'\0') != b'\\')
                            || ch == b'\n'
                            || ch == b'\r'
                        {
                            state = SCE_NNCRONTAB_DEFAULT;
                        }
                        styler.colour_to(i as usize, SCE_NNCRONTAB_STRING);
                    }
                }

                SCE_NNCRONTAB_ENVIRONMENT => {
                    // if we find the end of a string char, we simply go to
                    // default state, else we're still dealing with a string
                    if ch == b'%' && inside_string {
                        state = SCE_NNCRONTAB_STRING;
                        inside_string = false;
                        // `break` in the reference, not `continue` (see the
                        // STRING state's note: `continue` skips the tail
                        // `i += 1`). The byte itself stays unstyled here —
                        // the STRING state styles it on the next pass.
                    } else if (ch == b'%' && styler.safe_get_char_at(i - 1, b'\0') != b'\\')
                        || ch == b'\n'
                        || ch == b'\r'
                        || ch == b'>'
                    {
                        state = SCE_NNCRONTAB_DEFAULT;
                        styler.colour_to(i as usize, SCE_NNCRONTAB_ENVIRONMENT);
                        // `break` in the reference, not `continue` (same
                        // desynchronisation as above).
                    } else {
                        styler.colour_to((i + 1) as usize, SCE_NNCRONTAB_ENVIRONMENT);
                    }
                }

                SCE_NNCRONTAB_IDENTIFIER => {
                    // stay in CONF_IDENTIFIER state until we find a
                    // non-alphanumeric
                    if (is_ascii_char(i32::from(ch)) && is_alpha_numeric(i32::from(ch)))
                        || ch == b'_'
                        || ch == b'-'
                        || ch == b'/'
                        || ch == b'$'
                        || ch == b'.'
                        || ch == b'<'
                        || ch == b'>'
                        || ch == b'@'
                    {
                        // the reference just appends to the heap buffer
                    } else {
                        state = SCE_NNCRONTAB_DEFAULT;
                        // reconstruct the buffered word [word_start, i)
                        let word = styler.get_range(word_start, i);

                        // check if the buffer contains a keyword, and
                        // highlight it if it is a keyword
                        if self.keywords[0].in_list(&word) {
                            styler.colour_to(i as usize, SCE_NNCRONTAB_SECTION);
                        } else if self.keywords[1].in_list(&word) {
                            styler.colour_to((i - 1) as usize, SCE_NNCRONTAB_KEYWORD);
                        } else if self.keywords[2].in_list(&word) {
                            styler.colour_to((i - 1) as usize, SCE_NNCRONTAB_MODIFIER);
                        } else {
                            styler.colour_to((i - 1) as usize, SCE_NNCRONTAB_DEFAULT);
                        }
                        // push back the faulty character
                        ch_next = ch;
                        i -= 1;
                    }
                }

                SCE_NNCRONTAB_NUMBER => {
                    // stay in CONF_NUMBER state until we find a non-numeric
                    if is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch)) {
                        // the reference just appends to the heap buffer
                    } else {
                        state = SCE_NNCRONTAB_DEFAULT;
                        // Colourize here... (normal number)
                        styler.colour_to((i - 1) as usize, SCE_NNCRONTAB_NUMBER);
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

impl Lexer5 for LexerNncrontab {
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
        crate::option_set::join_word_list_descriptions(NCRONTAB_WORD_LIST_DESC)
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

    // Upstream registers no folder for the nncrontab lexer.

    fn get_name(&mut self) -> String {
        "nncrontab".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_NNCRONTAB
    }
}

/// Module descriptor for the `nncrontab` lexer.
pub static LM_NNCRONTAB: LexerModule = LexerModule {
    language: SCLEX_NNCRONTAB,
    language_name: "nncrontab",
    word_list_descriptions: Some(NCRONTAB_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerNncrontab::new()),
};

// Reference helper (kept to document the ignored whitespace class).
const _: fn(i32) -> bool = is_a_space_or_tab;
