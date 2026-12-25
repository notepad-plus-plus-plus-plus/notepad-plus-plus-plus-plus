//! Lexer for TADS3 (Text Adventure Development System).
//!
//! Port of Lexilla's `lexers/LexTADS3.cxx`: StyleContext colouriser with the
//! per-line state machine for single/double quoted strings, embedded HTML
//! tags `<tag key="value">`, library directives `<.directive>`, message
//! parameters `{The doctor's/his}` and `<< … >>` interpolated expressions
//! (which may nest single quoted strings but not further interpolation),
//! `#` preprocessor lines, `//` and `/* */` comments, `is`/`not in`
//! keyword look-ahead, hex/exponent numbers, the `...` placeholder and
//! `{`/`}`-vs-`SCE_T3_OPERATOR` brace styling. The folder tracks both
//! brace-style and braceless top level blocks with its `T3_EXPECTING*`
//! bits stored in the high fold-level half, plus string and comment
//! transitions.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric,
    is_upper_or_lower_case, make_lower_case,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const TADS3_WORD_LISTS: &[&str] = &[
    "TADS3 Keywords",
    "User defined 1",
    "User defined 2",
    "User defined 3",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// consults the first four (keywords, user defined 1-3).
const NUM_TADS3_WORD_LISTS: usize = 9;

/// Line-state bit: last string was single quoted (`T3_SINGLE_QUOTE`).
const T3_SINGLE_QUOTE: i32 = 1;
/// Line-state bit: inside a `<< … >>` interpolated expression
/// (`T3_INT_EXPRESSION`).
const T3_INT_EXPRESSION: i32 = 2;
/// Line-state bit: the expression started inside an HTML tag string
/// (`T3_INT_EXPRESSION_IN_TAG`).
const T3_INT_EXPRESSION_IN_TAG: i32 = 4;
/// Line-state bit: the HTML tag string was single quoted
/// (`T3_HTML_SQUOTE`).
const T3_HTML_SQUOTE: i32 = 8;

/// Fold-level flag: a braceless top level block may have started
/// (`T3_SEENSTART`).
const T3_SEENSTART: i32 = 1 << 12;
/// Fold-level flag: an identifier is expected (`T3_EXPECTINGIDENTIFIER`).
const T3_EXPECTINGIDENTIFIER: i32 = 1 << 13;
/// Fold-level flag: punctuation is expected (`T3_EXPECTINGPUNCTUATION`).
const T3_EXPECTINGPUNCTUATION: i32 = 1 << 14;

/// `IsEOL`.
fn is_eol(ch: i32, ch_next: i32) -> bool {
    (ch == i32::from(b'\r') && ch_next != i32::from(b'\n')) || (ch == i32::from(b'\n'))
}

/// `IsEOLSkip`: test for the start of an EOL sequence, skipping the CR of a
/// CR-LF pair so the caller stops on the LF.
fn is_eol_skip(sc: &mut StyleContext<'_>) -> bool {
    // test for CR-LF
    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
        // got CR-LF - skip the CR and indicate that we're at a newline
        sc.forward();
        return true;
    }
    // in other cases, we have at most a 1-character newline, so do the
    // normal IsEOL test
    is_eol(sc.ch, sc.ch_next)
}

/// `IsATADS3Operator`.
fn is_a_tads3_operator(ch: i32) -> bool {
    ch == i32::from(b'=')
        || ch == i32::from(b'{')
        || ch == i32::from(b'}')
        || ch == i32::from(b'(')
        || ch == i32::from(b')')
        || ch == i32::from(b'[')
        || ch == i32::from(b']')
        || ch == i32::from(b',')
        || ch == i32::from(b':')
        || ch == i32::from(b';')
        || ch == i32::from(b'+')
        || ch == i32::from(b'-')
        || ch == i32::from(b'*')
        || ch == i32::from(b'/')
        || ch == i32::from(b'%')
        || ch == i32::from(b'?')
        || ch == i32::from(b'!')
        || ch == i32::from(b'<')
        || ch == i32::from(b'>')
        || ch == i32::from(b'|')
        || ch == i32::from(b'@')
        || ch == i32::from(b'&')
        || ch == i32::from(b'~')
}

/// `IsAWordChar`.
fn is_a_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

/// `IsAWordStart`.
fn is_a_word_start(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || ch == i32::from(b'_')
}

/// `IsAnHTMLChar`.
fn is_an_html_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'-') || ch == i32::from(b'_') || ch == i32::from(b'.')
}

/// `IsADirectiveChar`.
fn is_a_directive_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || is_a_space(ch) || ch == i32::from(b'-') || ch == i32::from(b'/')
}

/// `IsANumberStart`.
fn is_a_number_start(sc: &StyleContext<'_>) -> bool {
    is_a_digit(sc.ch)
        || (!is_a_digit(sc.ch_prev) && sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
}

/// `ColouriseTADS3Operator`.
fn colourise_tads3_operator(sc: &mut StyleContext<'_>) {
    let init_state = sc.state;
    let c = sc.ch;
    sc.set_state(if c == i32::from(b'{') || c == i32::from(b'}') {
        SCE_T3_BRACE
    } else {
        SCE_T3_OPERATOR
    });
    sc.forward_set_state(init_state);
}

/// `ColouriseTADSHTMLString`: a quoted attribute string inside an HTML tag.
fn colourise_tads_html_string(sc: &mut StyleContext<'_>, line_state: &mut i32) {
    let mut end_state = sc.state;
    let mut ch_quote = sc.ch;
    let mut ch_string = if (*line_state & T3_SINGLE_QUOTE) != 0 {
        i32::from(b'\'')
    } else {
        i32::from(b'"')
    };
    if end_state == SCE_T3_HTML_STRING {
        if (*line_state & T3_SINGLE_QUOTE) != 0 {
            end_state = SCE_T3_S_STRING;
            ch_string = i32::from(b'\'');
        } else if (*line_state & T3_INT_EXPRESSION) != 0 {
            end_state = SCE_T3_X_STRING;
            ch_string = i32::from(b'"');
        } else {
            end_state = SCE_T3_HTML_DEFAULT;
            ch_string = i32::from(b'"');
        }
        ch_quote = if (*line_state & T3_HTML_SQUOTE) != 0 {
            i32::from(b'\'')
        } else {
            i32::from(b'"')
        };
    } else {
        sc.set_state(SCE_T3_HTML_STRING);
        sc.forward();
    }
    if ch_quote == i32::from(b'"') {
        *line_state &= !T3_HTML_SQUOTE;
    } else {
        *line_state |= T3_HTML_SQUOTE;
    }

    while sc.more() {
        if is_eol(sc.ch, sc.ch_next) {
            return;
        }
        if sc.ch == ch_quote {
            sc.forward_set_state(end_state);
            return;
        }
        if sc.matches2(b'\\', ch_quote as u8) {
            sc.forward_by(2);
            sc.set_state(end_state);
            return;
        }
        if sc.ch == ch_string {
            sc.set_state(SCE_T3_DEFAULT);
            return;
        }

        if sc.matches2(b'<', b'<') {
            *line_state |= T3_INT_EXPRESSION | T3_INT_EXPRESSION_IN_TAG;
            sc.set_state(SCE_T3_X_DEFAULT);
            sc.forward_by(2);
            return;
        }

        if sc.matches2(b'\\', ch_quote as u8)
            || sc.matches2(b'\\', ch_string as u8)
            || sc.matches2(b'\\', b'\\')
        {
            sc.forward_by(2);
        } else {
            sc.forward();
        }
    }
}

/// `ColouriseTADS3HTMLTagStart`.
fn colourise_tads3_html_tag_start(sc: &mut StyleContext<'_>) {
    sc.set_state(SCE_T3_HTML_TAG);
    sc.forward();
    if sc.ch == i32::from(b'/') {
        sc.forward();
    }
    while is_an_html_char(sc.ch) {
        sc.forward();
    }
}

/// `ColouriseTADS3HTMLTag`.
fn colourise_tads3_html_tag(sc: &mut StyleContext<'_>, line_state: &mut i32) {
    let mut end_state = sc.state;
    let mut ch_quote = i32::from(b'"');
    let mut ch_string = i32::from(b'\'');
    match end_state {
        SCE_T3_S_STRING => {
            colourise_tads3_html_tag_start(sc);
            sc.set_state(SCE_T3_HTML_DEFAULT);
            ch_quote = i32::from(b'\'');
            ch_string = i32::from(b'"');
        }
        SCE_T3_D_STRING | SCE_T3_X_STRING => {
            colourise_tads3_html_tag_start(sc);
            sc.set_state(SCE_T3_HTML_DEFAULT);
        }
        SCE_T3_HTML_DEFAULT => {
            if (*line_state & T3_SINGLE_QUOTE) != 0 {
                end_state = SCE_T3_S_STRING;
                ch_quote = i32::from(b'\'');
                ch_string = i32::from(b'"');
            } else if (*line_state & T3_INT_EXPRESSION) != 0 {
                end_state = SCE_T3_X_STRING;
            } else {
                end_state = SCE_T3_D_STRING;
            }
        }
        _ => {}
    }

    while sc.more() {
        if is_eol(sc.ch, sc.ch_next) {
            return;
        }
        if sc.matches2(b'/', b'>') {
            sc.set_state(SCE_T3_HTML_TAG);
            sc.forward_by(2);
            sc.set_state(end_state);
            return;
        }
        if sc.ch == i32::from(b'>') {
            sc.set_state(SCE_T3_HTML_TAG);
            sc.forward_set_state(end_state);
            return;
        }
        if sc.ch == ch_quote {
            sc.set_state(end_state);
            return;
        }
        if sc.matches2(b'\\', ch_quote as u8) {
            sc.forward();
            colourise_tads_html_string(sc, line_state);
            if sc.state == SCE_T3_X_DEFAULT {
                break;
            }
        } else if sc.ch == ch_string {
            colourise_tads_html_string(sc, line_state);
        } else if sc.ch == i32::from(b'=') {
            colourise_tads3_operator(sc);
        } else {
            sc.forward();
        }
    }
}

/// `ColouriseTADS3Keyword`.
fn colourise_tads3_keyword(keywords: &[WordList], sc: &mut StyleContext<'_>, end_pos: SciPosition) {
    let mut s = [0u8; 250];
    let init_state = sc.state;
    sc.set_state(SCE_T3_IDENTIFIER);
    while sc.more() && is_a_word_char(sc.ch) {
        sc.forward();
    }
    sc.get_current(&mut s);
    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
    let word = &s[..len];
    if word == b"is" || word == b"not" {
        // have to find if "in" is next
        let mut n: SciPosition = 1;
        while n + (sc.current_pos as SciPosition) < end_pos
            && is_a_space_or_tab(sc.get_relative(n, 0))
        {
            n += 1;
        }
        if sc.get_relative(n, 0) == i32::from(b'i') && sc.get_relative(n + 1, 0) == i32::from(b'n')
        {
            sc.forward_by(n + 2);
            sc.change_state(SCE_T3_KEYWORD);
        }
    } else if keywords[0].in_list(word) {
        sc.change_state(SCE_T3_KEYWORD);
    } else if keywords[3].in_list(word) {
        sc.change_state(SCE_T3_USER3);
    } else if keywords[2].in_list(word) {
        sc.change_state(SCE_T3_USER2);
    } else if keywords[1].in_list(word) {
        sc.change_state(SCE_T3_USER1);
    }
    sc.set_state(init_state);
}

/// `ColouriseTADS3MsgParam`.
fn colourise_tads3_msg_param(sc: &mut StyleContext<'_>, line_state: &mut i32) {
    let mut end_state = sc.state;
    let mut ch_quote = i32::from(b'"');
    match end_state {
        SCE_T3_S_STRING => {
            sc.set_state(SCE_T3_MSG_PARAM);
            sc.forward();
            ch_quote = i32::from(b'\'');
        }
        SCE_T3_D_STRING | SCE_T3_X_STRING => {
            sc.set_state(SCE_T3_MSG_PARAM);
            sc.forward();
        }
        SCE_T3_MSG_PARAM => {
            if (*line_state & T3_SINGLE_QUOTE) != 0 {
                end_state = SCE_T3_S_STRING;
                ch_quote = i32::from(b'\'');
            } else if (*line_state & T3_INT_EXPRESSION) != 0 {
                end_state = SCE_T3_X_STRING;
            } else {
                end_state = SCE_T3_D_STRING;
            }
        }
        _ => {}
    }
    while sc.more() && sc.ch != i32::from(b'}') && sc.ch != ch_quote {
        if is_eol(sc.ch, sc.ch_next) {
            return;
        }
        if sc.ch == i32::from(b'\\') {
            sc.forward();
        }
        sc.forward();
    }
    if sc.ch == ch_quote {
        sc.set_state(end_state);
    } else {
        sc.forward_set_state(end_state);
    }
}

/// `ColouriseTADS3LibDirective`.
fn colourise_tads3_lib_directive(sc: &mut StyleContext<'_>, line_state: &mut i32) {
    let mut init_state = sc.state;
    let mut ch_quote = i32::from(b'"');
    match init_state {
        SCE_T3_S_STRING => {
            sc.set_state(SCE_T3_LIB_DIRECTIVE);
            sc.forward_by(2);
            ch_quote = i32::from(b'\'');
        }
        SCE_T3_D_STRING => {
            sc.set_state(SCE_T3_LIB_DIRECTIVE);
            sc.forward_by(2);
        }
        SCE_T3_LIB_DIRECTIVE => {
            if (*line_state & T3_SINGLE_QUOTE) != 0 {
                init_state = SCE_T3_S_STRING;
                ch_quote = i32::from(b'\'');
            } else {
                init_state = SCE_T3_D_STRING;
            }
        }
        _ => {}
    }
    while sc.more() && is_a_directive_char(sc.ch) {
        if is_eol(sc.ch, sc.ch_next) {
            return;
        }
        sc.forward();
    }
    if sc.ch == i32::from(b'>') || !sc.more() {
        sc.forward_set_state(init_state);
    } else if sc.ch == ch_quote {
        sc.set_state(init_state);
    } else {
        sc.change_state(init_state);
        sc.forward();
    }
}

/// `ColouriseTADS3String`.
fn colourise_tads3_string(sc: &mut StyleContext<'_>, line_state: &mut i32) {
    let mut ch_quote = sc.ch;
    let mut end_state = sc.state;
    match sc.state {
        SCE_T3_DEFAULT | SCE_T3_X_DEFAULT => {
            if ch_quote == i32::from(b'"') {
                if sc.state == SCE_T3_DEFAULT {
                    sc.set_state(SCE_T3_D_STRING);
                } else {
                    sc.set_state(SCE_T3_X_STRING);
                }
                *line_state &= !T3_SINGLE_QUOTE;
            } else {
                sc.set_state(SCE_T3_S_STRING);
                *line_state |= T3_SINGLE_QUOTE;
            }
            sc.forward();
        }
        SCE_T3_S_STRING => {
            ch_quote = i32::from(b'\'');
            end_state = if (*line_state & T3_INT_EXPRESSION) != 0 {
                SCE_T3_X_DEFAULT
            } else {
                SCE_T3_DEFAULT
            };
        }
        SCE_T3_D_STRING => {
            ch_quote = i32::from(b'"');
            end_state = SCE_T3_DEFAULT;
        }
        SCE_T3_X_STRING => {
            ch_quote = i32::from(b'"');
            end_state = SCE_T3_X_DEFAULT;
        }
        _ => {}
    }
    while sc.more() {
        if is_eol(sc.ch, sc.ch_next) {
            return;
        }
        if sc.ch == ch_quote {
            sc.forward_set_state(end_state);
            return;
        }
        if sc.state == SCE_T3_D_STRING && sc.matches2(b'<', b'<') {
            *line_state |= T3_INT_EXPRESSION;
            sc.set_state(SCE_T3_X_DEFAULT);
            sc.forward_by(2);
            return;
        }
        if sc.matches2(b'\\', ch_quote as u8) || sc.matches2(b'\\', b'\\') {
            sc.forward_by(2);
        } else if sc.ch == i32::from(b'{') {
            colourise_tads3_msg_param(sc, line_state);
        } else if sc.matches2(b'<', b'.') {
            colourise_tads3_lib_directive(sc, line_state);
        } else if sc.ch == i32::from(b'<') {
            colourise_tads3_html_tag(sc, line_state);
            if sc.state == SCE_T3_X_DEFAULT {
                return;
            }
        } else {
            sc.forward();
        }
    }
}

/// `ColouriseTADS3Comment`.
fn colourise_tads3_comment(sc: &mut StyleContext<'_>, end_state: i32) {
    sc.set_state(SCE_T3_BLOCK_COMMENT);
    while sc.more() {
        if is_eol(sc.ch, sc.ch_next) {
            return;
        }
        if sc.matches2(b'*', b'/') {
            sc.forward_by(2);
            sc.set_state(end_state);
            return;
        }
        sc.forward();
    }
}

/// `ColouriseToEndOfLine`.
fn colourise_to_end_of_line(sc: &mut StyleContext<'_>, init_state: i32, end_state: i32) {
    sc.set_state(init_state);
    while sc.more() {
        if sc.ch == i32::from(b'\\') {
            sc.forward();
            if is_eol_skip(sc) {
                return;
            }
        }
        if is_eol(sc.ch, sc.ch_next) {
            sc.set_state(end_state);
            return;
        }
        sc.forward();
    }
}

/// `ColouriseTADS3Number`.
fn colourise_tads3_number(sc: &mut StyleContext<'_>) {
    let end_state = sc.state;
    let mut in_hex_number = false;
    let mut seen_e = false;
    let mut seen_dot = sc.ch == i32::from(b'.');
    sc.set_state(SCE_T3_NUMBER);
    if sc.more() {
        sc.forward();
    }
    if sc.ch_prev == i32::from(b'0') && make_lower_case(sc.ch) == i32::from(b'x') {
        in_hex_number = true;
        sc.forward();
    }
    while sc.more() {
        if in_hex_number {
            if !is_a_hex_digit(sc.ch) {
                break;
            }
        } else if !is_a_digit(sc.ch) {
            if !seen_e && make_lower_case(sc.ch) == i32::from(b'e') {
                seen_e = true;
                seen_dot = true;
                if sc.ch_next == i32::from(b'+') || sc.ch_next == i32::from(b'-') {
                    sc.forward();
                }
            } else if !seen_dot && sc.ch == i32::from(b'.') {
                seen_dot = true;
            } else {
                break;
            }
        }
        sc.forward();
    }
    sc.set_state(end_state);
}

/// `IsStringTransition`.
fn is_string_transition(s1: i32, s2: i32) -> bool {
    s1 != s2
        && (s1 == SCE_T3_S_STRING
            || s1 == SCE_T3_X_STRING
            || (s1 == SCE_T3_D_STRING && s2 != SCE_T3_X_DEFAULT))
        && s2 != SCE_T3_LIB_DIRECTIVE
        && s2 != SCE_T3_MSG_PARAM
        && s2 != SCE_T3_HTML_TAG
        && s2 != SCE_T3_HTML_STRING
}

/// `IsATADS3Punctuation`.
fn is_a_tads3_punctuation(ch: i32) -> bool {
    ch == i32::from(b':') || ch == i32::from(b',') || ch == i32::from(b'(') || ch == i32::from(b')')
}

/// `IsAnIdentifier`.
fn is_an_identifier(style: i32) -> bool {
    style == SCE_T3_IDENTIFIER
        || style == SCE_T3_USER1
        || style == SCE_T3_USER2
        || style == SCE_T3_USER3
}

/// `IsAnOperator`.
fn is_an_operator(style: i32) -> bool {
    style == SCE_T3_OPERATOR || style == SCE_T3_BRACE
}

/// `IsSpaceEquivalent`.
fn is_space_equivalent(ch: i32, style: i32) -> bool {
    is_a_space(ch)
        || style == SCE_T3_BLOCK_COMMENT
        || style == SCE_T3_LINE_COMMENT
        || style == SCE_T3_PREPROCESSOR
}

/// `peekAhead`: classify the next non-space-equivalent character.
fn peek_ahead(styler: &mut LexAccessor<'_>, start_pos: SciPosition, end_pos: SciPosition) -> u8 {
    let mut i = start_pos;
    while i < end_pos {
        let style = i32::from(styler.style_at(i));
        let ch = i32::from(styler.char_at(i));
        if !is_space_equivalent(ch, style) {
            if is_an_identifier(style) {
                return b'a';
            }
            if is_a_tads3_punctuation(ch) {
                return b':';
            }
            if ch == i32::from(b'{') {
                return b'{';
            }
            return b'*';
        }
        i += 1;
    }
    b' '
}

pub struct LexerTads3 {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerTads3 {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTads3 {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_TADS3_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseTADS3Doc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut visible_chars = 0;
        let mut bracket_level = 0;
        let mut line_state = 0;
        let end_pos = start_pos as SciPosition + length;
        let styler = LexAccessor::new(doc);
        let mut line_current = styler.get_line(start_pos as SciPosition);
        if line_current > 0 {
            line_state = styler.get_line_state(line_current - 1);
        }
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if is_eol(sc.ch, sc.ch_next) {
                sc.styler.set_line_state(line_current, line_state);
                line_current += 1;
                visible_chars = 0;
                sc.forward();
                if sc.ch == i32::from(b'\n') {
                    sc.forward();
                }
            }

            match sc.state {
                SCE_T3_PREPROCESSOR | SCE_T3_LINE_COMMENT => {
                    let init_state = sc.state;
                    let end_state = if (line_state & T3_INT_EXPRESSION) != 0 {
                        SCE_T3_X_DEFAULT
                    } else {
                        SCE_T3_DEFAULT
                    };
                    colourise_to_end_of_line(&mut sc, init_state, end_state);
                }
                SCE_T3_S_STRING | SCE_T3_D_STRING | SCE_T3_X_STRING => {
                    colourise_tads3_string(&mut sc, &mut line_state);
                    visible_chars += 1;
                }
                SCE_T3_MSG_PARAM => {
                    colourise_tads3_msg_param(&mut sc, &mut line_state);
                }
                SCE_T3_LIB_DIRECTIVE => {
                    colourise_tads3_lib_directive(&mut sc, &mut line_state);
                }
                SCE_T3_HTML_DEFAULT => {
                    colourise_tads3_html_tag(&mut sc, &mut line_state);
                }
                SCE_T3_HTML_STRING => {
                    colourise_tads_html_string(&mut sc, &mut line_state);
                }
                SCE_T3_BLOCK_COMMENT => {
                    let end_state = if (line_state & T3_INT_EXPRESSION) != 0 {
                        SCE_T3_X_DEFAULT
                    } else {
                        SCE_T3_DEFAULT
                    };
                    colourise_tads3_comment(&mut sc, end_state);
                }
                SCE_T3_DEFAULT | SCE_T3_X_DEFAULT => {
                    if is_a_space_or_tab(sc.ch) {
                        sc.forward();
                    } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                        let end_state = sc.state;
                        colourise_to_end_of_line(&mut sc, SCE_T3_PREPROCESSOR, end_state);
                    } else if sc.matches2(b'/', b'*') {
                        let end_state = sc.state;
                        colourise_tads3_comment(&mut sc, end_state);
                        visible_chars += 1;
                    } else if sc.matches2(b'/', b'/') {
                        let end_state = sc.state;
                        colourise_to_end_of_line(&mut sc, SCE_T3_LINE_COMMENT, end_state);
                    } else if sc.ch == i32::from(b'"') {
                        bracket_level = 0;
                        colourise_tads3_string(&mut sc, &mut line_state);
                        visible_chars += 1;
                    } else if sc.ch == i32::from(b'\'') {
                        colourise_tads3_string(&mut sc, &mut line_state);
                        visible_chars += 1;
                    } else if sc.state == SCE_T3_X_DEFAULT
                        && bracket_level == 0
                        && sc.matches2(b'>', b'>')
                    {
                        sc.forward_by(2);
                        sc.set_state(SCE_T3_D_STRING);
                        if (line_state & T3_INT_EXPRESSION_IN_TAG) != 0 {
                            sc.set_state(SCE_T3_HTML_STRING);
                        }
                        line_state &=
                            !(T3_SINGLE_QUOTE | T3_INT_EXPRESSION | T3_INT_EXPRESSION_IN_TAG);
                    } else if is_a_tads3_operator(sc.ch) {
                        if sc.state == SCE_T3_X_DEFAULT {
                            if sc.ch == i32::from(b'(') {
                                bracket_level += 1;
                            } else if sc.ch == i32::from(b')') && bracket_level > 0 {
                                bracket_level -= 1;
                            }
                        }
                        colourise_tads3_operator(&mut sc);
                        visible_chars += 1;
                    } else if is_a_number_start(&sc) {
                        colourise_tads3_number(&mut sc);
                        visible_chars += 1;
                    } else if is_a_word_start(sc.ch) {
                        let keywords = &self.keywords;
                        colourise_tads3_keyword(keywords, &mut sc, end_pos);
                        visible_chars += 1;
                    } else if sc.matches(b"...") {
                        sc.set_state(SCE_T3_IDENTIFIER);
                        sc.forward_by(3);
                        sc.set_state(SCE_T3_DEFAULT);
                    } else {
                        sc.forward();
                        visible_chars += 1;
                    }
                }
                _ => {
                    sc.set_state(SCE_T3_DEFAULT);
                    sc.forward();
                }
            }
        }
        sc.complete();
    }

    /// `FoldTADS3Doc`.
    #[allow(clippy::too_many_lines)]
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as SciPosition + length;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut seen_start = level_current & T3_SEENSTART;
        let mut expecting_identifier = level_current & T3_EXPECTINGIDENTIFIER;
        let mut expecting_punctuation = level_current & T3_EXPECTINGPUNCTUATION;
        level_current &= SC_FOLDLEVELNUMBERMASK;
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        let mut style = init_style;
        let mut ch = ch_next;
        let mut style_prev = style;
        let mut redo = false;
        let mut i = start_pos as SciPosition;
        while i < end_pos {
            if redo {
                redo = false;
                i -= 1;
            } else {
                ch = ch_next;
                ch_next = styler.safe_get_char_at(i + 1, b'\0');
                style_prev = style;
                style = style_next;
                style_next = i32::from(styler.style_at(i + 1));
            }
            let at_eol = is_eol(i32::from(ch), i32::from(ch_next));

            if level_next == SC_FOLDLEVELBASE {
                if is_space_equivalent(i32::from(ch), style) {
                    if expecting_punctuation != 0 {
                        expecting_identifier = 0;
                    }
                    if style == SCE_T3_BLOCK_COMMENT {
                        level_next += 1;
                    }
                } else if ch == b'{' {
                    level_next += 1;
                    seen_start = 0;
                } else if ch == b'\'' || ch == b'"' || ch == b'[' {
                    level_next += 1;
                    if seen_start != 0 {
                        redo = true;
                    }
                } else if ch == b';' {
                    seen_start = 0;
                    expecting_identifier = 0;
                    expecting_punctuation = 0;
                } else if expecting_identifier != 0 && expecting_punctuation != 0 {
                    if is_a_tads3_punctuation(i32::from(ch)) {
                        if ch == b')' && peek_ahead(&mut styler, i + 1, end_pos) != b'{' {
                            level_next += 1;
                        } else {
                            expecting_punctuation = 0;
                        }
                    } else if !is_an_identifier(style) {
                        level_next += 1;
                    }
                } else if expecting_identifier != 0 && expecting_punctuation == 0 {
                    if !is_an_identifier(style) {
                        level_next += 1;
                    } else {
                        expecting_punctuation = T3_EXPECTINGPUNCTUATION;
                    }
                } else if expecting_identifier == 0 && expecting_punctuation != 0 {
                    if !is_a_tads3_punctuation(i32::from(ch)) {
                        level_next += 1;
                    } else if ch == b')' && peek_ahead(&mut styler, i + 1, end_pos) != b'{' {
                        level_next += 1;
                    } else {
                        expecting_identifier = T3_EXPECTINGIDENTIFIER;
                        expecting_punctuation = 0;
                    }
                } else if expecting_identifier == 0 && expecting_punctuation == 0 {
                    if is_an_identifier(style) {
                        seen_start = T3_SEENSTART;
                        expecting_identifier = T3_EXPECTINGIDENTIFIER;
                        expecting_punctuation = T3_EXPECTINGPUNCTUATION;
                    }
                }

                if level_next != SC_FOLDLEVELBASE && style != SCE_T3_BLOCK_COMMENT {
                    expecting_identifier = 0;
                    expecting_punctuation = 0;
                }
            } else if level_next == SC_FOLDLEVELBASE + 1
                && seen_start != 0
                && ch == b';'
                && is_an_operator(style)
            {
                level_next -= 1;
                seen_start = 0;
            } else if style == SCE_T3_BLOCK_COMMENT {
                if style_prev != SCE_T3_BLOCK_COMMENT {
                    level_next += 1;
                } else if style_next != SCE_T3_BLOCK_COMMENT && !at_eol {
                    // Comments don't end at end of line and the next character
                    // may be unstyled.
                    level_next -= 1;
                }
            } else if ch == b'\'' || ch == b'"' {
                if is_string_transition(style, style_prev) {
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if is_string_transition(style, style_next) {
                    level_next -= 1;
                }
            } else if is_an_operator(style) {
                if ch == b'{' || ch == b'[' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' || ch == b']' {
                    level_next -= 1;
                }
            }

            if at_eol {
                if seen_start != 0 && level_next == SC_FOLDLEVELBASE {
                    match peek_ahead(&mut styler, i + 1, end_pos) {
                        b' ' | b'{' => {}
                        b'*' => {
                            level_next += 1;
                        }
                        b'a' => {
                            if expecting_punctuation != 0 {
                                level_next += 1;
                            }
                        }
                        b':' => {
                            if expecting_identifier != 0 {
                                level_next += 1;
                            }
                        }
                        _ => {}
                    }
                    if level_next != SC_FOLDLEVELBASE {
                        expecting_identifier = 0;
                        expecting_punctuation = 0;
                    }
                }
                let mut lev = level_min_current
                    | ((level_next | expecting_identifier | expecting_punctuation | seen_start)
                        << 16);
                if level_min_current < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_current = level_next;
                level_min_current = level_current;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerTads3 {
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
        crate::option_set::join_word_list_descriptions(TADS3_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_TADS3_WORD_LISTS {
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
        "tads3".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TADS3
    }
}

/// Module descriptor for the `tads3` lexer.
pub static LM_TADS3: LexerModule = LexerModule {
    language: SCLEX_TADS3,
    language_name: "tads3",
    word_list_descriptions: Some(TADS3_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerTads3::new()),
};
