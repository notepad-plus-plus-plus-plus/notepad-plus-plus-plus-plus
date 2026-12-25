//! Lexer for Harbour and FlagShip (xBase dialects).
//!
//! Port of Lexilla's `lexers/LexFlagship.cxx`: five keyword lists with
//! the inactive-code `_C` style twins for `#pragma begindump` blocks,
//! `.and.`/`.or.`/`.not.` word operators, `.t.`/`.f.`/`nil` constants,
//! Doxygen/JavaDoc `@keyword` handling in doc comments, `#pragma
//! begin/enddump` disabled-code machinery, `#include <...>` with the
//! `closeStringChar` carry, `^`-dates in braces, and
//! indentation-based folding with the blank-line lookahead.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric, is_ascii_char, isoperator,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const FLAGSHIP_WORD_LISTS: &[&str] = &[
    "Keywords Commands",
    "Std Library Functions",
    "Procedure, return, exit",
    "Class (oop)",
    "Doxygen keywords",
];

/// `IsAWordChar` — extended to accept accented characters.
fn is_a_word_char_fs(ch: i32) -> bool {
    ch >= 0x80 || (is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_')))
}

pub struct LexerFlagShip {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerFlagShip {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerFlagShip {
    pub fn new() -> Self {
        Self {
            keywords: (0..5).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseFlagShipDoc`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Whether all preprocessor code is styled in the preprocessor style
        // (0) or only from the initial # to the end of the command word (1,
        // the default).
        let styling_within_preprocessor = self
            .props
            .get_int("lexer.flagship.styling.within.preprocessor", 1)
            != 0;

        let mut visible_chars = 0;
        let mut close_string_char = 0;
        let mut style_before_dc_keyword = SCE_FS_DEFAULT;
        let mut b_enable_code = init_style < SCE_FS_DISABLEDCODE;

        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // Determine if the current state should terminate.
            match sc.state {
                SCE_FS_OPERATOR | SCE_FS_OPERATOR_C | SCE_FS_WORDOPERATOR => {
                    sc.set_state(if b_enable_code {
                        SCE_FS_DEFAULT
                    } else {
                        SCE_FS_DEFAULT_C
                    });
                }
                SCE_FS_IDENTIFIER | SCE_FS_IDENTIFIER_C => {
                    if !is_a_word_char_fs(sc.ch) {
                        let s = sc.get_current_string(crate::style_context::Transform::Lower);
                        if self.keywords[0].in_list(&s) {
                            sc.change_state(if b_enable_code {
                                SCE_FS_KEYWORD
                            } else {
                                SCE_FS_KEYWORD_C
                            });
                        } else if self.keywords[1].in_list(&s) {
                            sc.change_state(if b_enable_code {
                                SCE_FS_KEYWORD2
                            } else {
                                SCE_FS_KEYWORD2_C
                            });
                        } else if b_enable_code && self.keywords[2].in_list(&s) {
                            sc.change_state(SCE_FS_KEYWORD3);
                        } else if b_enable_code && self.keywords[3].in_list(&s) {
                            sc.change_state(SCE_FS_KEYWORD4);
                        } // Else, it is really an identifier...
                        sc.set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    }
                }
                SCE_FS_NUMBER => {
                    if !is_a_word_char_fs(sc.ch)
                        && !(sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    {
                        sc.set_state(SCE_FS_DEFAULT);
                    }
                }
                SCE_FS_NUMBER_C => {
                    if !is_a_word_char_fs(sc.ch) && sc.ch != i32::from(b'.') {
                        sc.set_state(SCE_FS_DEFAULT_C);
                    }
                }
                SCE_FS_CONSTANT => {
                    if !is_a_word_char_fs(sc.ch) {
                        sc.set_state(SCE_FS_DEFAULT);
                    }
                }
                SCE_FS_STRING | SCE_FS_STRING_C => {
                    if sc.ch == close_string_char {
                        sc.forward_set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    } else if sc.at_line_end {
                        sc.change_state(if b_enable_code {
                            SCE_FS_STRINGEOL
                        } else {
                            SCE_FS_STRINGEOL_C
                        });
                    }
                }
                SCE_FS_STRINGEOL | SCE_FS_STRINGEOL_C => {
                    if sc.at_line_start {
                        sc.set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    }
                }
                SCE_FS_COMMENTDOC | SCE_FS_COMMENTDOC_C => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        if (is_a_space(sc.ch_prev) || sc.ch_prev == i32::from(b'*'))
                            && (!is_a_space(sc.ch_next))
                        {
                            style_before_dc_keyword = if b_enable_code {
                                SCE_FS_COMMENTDOC
                            } else {
                                SCE_FS_COMMENTDOC_C
                            };
                            sc.set_state(SCE_FS_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_FS_COMMENT | SCE_FS_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_FS_DEFAULT);
                    }
                }
                SCE_FS_COMMENTLINEDOC | SCE_FS_COMMENTLINEDOC_C => {
                    if sc.at_line_start {
                        sc.set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        if (is_a_space(sc.ch_prev)
                            || sc.ch_prev == i32::from(b'/')
                            || sc.ch_prev == i32::from(b'!'))
                            && (!is_a_space(sc.ch_next))
                        {
                            style_before_dc_keyword = if b_enable_code {
                                SCE_FS_COMMENTLINEDOC
                            } else {
                                SCE_FS_COMMENTLINEDOC_C
                            };
                            sc.set_state(SCE_FS_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_FS_COMMENTDOCKEYWORD => {
                    if (style_before_dc_keyword == SCE_FS_COMMENTDOC
                        || style_before_dc_keyword == SCE_FS_COMMENTDOC_C)
                        && sc.matches2(b'*', b'/')
                    {
                        sc.change_state(SCE_FS_COMMENTDOCKEYWORDERROR);
                        sc.forward();
                        sc.forward_set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    } else if !is_doxygen_char_fs(sc.ch) {
                        let s = sc.get_current_string(crate::style_context::Transform::Lower);
                        // Compare against s + 1 (skip the introducer char).
                        let ok =
                            is_a_space(sc.ch) && s.len() > 1 && self.keywords[4].in_list(&s[1..]);
                        if !ok {
                            sc.change_state(SCE_FS_COMMENTDOCKEYWORDERROR);
                        }
                        sc.set_state(style_before_dc_keyword);
                    }
                }
                SCE_FS_PREPROCESSOR | SCE_FS_PREPROCESSOR_C => {
                    if sc.at_line_end {
                        if !(sc.ch_prev == i32::from(b';')
                            || sc.get_relative(-2, b'\0') == i32::from(b';'))
                        {
                            sc.set_state(if b_enable_code {
                                SCE_FS_DEFAULT
                            } else {
                                SCE_FS_DEFAULT_C
                            });
                        }
                    } else if styling_within_preprocessor {
                        if is_a_space_or_tab(sc.ch) {
                            sc.set_state(if b_enable_code {
                                SCE_FS_DEFAULT
                            } else {
                                SCE_FS_DEFAULT_C
                            });
                        }
                    } else if sc.matches2(b'/', b'*')
                        || sc.matches2(b'/', b'/')
                        || sc.matches2(b'&', b'&')
                    {
                        sc.set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    }
                }
                SCE_FS_DISABLEDCODE => {
                    if sc.ch == i32::from(b'#') && visible_chars == 0 {
                        sc.set_state(if b_enable_code {
                            SCE_FS_PREPROCESSOR
                        } else {
                            SCE_FS_PREPROCESSOR_C
                        });
                        // Skip whitespace between # and preprocessor word
                        loop {
                            sc.forward();
                            if !(is_a_space_or_tab(sc.ch) && sc.more()) {
                                break;
                            }
                        }
                        if sc.matches_ignore_case(b"pragma") {
                            sc.forward_by(6);
                            // Skip more whitespace until keyword
                            loop {
                                sc.forward();
                                if !(is_a_space_or_tab(sc.ch) && sc.more()) {
                                    break;
                                }
                            }
                            if sc.matches_ignore_case(b"enddump")
                                || sc.matches_ignore_case(b"__endtext")
                            {
                                b_enable_code = true;
                                sc.set_state(SCE_FS_DISABLEDCODE);
                                sc.forward_by(if sc.ch == i32::from(b'_') { 8 } else { 6 });
                                sc.forward_set_state(SCE_FS_DEFAULT);
                            } else {
                                sc.change_state(SCE_FS_DISABLEDCODE);
                            }
                        } else {
                            sc.change_state(SCE_FS_DISABLEDCODE);
                        }
                    }
                }
                SCE_FS_DATE => {
                    if sc.ch == i32::from(b'}') {
                        sc.forward_set_state(SCE_FS_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_FS_STRINGEOL);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_FS_DEFAULT || sc.state == SCE_FS_DEFAULT_C {
                if b_enable_code
                    && (sc.matches_ignore_case(b".and.") || sc.matches_ignore_case(b".not."))
                {
                    sc.set_state(SCE_FS_WORDOPERATOR);
                    sc.forward_by(4);
                } else if b_enable_code && sc.matches_ignore_case(b".or.") {
                    sc.set_state(SCE_FS_WORDOPERATOR);
                    sc.forward_by(3);
                } else if b_enable_code
                    && (sc.matches_ignore_case(b".t.")
                        || sc.matches_ignore_case(b".f.")
                        || (!is_a_word_char_fs(sc.get_relative(3, b'\0'))
                            && sc.matches_ignore_case(b"nil")))
                {
                    sc.set_state(SCE_FS_CONSTANT);
                    sc.forward_by(2);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(if b_enable_code {
                        SCE_FS_COMMENTDOC
                    } else {
                        SCE_FS_COMMENTDOC_C
                    });
                    sc.forward();
                } else if b_enable_code && sc.matches2(b'&', b'&') {
                    sc.set_state(SCE_FS_COMMENTLINE);
                    sc.forward();
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(if b_enable_code {
                        SCE_FS_COMMENTLINEDOC
                    } else {
                        SCE_FS_COMMENTLINEDOC_C
                    });
                    sc.forward();
                } else if b_enable_code && sc.ch == i32::from(b'*') && visible_chars == 0 {
                    sc.set_state(SCE_FS_COMMENT);
                } else if sc.ch == i32::from(b'"') || sc.ch == i32::from(b'\'') {
                    sc.set_state(if b_enable_code {
                        SCE_FS_STRING
                    } else {
                        SCE_FS_STRING_C
                    });
                    close_string_char = sc.ch;
                } else if close_string_char == i32::from(b'>') && sc.ch == i32::from(b'<') {
                    sc.set_state(if b_enable_code {
                        SCE_FS_STRING
                    } else {
                        SCE_FS_STRING_C
                    });
                } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                    sc.set_state(if b_enable_code {
                        SCE_FS_PREPROCESSOR
                    } else {
                        SCE_FS_PREPROCESSOR_C
                    });
                    // Skip whitespace between # and preprocessor word
                    loop {
                        sc.forward();
                        if !(is_a_space_or_tab(sc.ch) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(if b_enable_code {
                            SCE_FS_DEFAULT
                        } else {
                            SCE_FS_DEFAULT_C
                        });
                    } else if sc.matches_ignore_case(b"include") {
                        if styling_within_preprocessor {
                            close_string_char = i32::from(b'>');
                        }
                    } else if sc.matches_ignore_case(b"pragma") {
                        sc.forward_by(6);
                        // Skip more whitespace until keyword
                        loop {
                            sc.forward();
                            if !(is_a_space_or_tab(sc.ch) && sc.more()) {
                                break;
                            }
                        }
                        if sc.matches_ignore_case(b"begindump")
                            || sc.matches_ignore_case(b"__cstream")
                        {
                            b_enable_code = false;
                            if styling_within_preprocessor {
                                sc.set_state(SCE_FS_DISABLEDCODE);
                                sc.forward_by(8);
                                sc.forward_set_state(SCE_FS_DEFAULT_C);
                            } else {
                                sc.set_state(SCE_FS_DISABLEDCODE);
                            }
                        } else if sc.matches_ignore_case(b"enddump")
                            || sc.matches_ignore_case(b"__endtext")
                        {
                            b_enable_code = true;
                            sc.set_state(SCE_FS_DISABLEDCODE);
                            sc.forward_by(if sc.ch == i32::from(b'_') { 8 } else { 6 });
                            sc.forward_set_state(SCE_FS_DEFAULT);
                        }
                    }
                } else if b_enable_code && sc.ch == i32::from(b'{') {
                    // Date or operator
                    let mut p: isize = 0;
                    let end_pos = start_pos as isize + length;
                    let mut ch_seek;
                    loop {
                        // Skip whitespace
                        p += 1;
                        ch_seek = sc.get_relative(p, b'\0');
                        if !(is_a_space_or_tab(ch_seek) && (sc.current_pos as isize + p) < end_pos)
                        {
                            break;
                        }
                    }
                    if ch_seek == i32::from(b'^') {
                        sc.set_state(SCE_FS_DATE);
                    } else {
                        sc.set_state(SCE_FS_OPERATOR);
                    }
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(if b_enable_code {
                        SCE_FS_NUMBER
                    } else {
                        SCE_FS_NUMBER_C
                    });
                } else if is_a_word_char_fs(sc.ch) {
                    sc.set_state(if b_enable_code {
                        SCE_FS_IDENTIFIER
                    } else {
                        SCE_FS_IDENTIFIER_C
                    });
                } else if isoperator(sc.ch) || (b_enable_code && sc.ch == i32::from(b'@')) {
                    sc.set_state(if b_enable_code {
                        SCE_FS_OPERATOR
                    } else {
                        SCE_FS_OPERATOR_C
                    });
                }
            }

            if sc.at_line_end {
                visible_chars = 0;
                close_string_char = 0;
            }
            if !is_a_space(sc.ch) {
                visible_chars += 1;
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `FoldFlagShipDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;

        // Backtrack to previous line in case need to fix its fold status
        let mut start_pos = start_pos as isize;
        let mut line_current = styler.get_line(start_pos);
        if start_pos > 0 && line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
        }
        let mut space_flags = 0;
        let mut indent_current = styler.indent_amount(line_current, &mut space_flags, None);
        let mut ch_next = styler.char_at(start_pos);
        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if (ch == b'\r' && ch_next != b'\n') || (ch == b'\n') || (i == end_pos - 1) {
                let mut lev = indent_current;
                let indent_next = styler.indent_amount(line_current + 1, &mut space_flags, None);
                if indent_current & SC_FOLDLEVELWHITEFLAG == 0 {
                    if (indent_current & SC_FOLDLEVELNUMBERMASK)
                        < (indent_next & SC_FOLDLEVELNUMBERMASK)
                    {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    } else if indent_next & SC_FOLDLEVELWHITEFLAG != 0 {
                        let mut space_flags2 = 0;
                        let indent_next2 =
                            styler.indent_amount(line_current + 2, &mut space_flags2, None);
                        if (indent_current & SC_FOLDLEVELNUMBERMASK)
                            < (indent_next2 & SC_FOLDLEVELNUMBERMASK)
                        {
                            lev |= SC_FOLDLEVELHEADERFLAG;
                        }
                    }
                }
                indent_current = indent_next;
                styler.set_level(line_current, lev);
                line_current += 1;
            }
            i += 1;
        }
    }
}

/// `setDoxygen(CharacterSet::setAlpha, "$@\\&<>#{}[]")`.
fn is_doxygen_char_fs(ch: i32) -> bool {
    is_ascii_char(ch)
        && (crate::character_set::is_upper_or_lower_case(ch)
            || crate::AnyOf!(
                ch,
                i32::from(b'$'),
                i32::from(b'@'),
                i32::from(b'\\'),
                i32::from(b'&'),
                i32::from(b'<'),
                i32::from(b'>'),
                i32::from(b'#'),
                i32::from(b'{'),
                i32::from(b'}'),
                i32::from(b'['),
                i32::from(b']')
            ))
}

impl Lexer5 for LexerFlagShip {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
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
        crate::option_set::join_word_list_descriptions(FLAGSHIP_WORD_LISTS)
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
        "flagship".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_FLAGSHIP
    }
}

/// Module descriptor for the `flagship` lexer.
pub static LM_FLAGSHIP: LexerModule = LexerModule {
    language: SCLEX_FLAGSHIP,
    language_name: "flagship",
    word_list_descriptions: Some(FLAGSHIP_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerFlagShip::new()),
};
