//! Lexer for Tcl.
//!
//! Port of Lexilla's `lexers/LexTCL.cxx` (the colouriser performs the
//! folding as well; upstream registers no separate folder): nine keyword
//! slots, `{keyword}` expansion words, `${}` brace substitution, `$var`
//! and `$var(...)` substitution with comma handling, `#` comments with
//! `#~` block and `#`/`#-` comment boxes, quoted words with `[`/`]`
//! sub-command tracking, `-modifier` words, numbers including `#hex`
//! after operators, command-expected tracking across line ends, and
//! comment-box/open-quote/open-comment line states carried through
//! `SetLineState` with fold levels encoded in the high bits.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::too_many_arguments
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_digit_in_base, is_alpha_numeric, is_upper_or_lower_case, isoperator,
    isspacechar, make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPosition;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::join_word_list_descriptions;
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const TCL_WORD_LIST_DESC: &[&str] = &[
    "TCL Keywords",
    "TK Keywords",
    "iTCL Keywords",
    "tkCommands",
    "expand",
    "user1",
    "user2",
    "user3",
    "user4",
];

const SCE_TCL_UPPER_BOUND_UNUSED: i32 = 0; // keeps constant list aligned; not used

fn is_a_word_char(ch: i32) -> bool {
    // Extended to accept accented characters
    ch >= 0x80
        || is_alpha_numeric(ch)
        || ch == i32::from(b'_')
        || ch == i32::from(b':')
        || ch == i32::from(b'.')
    // : name space separator
}

fn is_a_word_start(ch: i32) -> bool {
    ch >= 0x80 || ch == i32::from(b':') || is_upper_or_lower_case(ch) || ch == i32::from(b'_')
}

fn is_a_number_char(ch: i32) -> bool {
    // Not exactly following number definition (several dots are seen as OK, etc.)
    // but probably enough in most cases.
    (ch < 0x80)
        && (is_a_digit_in_base(ch, 0x10)
            || make_upper_case(ch) == i32::from(b'E')
            || ch == i32::from(b'.')
            || ch == i32::from(b'-')
            || ch == i32::from(b'+'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineState {
    Default,
    OpenComment,
    OpenDoubleQuote,
    CommentBox,
}
const LS_MASK_STATE: i32 = 0xf;
const LS_COMMAND_EXPECTED: i32 = 16;
const LS_BRACE_ONLY: i32 = 32;

pub struct LexerTCL {
    keywordlists: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerTCL {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTCL {
    pub fn new() -> Self {
        Self {
            keywordlists: (0..9).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if (n as usize) < self.keywordlists.len() && self.keywordlists[n as usize].set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

    fn is_comment(state: i32) -> bool {
        state == SCE_TCL_COMMENT
            || state == SCE_TCL_COMMENTLINE
            || state == SCE_TCL_COMMENT_BOX
            || state == SCE_TCL_BLOCK_COMMENT
    }

    #[allow(clippy::needless_late_init)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut comment_level = false;
        let mut sub_brace = false; // substitution begin with a brace ${.....}
        let mut line_state = LineState::Default;
        let mut prev_slash = false;
        let mut current_level: i32 = 0;
        let mut expected = false;
        let mut sub_paren = false;

        let mut current_line;
        let overlap_start;
        {
            let probe = LexAccessor::new(doc);
            current_line = probe.get_line(start_pos as SciPosition);
            if current_line > 0 {
                current_line -= 1;
            }
            overlap_start = probe.line_start(current_line);
        }
        let mut length = length;
        length += start_pos as SciPosition - overlap_start;
        // make sure lines overlap
        let start_pos = overlap_start as usize;

        let keywords = &self.keywordlists[0];
        let keywords2 = &self.keywordlists[1];
        let keywords3 = &self.keywordlists[2];
        let keywords4 = &self.keywordlists[3];
        let keywords5 = &self.keywordlists[4];
        let keywords6 = &self.keywordlists[5];
        let keywords7 = &self.keywordlists[6];
        let keywords8 = &self.keywordlists[7];
        let keywords9 = &self.keywordlists[8];

        let mut styler = LexAccessor::new(doc);

        if current_line > 0 {
            let ls = styler.get_line_state(current_line - 1);
            line_state = match ls & LS_MASK_STATE {
                1 => LineState::OpenComment,
                2 => LineState::OpenDoubleQuote,
                3 => LineState::CommentBox,
                _ => LineState::Default,
            };
            expected = LS_COMMAND_EXPECTED == (ls & LS_COMMAND_EXPECTED);
            sub_brace = LS_BRACE_ONLY == (ls & LS_BRACE_ONLY);
            current_level = styler.level_at(current_line - 1) >> 17;
            comment_level = ((styler.level_at(current_line - 1) >> 16) & 1) != 0;
        } else {
            styler.set_level(0, SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        }
        let mut visible_chars = false;

        let mut previous_level = current_level;
        let styler2 = styler;
        let mut sc = StyleContext::new(start_pos, length, SCE_TCL_DEFAULT, styler2);

        // The C++ loop uses `for (;; sc.Forward())` with a `next:` label;
        // `continue 'body'` here restarts without Forward (`goto next`),
        // while `sc.forward(); continue 'body';` replicates `continue`.
        'body: loop {
            if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                // only ignore \r on PC process on the mac
                sc.forward();
                continue 'body;
            }
            let at_end = !sc.more(); // make sure we coloured the last word
            if line_state != LineState::Default {
                sc.set_state(SCE_TCL_DEFAULT);
                if line_state == LineState::OpenComment {
                    sc.set_state(SCE_TCL_COMMENTLINE);
                } else if line_state == LineState::OpenDoubleQuote {
                    sc.set_state(SCE_TCL_IN_QUOTE);
                } else if line_state == LineState::CommentBox
                    && (sc.ch == i32::from(b'#')
                        || (sc.ch == i32::from(b' ') && sc.ch_next == i32::from(b'#')))
                {
                    sc.set_state(SCE_TCL_COMMENT_BOX);
                }
                line_state = LineState::Default;
            }
            if sub_brace {
                // ${ overrides every thing even \ except }
                if sc.ch == i32::from(b'}') {
                    sub_brace = false;
                    sc.set_state(SCE_TCL_OPERATOR);
                    sc.forward_set_state(SCE_TCL_DEFAULT);
                    continue 'body;
                } else {
                    sc.set_state(SCE_TCL_SUB_BRACE);
                }
                if !sc.at_line_end {
                    sc.forward();
                    continue 'body;
                }
            } else if sc.state == SCE_TCL_DEFAULT || sc.state == SCE_TCL_OPERATOR {
                expected &=
                    isspacechar(sc.ch) || is_a_word_start(sc.ch) || sc.ch == i32::from(b'#');
            } else if sc.state == SCE_TCL_SUBSTITUTION {
                match sc.ch {
                    0x28 /* ( */ => {
                        sub_paren = true;
                        sc.set_state(SCE_TCL_OPERATOR);
                        sc.forward_set_state(SCE_TCL_SUBSTITUTION);
                        continue 'body;
                    }
                    0x29 /* ) */ => {
                        sc.set_state(SCE_TCL_OPERATOR);
                        sub_paren = false;
                        sc.forward();
                        continue 'body;
                    }
                    0x24 /* $ */ => {
                        sc.forward();
                        continue 'body;
                    }
                    0x2C /* , */ => {
                        sc.set_state(SCE_TCL_OPERATOR);
                        if sub_paren {
                            sc.forward_set_state(SCE_TCL_SUBSTITUTION);
                            continue 'body; // Already forwarded so avoid loop's Forward()
                        }
                        sc.forward();
                        continue 'body;
                    }
                    _ => {
                        // maybe spaces should be allowed ???
                        if !is_a_word_char(sc.ch) {
                            // probably the code is wrong
                            sc.set_state(SCE_TCL_DEFAULT);
                            sub_paren = false;
                        }
                    }
                }
            } else if Self::is_comment(sc.state) {
                // keep the comment state
            } else if !is_a_word_char(sc.ch) {
                if (sc.state == SCE_TCL_IDENTIFIER && expected) || sc.state == SCE_TCL_MODIFIER {
                    let mut buf = [0u8; 100];
                    sc.get_current(&mut buf);
                    let mut len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    if len > 0 && buf[len - 1] == b'\r' {
                        len -= 1;
                    }
                    let mut s = String::from_utf8_lossy(&buf[..len]).into_owned();
                    let mut view = s.as_str();
                    while view.starts_with(':') {
                        // ignore leading : like in ::set a 10
                        view = &view[1..];
                    }
                    s = view.to_string();
                    let quote = sc.state == SCE_TCL_IN_QUOTE;
                    if comment_level || expected {
                        if keywords.in_list_str(&s) {
                            sc.change_state(if quote {
                                SCE_TCL_WORD_IN_QUOTE
                            } else {
                                SCE_TCL_WORD
                            });
                        } else if keywords2.in_list_str(&s) {
                            sc.change_state(if quote {
                                SCE_TCL_WORD_IN_QUOTE
                            } else {
                                SCE_TCL_WORD2
                            });
                        } else if keywords3.in_list_str(&s) {
                            sc.change_state(if quote {
                                SCE_TCL_WORD_IN_QUOTE
                            } else {
                                SCE_TCL_WORD3
                            });
                        } else if keywords4.in_list_str(&s) {
                            sc.change_state(if quote {
                                SCE_TCL_WORD_IN_QUOTE
                            } else {
                                SCE_TCL_WORD4
                            });
                        } else if sc.get_relative(-(s.len() as isize) - 1, 0) == i32::from(b'{')
                            && keywords5.in_list_str(&s)
                            && sc.ch == i32::from(b'}')
                        {
                            // {keyword} exactly no spaces
                            sc.change_state(SCE_TCL_EXPAND);
                        }
                        if keywords6.in_list_str(&s) {
                            sc.change_state(SCE_TCL_WORD5);
                        } else if keywords7.in_list_str(&s) {
                            sc.change_state(SCE_TCL_WORD6);
                        } else if keywords8.in_list_str(&s) {
                            sc.change_state(SCE_TCL_WORD7);
                        } else if keywords9.in_list_str(&s) {
                            sc.change_state(SCE_TCL_WORD8);
                        }
                    }
                    expected = false;
                    sc.set_state(if quote {
                        SCE_TCL_IN_QUOTE
                    } else {
                        SCE_TCL_DEFAULT
                    });
                } else if sc.state == SCE_TCL_MODIFIER || sc.state == SCE_TCL_IDENTIFIER {
                    sc.set_state(SCE_TCL_DEFAULT);
                }
            }
            if at_end {
                break 'body;
            }
            if sc.at_line_end {
                line_state = LineState::Default;
                current_line = sc.styler.get_line(sc.current_pos as SciPosition);
                if fold_comment && sc.state != SCE_TCL_COMMENT && Self::is_comment(sc.state) {
                    if current_level == 0 {
                        current_level += 1;
                        comment_level = true;
                    }
                } else if visible_chars && comment_level {
                    current_level -= 1;
                    previous_level -= 1;
                    comment_level = false;
                }
                let mut flag = 0;
                if !visible_chars && fold_compact {
                    flag = SC_FOLDLEVELWHITEFLAG;
                }
                if current_level > previous_level {
                    flag = SC_FOLDLEVELHEADERFLAG;
                }
                sc.styler.set_level(
                    current_line,
                    flag + previous_level
                        + SC_FOLDLEVELBASE
                        + (current_level << 17)
                        + (i32::from(comment_level) << 16),
                );

                // Update the line state, so it can be seen by next line
                if sc.state == SCE_TCL_IN_QUOTE {
                    line_state = LineState::OpenDoubleQuote;
                } else if prev_slash {
                    if Self::is_comment(sc.state) {
                        line_state = LineState::OpenComment;
                    }
                } else if sc.state == SCE_TCL_COMMENT_BOX {
                    line_state = LineState::CommentBox;
                }
                sc.styler.set_line_state(
                    current_line,
                    (if sub_brace { LS_BRACE_ONLY } else { 0 })
                        | (if expected { LS_COMMAND_EXPECTED } else { 0 })
                        | match line_state {
                            LineState::Default => 0,
                            LineState::OpenComment => 1,
                            LineState::OpenDoubleQuote => 2,
                            LineState::CommentBox => 3,
                        },
                );
                if line_state == LineState::CommentBox {
                    sc.forward_set_state(SCE_TCL_COMMENT_BOX);
                } else if line_state == LineState::OpenDoubleQuote {
                    sc.forward_set_state(SCE_TCL_IN_QUOTE);
                } else {
                    sc.forward_set_state(SCE_TCL_DEFAULT);
                }
                prev_slash = false;
                previous_level = current_level;
                visible_chars = false;
                continue 'body;
            }

            if prev_slash {
                prev_slash = false;
                if sc.ch == i32::from(b'#') && is_a_number_char(sc.ch_next) {
                    sc.forward_set_state(SCE_TCL_NUMBER);
                }
                sc.forward();
                continue 'body;
            }
            prev_slash = sc.ch == i32::from(b'\\');
            if Self::is_comment(sc.state) {
                sc.forward();
                continue 'body;
            }
            if sc.at_line_start {
                visible_chars = false;
                if sc.state != SCE_TCL_IN_QUOTE && !Self::is_comment(sc.state) {
                    sc.set_state(SCE_TCL_DEFAULT);
                    expected = is_a_word_start(sc.ch) || isspacechar(sc.ch);
                }
            }

            match sc.state {
                SCE_TCL_NUMBER => {
                    if !is_a_number_char(sc.ch) {
                        sc.set_state(SCE_TCL_DEFAULT);
                    }
                }
                SCE_TCL_IN_QUOTE => {
                    if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_TCL_DEFAULT);
                        visible_chars = true; // necessary if a " is the first and only character on a line
                        continue 'body;
                    } else if sc.ch == i32::from(b'[')
                        || sc.ch == i32::from(b']')
                        || sc.ch == i32::from(b'$')
                    {
                        sc.set_state(SCE_TCL_OPERATOR);
                        expected = sc.ch == i32::from(b'[');
                        sc.forward_set_state(SCE_TCL_IN_QUOTE);
                        continue 'body;
                    } else {
                        sc.forward();
                        continue 'body;
                    }
                }
                SCE_TCL_OPERATOR => {
                    sc.set_state(SCE_TCL_DEFAULT);
                }
                _ => {}
            }

            if sc.ch == i32::from(b'#') {
                if visible_chars {
                    if sc.state != SCE_TCL_IN_QUOTE && expected {
                        sc.set_state(SCE_TCL_COMMENT);
                    }
                } else {
                    sc.set_state(SCE_TCL_COMMENTLINE);
                    if sc.ch_next == i32::from(b'~') {
                        sc.set_state(SCE_TCL_BLOCK_COMMENT);
                    }
                    if sc.at_line_start
                        && (sc.ch_next == i32::from(b'#') || sc.ch_next == i32::from(b'-'))
                    {
                        sc.set_state(SCE_TCL_COMMENT_BOX);
                    }
                }
            }

            if !isspacechar(sc.ch) {
                visible_chars = true;
            }

            if sc.ch == i32::from(b'\\') {
                prev_slash = true;
                sc.forward();
                continue 'body;
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_TCL_DEFAULT {
                if is_a_word_start(sc.ch) {
                    sc.set_state(SCE_TCL_IDENTIFIER);
                } else if is_a_digit(sc.ch) && !is_a_word_char(sc.ch_prev) {
                    sc.set_state(SCE_TCL_NUMBER);
                } else {
                    match sc.ch {
                        0x22 /* " */ => {
                            sc.set_state(SCE_TCL_IN_QUOTE);
                        }
                        0x7B /* { */ => {
                            sc.set_state(SCE_TCL_OPERATOR);
                            expected = true;
                            current_level += 1;
                        }
                        0x7D /* } */ => {
                            sc.set_state(SCE_TCL_OPERATOR);
                            expected = true;
                            current_level -= 1;
                        }
                        0x5B /* [ */ => {
                            expected = true;
                            sc.set_state(SCE_TCL_OPERATOR);
                        }
                        0x5D | 0x28 | 0x29 /* ] ( ) */ => {
                            sc.set_state(SCE_TCL_OPERATOR);
                        }
                        0x3B /* ; */ => {
                            expected = true;
                        }
                        0x24 /* $ */ => {
                            sub_paren = false;
                            if sc.ch_next != i32::from(b'{') {
                                sc.set_state(SCE_TCL_SUBSTITUTION);
                            } else {
                                sc.set_state(SCE_TCL_OPERATOR); // $
                                sc.forward(); // {
                                sc.forward_set_state(SCE_TCL_SUB_BRACE);
                                sub_brace = true;
                            }
                        }
                        0x23 /* # */ => {
                            if (isspacechar(sc.ch_prev) || isoperator(sc.ch_prev))
                                && is_a_digit_in_base(sc.ch_next, 0x10)
                            {
                                sc.set_state(SCE_TCL_NUMBER);
                            }
                        }
                        0x2D /* - */ => {
                            sc.set_state(if is_a_digit(sc.ch_next) {
                                SCE_TCL_NUMBER
                            } else {
                                SCE_TCL_MODIFIER
                            });
                        }
                        _ => {
                            if isoperator(sc.ch) {
                                sc.set_state(SCE_TCL_OPERATOR);
                            }
                        }
                    }
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerTCL {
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
        self.props.set(key, val);
        0
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        join_word_list_descriptions(TCL_WORD_LIST_DESC)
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
        // initStyle is ignored by the reference (state forced to SCE_TCL_DEFAULT).
        self.colourise(start_pos, length_doc, init_style, doc)
    }

    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // this code supports folding in the colourizer (upstream passes 0 as folder)
    }

    fn get_name(&mut self) -> String {
        "tcl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TCL
    }
}

/// Module descriptor for the `tcl` lexer.
pub static LM_TCL: LexerModule = LexerModule {
    language: SCLEX_TCL,
    language_name: "tcl",
    word_list_descriptions: Some(TCL_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerTCL::new()),
};

const _: i32 = SCE_TCL_UPPER_BOUND_UNUSED;
