//! Lexer for OPAL (functional language similar to Haskell).
//!
//! Port of Lexilla's `lexers/LexOpal.cxx` (written by Sebastian Pipping):
//! a hand-rolled Accessor scanner (no StyleContext) that walks the document
//! with a `cur` cursor up to `one_too_much`, delegating to per-token
//! handlers. `-` only opens a comment when followed by `- ` (dash, dash,
//! space/tab); `/*` blocks, `"` strings that deny multi-line with backslash
//! parity tracking, `_`/`-`-carrying case-sensitive words classified
//! against the Keywords and Sorts lists, and the `true`/`false` boolean
//! constants. `SCE_OPAL_DEFAULT` is style 32; there is no fold function.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_ascii_char, is_lower_case, is_upper_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const OPAL_WORD_LISTS: &[&str] = &["Keywords", "Sorts"];

/// LexerSimple accepts `KEYWORDSET_MAX + 1` word list slots; the scanner
/// consults the first two.
const NUM_OPAL_WORD_LISTS: usize = 9;

/// `HandleString` — wait for the string to close; multi-line strings are
/// denied (`\015` = CR, `\012` = LF).
fn handle_string(cur: &mut usize, one_too_much: usize, styler: &mut LexAccessor<'_>) -> bool {
    // Wait for string to close
    let mut even_backslash_count = true; // Without gaps in between
    *cur += 1; // Skip initial quote
    loop {
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_STRING);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if (ch == b'\r') || (ch == b'\n') {
            // Deny multi-line strings
            styler.colour_to(*cur - 1, SCE_OPAL_STRING);
            styler.start_segment(*cur);
            return true;
        } else if even_backslash_count {
            if ch == b'"' {
                styler.colour_to(*cur, SCE_OPAL_STRING);
                *cur += 1;
                if *cur >= one_too_much {
                    return false; // STOP
                }
                styler.start_segment(*cur);
                return true;
            } else if ch == b'\\' {
                even_backslash_count = false;
            }
        } else {
            even_backslash_count = true;
        }

        *cur += 1;
    }
}

/// `HandleCommentBlock` — wait for the comment to close.
fn handle_comment_block(
    cur: &mut usize,
    one_too_much: usize,
    styler: &mut LexAccessor<'_>,
    could_fail: bool,
) -> bool {
    if could_fail {
        *cur += 1;
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if ch != b'*' {
            styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
            styler.start_segment(*cur);
            return true;
        }
    }

    // Wait for comment close
    *cur += 1;
    let mut star_found = false;
    loop {
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_COMMENT_BLOCK);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if star_found {
            if ch == b'/' {
                styler.colour_to(*cur, SCE_OPAL_COMMENT_BLOCK);
                *cur += 1;
                if *cur >= one_too_much {
                    return false; // STOP
                }
                styler.start_segment(*cur);
                return true;
            } else if ch != b'*' {
                star_found = false;
            }
        } else if ch == b'*' {
            star_found = true;
        }
        *cur += 1;
    }
}

/// `HandleCommentLine` — `-- ` comments; wait for the end of line.
fn handle_comment_line(
    cur: &mut usize,
    one_too_much: usize,
    styler: &mut LexAccessor<'_>,
    could_fail: bool,
) -> bool {
    if could_fail {
        *cur += 1;
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if ch != b'-' {
            styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
            styler.start_segment(*cur);
            return true;
        }

        *cur += 1;
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if (ch != b' ') && (ch != b'\t') {
            styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
            styler.start_segment(*cur);
            return true;
        }
    }

    // Wait for end of line
    let mut fifteen_found = false;

    loop {
        *cur += 1;

        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_COMMENT_LINE);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if fifteen_found {
            // The CR has been consumed; rewind so the line ending is
            // re-processed by the main loop.
            *cur -= 1;
            styler.colour_to(*cur - 1, SCE_OPAL_COMMENT_LINE);
            styler.start_segment(*cur);
            return true;
        } else if ch == b'\r' {
            fifteen_found = true;
        } else if ch == b'\n' {
            // One newline on Linux (012)
            styler.colour_to(*cur - 1, SCE_OPAL_COMMENT_LINE);
            styler.start_segment(*cur);
            return true;
        }
    }
}

/// `HandlePar` — brackets.
fn handle_par(cur: &mut usize, styler: &mut LexAccessor<'_>) -> bool {
    styler.colour_to(*cur, SCE_OPAL_PAR);

    *cur += 1;

    styler.start_segment(*cur);
    true
}

/// `HandleSpace` — whitespace runs.
fn handle_space(cur: &mut usize, one_too_much: usize, styler: &mut LexAccessor<'_>) -> bool {
    *cur += 1;
    loop {
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_SPACE);
            return false;
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if crate::AnyOf!(ch, b' ', b'\t', b'\r', b'\n') {
            *cur += 1;
        } else {
            styler.colour_to(*cur - 1, SCE_OPAL_SPACE);
            styler.start_segment(*cur);
            return true;
        }
    }
}

/// `HandleInteger` — decimal digits.
fn handle_integer(cur: &mut usize, one_too_much: usize, styler: &mut LexAccessor<'_>) -> bool {
    loop {
        *cur += 1;
        if *cur >= one_too_much {
            styler.colour_to(*cur - 1, SCE_OPAL_INTEGER);
            return false; // STOP
        }

        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if !(is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch))) {
            styler.colour_to(*cur - 1, SCE_OPAL_INTEGER);
            styler.start_segment(*cur);
            return true;
        }
    }
}

/// `HandleWord` — keyword / sort / bool-const / default classification.
fn handle_word(
    cur: &mut usize,
    one_too_much: usize,
    keywords: &WordList,
    classwords: &WordList,
    styler: &mut LexAccessor<'_>,
) -> bool {
    let beg = *cur;

    *cur += 1;
    loop {
        let ch = styler.safe_get_char_at(*cur as isize, b' ');
        if (ch != b'_')
            && (ch != b'-')
            && !(is_ascii_char(i32::from(ch))
                && (is_lower_case(i32::from(ch))
                    || is_upper_case(i32::from(ch))
                    || is_a_digit(i32::from(ch))))
        {
            break;
        }

        *cur += 1;
        if *cur >= one_too_much {
            break;
        }
    }

    let ide = styler.get_range(beg as isize, *cur as isize);

    let style = if keywords.in_list(&ide) {
        // Keyword
        SCE_OPAL_KEYWORD
    } else if classwords.in_list(&ide) {
        // Sort
        SCE_OPAL_SORT
    } else if ide == b"true" || ide == b"false" {
        // Bool const
        SCE_OPAL_BOOL_CONST
    } else {
        // Unknown keyword
        SCE_OPAL_DEFAULT
    };

    styler.colour_to(*cur - 1, style);
    if *cur >= one_too_much {
        false // STOP
    } else {
        styler.start_segment(*cur);
        true
    }
}

/// `HandleSkip`.
fn handle_skip(cur: &mut usize, one_too_much: usize, styler: &mut LexAccessor<'_>) -> bool {
    *cur += 1;
    styler.colour_to(*cur - 1, SCE_OPAL_DEFAULT);
    if *cur >= one_too_much {
        false // STOP
    } else {
        styler.start_segment(*cur);
        true
    }
}

pub struct LexerOpal {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerOpal {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerOpal {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_OPAL_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseOpalDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let mut cur = start_pos;
        let one_too_much = start_pos.wrapping_add(length as usize);

        let mut state = init_style;

        loop {
            match state {
                SCE_OPAL_KEYWORD | SCE_OPAL_SORT => {
                    if !handle_word(
                        &mut cur,
                        one_too_much,
                        &self.keywords[0],
                        &self.keywords[1],
                        &mut styler,
                    ) {
                        break;
                    }
                    state = SCE_OPAL_DEFAULT;
                }
                SCE_OPAL_INTEGER => {
                    if !handle_integer(&mut cur, one_too_much, &mut styler) {
                        break;
                    }
                    state = SCE_OPAL_DEFAULT;
                }
                SCE_OPAL_COMMENT_BLOCK => {
                    if !handle_comment_block(&mut cur, one_too_much, &mut styler, false) {
                        break;
                    }
                    state = SCE_OPAL_DEFAULT;
                }
                SCE_OPAL_COMMENT_LINE => {
                    if !handle_comment_line(&mut cur, one_too_much, &mut styler, false) {
                        break;
                    }
                    state = SCE_OPAL_DEFAULT;
                }
                SCE_OPAL_STRING => {
                    if !handle_string(&mut cur, one_too_much, &mut styler) {
                        break;
                    }
                    state = SCE_OPAL_DEFAULT;
                }
                _ => {
                    // SCE_OPAL_DEFAULT:
                    let ch = styler.safe_get_char_at(cur as isize, b' ');

                    match ch {
                        // String
                        b'"' => {
                            if !handle_string(&mut cur, one_too_much, &mut styler) {
                                break;
                            }
                        }

                        // Comment block
                        b'/' => {
                            if !handle_comment_block(&mut cur, one_too_much, &mut styler, true) {
                                break;
                            }
                        }

                        // Comment line
                        b'-' => {
                            if !handle_comment_line(&mut cur, one_too_much, &mut styler, true) {
                                break;
                            }
                        }

                        // Par
                        b'(' | b')' | b'[' | b']' | b'{' | b'}' => {
                            if !handle_par(&mut cur, &mut styler) {
                                break;
                            }
                        }

                        // Whitespace
                        b' ' | b'\t' | b'\r' | b'\n' => {
                            if !handle_space(&mut cur, one_too_much, &mut styler) {
                                break;
                            }
                        }

                        _ => {
                            // Integer
                            if is_ascii_char(i32::from(ch)) && is_a_digit(i32::from(ch)) {
                                if !handle_integer(&mut cur, one_too_much, &mut styler) {
                                    break;
                                }
                            }
                            // Keyword
                            else if is_ascii_char(i32::from(ch))
                                && (is_lower_case(i32::from(ch)) || is_upper_case(i32::from(ch)))
                            {
                                if !handle_word(
                                    &mut cur,
                                    one_too_much,
                                    &self.keywords[0],
                                    &self.keywords[1],
                                    &mut styler,
                                ) {
                                    break;
                                }
                            }
                            // Skip
                            else if !handle_skip(&mut cur, one_too_much, &mut styler) {
                                break;
                            }
                        }
                    }
                }
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerOpal {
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

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(OPAL_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_OPAL_WORD_LISTS {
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
        "opal".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_OPAL
    }
}

/// Module descriptor for the `opal` lexer.
pub static LM_OPAL: LexerModule = LexerModule {
    language: SCLEX_OPAL,
    language_name: "opal",
    word_list_descriptions: Some(OPAL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerOpal::new()),
};
