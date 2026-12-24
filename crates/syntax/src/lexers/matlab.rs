//! Lexer for Matlab and Octave.
//!
//! Port of Lexilla's `lexers/LexMatlab.cxx` (shared colouriser and folder
//! for the `matlab` and `octave` lexers): transpose-vs-string apostrophe
//! tracking, `end` as keyword or number depending on bracket depth, `!`
//! shell commands (matlab) or operators (octave), `...` continuation
//! comments, single/double quoted strings, numbers with hex/suffix parts,
//! nested block comments `%{`/`%}` tracked in the line state, `function`/
//! `arguments` block and classdef scopes, and keyword-driven folding with
//! the next level in the high 16 bits of each fold level.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::needless_late_init
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_upper_or_lower_case, isoperator,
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

const MATLAB_WORD_LIST_DESC: &[&str] = &["Keywords"];
const OCTAVE_WORD_LIST_DESC: &[&str] = &["Keywords"];

fn is_matlab_comment_char(c: i32) -> bool {
    c == i32::from(b'%')
}

fn is_octave_comment_char(c: i32) -> bool {
    c == i32::from(b'%') || c == i32::from(b'#')
}

fn lower_case(c: i32) -> i32 {
    if (c >= i32::from(b'A')) && (c <= i32::from(b'Z')) {
        return i32::from(b'a') + c - i32::from(b'A');
    }
    c
}

fn check_keyword_fold_point(s: &[u8]) -> i32 {
    if s == b"if"
        || s == b"for"
        || s == b"switch"
        || s == b"while"
        || s == b"try"
        || s == b"do"
        || s == b"parfor"
        || s == b"classdef"
        || s == b"spmd"
        || s == b"arguments"
        || s == b"methods"
        || s == b"properties"
        || s == b"events"
        || s == b"function"
    {
        return 1;
    }
    if s.starts_with(b"end") || s == b"until" {
        return -1;
    }
    0
}

fn is_space_to_eol(start_pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let line = styler.get_line(start_pos);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in start_pos..eol_pos {
        let ch = styler.char_at(i);
        if !is_a_space(i32::from(ch)) {
            return false;
        }
    }
    true
}

const MATLAB_STATE_FOLD_LVL_OFFSET: i32 = 8;
const MATLAB_STATE_FOLD_LVL_MASK: i32 = 0xFF00;
const MATLAB_STATE_FLAGS_OFFSET: i32 = 16;
const MATLAB_STATE_COMM_DEPTH_OFFSET: i32 = 0;
const MATLAB_STATE_COMM_DEPTH_MASK: i32 = 0xFF;
const MATLAB_STATE_EXPECTING_ARG_BLOCK: i32 = 1 << MATLAB_STATE_FLAGS_OFFSET;
const MATLAB_STATE_IN_CLASS_SCOPE: i32 = 1 << (MATLAB_STATE_FLAGS_OFFSET + 1);
const MATLAB_STATE_IN_ARGUMENTS_SCOPE: i32 = 1 << (MATLAB_STATE_FLAGS_OFFSET + 2);

fn compose_line_state(
    comment_depth: i32,
    folding_level: i32,
    expecting_arguments_block: i32,
    in_class_scope: i32,
    in_arguments_scope: i32,
) -> i32 {
    ((comment_depth << MATLAB_STATE_COMM_DEPTH_OFFSET) & MATLAB_STATE_COMM_DEPTH_MASK)
        | ((folding_level << MATLAB_STATE_FOLD_LVL_OFFSET) & MATLAB_STATE_FOLD_LVL_MASK)
        | (expecting_arguments_block & MATLAB_STATE_EXPECTING_ARG_BLOCK)
        | (in_class_scope & MATLAB_STATE_IN_CLASS_SCOPE)
        | (in_arguments_scope & MATLAB_STATE_IN_ARGUMENTS_SCOPE)
}

fn colourise_matlab_octave_doc(
    keywords: &WordList,
    start_pos: usize,
    length: isize,
    init_style: i32,
    doc: &mut dyn Document,
    is_comment_char: fn(i32) -> bool,
    ismatlab: bool,
) {
    let mut styler = LexAccessor::new(doc);
    styler.start_at(start_pos);

    // boolean for when the ' is allowed to be transpose vs the start/end
    // of a string
    let mut transpose = false;

    // count of brackets as boolean for when end could be an operator not a keyword
    let mut allow_end_op = 0;

    // approximate position of first non space character in a line
    let mut non_space_column: i32 = -1;
    // approximate column position of the current character in a line
    let mut column: i32 = 0;

    // This line contains a function declaration
    let mut func_declaration_line = false;
    // We've just seen "function" keyword, so now we may expect the "arguments"
    // keyword opening the corresponding code block
    let mut expecting_arguments_block: i32 = 0;
    // We saw "arguments" keyword, but not the closing "end"
    let mut in_arguments_scope: i32 = 0;
    // Current line's folding level
    let mut folding_level: i32 = 0;
    // Current line in in class scope
    let mut in_class_scope: i32 = 0;

    // use the line state of each line to store the block comment depth
    let mut cur_line = styler.get_line(start_pos as SciPosition);
    let mut comment_depth: i32 = 0;
    // Restore the previous line's state, if there was such a line
    if cur_line > 0 {
        let prev_state = styler.get_line_state(cur_line - 1);
        comment_depth =
            (prev_state & MATLAB_STATE_COMM_DEPTH_MASK) >> MATLAB_STATE_COMM_DEPTH_OFFSET;
        folding_level = (prev_state & MATLAB_STATE_FOLD_LVL_MASK) >> MATLAB_STATE_FOLD_LVL_OFFSET;
        expecting_arguments_block = prev_state & MATLAB_STATE_EXPECTING_ARG_BLOCK;
        in_class_scope = prev_state & MATLAB_STATE_IN_CLASS_SCOPE;
        in_arguments_scope = prev_state & MATLAB_STATE_IN_ARGUMENTS_SCOPE;
    }

    let styler2 = styler;
    let mut sc = StyleContext::new(start_pos, length, init_style, styler2);

    loop {
        if !sc.more() {
            break;
        }

        if sc.at_line_start {
            // set the line state to the current commentDepth
            cur_line = sc.styler.get_line(sc.current_pos as SciPosition);
            sc.styler.set_line_state(
                cur_line,
                compose_line_state(
                    comment_depth,
                    folding_level,
                    expecting_arguments_block,
                    in_class_scope,
                    in_arguments_scope,
                ),
            );

            // reset the column to 0, nonSpace to -1 (not set)
            column = 0;
            non_space_column = -1;

            // Reset the flag
            func_declaration_line = false;
        }

        // Semicolon ends function declaration
        // This condition is for one line functions support
        if sc.ch_prev == i32::from(b';') {
            func_declaration_line = false;
        }

        // Only comments allowed between the function declaration and the
        // arguments code block
        if expecting_arguments_block != 0 && !(func_declaration_line || in_arguments_scope != 0) {
            if (sc.state != SCE_MATLAB_KEYWORD)
                && (sc.state != SCE_MATLAB_COMMENT)
                && (sc.state != SCE_MATLAB_DEFAULT)
                && !(sc.state == SCE_MATLAB_OPERATOR && sc.ch_prev == i32::from(b';'))
            {
                expecting_arguments_block = 0;
                sc.styler.set_line_state(
                    cur_line,
                    compose_line_state(
                        comment_depth,
                        folding_level,
                        expecting_arguments_block,
                        in_class_scope,
                        in_arguments_scope,
                    ),
                );
            }
        }

        // We've just left the class scope
        if (folding_level == 0) && in_class_scope != 0 {
            in_class_scope = 0;
        }

        // save the column position of first non space character in a line
        if (non_space_column == -1) && !is_a_space(sc.ch) {
            non_space_column = column;
        }

        // check for end of states
        if sc.state == SCE_MATLAB_OPERATOR {
            if sc.ch_prev == i32::from(b'.') {
                if sc.ch == i32::from(b'*')
                    || sc.ch == i32::from(b'/')
                    || sc.ch == i32::from(b'\\')
                    || sc.ch == i32::from(b'^')
                {
                    sc.forward_set_state(SCE_MATLAB_DEFAULT);
                    transpose = false;
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_MATLAB_DEFAULT);
                    transpose = true;
                } else if sc.ch == i32::from(b'.') && sc.ch_next == i32::from(b'.') {
                    // we werent an operator, but a '...'
                    sc.change_state(SCE_MATLAB_COMMENT);
                    transpose = false;
                } else {
                    sc.set_state(SCE_MATLAB_DEFAULT);
                }
            } else {
                sc.set_state(SCE_MATLAB_DEFAULT);
            }
        } else if sc.state == SCE_MATLAB_KEYWORD {
            if !is_alpha_numeric(sc.ch) && sc.ch != i32::from(b'_') {
                let mut buf = [0u8; 100];
                sc.get_current(&mut buf);
                let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                let s = &buf[..len];
                let mut not_keyword = false;
                transpose = false;

                if keywords.in_list(&buf[..len]) {
                    expecting_arguments_block = if func_declaration_line || in_arguments_scope != 0
                    {
                        expecting_arguments_block
                    } else {
                        0
                    };

                    if s == b"end" && allow_end_op != 0 {
                        sc.change_state(SCE_MATLAB_NUMBER);
                        not_keyword = true;
                    } else if s == b"end" && allow_end_op == 0 {
                        in_arguments_scope = 0;
                    } else if s == b"function" {
                        // Need this flag to handle "arguments" block correctly
                        func_declaration_line = true;
                        expecting_arguments_block = if ismatlab {
                            MATLAB_STATE_EXPECTING_ARG_BLOCK
                        } else {
                            0
                        };
                    } else if s == b"classdef" {
                        // Need this flag to process "events", "methods" and "properties" blocks
                        in_class_scope = MATLAB_STATE_IN_CLASS_SCOPE;
                    }
                } else {
                    // "arguments" is a keyword here, despite not being in the keywords list
                    if expecting_arguments_block != 0
                        && !(func_declaration_line || in_arguments_scope != 0)
                        && s == b"arguments"
                    {
                        // We've entered an "arguments" block
                        in_arguments_scope = MATLAB_STATE_IN_ARGUMENTS_SCOPE;
                    } else {
                        // Found an identifier or a keyword after the function declaration
                        // No need to wait for the arguments block anymore
                        expecting_arguments_block =
                            if func_declaration_line || in_arguments_scope != 0 {
                                expecting_arguments_block
                            } else {
                                0
                            };

                        // "properties", "methods" and "events" are not keywords if they're declared
                        // inside some function in methods block
                        // To avoid tracking possible nested functions scopes, lexer considers everything
                        // beyond level 2 of folding to be in a scope of some function declared in the
                        // methods block. It is ok for the valid syntax: classes can only be declared in
                        // a separate file, function - only in methods block. However, in case of the invalid
                        // syntax lexer may erroneously ignore a keyword.
                        if !(in_class_scope != 0
                            && folding_level <= 2
                            && (s == b"properties" || s == b"methods" || s == b"events"))
                        {
                            sc.change_state(SCE_MATLAB_IDENTIFIER);
                            transpose = true;
                            not_keyword = true;
                        }
                    }
                }

                sc.set_state(SCE_MATLAB_DEFAULT);
                if !not_keyword {
                    folding_level += check_keyword_fold_point(s);
                }
            }

            sc.styler.set_line_state(
                cur_line,
                compose_line_state(
                    comment_depth,
                    folding_level,
                    expecting_arguments_block,
                    in_class_scope,
                    in_arguments_scope,
                ),
            );
        } else if sc.state == SCE_MATLAB_NUMBER {
            if !is_a_digit(sc.ch)
                && sc.ch != i32::from(b'.')
                && !(sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                && !((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                    && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E')))
                && !(((sc.ch == i32::from(b'x') || sc.ch == i32::from(b'X'))
                    && sc.ch_prev == i32::from(b'0'))
                    || (sc.ch >= i32::from(b'a') && sc.ch <= i32::from(b'f'))
                    || (sc.ch >= i32::from(b'A') && sc.ch <= i32::from(b'F')))
                && !(sc.ch == i32::from(b's')
                    || sc.ch == i32::from(b'S')
                    || sc.ch == i32::from(b'u')
                    || sc.ch == i32::from(b'U'))
                && !(sc.ch == i32::from(b'i')
                    || sc.ch == i32::from(b'I')
                    || sc.ch == i32::from(b'j')
                    || sc.ch == i32::from(b'J'))
                && !(sc.ch == i32::from(b'_'))
            {
                sc.set_state(SCE_MATLAB_DEFAULT);
                transpose = true;
            }
        } else if sc.state == SCE_MATLAB_STRING {
            if sc.ch == i32::from(b'\'') {
                if sc.ch_next == i32::from(b'\'') {
                    sc.forward();
                } else {
                    sc.forward_set_state(SCE_MATLAB_DEFAULT);
                }
            } else if sc.match_line_end() {
                sc.set_state(SCE_MATLAB_DEFAULT);
            }
        } else if sc.state == SCE_MATLAB_DOUBLEQUOTESTRING {
            if sc.ch == i32::from(b'\\') && !ismatlab {
                sc.forward(); // skip escape sequence, new line and others after backlash
            } else if sc.ch == i32::from(b'"') {
                sc.forward_set_state(SCE_MATLAB_DEFAULT);
            } else if sc.match_line_end() {
                sc.set_state(SCE_MATLAB_DEFAULT);
            }
        } else if sc.state == SCE_MATLAB_COMMAND {
            if sc.at_line_end {
                sc.set_state(SCE_MATLAB_DEFAULT);
                transpose = false;
            }
        } else if sc.state == SCE_MATLAB_COMMENT {
            // end or start of a nested a block comment?
            if is_comment_char(sc.ch)
                && sc.ch_next == i32::from(b'}')
                && non_space_column == column
                && is_space_to_eol(sc.current_pos as SciPosition + 2, &mut sc.styler)
            {
                if comment_depth > 0 {
                    comment_depth -= 1;
                }

                cur_line = sc.styler.get_line(sc.current_pos as SciPosition);
                sc.styler.set_line_state(
                    cur_line,
                    compose_line_state(
                        comment_depth,
                        folding_level,
                        expecting_arguments_block,
                        in_class_scope,
                        in_arguments_scope,
                    ),
                );
                sc.forward();

                if comment_depth == 0 {
                    sc.forward_set_state(SCE_MATLAB_DEFAULT);
                    transpose = false;
                }
            } else if is_comment_char(sc.ch)
                && sc.ch_next == i32::from(b'{')
                && non_space_column == column
                && is_space_to_eol(sc.current_pos as SciPosition + 2, &mut sc.styler)
            {
                comment_depth += 1;

                cur_line = sc.styler.get_line(sc.current_pos as SciPosition);
                sc.styler.set_line_state(
                    cur_line,
                    compose_line_state(
                        comment_depth,
                        folding_level,
                        expecting_arguments_block,
                        in_class_scope,
                        in_arguments_scope,
                    ),
                );
                sc.forward();
                transpose = false;
            } else if comment_depth == 0 {
                // single line comment
                if sc.at_line_end || sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_MATLAB_DEFAULT);
                    transpose = false;
                }
            }
        }

        // check start of a new state
        if sc.state == SCE_MATLAB_DEFAULT {
            if is_comment_char(sc.ch) {
                // ncrement depth if we are a block comment
                if sc.ch_next == i32::from(b'{') && non_space_column == column {
                    if is_space_to_eol(sc.current_pos as SciPosition + 2, &mut sc.styler) {
                        comment_depth += 1;
                    }
                }
                cur_line = sc.styler.get_line(sc.current_pos as SciPosition);
                sc.styler.set_line_state(
                    cur_line,
                    compose_line_state(
                        comment_depth,
                        folding_level,
                        expecting_arguments_block,
                        in_class_scope,
                        in_arguments_scope,
                    ),
                );
                sc.set_state(SCE_MATLAB_COMMENT);
            } else if sc.ch == i32::from(b'!') && sc.ch_next != i32::from(b'=') {
                if ismatlab {
                    sc.set_state(SCE_MATLAB_COMMAND);
                } else {
                    sc.set_state(SCE_MATLAB_OPERATOR);
                }
            } else if sc.ch == i32::from(b'\'') {
                if transpose {
                    sc.set_state(SCE_MATLAB_OPERATOR);
                } else {
                    sc.set_state(SCE_MATLAB_STRING);
                }
            } else if sc.ch == i32::from(b'"') {
                sc.set_state(SCE_MATLAB_DOUBLEQUOTESTRING);
            } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                sc.set_state(SCE_MATLAB_NUMBER);
            } else if is_upper_or_lower_case(sc.ch) {
                sc.set_state(SCE_MATLAB_KEYWORD);
            } else if isoperator(sc.ch) || sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                if sc.ch == i32::from(b'(') || sc.ch == i32::from(b'[') || sc.ch == i32::from(b'{')
                {
                    allow_end_op += 1;
                } else if (sc.ch == i32::from(b')')
                    || sc.ch == i32::from(b']')
                    || sc.ch == i32::from(b'}'))
                    && (allow_end_op > 0)
                {
                    allow_end_op -= 1;
                }

                transpose = sc.ch == i32::from(b')')
                    || sc.ch == i32::from(b']')
                    || sc.ch == i32::from(b'}');
                sc.set_state(SCE_MATLAB_OPERATOR);
            } else {
                transpose = false;
            }
        }

        sc.forward();
        column += 1;
    }
    sc.complete();
}

pub struct LexerMatlab {
    keywords: WordList,
    props: PropSet,
}

impl Default for LexerMatlab {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMatlab {
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            props: PropSet::new(),
        }
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if n == 0 && self.keywords.set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        self.props.set(key, val);
        0
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
        ismatlab: bool,
    ) {
        colourise_matlab_octave_doc(
            &self.keywords,
            start_pos,
            length,
            init_style,
            doc,
            is_matlab_comment_char,
            ismatlab,
        );
    }

    fn fold(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
        is_comment: fn(i32) -> bool,
    ) {
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        fold_matlab_octave_doc_inner(&self.props, start_pos, length, init_style, doc, is_comment);
    }
}

fn fold_matlab_octave_doc_inner(
    props: &PropSet,
    start_pos: usize,
    length: isize,
    _init_style: i32,
    doc: &mut dyn Document,
    is_comment: fn(i32) -> bool,
) {
    if props.get_int("fold", 0) == 0 {
        return;
    }

    let fold_comment = props.get_int("fold.comment", 0) != 0;
    let fold_compact = props.get_int("fold.compact", 1) != 0;

    let mut styler = LexAccessor::new(doc);
    let end_pos: SciPosition = start_pos as SciPosition + length;
    let mut visible_chars = 0;
    let mut line_current = styler.get_line(start_pos as SciPosition);
    let mut level_current = SC_FOLDLEVELBASE;
    if line_current > 0 {
        level_current = styler.level_at(line_current - 1) >> 16;
    }
    let mut level_next = level_current;
    let mut ch_next = styler.char_at(start_pos as SciPosition);
    let mut style_next = styler.style_at(start_pos as SciPosition);
    let mut word: Vec<u8> = Vec::new();
    let mut i = start_pos as SciPosition;
    while i < end_pos {
        let ch = ch_next;
        ch_next = styler.safe_get_char_at(i + 1, 0);
        let style = style_next;
        style_next = styler.style_at(i + 1);
        let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

        // a line that starts with a comment
        if fold_comment
            && style == SCE_MATLAB_COMMENT as u8
            && is_comment(i32::from(ch))
            && visible_chars == 0
        {
            // start/end of block comment
            if ch_next == b'{' && is_space_to_eol(i + 2, &mut styler) {
                level_next += 1;
            }
            if ch_next == b'}' && is_space_to_eol(i + 2, &mut styler) {
                level_next -= 1;
            }
        }
        // keyword
        if style == SCE_MATLAB_KEYWORD as u8 {
            word.push(lower_case(i32::from(ch)) as u8);
            if word.len() == 100 {
                // prevent overflow
                word.clear();
                word.push(0);
            }
            if style_next != SCE_MATLAB_KEYWORD as u8 {
                let level_delta = check_keyword_fold_point(&word);
                word.clear();

                level_next += level_delta;
            }
        }
        if !is_a_space(i32::from(ch)) {
            visible_chars += 1;
        }
        if at_eol || i == end_pos - 1 {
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
            line_current += 1;
            level_current = level_next;
            if at_eol && i == styler.length() - 1 {
                // There is an empty line at end of file so give it same level and empty
                styler.set_level(
                    line_current,
                    (level_current | level_current << 16) | SC_FOLDLEVELWHITEFLAG,
                );
            }
            visible_chars = 0;
        }
        i += 1;
    }
}

pub struct LexerOctave {
    inner: LexerMatlab,
}

impl Default for LexerOctave {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerOctave {
    pub fn new() -> Self {
        Self {
            inner: LexerMatlab::new(),
        }
    }
}

macro_rules! impl_matlab_lexer5 {
    ($ty:ty, $is_matlab:expr, $is_comment:expr, $name:expr, $id:expr) => {
        impl Lexer5 for $ty {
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
                self.property_set(key, val)
            }

            fn property_get(&mut self, key: &str) -> Vec<u8> {
                self.props.get(key).to_vec()
            }

            fn describe_word_list_sets(&mut self) -> String {
                join_word_list_descriptions(MATLAB_WORD_LIST_DESC)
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
                self.colourise(start_pos, length_doc, init_style, doc, $is_matlab)
            }

            fn fold(
                &mut self,
                start_pos: usize,
                length_doc: isize,
                init_style: i32,
                doc: &mut dyn Document,
            ) {
                // Upstream LexerSimple::Fold is gated on the `fold` property, and
                // LexerModule::Fold moves the fold span back one line in case deletion
                // wrecked the current line's fold state.
                if self.props.get_int("fold", 0) == 0 {
                    return;
                }
                let (start_pos, length_doc, init_style) =
                    crate::lexers::shared::fold_rewind_span_with_init(
                        doc, start_pos, length_doc, init_style,
                    );

                self.fold(start_pos, length_doc, init_style, doc, $is_comment)
            }

            fn get_name(&mut self) -> String {
                $name.to_string()
            }

            fn get_identifier(&mut self) -> i32 {
                $id
            }
        }
    };
}

impl_matlab_lexer5!(
    LexerMatlab,
    true,
    is_matlab_comment_char,
    "matlab",
    SCLEX_MATLAB
);

impl Lexer5 for LexerOctave {
    fn property_names(&mut self) -> String {
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        self.inner.property_set(key, val)
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.inner.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        join_word_list_descriptions(OCTAVE_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        self.inner.word_list_set(n, wl)
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        colourise_matlab_octave_doc(
            &self.inner.keywords,
            start_pos,
            length_doc,
            init_style,
            doc,
            is_octave_comment_char,
            false,
        );
    }

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        if self.inner.props.get_int("fold", 0) == 0 {
            return;
        }
        fold_matlab_octave_doc_inner(
            &self.inner.props,
            start_pos,
            length_doc,
            _init_style,
            doc,
            is_octave_comment_char,
        );
    }

    fn get_name(&mut self) -> String {
        "octave".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_OCTAVE
    }
}

/// Module descriptor for the `matlab` lexer.
pub static LM_MATLAB: LexerModule = LexerModule {
    language: SCLEX_MATLAB,
    language_name: "matlab",
    word_list_descriptions: Some(MATLAB_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerMatlab::new()),
};

/// Module descriptor for the `octave` lexer.
pub static LM_OCTAVE: LexerModule = LexerModule {
    language: SCLEX_OCTAVE,
    language_name: "octave",
    word_list_descriptions: Some(OCTAVE_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerOctave::new()),
};
