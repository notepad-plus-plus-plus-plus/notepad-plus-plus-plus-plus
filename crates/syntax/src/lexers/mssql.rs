//! Lexer for MSSQL.
//!
//! Port of Lexilla's `lexers/LexMSSQL.cxx`: seven keyword lists with
//! data-type preferring (`DEFAULT_PREF_DATATYPE`) word classification,
//! `@variable` and `@@global` variables, `'string'`s with doubled quotes,
//! `"column"` and `[column]` names, `--` line comments and nested `/* */`
//! block comments tracked through the line state, and indent-based
//! `fold`/`fold.comment`/`fold.compact` folding with `begin`/`case`/`end`
//! keyword levels.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, isoperator, isspacechar, iswordchar, iswordstart, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const MSSQL_WORD_LISTS: &[&str] = &[
    "Statements",
    "Data Types",
    "System tables",
    "Global variables",
    "Functions",
    "System Stored Procedures",
    "Operators",
];

/// `KW_MSSQL_STATEMENTS` ... `KW_MSSQL_OPERATORS` word list indices.
const KW_MSSQL_STATEMENTS: usize = 0;
const KW_MSSQL_DATA_TYPES: usize = 1;
const KW_MSSQL_SYSTEM_TABLES: usize = 2;
const KW_MSSQL_GLOBAL_VARIABLES: usize = 3;
const KW_MSSQL_FUNCTIONS: usize = 4;
const KW_MSSQL_STORED_PROCEDURES: usize = 5;
const KW_MSSQL_OPERATORS: usize = 6;

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads the seven described ones.
const NUM_MSSQL_WORD_LISTS: usize = 9;

pub struct LexerMssql {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerMssql {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMssql {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_MSSQL_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `classifyWordSQL`.
    fn classify_word_sql(
        &mut self,
        styler: &mut LexAccessor<'_>,
        start: SciPosition,
        end: SciPosition,
        actual_state: i32,
        prev_state: i32,
    ) -> i32 {
        let mut s = [0u8; 256];
        let word_is_number =
            is_a_digit(i32::from(styler.char_at(start))) || (styler.char_at(start) == b'.');

        for i in 0..=(end - start).min(127) {
            s[i as usize] = make_lower_case_byte(styler.char_at(start + i));
            s[(i + 1) as usize] = 0;
        }
        let len = s.iter().position(|&b| b == 0).unwrap_or(128);
        let word = &s[..len];
        let mut ch_attr = SCE_MSSQL_IDENTIFIER;

        if actual_state == SCE_MSSQL_GLOBAL_VARIABLE {
            // The body after the leading `@@`.
            let body = &s[2.min(len)..len];
            if self.keywords[KW_MSSQL_GLOBAL_VARIABLES].in_list(body) {
                ch_attr = SCE_MSSQL_GLOBAL_VARIABLE;
            }
        } else if word_is_number {
            ch_attr = SCE_MSSQL_NUMBER;
        } else if prev_state == SCE_MSSQL_DEFAULT_PREF_DATATYPE {
            // Look first in datatypes
            if self.keywords[KW_MSSQL_DATA_TYPES].in_list(word) {
                ch_attr = SCE_MSSQL_DATATYPE;
            } else if self.keywords[KW_MSSQL_OPERATORS].in_list(word) {
                ch_attr = SCE_MSSQL_OPERATOR;
            } else if self.keywords[KW_MSSQL_STATEMENTS].in_list(word) {
                ch_attr = SCE_MSSQL_STATEMENT;
            } else if self.keywords[KW_MSSQL_SYSTEM_TABLES].in_list(word) {
                ch_attr = SCE_MSSQL_SYSTABLE;
            } else if self.keywords[KW_MSSQL_FUNCTIONS].in_list(word) {
                ch_attr = SCE_MSSQL_FUNCTION;
            } else if self.keywords[KW_MSSQL_STORED_PROCEDURES].in_list(word) {
                ch_attr = SCE_MSSQL_STORED_PROCEDURE;
            }
        } else {
            if self.keywords[KW_MSSQL_OPERATORS].in_list(word) {
                ch_attr = SCE_MSSQL_OPERATOR;
            } else if self.keywords[KW_MSSQL_STATEMENTS].in_list(word) {
                ch_attr = SCE_MSSQL_STATEMENT;
            } else if self.keywords[KW_MSSQL_SYSTEM_TABLES].in_list(word) {
                ch_attr = SCE_MSSQL_SYSTABLE;
            } else if self.keywords[KW_MSSQL_FUNCTIONS].in_list(word) {
                ch_attr = SCE_MSSQL_FUNCTION;
            } else if self.keywords[KW_MSSQL_STORED_PROCEDURES].in_list(word) {
                ch_attr = SCE_MSSQL_STORED_PROCEDURE;
            } else if self.keywords[KW_MSSQL_DATA_TYPES].in_list(word) {
                ch_attr = SCE_MSSQL_DATATYPE;
            }
        }

        styler.colour_to(end as usize, ch_attr);

        ch_attr
    }

    /// `ColouriseMSSQLDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let fold = self.props.get_int("fold", 0) != 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut space_flags = 0;

        let mut state = init_style;
        let mut prev_state = init_style;
        let mut ch_prev = b' ';
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut nesting = 0;

        if line_current >= 1 {
            nesting = styler.get_line_state(line_current - 1);
        }

        styler.start_segment(start_pos);
        let length_doc = start_pos as isize + length;
        let mut i = start_pos as isize;
        while i < length_doc {
            let line_start_next = styler.line_start(line_current + 1);
            let at_eol = i == line_start_next - 1;
            let mut ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            if (ch == b'\r' && ch_next != b'\n') || (ch == b'\n') {
                let indent_current = styler.indent_amount(line_current, &mut space_flags, None);
                let mut lev = indent_current;
                if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                    // Only non whitespace lines can be headers
                    let indent_next =
                        styler.indent_amount(line_current + 1, &mut space_flags, None);
                    if indent_current < (indent_next & !SC_FOLDLEVELWHITEFLAG) {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    }
                }
                if fold {
                    styler.set_level(line_current, lev);
                }
            }

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b' ');
                ch_prev = b' ';
                i += 1;
                continue;
            }

            // When the last char isn't part of the state (have to deal with
            // it too)...
            if state == SCE_MSSQL_IDENTIFIER
                || state == SCE_MSSQL_STORED_PROCEDURE
                || state == SCE_MSSQL_DATATYPE
                // state == SCE_MSSQL_COLUMN_NAME is commented out upstream
                || state == SCE_MSSQL_FUNCTION
                // state == SCE_MSSQL_GLOBAL_VARIABLE is commented out upstream
                || state == SCE_MSSQL_VARIABLE
            {
                if !iswordchar(i32::from(ch)) {
                    let state_tmp =
                        if (state == SCE_MSSQL_VARIABLE) || (state == SCE_MSSQL_COLUMN_NAME) {
                            styler.colour_to((i - 1) as usize, state);
                            state
                        } else {
                            let seg_start = styler.get_start_segment() as isize;
                            self.classify_word_sql(&mut styler, seg_start, i - 1, state, prev_state)
                        };
                    prev_state = state;

                    if state_tmp == SCE_MSSQL_IDENTIFIER || state_tmp == SCE_MSSQL_VARIABLE {
                        state = SCE_MSSQL_DEFAULT_PREF_DATATYPE;
                    } else {
                        state = SCE_MSSQL_DEFAULT;
                    }
                }
            } else if state == SCE_MSSQL_LINE_COMMENT {
                if ch == b'\r' || ch == b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    prev_state = state;
                    state = SCE_MSSQL_DEFAULT;
                }
            } else if state == SCE_MSSQL_GLOBAL_VARIABLE {
                if (ch != b'@') && !iswordchar(i32::from(ch)) {
                    let seg_start = styler.get_start_segment() as isize;
                    self.classify_word_sql(&mut styler, seg_start, i - 1, state, prev_state);
                    prev_state = state;
                    state = SCE_MSSQL_DEFAULT;
                }
            }

            // If is the default or one of the above succeeded
            if state == SCE_MSSQL_DEFAULT || state == SCE_MSSQL_DEFAULT_PREF_DATATYPE {
                if iswordstart(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    prev_state = state;
                    state = SCE_MSSQL_IDENTIFIER;
                } else if ch == b'/' && ch_next == b'*' {
                    styler.colour_to((i - 1) as usize, SCE_MSSQL_DEFAULT);
                    prev_state = state;
                    state = SCE_MSSQL_COMMENT;
                } else if ch == b'-' && ch_next == b'-' {
                    styler.colour_to((i - 1) as usize, state);
                    prev_state = state;
                    state = SCE_MSSQL_LINE_COMMENT;
                } else if ch == b'\'' {
                    styler.colour_to((i - 1) as usize, SCE_MSSQL_DEFAULT);
                    prev_state = state;
                    state = SCE_MSSQL_STRING;
                } else if ch == b'"' {
                    styler.colour_to((i - 1) as usize, SCE_MSSQL_DEFAULT);
                    prev_state = state;
                    state = SCE_MSSQL_COLUMN_NAME;
                } else if ch == b'[' {
                    styler.colour_to((i - 1) as usize, SCE_MSSQL_DEFAULT);
                    prev_state = state;
                    state = SCE_MSSQL_COLUMN_NAME_2;
                } else if isoperator(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_MSSQL_OPERATOR);
                    prev_state = state;
                    state = SCE_MSSQL_DEFAULT;
                } else if ch == b'@' {
                    styler.colour_to((i - 1) as usize, SCE_MSSQL_DEFAULT);
                    prev_state = state;
                    if ch_next == b'@' {
                        state = SCE_MSSQL_GLOBAL_VARIABLE;
                    } else {
                        state = SCE_MSSQL_VARIABLE;
                    }
                }

            // When the last char is part of the state...
            } else if state == SCE_MSSQL_COMMENT {
                if ch == b'/' && ch_next == b'*' {
                    nesting += 1;
                } else if ch == b'/' && ch_prev == b'*' {
                    if nesting > 0 {
                        nesting -= 1;
                    } else if (i > (styler.get_start_segment() as isize + 2))
                        || ((init_style == SCE_MSSQL_COMMENT)
                            && (styler.get_start_segment() as isize) == (start_pos as isize))
                    {
                        styler.colour_to(i as usize, state);
                        prev_state = state;
                        state = SCE_MSSQL_DEFAULT;
                    }
                }
            } else if state == SCE_MSSQL_STRING {
                if ch == b'\'' {
                    if ch_next == b'\'' {
                        i += 1;
                        ch = ch_next;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    } else {
                        styler.colour_to(i as usize, state);
                        prev_state = state;
                        state = SCE_MSSQL_DEFAULT;
                    }
                }
            } else if state == SCE_MSSQL_COLUMN_NAME {
                if ch == b'"' {
                    if ch_next == b'"' {
                        i += 1;
                        ch = ch_next;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    } else {
                        styler.colour_to(i as usize, state);
                        prev_state = state;
                        state = SCE_MSSQL_DEFAULT_PREF_DATATYPE;
                    }
                }
            } else if state == SCE_MSSQL_COLUMN_NAME_2 {
                if ch == b']' {
                    styler.colour_to(i as usize, state);
                    prev_state = state;
                    state = SCE_MSSQL_DEFAULT_PREF_DATATYPE;
                }
            }

            if at_eol {
                styler.set_line_state(
                    line_current,
                    if state == SCE_MSSQL_COMMENT {
                        nesting
                    } else {
                        0
                    },
                );
                line_current += 1;
            }

            ch_prev = ch;
            i += 1;
        }
        styler.colour_to((length_doc - 1) as usize, state);
        styler.flush();
    }

    /// `FoldMSSQLDoc`.
    fn fold_mssql(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut in_comment =
            i32::from(styler.style_at(start_pos as isize - 1)) == SCE_MSSQL_COMMENT;
        let mut s = [0u8; 10];
        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style = i32::from(styler.style_at(i));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            // Comment folding
            if fold_comment {
                if !in_comment && (style == SCE_MSSQL_COMMENT) {
                    level_current += 1;
                } else if in_comment && (style != SCE_MSSQL_COMMENT) {
                    level_current -= 1;
                }
                in_comment = style == SCE_MSSQL_COMMENT;
            }
            if style == SCE_MSSQL_STATEMENT {
                // Folding between begin or case and end
                if ch == b'b' || ch == b'B' || ch == b'c' || ch == b'C' || ch == b'e' || ch == b'E'
                {
                    for j in 0..5isize {
                        if !iswordchar(i32::from(styler.char_at(i + j))) {
                            break;
                        }
                        s[j as usize] = make_lower_case_byte(styler.char_at(i + j));
                        s[(j + 1) as usize] = 0;
                    }
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    let word = &s[..len];
                    if word == b"begin" || word == b"case" {
                        level_current += 1;
                    }
                    if word == b"end" {
                        level_current -= 1;
                    }
                }
            }
            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerMssql {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold_mssql(start_pos, length_doc, doc);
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
        crate::option_set::join_word_list_descriptions(MSSQL_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_MSSQL_WORD_LISTS {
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
        "mssql".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MSSQL
    }
}

/// Module descriptor for the `mssql` lexer.
pub static LM_MSSQL: LexerModule = LexerModule {
    language: SCLEX_MSSQL,
    language_name: "mssql",
    word_list_descriptions: Some(MSSQL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerMssql::new()),
};
