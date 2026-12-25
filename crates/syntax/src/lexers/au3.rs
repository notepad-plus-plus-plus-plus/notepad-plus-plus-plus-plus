//! Lexer for AutoIt3.
//!
//! Port of Lexilla's `lexers/LexAU3.cxx`: `;` line comments and
//! `#cs`/`#comments-start` … `#ce`/`#comments-end` block comments (with the
//! `;` line-skip and comment-line takeover quirks), `$variables`, `@macros`
//! and `#` directives through keyword lists, numbers with `0x` hex and `e`
//! notation plus the double-decimal fallback to default, `#include <…>`
//! angle-bracket strings, COM object member access after `.`, send-key
//! highlighting inside strings (single-character `{x}` keys, word-list
//! lookups, `{key count}`/`{key down}`/`{key up}` second parameters and
//! re-entry after a closing brace), `_` continuation lines (the colouriser
//! backtracks to the first non-continuation line) and the last-word fix-up
//! after the loop. The folder counts the first word of each line (`if` only
//! with a trailing `then`, `select`/`switch` double folds, `case`/`else`/
//! `elseif` end-side adjustments, `#region`/`#endregion`), folds comment and
//! preprocessor runs, and honours `fold.comment` (mode 2 folds keyword
//! blocks inside comment blocks), `fold.preprocessor` and `fold.compact`.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, isspacechar, make_lower_case, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const AU3_WORD_LISTS: &[&str] = &[
    "#autoit keywords",
    "#autoit functions",
    "#autoit macros",
    "#autoit Sent keys",
    "#autoit Pre-processors",
    "#autoit Special",
    "#autoit Expand",
    "#autoit UDF",
];

/// Number of word list slots accepted by `LexerBase` (`KEYWORDSET_MAX + 1`);
/// the reference reads the first eight of them.
const NUM_AU3_WORD_LISTS: usize = 9;

/// The NUL-terminated prefix of a fixed-size C buffer.
fn c_str(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

/// `IsTypeCharacter`.
fn is_type_character(ch: i32) -> bool {
    ch == i32::from(b'$')
}

/// `IsAWordChar`.
fn is_a_word_char_au3(ch: i32) -> bool {
    (ch < 0x80) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsAWordStart`.
fn is_a_word_start_au3(ch: i32) -> bool {
    (ch < 0x80)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'_')
            || ch == i32::from(b'@')
            || ch == i32::from(b'#')
            || ch == i32::from(b'$')
            || ch == i32::from(b'.'))
}

/// `IsAOperator`.
fn is_an_au3_operator(ch: i32) -> bool {
    if is_ascii_char(ch) && is_alpha_numeric(ch) {
        return false;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'+'),
        i32::from(b'-'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'&'),
        i32::from(b'^'),
        i32::from(b'='),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b',')
    )
}

/// `GetSendKey`: splits the portion before and after the space(s) of a
/// send key, returns `{key}` in `sz_key` and reports whether the second
/// portion is invalid (the C++ return value, 1 = bad).
fn get_send_key(sz_line: &[u8], sz_key: &mut [u8; 100]) -> i32 {
    let mut n_flag = 0;
    let mut n_start_found = 0;
    let mut n_key_pos = 0usize;
    let mut n_spec_pos = 0usize;
    let mut n_spec_num = 1;
    let mut sz_special = [0u8; 100];

    for &c_temp in sz_line {
        if c_temp == 0 {
            break;
        }
        // skip leading Ctrl/Shift/Alt state
        if c_temp == b'{' {
            n_start_found = 1;
        }
        if n_start_found == 1 {
            if c_temp == b' ' && n_flag == 0 {
                // get the stuff till first space
                n_flag = 1;
                // Add } to the end of the first bit for table lookup later.
                if n_key_pos < sz_key.len() {
                    sz_key[n_key_pos] = b'}';
                    n_key_pos += 1;
                }
            } else if c_temp == b' ' {
                // skip other spaces
            } else if n_flag == 0 {
                // save first portion into var till space or } is hit
                if n_key_pos < sz_key.len() {
                    sz_key[n_key_pos] = c_temp;
                    n_key_pos += 1;
                }
            } else if n_flag == 1 && c_temp != b'}' {
                // Save second portion into var...
                if n_spec_pos < sz_special.len() {
                    sz_special[n_spec_pos] = c_temp;
                    n_spec_pos += 1;
                }
                // check if Second portion is all numbers for repeat function
                if !is_a_digit(i32::from(c_temp)) {
                    n_spec_num = 0;
                }
            }
        }
    }

    if n_key_pos < sz_key.len() {
        sz_key[n_key_pos] = 0;
    }
    if n_spec_pos < sz_special.len() {
        sz_special[n_spec_pos] = 0;
    }

    // Check if the second portion is either a number or one of these keywords
    let special = c_str(&sz_special);
    if special == b"down"
        || special == b"up"
        || special == b"on"
        || special == b"off"
        || special == b"toggle"
        || n_spec_num == 1
    {
        n_flag = 0;
    } else {
        n_flag = 1;
    }
    n_flag // 1 is bad, 0 is good
}

/// `IsContinuationLine`: whether the last non-space character of the line is
/// `_`, checking the style of the line's first character only (reference
/// behaviour: `nsPos` never advances).
fn is_continuation_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let ns_pos = styler.line_start(line);
    let mut ne_pos = styler.line_start(line + 1) - 2;
    while ns_pos < ne_pos {
        let stylech = i32::from(styler.style_at(ns_pos));
        if stylech != SCE_AU3_COMMENT {
            let ch = styler.safe_get_char_at(ne_pos, b' ');
            if !isspacechar(i32::from(ch)) {
                return ch == b'_';
            }
        }
        ne_pos -= 1; // skip to next char
    }
    false
}

/// `GetStyleFirstWord`: style of the first non-space character of the line.
fn get_style_first_word(line: SciPosition, styler: &mut LexAccessor<'_>) -> i32 {
    let mut ns_pos = styler.line_start(line);
    let ne_pos = styler.line_start(line + 1) - 1;
    while isspacechar(i32::from(styler.safe_get_char_at(ns_pos, b' '))) && ns_pos < ne_pos {
        ns_pos += 1;
    }
    i32::from(styler.style_at(ns_pos))
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_AU3_COMMENT || style == SCE_AU3_COMMENTBLOCK
}

/// Scan of the current segment deciding whether a send-key start is valid
/// (the `nState` walk of `SCE_AU3_SENT`).
fn send_key_start_scan(s: &[u8]) -> i32 {
    let mut n_pos = 0usize;
    let mut n_state = 1;
    while n_state != 2 && n_pos < s.len() && s[n_pos] != 0 {
        let c_temp = s[n_pos];
        if c_temp == b'{' && n_state == 1 {
            n_state = 2;
        }
        if n_state == 1 && !(c_temp == b'+' || c_temp == b'!' || c_temp == b'^' || c_temp == b'#') {
            n_state = 0;
        }
        n_pos += 1;
    }
    n_state
}

pub struct LexerAu3 {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAu3 {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAu3 {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_AU3_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseAU3Doc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        mut length: isize,
        mut init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start_pos;
        let s_start_pos = start_pos;

        // find the first previous line without continuation character at the end
        let mut line_current = styler.get_line(start_pos as SciPosition);
        // When not inside a Block comment: find first line without _
        if init_style != SCE_AU3_COMMENTBLOCK {
            while (line_current > 0 && is_continuation_line(line_current, &mut styler))
                || (line_current > 1 && is_continuation_line(line_current - 1, &mut styler))
            {
                line_current -= 1;
                start_pos = styler.line_start(line_current) as usize; // get start position
                init_style = 0; // reset the start style to 0
            }
        }
        // Set the new length to include it from the start and set the start position
        length += s_start_pos as isize - start_pos as isize;
        styler.start_at(start_pos);

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        // string indicator "=1 '=2
        let mut si: i32 = 0;
        // Numeric indicator error=9 normal=0 normal+dec=1 hex=2 Enot=3
        let mut ni: i32 = 0;
        // comment indicator 0=not linecomment(;)
        let mut ci: i32 = 0;
        let mut s_save = [0u8; 100];

        while sc.more() {
            let mut s = [0u8; 100];
            sc.get_current_lowered(&mut s);
            let s_view = c_str(&s);
            // save the total current word for eof processing
            if is_a_word_char_au3(sc.ch) || sc.ch == i32::from(b'}') {
                if s_view.len() < s_save.len() {
                    s_save[..s_view.len()].copy_from_slice(s_view);
                    s_save[s_view.len()] = 0;
                }
                let tp = c_str(&s_save).len();
                if tp < 99 {
                    s_save[tp] = make_lower_case(sc.ch) as u8;
                    s_save[tp + 1] = 0;
                }
            }

            match sc.state {
                SCE_AU3_COMMENTBLOCK => {
                    // Reset at line end
                    if sc.at_line_end {
                        ci = 0;
                        if s_view == b"#ce" || s_view == b"#comments-end" {
                            if sc.at_line_end {
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else {
                                sc.set_state(SCE_AU3_COMMENTBLOCK);
                            }
                        }
                    } else {
                        // skip rest of line when a ; is encountered
                        if sc.ch_prev == i32::from(b';') {
                            ci = 2;
                            sc.set_state(SCE_AU3_COMMENTBLOCK);
                        }
                        // skip rest of the line
                        if ci == 2 {
                            // break
                        } else {
                            // check when first character is detected on the line
                            if ci == 0 {
                                if is_a_word_start_au3(sc.ch) || is_an_au3_operator(sc.ch) {
                                    ci = 1;
                                    sc.set_state(SCE_AU3_COMMENTBLOCK);
                                }
                            } else if !(is_a_word_char_au3(sc.ch)
                                || (sc.ch == i32::from(b'-') && s_view == b"#comments"))
                            {
                                if s_view == b"#ce" || s_view == b"#comments-end" {
                                    // set to comment line for the rest of the line
                                    sc.set_state(SCE_AU3_COMMENT);
                                } else {
                                    // line doesn't begin with #CE so skip the rest of the line
                                    ci = 2;
                                }
                            }
                        }
                    }
                }

                SCE_AU3_COMMENT => {
                    if sc.at_line_end {
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_OPERATOR => {
                    // check if its a COMobject
                    if sc.ch_prev == i32::from(b'.') && is_a_word_char_au3(sc.ch) {
                        sc.set_state(SCE_AU3_COMOBJ);
                    } else {
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_SPECIAL => {
                    if sc.ch == i32::from(b';') {
                        sc.set_state(SCE_AU3_COMMENT);
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_KEYWORD => {
                    let mut keyword_done = false;
                    if !(is_a_word_char_au3(sc.ch)
                        || (sc.ch == i32::from(b'-')
                            && (s_view == b"#comments" || s_view == b"#include")))
                    {
                        if !is_type_character(sc.ch) {
                            if s_view == b"#cs" || s_view == b"#comments-start" {
                                sc.change_state(SCE_AU3_COMMENTBLOCK);
                                sc.set_state(SCE_AU3_COMMENTBLOCK);
                                keyword_done = true;
                            } else if self.keywords[0].in_list(s_view) {
                                sc.change_state(SCE_AU3_KEYWORD);
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else if self.keywords[1].in_list(s_view) {
                                sc.change_state(SCE_AU3_FUNCTION);
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else if self.keywords[2].in_list(s_view) {
                                sc.change_state(SCE_AU3_MACRO);
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else if self.keywords[4].in_list(s_view) {
                                sc.change_state(SCE_AU3_PREPROCESSOR);
                                sc.set_state(SCE_AU3_DEFAULT);
                                if s_view == b"#include" {
                                    // use to determine string start for #inlude <>
                                    si = 3;
                                }
                            } else if self.keywords[5].in_list(s_view) {
                                sc.change_state(SCE_AU3_SPECIAL);
                                sc.set_state(SCE_AU3_SPECIAL);
                            } else if self.keywords[6].in_list(s_view) && !is_an_au3_operator(sc.ch)
                            {
                                sc.change_state(SCE_AU3_EXPAND);
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else if self.keywords[7].in_list(s_view) {
                                sc.change_state(SCE_AU3_UDF);
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else if s_view == b"_" {
                                sc.change_state(SCE_AU3_OPERATOR);
                                sc.set_state(SCE_AU3_DEFAULT);
                            } else if !is_a_word_char_au3(sc.ch) {
                                sc.change_state(SCE_AU3_DEFAULT);
                                sc.set_state(SCE_AU3_DEFAULT);
                            }
                        }
                    }
                    if !keyword_done && sc.at_line_end {
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_NUMBER => {
                    // Numeric indicator error=9 normal=0 normal+dec=1 hex=2 E-not=3
                    // test for Hex notation
                    if s_view == b"0"
                        && (sc.ch == i32::from(b'x') || sc.ch == i32::from(b'X'))
                        && ni == 0
                    {
                        ni = 2;
                    } else if is_a_digit(sc.ch_prev)
                        && (sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                        && ni <= 1
                    {
                        // test for E notation
                        ni = 3;
                    } else if ni == 2
                        && crate::AnyOf!(
                            sc.ch,
                            i32::from(b'a'),
                            i32::from(b'b'),
                            i32::from(b'c'),
                            i32::from(b'd'),
                            i32::from(b'e'),
                            i32::from(b'f'),
                            i32::from(b'A'),
                            i32::from(b'B'),
                            i32::from(b'C'),
                            i32::from(b'D'),
                            i32::from(b'E'),
                            i32::from(b'F')
                        )
                    {
                        // Allow Hex characters inside hex numeric strings
                    } else if sc.ch == i32::from(b'.') {
                        // test for 1 dec point only
                        if ni == 0 {
                            ni = 1;
                        } else {
                            ni = 9;
                        }
                    } else if !is_a_digit(sc.ch) {
                        // end of numeric string ?
                        if ni == 9 {
                            sc.change_state(SCE_AU3_DEFAULT);
                        }
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_VARIABLE => {
                    // Check if its a COMObject
                    if sc.ch == i32::from(b'.') && !is_a_digit(sc.ch_next) {
                        sc.set_state(SCE_AU3_OPERATOR);
                    } else if !is_a_word_char_au3(sc.ch) {
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_COMOBJ => {
                    if !is_a_word_char_au3(sc.ch) {
                        sc.set_state(SCE_AU3_DEFAULT);
                    }
                }

                SCE_AU3_STRING => {
                    // check for " to end a double quoted string or
                    // check for ' to end a single quoted string
                    if (si == 1 && sc.ch == i32::from(b'"'))
                        || (si == 2 && sc.ch == i32::from(b'\''))
                        || (si == 3 && sc.ch == i32::from(b'>'))
                    {
                        sc.forward_set_state(SCE_AU3_DEFAULT);
                        si = 0;
                    } else if sc.at_line_end {
                        si = 0;
                        // at line end and not found a continuation char then reset to default
                        let line_current_pos = sc.styler.get_line(sc.current_pos as SciPosition);
                        if !is_continuation_line(line_current_pos, &mut sc.styler) {
                            sc.set_state(SCE_AU3_DEFAULT);
                        } else {
                            // find Sendkeys in a STRING
                            if sc.ch == i32::from(b'{')
                                || sc.ch == i32::from(b'+')
                                || sc.ch == i32::from(b'!')
                                || sc.ch == i32::from(b'^')
                                || sc.ch == i32::from(b'#')
                            {
                                sc.set_state(SCE_AU3_SENT);
                            }
                        }
                    } else {
                        // find Sendkeys in a STRING
                        if sc.ch == i32::from(b'{')
                            || sc.ch == i32::from(b'+')
                            || sc.ch == i32::from(b'!')
                            || sc.ch == i32::from(b'^')
                            || sc.ch == i32::from(b'#')
                        {
                            sc.set_state(SCE_AU3_SENT);
                        }
                    }
                }

                SCE_AU3_SENT => {
                    // Send key string ended
                    if sc.ch_prev == i32::from(b'}') && sc.ch != i32::from(b'}') {
                        // set color to SENDKEY when valid sendkey .. else set back to regular string
                        let mut sk = [0u8; 100];
                        // split {111 222} and return {111} and check if 222 is valid.
                        // if return code = 1 then invalid 222 so must be string
                        if get_send_key(s_view, &mut sk) != 0 {
                            sc.change_state(SCE_AU3_STRING);
                        } else if c_str(&sk).len() == 3 {
                            // if single char between {?} then its ok as sendkey for a single character
                            sc.change_state(SCE_AU3_SENT);
                        } else if self.keywords[3].in_list(c_str(&sk)) {
                            // if sendkey {111} is in table then ok as sendkey
                            sc.change_state(SCE_AU3_SENT);
                        } else {
                            sc.change_state(SCE_AU3_STRING);
                        }
                        sc.set_state(SCE_AU3_STRING);
                    } else {
                        // check if the start is a valid SendKey start
                        let n_state = send_key_start_scan(s_view);
                        // Verify characters in front of { ... if not assume regular string
                        if n_state == 1
                            && !(sc.ch == i32::from(b'{')
                                || sc.ch == i32::from(b'+')
                                || sc.ch == i32::from(b'!')
                                || sc.ch == i32::from(b'^')
                                || sc.ch == i32::from(b'#'))
                        {
                            sc.change_state(SCE_AU3_STRING);
                            sc.set_state(SCE_AU3_STRING);
                        }
                        // If invalid character found then assume its a regular string
                        if n_state == 0 {
                            sc.change_state(SCE_AU3_STRING);
                            sc.set_state(SCE_AU3_STRING);
                        }
                    }
                    // check if next portion is again a sendkey
                    if sc.at_line_end {
                        sc.change_state(SCE_AU3_STRING);
                        sc.set_state(SCE_AU3_DEFAULT);
                        si = 0; // reset string indicator
                    }
                    // check in next characters following a sentkey are again a sent key
                    // Need this test incase of 2 sentkeys like {F1}{ENTER} but not detect {{}
                    if sc.state == SCE_AU3_STRING
                        && (sc.ch == i32::from(b'{')
                            || sc.ch == i32::from(b'+')
                            || sc.ch == i32::from(b'!')
                            || sc.ch == i32::from(b'^')
                            || sc.ch == i32::from(b'#'))
                    {
                        sc.set_state(SCE_AU3_SENT);
                    }
                    // check to see if the string ended...
                    // Sendkey string isn't complete but the string ended....
                    if (si == 1 && sc.ch == i32::from(b'"'))
                        || (si == 2 && sc.ch == i32::from(b'\''))
                    {
                        sc.change_state(SCE_AU3_STRING);
                        sc.forward_set_state(SCE_AU3_DEFAULT);
                    }
                }

                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_AU3_DEFAULT {
                if sc.ch == i32::from(b';') {
                    sc.set_state(SCE_AU3_COMMENT);
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_AU3_KEYWORD);
                } else if sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_AU3_VARIABLE);
                } else if sc.ch == i32::from(b'.') && !is_a_digit(sc.ch_next) {
                    sc.set_state(SCE_AU3_OPERATOR);
                } else if sc.ch == i32::from(b'@') {
                    sc.set_state(SCE_AU3_KEYWORD);
                } else if sc.ch == i32::from(b'<') && si == 3 {
                    // string after #include
                    sc.set_state(SCE_AU3_STRING);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_AU3_STRING);
                    si = 1;
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_AU3_STRING);
                    si = 2;
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_AU3_NUMBER);
                    ni = 0;
                } else if is_a_word_start_au3(sc.ch) {
                    sc.set_state(SCE_AU3_KEYWORD);
                } else if is_an_au3_operator(sc.ch) {
                    sc.set_state(SCE_AU3_OPERATOR);
                } else if sc.at_line_end {
                    sc.set_state(SCE_AU3_DEFAULT);
                }
            }

            sc.forward();
        }

        //*************************************
        // Colourize the last word correctly
        //*************************************
        if sc.state == SCE_AU3_KEYWORD {
            let s_save_view = c_str(&s_save);
            if s_save_view == b"#cs" || s_save_view == b"#comments-start" {
                sc.change_state(SCE_AU3_COMMENTBLOCK);
                sc.set_state(SCE_AU3_COMMENTBLOCK);
            } else if self.keywords[0].in_list(s_save_view) {
                sc.change_state(SCE_AU3_KEYWORD);
                sc.set_state(SCE_AU3_KEYWORD);
            } else if self.keywords[1].in_list(s_save_view) {
                sc.change_state(SCE_AU3_FUNCTION);
                sc.set_state(SCE_AU3_FUNCTION);
            } else if self.keywords[2].in_list(s_save_view) {
                sc.change_state(SCE_AU3_MACRO);
                sc.set_state(SCE_AU3_MACRO);
            } else if self.keywords[4].in_list(s_save_view) {
                sc.change_state(SCE_AU3_PREPROCESSOR);
                sc.set_state(SCE_AU3_PREPROCESSOR);
            } else if self.keywords[5].in_list(s_save_view) {
                sc.change_state(SCE_AU3_SPECIAL);
                sc.set_state(SCE_AU3_SPECIAL);
            } else if self.keywords[6].in_list(s_save_view) && sc.at_line_end {
                sc.change_state(SCE_AU3_EXPAND);
                sc.set_state(SCE_AU3_EXPAND);
            } else if self.keywords[7].in_list(s_save_view) {
                sc.change_state(SCE_AU3_UDF);
                sc.set_state(SCE_AU3_UDF);
            } else {
                sc.change_state(SCE_AU3_DEFAULT);
                sc.set_state(SCE_AU3_DEFAULT);
            }
        }
        if sc.state == SCE_AU3_SENT {
            let s_save_view = c_str(&s_save);
            // Send key string ended
            if sc.ch_prev == i32::from(b'}') && sc.ch != i32::from(b'}') {
                // set color to SENDKEY when valid sendkey .. else set back to regular string
                let mut sk = [0u8; 100];
                // split {111 222} and return {111} and check if 222 is valid.
                // if return code = 1 then invalid 222 so must be string
                if get_send_key(s_save_view, &mut sk) != 0 {
                    sc.change_state(SCE_AU3_STRING);
                } else if c_str(&sk).len() == 3 {
                    // if single char between {?} then its ok as sendkey for a single character
                    sc.change_state(SCE_AU3_SENT);
                } else if self.keywords[3].in_list(c_str(&sk)) {
                    // if sendkey {111} is in table then ok as sendkey
                    sc.change_state(SCE_AU3_SENT);
                } else {
                    sc.change_state(SCE_AU3_STRING);
                }
                sc.set_state(SCE_AU3_STRING);
            }
            // check if next portion is again a sendkey
            if sc.at_line_end {
                sc.change_state(SCE_AU3_STRING);
                sc.set_state(SCE_AU3_DEFAULT);
            }
        }
        //*************************************
        sc.complete();
    }

    /// `FoldAU3Doc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        // get settings from the config files for folding comments and preprocessor lines
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_in_comment = self.props.get_int("fold.comment", 0) == 2;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_preprocessor = self.props.get_int("fold.preprocessor", 0) != 0;

        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start_pos as SciPosition;
        let end_pos = start_pos + length;
        // Backtrack to previous line in case need to fix its fold status
        let mut line_current = styler.get_line(start_pos);
        if start_pos > 0 {
            if line_current > 0 {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
            }
        }
        // vars for style of previous/current/next lines
        let mut style = get_style_first_word(line_current, &mut styler);
        let mut style_prev = 0;
        // find the first previous line without continuation character at the end
        while (line_current > 0 && is_continuation_line(line_current, &mut styler))
            || (line_current > 1 && is_continuation_line(line_current - 1, &mut styler))
        {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
        }
        if line_current > 0 {
            style_prev = get_style_first_word(line_current - 1, &mut styler);
        }
        // vars for getting first word to check for keywords
        let mut first_word_start = false;
        let mut first_word_end = false;
        let mut sz_keyword = [0u8; 11];
        let mut sz_keyword_len = 0usize;
        let mut sz_then = [0u8; 5];
        let mut sz_then_len = 0usize;
        let mut then_found_last = false;
        // var for indentlevel
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_next = level_current;

        let mut visible_chars = 0;
        let mut ch_next = styler.safe_get_char_at(start_pos, b' ');
        let mut ch_prev = b' ';

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            if is_a_word_char_au3(i32::from(ch)) {
                visible_chars += 1;
            }
            // get the style for the current character needed to check in comment
            let stylech = i32::from(styler.style_at(i));
            // get first word for the line for indent check max 9 characters
            if first_word_start && !first_word_end {
                if !is_a_word_char_au3(i32::from(ch)) {
                    first_word_end = true;
                    sz_keyword[sz_keyword_len] = 0;
                } else if sz_keyword_len < 10 {
                    sz_keyword[sz_keyword_len] = make_lower_case_byte(ch);
                    sz_keyword_len += 1;
                }
            }
            // start the capture of the first word
            if !first_word_start
                && (is_a_word_char_au3(i32::from(ch))
                    || is_a_word_start_au3(i32::from(ch))
                    || ch == b';')
            {
                first_word_start = true;
                sz_keyword[sz_keyword_len] = make_lower_case_byte(ch);
                sz_keyword_len += 1;
            }
            // only process this logic when not in comment section
            if stylech != SCE_AU3_COMMENT {
                if then_found_last && is_a_word_char_au3(i32::from(ch)) {
                    then_found_last = false;
                }
                // find out if the word "then" is the last on a "if" line
                if first_word_end && c_str(&sz_keyword) == b"if" {
                    if sz_then_len == 4 {
                        sz_then.copy_within(1..4, 0);
                        sz_then[3] = make_lower_case_byte(ch);
                        if c_str(&sz_then) == b"then" {
                            then_found_last = true;
                        }
                    } else {
                        sz_then[sz_then_len] = make_lower_case_byte(ch);
                        sz_then_len += 1;
                        if sz_then_len == 4 {
                            sz_then[4] = 0;
                        }
                    }
                }
            }
            // End of Line found so process the information
            if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' || i == end_pos {
                // **************************
                // Folding logic for Keywords
                // **************************
                // if a keyword is found on the current line and the line doesn't end
                // with _ (continuation) and we are not inside a commentblock.
                if sz_keyword_len > 0
                    && ch_prev != b'_'
                    && (!is_stream_comment_style(style) || fold_in_comment)
                {
                    sz_keyword[sz_keyword_len] = 0;
                    let keyword = c_str(&sz_keyword);
                    // only fold "if" when last keyword is "then" (else its a one line if)
                    if keyword == b"if" && then_found_last {
                        level_next += 1;
                    }
                    // create new fold for these words
                    if keyword == b"do"
                        || keyword == b"for"
                        || keyword == b"func"
                        || keyword == b"while"
                        || keyword == b"with"
                        || keyword == b"#region"
                    {
                        level_next += 1;
                    }
                    // create double Fold for select&switch because Case will subtract one
                    // of the current level
                    if keyword == b"select" || keyword == b"switch" {
                        level_next += 1;
                        level_next += 1;
                    }
                    // end the fold for these words before the current line
                    if keyword == b"endfunc"
                        || keyword == b"endif"
                        || keyword == b"next"
                        || keyword == b"until"
                        || keyword == b"endwith"
                        || keyword == b"wend"
                    {
                        level_next -= 1;
                        level_current -= 1;
                    }
                    // end the fold for these words before the current line and start new
                    // fold
                    if keyword == b"case" || keyword == b"else" || keyword == b"elseif" {
                        level_current -= 1;
                    }
                    // end the double fold for this word before the current line
                    if keyword == b"endselect" || keyword == b"endswitch" {
                        level_next -= 1;
                        level_next -= 1;
                        level_current -= 1;
                        level_current -= 1;
                    }
                    // end the fold for these words on the current line
                    if keyword == b"#endregion" {
                        level_next -= 1;
                    }
                }
                // Preprocessor and Comment folding
                let style_next = get_style_first_word(line_current + 1, &mut styler);
                // *************************************
                // Folding logic for preprocessor blocks
                // *************************************
                if fold_preprocessor && style == SCE_AU3_PREPROCESSOR {
                    // process preprocessor line
                    if style_prev != SCE_AU3_PREPROCESSOR && style_next == SCE_AU3_PREPROCESSOR {
                        level_next += 1;
                    }
                    // fold till the last line for normal comment lines
                    else if style_prev == SCE_AU3_PREPROCESSOR
                        && style_next != SCE_AU3_PREPROCESSOR
                    {
                        level_next -= 1;
                    }
                }
                // *********************************
                // Folding logic for Comment blocks
                // *********************************
                if fold_comment && is_stream_comment_style(style) {
                    // Start of a comment block
                    if style_prev != style
                        && is_stream_comment_style(style_next)
                        && style_next == style
                    {
                        level_next += 1;
                    }
                    // fold till the last line for normal comment lines
                    else if is_stream_comment_style(style_prev)
                        && style_next != SCE_AU3_COMMENT
                        && style_prev == SCE_AU3_COMMENT
                        && style == SCE_AU3_COMMENT
                    {
                        level_next -= 1;
                    }
                    // fold till the one but last line for Blockcomment lines
                    else if is_stream_comment_style(style_prev)
                        && style_next != SCE_AU3_COMMENTBLOCK
                        && style == SCE_AU3_COMMENTBLOCK
                    {
                        level_next -= 1;
                        level_current -= 1;
                    }
                }
                let level_use = level_current;
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                // reset values for the next line
                line_current += 1;
                style_prev = style;
                style = style_next;
                level_current = level_next;
                visible_chars = 0;
                // if the last character is an Underscore then don't reset since the
                // line continues on the next line.
                if ch_prev != b'_' {
                    sz_keyword_len = 0;
                    sz_then_len = 0;
                    first_word_start = false;
                    first_word_end = false;
                    then_found_last = false;
                }
            }
            // save the last processed character
            if !isspacechar(i32::from(ch)) {
                ch_prev = ch;
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerAu3 {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        self.fold(start_pos, length_doc, init_style, doc);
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

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(AU3_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_AU3_WORD_LISTS {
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
        "au3".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_AU3
    }
}

/// Module descriptor for the `au3` lexer.
pub static LM_AU3: LexerModule = LexerModule {
    language: SCLEX_AU3,
    language_name: "au3",
    word_list_descriptions: Some(AU3_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerAu3::new()),
};
