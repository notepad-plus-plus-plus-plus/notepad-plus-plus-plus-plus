//! Lexer for Objective Caml (and its Standard ML '97 mode).
//!
//! Port of Lexilla's `lexers/LexCaml.cxx`: `state2`/`advance`/`chColor`
//! scanning machinery, type-var `` ` `` tag names, `#` line directives,
//! based numbers via the `baseT` table with the SML `w` word indicator,
//! char literals with the maybe-identifier fallback, `(...)` `(...*)`
//! nested comments with the `(*)` corner handled by mutating the current
//! char, the `lexer.caml.magic` read-only comment switch riding the
//! high style bit, SML `\"`-escaped embedded whitespace (the WHITE
//! state with its backtrack-to-literal-type) and the `()`/`[]`/`_`
//! special-case keywords.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_upper_or_lower_case, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const CAML_WORD_LIST_DESC: &[&str] = &["Keywords", "Keywords2", "Keywords3"];

/// `iscaml`.
fn iscaml(c: i32) -> bool {
    is_alpha_numeric(c) || c == i32::from(b'_')
}

/// `iscamlf`.
fn iscamlf(c: i32) -> bool {
    is_upper_or_lower_case(c) || c == i32::from(b'_')
}

/// `baseT`: base by letter index (`a`..`x`); `b`=2, `o`=8, `x`=16.
const BASE_T: [i32; 24] = [
    0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, /* A - L */
    0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 16, /* M - X */
];

/// `strchr(set, ch) != nullptr`.
fn strchr_match(set: &[u8], ch: i32) -> bool {
    set.contains(&(ch as u8))
}

/// `IsADigit(ch, base)`.
fn is_a_digit_base(ch: i32, base: i32) -> bool {
    const DIGITS: i32 = 10;
    if base <= DIGITS {
        return (ch >= i32::from(b'0')) && (ch < i32::from(b'0') + base);
    }
    (ch >= i32::from(b'0') && ch <= i32::from(b'9'))
        || (ch >= i32::from(b'A') && ch < i32::from(b'A') + base - DIGITS)
        || (ch >= i32::from(b'a') && ch < i32::from(b'a') + base - DIGITS)
}

pub struct LexerCaml {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerCaml {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCaml {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseCamlDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // initialize styler
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut ch_token: usize = 0;
        let mut ch_base: i32 = 0;
        let mut ch_lit: i32 = 0;
        let is_sml = self.keywords[0].in_list_str("andalso");
        let use_magic = self.props.get_int("lexer.caml.magic", 0);

        // set up [initial] state info (terminating states that shouldn't "bleed")
        let state_ = sc.state & 0x0f;
        if state_ <= SCE_CAML_CHAR || (is_sml && state_ == SCE_CAML_STRING) {
            sc.state = SCE_CAML_DEFAULT;
        }
        let mut nesting: i32 = if state_ >= SCE_CAML_COMMENT {
            state_ - SCE_CAML_COMMENT
        } else {
            0
        };

        // foreach char in range...
        while sc.more() {
            // set up [per-char] state info
            let mut state2: i32 = -1; // (ASSUME no state change)
            let mut ch_color: isize = sc.current_pos as isize - 1; // (ASSUME standard coloring range)
            let mut advance = true; // (ASSUME scanner "eats" 1 char)

            // step state machine
            match sc.state & 0x0f {
                SCE_CAML_DEFAULT => {
                    ch_token = sc.current_pos; // save [possible] token start (JIC)
                    // it's wide open; what do we have?
                    if iscamlf(sc.ch) {
                        state2 = SCE_CAML_IDENTIFIER;
                    } else if !is_sml && sc.matches_char(b'`') && iscamlf(sc.ch_next) {
                        state2 = SCE_CAML_TAGNAME;
                    } else if !is_sml && sc.matches_char(b'#') && is_a_digit(sc.ch_next) {
                        state2 = SCE_CAML_LINENUM;
                    } else if is_a_digit(sc.ch) {
                        // it's a number, assume base 10
                        state2 = SCE_CAML_NUMBER;
                        ch_base = 10;
                        if sc.matches_char(b'0') {
                            // there MAY be a base specified...
                            let mut base_c: &[u8] = b"bBoOxX";
                            if is_sml {
                                if sc.ch_next == i32::from(b'w') {
                                    // (consume SML "word" indicator)
                                    sc.forward();
                                }
                                base_c = b"x";
                            }
                            // ... change to specified base AS REQUIRED
                            if base_c.contains(&(sc.ch_next as u8)) {
                                let index = make_lower_case(sc.ch_next) - i32::from(b'a');
                                if (index as usize) < BASE_T.len() {
                                    ch_base = BASE_T[index as usize];
                                    sc.forward();
                                }
                            }
                        }
                    } else if !is_sml && sc.matches_char(b'\'') {
                        // (Caml char literal?)
                        state2 = SCE_CAML_CHAR;
                        ch_lit = 0;
                    } else if is_sml && sc.matches2(b'#', b'"') {
                        // (SML char literal?)
                        state2 = SCE_CAML_CHAR;
                        sc.forward();
                    } else if sc.matches_char(b'"') {
                        state2 = SCE_CAML_STRING;
                    } else if sc.matches2(b'(', b'*') {
                        state2 = SCE_CAML_COMMENT;
                        sc.forward();
                        // (*)...
                        sc.ch = i32::from(b' ');
                    } else if strchr_match(b"!?~=<>@^|&+-*/$%()[]{};,:.#", sc.ch)
                        || (is_sml && (sc.matches_char(b'\\') || sc.matches_char(b'`')))
                    {
                        state2 = SCE_CAML_OPERATOR;
                    }
                }

                SCE_CAML_IDENTIFIER => {
                    // [try to] interpret as [additional] identifier char
                    if !(iscaml(sc.ch) || sc.matches_char(b'\'')) {
                        let n = sc.current_pos as isize - ch_token as isize;
                        if n < 24 {
                            // length is believable as keyword, [re-]construct token
                            let mut t = [0u8; 24];
                            let mut i = -n;
                            while i < 0 {
                                t[(n + i) as usize] = sc.get_relative(i, b'\0') as u8;
                                i += 1;
                            }
                            let len = n as usize;
                            // special-case "_" token as KEYWORD
                            if (n == 1 && sc.ch_prev == i32::from(b'_'))
                                || self.keywords[0].in_list(&t[..len])
                            {
                                sc.change_state(SCE_CAML_KEYWORD);
                            } else if self.keywords[1].in_list(&t[..len]) {
                                sc.change_state(SCE_CAML_KEYWORD2);
                            } else if self.keywords[2].in_list(&t[..len]) {
                                sc.change_state(SCE_CAML_KEYWORD3);
                            }
                        }
                        state2 = SCE_CAML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_CAML_TAGNAME => {
                    // [try to] interpret as [additional] tagname char
                    if !(iscaml(sc.ch) || sc.matches_char(b'\'')) {
                        state2 = SCE_CAML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_CAML_LINENUM => {
                    // [try to] interpret as [additional] linenum directive char
                    if !is_a_digit(sc.ch) {
                        state2 = SCE_CAML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_CAML_OPERATOR => {
                    // [try to] interpret as [additional] operator char
                    let close_set: &[u8] = b")]};,'\"#";
                    let in_close_set = strchr_match(close_set, sc.ch);
                    if iscaml(sc.ch)
                        || is_a_space(sc.ch)
                        || in_close_set
                        || (!is_sml && sc.matches_char(b'`'))
                        || (!strchr_match(b"!$%&*+-./:<=>?@^|~", sc.ch)
                            && !(is_sml && (sc.matches_char(b'\\') || sc.matches_char(b'`'))))
                    {
                        // check for INCLUSIVE termination
                        if in_close_set && strchr_match(b")]};,", sc.ch) {
                            if (sc.matches_char(b')') && sc.ch_prev == i32::from(b'('))
                                || (sc.matches_char(b']') && sc.ch_prev == i32::from(b'['))
                            {
                                // special-case "()" and "[]" tokens as KEYWORDS
                                sc.change_state(SCE_CAML_KEYWORD);
                            }
                            ch_color += 1;
                        } else {
                            advance = false;
                        }
                        state2 = SCE_CAML_DEFAULT;
                    }
                }

                SCE_CAML_NUMBER => {
                    // [try to] interpret as [additional] numeric literal char
                    if (!is_sml && sc.matches_char(b'_')) || is_a_digit_base(sc.ch, ch_base) {
                        // still inside the literal
                    } else if !is_sml
                        && (sc.matches_char(b'l') || sc.matches_char(b'L') || sc.matches_char(b'n'))
                        && (sc.ch_prev == i32::from(b'_') || is_a_digit_base(sc.ch_prev, ch_base))
                    {
                        // integer suffix
                    } else if ch_base == 10 {
                        // with a decimal point?
                        if sc.matches_char(b'.')
                            && ((!is_sml && sc.ch_prev == i32::from(b'_'))
                                || is_a_digit_base(sc.ch_prev, ch_base))
                        {
                            // still inside
                        }
                        // with an exponent? (I)
                        else if (sc.matches_char(b'e') || sc.matches_char(b'E'))
                            && ((!is_sml
                                && (sc.ch_prev == i32::from(b'.')
                                    || sc.ch_prev == i32::from(b'_')))
                                || is_a_digit_base(sc.ch_prev, ch_base))
                        {
                            // still inside
                        }
                        // with an exponent? (II)
                        else if ((!is_sml && (sc.matches_char(b'+') || sc.matches_char(b'-')))
                            || (is_sml && sc.matches_char(b'~')))
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))
                        {
                            // still inside
                        } else {
                            state2 = SCE_CAML_DEFAULT;
                            advance = false;
                        }
                    } else {
                        // it looks like we have run out of number
                        state2 = SCE_CAML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_CAML_CHAR => {
                    if !is_sml {
                        // [try to] interpret as [additional] char literal char
                        if sc.matches_char(b'\\') {
                            ch_lit = 1; // (definitely IS a char literal)
                            if sc.ch_prev == i32::from(b'\\') {
                                // (...\\')
                                sc.ch = i32::from(b' ');
                            }
                        // should we be terminating - one way or another?
                        } else if (sc.matches_char(b'\'') && sc.ch_prev != i32::from(b'\\'))
                            || sc.at_line_end
                        {
                            state2 = SCE_CAML_DEFAULT;
                            if sc.matches_char(b'\'') {
                                ch_color += 1;
                            } else {
                                sc.change_state(SCE_CAML_IDENTIFIER);
                            }
                        // ... maybe a char literal, maybe not
                        } else if ch_lit < 1 && sc.current_pos as isize - ch_token as isize >= 2 {
                            sc.change_state(SCE_CAML_IDENTIFIER);
                            advance = false;
                        }
                    } else {
                        // SML char literal (handle like string)
                        if is_sml
                            && sc.matches_char(b'\\')
                            && sc.ch_prev != i32::from(b'\\')
                            && is_a_space(sc.ch_next)
                        {
                            state2 = SCE_CAML_WHITE;
                        } else if sc.matches_char(b'\\') && sc.ch_prev == i32::from(b'\\') {
                            // (...\\")
                            sc.ch = i32::from(b' ');
                        } else if (sc.matches_char(b'"') && sc.ch_prev != i32::from(b'\\'))
                            || (is_sml && sc.at_line_end)
                        {
                            state2 = SCE_CAML_DEFAULT;
                            if sc.matches_char(b'"') {
                                ch_color += 1;
                            }
                        }
                    }
                }

                SCE_CAML_STRING => {
                    // [try to] interpret as [additional] [SML char/] string literal char
                    if is_sml
                        && sc.matches_char(b'\\')
                        && sc.ch_prev != i32::from(b'\\')
                        && is_a_space(sc.ch_next)
                    {
                        state2 = SCE_CAML_WHITE;
                    } else if sc.matches_char(b'\\') && sc.ch_prev == i32::from(b'\\') {
                        // (...\\")
                        sc.ch = i32::from(b' ');
                    } else if (sc.matches_char(b'"') && sc.ch_prev != i32::from(b'\\'))
                        || (is_sml && sc.at_line_end)
                    {
                        state2 = SCE_CAML_DEFAULT;
                        if sc.matches_char(b'"') {
                            ch_color += 1;
                        }
                    }
                }

                SCE_CAML_WHITE => {
                    // [try to] interpret as [additional] SML embedded whitespace char
                    if sc.matches_char(b'\\') {
                        // style this puppy NOW...
                        state2 = SCE_CAML_STRING;
                        // (...\")
                        sc.ch = i32::from(b' ');
                        ch_color += 1;
                        sc.styler.colour_to(ch_color as usize, SCE_CAML_WHITE);
                        sc.styler.flush();
                        // ... then backtrack to determine original SML literal type
                        let mut p = ch_color - 2;
                        while p >= 0 && i32::from(sc.styler.style_at(p)) == SCE_CAML_WHITE {
                            p -= 1;
                        }
                        if p >= 0 {
                            state2 = i32::from(sc.styler.style_at(p));
                        }
                        // take care of state change NOW
                        sc.change_state(state2);
                        state2 = -1;
                    }
                }

                SCE_CAML_COMMENT | SCE_CAML_COMMENT1 | SCE_CAML_COMMENT2 | SCE_CAML_COMMENT3 => {
                    // we're IN a comment - does this start a NESTED comment?
                    if sc.matches2(b'(', b'*') {
                        state2 = sc.state + 1;
                        ch_token = sc.current_pos;
                        sc.forward();
                        // (*)
                        sc.ch = i32::from(b' ');
                        nesting += 1;
                    // [try to] interpret as [additional] comment char
                    } else if sc.matches_char(b')') && sc.ch_prev == i32::from(b'*') {
                        if nesting != 0 {
                            state2 = (sc.state & 0x0f) - 1;
                            ch_token = 0;
                            nesting -= 1;
                        } else {
                            state2 = SCE_CAML_DEFAULT;
                        }
                        ch_color += 1;
                    // enable "magic" (read-only) comment AS REQUIRED
                    } else if use_magic != 0
                        && sc.current_pos as isize - ch_token as isize == 4
                        && sc.matches_char(b'c')
                        && sc.ch_prev == i32::from(b'r')
                        && sc.get_relative(-2, b'\0') == i32::from(b'@')
                    {
                        // (switch to read-only comment style)
                        sc.state |= 0x10;
                    }
                }

                _ => {}
            }

            // handle state change and char coloring AS REQUIRED
            if state2 >= 0 {
                sc.styler.colour_to(ch_color as usize, sc.state);
                sc.change_state(state2);
            }
            // move to next char UNLESS re-scanning current char
            if advance {
                sc.forward();
            }
        }

        // do any required terminal char coloring (JIC)
        sc.complete();
        sc.styler.flush();
    }
}

impl Lexer5 for LexerCaml {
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
        crate::option_set::join_word_list_descriptions(CAML_WORD_LIST_DESC)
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
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers an empty folder.
    }

    fn get_name(&mut self) -> String {
        "caml".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_CAML
    }
}

/// Module descriptor for the `caml` lexer.
pub static LM_CAML: LexerModule = LexerModule {
    language: SCLEX_CAML,
    language_name: "caml",
    word_list_descriptions: Some(CAML_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerCaml::new()),
};
