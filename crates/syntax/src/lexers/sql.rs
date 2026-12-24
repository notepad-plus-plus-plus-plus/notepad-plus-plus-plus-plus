//! Lexer for SQL, including PL/SQL and SQL*Plus.
//!
//! Port of Lexilla's `lexers/LexSQL.cxx`: keywords in 8 word lists, `--` and
//! `/* */` comments with doxygen keyword support, `'` strings, `"` strings,
//! `` ` `` quoted identifiers, `q'[...]'` quote operators, SQL*Plus commands,
//! and a folding engine driven by per-line `SQLStates` (nested `CASE`
//! tracking, MERGE/CREATE VIEW/EXCEPTION/DECLARE awareness).

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::too_many_arguments,
    // The SQLStates helper names mirror the C++ reference (`IntoCondition`
    // and friends), so the `into_*` receiver convention does not apply.
    clippy::wrong_self_convention
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric, is_lower_case,
    is_upper_or_lower_case, isspacechar, iswordchar, make_lower_case, make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{
    LexAccessor, SciPosition, fold_level_flags, fold_level_for_current_next, fold_level_start,
};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::sparse_state::SparseState;
use crate::style_context::{StyleContext, Transform};
use crate::word_list::WordList;

fn is_a_word_char(ch: i32, sql_allow_dotted_word: bool) -> bool {
    if !sql_allow_dotted_word {
        (ch < 0x80) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
    } else {
        (ch < 0x80) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'.'))
    }
}

fn is_a_word_start(ch: i32) -> bool {
    (ch < 0x80) && (is_upper_or_lower_case(ch) || ch == i32::from(b'_'))
}

fn is_a_doxygen_char(ch: i32) -> bool {
    is_lower_case(ch)
        || ch == i32::from(b'$')
        || ch == i32::from(b'@')
        || ch == i32::from(b'\\')
        || ch == i32::from(b'&')
        || ch == i32::from(b'<')
        || ch == i32::from(b'>')
        || ch == i32::from(b'#')
        || ch == i32::from(b'{')
        || ch == i32::from(b'}')
        || ch == i32::from(b'[')
        || ch == i32::from(b']')
}

fn is_a_number_char(ch: i32, ch_prev: i32) -> bool {
    // Not exactly following number definition (several dots are seen as OK, etc.)
    // but probably enough in most cases.
    (ch < 0x80)
        && (is_a_digit(ch)
            || make_upper_case(ch) == i32::from(b'E')
            || ch == i32::from(b'.')
            || ((ch == i32::from(b'-') || ch == i32::from(b'+'))
                && ch_prev < 0x80
                && make_upper_case(ch_prev) == i32::from(b'E')))
}

fn get_quote_complement(ch: i32) -> i32 {
    match ch {
        c if c == i32::from(b'<') => i32::from(b'>'),
        c if c == i32::from(b'(') => i32::from(b')'),
        c if c == i32::from(b'{') => i32::from(b'}'),
        c if c == i32::from(b'[') => i32::from(b']'),
        c => c,
    }
}

type SqlState = u32;

const MASK_NESTED_CASES: SqlState = 0x0000_01FF;
const MASK_INTO_SELECT_STATEMENT_OR_ASSIGNEMENT: SqlState = 0x0000_0200;
const MASK_CASE_MERGE_WITHOUT_WHEN_FOUND: SqlState = 0x0000_0400;
const MASK_MERGE_STATEMENT: SqlState = 0x0000_0800;
const MASK_INTO_DECLARE: SqlState = 0x0000_1000;
const MASK_INTO_EXCEPTION: SqlState = 0x0000_2000;
const MASK_INTO_CONDITION: SqlState = 0x0000_4000;
const MASK_IGNORE_WHEN: SqlState = 0x0000_8000;
const MASK_INTO_CREATE: SqlState = 0x0001_0000;
const MASK_INTO_CREATE_VIEW: SqlState = 0x0002_0000;
const MASK_INTO_CREATE_VIEW_AS_STATEMENT: SqlState = 0x0004_0000;

/// Per-line folding state tracker (`SQLStates`).
#[derive(Default)]
struct SqlStates {
    sql_statement: SparseState<SqlState>,
}

impl SqlStates {
    fn set(&mut self, line_number: SciPosition, sql_states_line: SqlState) {
        self.sql_statement.set(line_number, sql_states_line);
    }

    fn ignore_when(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_IGNORE_WHEN;
        } else {
            sql_states_line &= !MASK_IGNORE_WHEN;
        }
        sql_states_line
    }

    fn into_condition(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_INTO_CONDITION;
        } else {
            sql_states_line &= !MASK_INTO_CONDITION;
        }
        sql_states_line
    }

    fn into_exception_block(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_INTO_EXCEPTION;
        } else {
            sql_states_line &= !MASK_INTO_EXCEPTION;
        }
        sql_states_line
    }

    fn into_declare_block(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_INTO_DECLARE;
        } else {
            sql_states_line &= !MASK_INTO_DECLARE;
        }
        sql_states_line
    }

    fn into_merge_statement(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_MERGE_STATEMENT;
        } else {
            sql_states_line &= !MASK_MERGE_STATEMENT;
        }
        sql_states_line
    }

    fn case_merge_without_when_found(
        &self,
        mut sql_states_line: SqlState,
        found: bool,
    ) -> SqlState {
        if found {
            sql_states_line |= MASK_CASE_MERGE_WITHOUT_WHEN_FOUND;
        } else {
            sql_states_line &= !MASK_CASE_MERGE_WITHOUT_WHEN_FOUND;
        }
        sql_states_line
    }

    fn into_select_statement_or_assignment(
        &self,
        mut sql_states_line: SqlState,
        found: bool,
    ) -> SqlState {
        if found {
            sql_states_line |= MASK_INTO_SELECT_STATEMENT_OR_ASSIGNEMENT;
        } else {
            sql_states_line &= !MASK_INTO_SELECT_STATEMENT_OR_ASSIGNEMENT;
        }
        sql_states_line
    }

    fn begin_case_block(&self, mut sql_states_line: SqlState) -> SqlState {
        if (sql_states_line & MASK_NESTED_CASES) < MASK_NESTED_CASES {
            sql_states_line += 1;
        }
        sql_states_line
    }

    fn end_case_block(&self, mut sql_states_line: SqlState) -> SqlState {
        if (sql_states_line & MASK_NESTED_CASES) > 0 {
            sql_states_line -= 1;
        }
        sql_states_line
    }

    fn into_create_statement(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_INTO_CREATE;
        } else {
            sql_states_line &= !MASK_INTO_CREATE;
        }
        sql_states_line
    }

    fn into_create_view_statement(&self, mut sql_states_line: SqlState, enable: bool) -> SqlState {
        if enable {
            sql_states_line |= MASK_INTO_CREATE_VIEW;
        } else {
            sql_states_line &= !MASK_INTO_CREATE_VIEW;
        }
        sql_states_line
    }

    fn into_create_view_as_statement(
        &self,
        mut sql_states_line: SqlState,
        enable: bool,
    ) -> SqlState {
        if enable {
            sql_states_line |= MASK_INTO_CREATE_VIEW_AS_STATEMENT;
        } else {
            sql_states_line &= !MASK_INTO_CREATE_VIEW_AS_STATEMENT;
        }
        sql_states_line
    }

    fn is_ignore_when(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_IGNORE_WHEN) != 0
    }

    fn is_into_condition(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_CONDITION) != 0
    }

    fn is_into_case_block(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_NESTED_CASES) != 0
    }

    fn is_into_exception_block(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_EXCEPTION) != 0
    }

    fn is_into_select_statement_or_assignment(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_SELECT_STATEMENT_OR_ASSIGNEMENT) != 0
    }

    fn is_case_merge_without_when_found(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_CASE_MERGE_WITHOUT_WHEN_FOUND) != 0
    }

    fn is_into_declare_block(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_DECLARE) != 0
    }

    fn is_into_merge_statement(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_MERGE_STATEMENT) != 0
    }

    fn is_into_create_statement(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_CREATE) != 0
    }

    fn is_into_create_view_statement(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_CREATE_VIEW) != 0
    }

    fn is_into_create_view_as_statement(&self, sql_states_line: SqlState) -> bool {
        (sql_states_line & MASK_INTO_CREATE_VIEW_AS_STATEMENT) != 0
    }

    fn for_line(&self, line_number: SciPosition) -> SqlState {
        self.sql_statement.value_at(line_number)
    }
}

#[derive(Default)]
struct OptionsSql {
    fold: bool,
    fold_at_else: bool,
    fold_comment: bool,
    fold_compact: bool,
    fold_only_begin: bool,
    sql_backticks_identifier: bool,
    sql_numbersign_comment: bool,
    sql_backslash_escapes: bool,
    sql_allow_dotted_word: bool,
}

const SQL_WORD_LIST_DESCRIPTION: [&str; 8] = [
    "Keywords",
    "Database Objects",
    "PLDoc",
    "SQL*Plus",
    "User Keywords 1",
    "User Keywords 2",
    "User Keywords 3",
    "User Keywords 4",
];

fn make_option_set() -> OptionSet<OptionsSql> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.sql.at.else",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.fold_at_else, v),
        "This option enables SQL folding on a \"ELSE\" and \"ELSIF\" line of an IF statement.",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.sql.only.begin",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.fold_only_begin, v),
        "Set to 1 to only fold on 'begin' but not other keywords.",
    );
    os.define_property_bool(
        "lexer.sql.backticks.identifier",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.sql_backticks_identifier, v),
        "Recognise backtick quoting of identifiers.",
    );
    os.define_property_bool("lexer.sql.numbersign.comment", |o: &mut OptionsSql, v| {
        set_option_value_bool(&mut o.sql_numbersign_comment, v)
    },
    "If \"lexer.sql.numbersign.comment\" property is set to 0 a line beginning with '#' will not be a comment.");
    os.define_property_bool(
        "sql.backslash.escapes",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.sql_backslash_escapes, v),
        "Enables backslash as an escape character in SQL.",
    );
    os.define_property_bool(
        "lexer.sql.allow.dotted.word",
        |o: &mut OptionsSql, v| set_option_value_bool(&mut o.sql_allow_dotted_word, v),
        "Set to 1 to colourise recognized words with dots (recommended for Oracle PL/SQL objects).",
    );
    os.define_word_list_sets(&SQL_WORD_LIST_DESCRIPTION);
    os
}

/// The SQL lexer (`LexerSQL`).
pub struct LexerSql {
    options: OptionsSql,
    option_set: OptionSet<OptionsSql>,
    sql_states: SqlStates,
    q_complements: SparseState<i32>,

    keywords1: WordList,
    keywords2: WordList,
    kw_pldoc: WordList,
    kw_sqlplus: WordList,
    kw_user1: WordList,
    kw_user2: WordList,
    kw_user3: WordList,
    kw_user4: WordList,
}

impl Default for LexerSql {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSql {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            options: OptionsSql::default(),
            option_set: make_option_set(),
            sql_states: SqlStates::default(),
            q_complements: SparseState::new(-1),
            keywords1: WordList::new(false),
            keywords2: WordList::new(false),
            kw_pldoc: WordList::new(false),
            kw_sqlplus: WordList::new(false),
            kw_user1: WordList::new(false),
            kw_user2: WordList::new(false),
            kw_user3: WordList::new(false),
            kw_user4: WordList::new(false),
        }
    }

    fn is_stream_comment_style(&self, style: i32) -> bool {
        style == SCE_SQL_COMMENT
            || style == SCE_SQL_COMMENTDOC
            || style == SCE_SQL_COMMENTDOCKEYWORD
            || style == SCE_SQL_COMMENTDOCKEYWORDERROR
    }

    fn is_comment_style(&self, style: i32) -> bool {
        matches!(
            style,
            SCE_SQL_COMMENT
                | SCE_SQL_COMMENTDOC
                | SCE_SQL_COMMENTLINE
                | SCE_SQL_COMMENTLINEDOC
                | SCE_SQL_COMMENTDOCKEYWORD
                | SCE_SQL_COMMENTDOCKEYWORDERROR
        )
    }

    fn is_comment_line(&self, line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
        let pos = styler.line_start(line);
        let eol_pos = styler.line_start(line + 1) - 1;
        let mut i = pos;
        while i + 1 < eol_pos {
            let style = styler.style_at(i) as i32;
            // MySQL needs -- comments to be followed by space or control char
            if style == SCE_SQL_COMMENTLINE && styler.matches(i, b"--") {
                return true;
            } else if !is_a_space_or_tab(i32::from(styler.char_at(i))) {
                return false;
            }
            i += 1;
        }
        false
    }

    fn lex_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut style_before_dc_keyword = SCE_SQL_DEFAULT;

        let mut q_complement = self.q_complements.start_at(sc.current_line);

        while sc.more() {
            // Determine if the current state should terminate.
            match sc.state {
                SCE_SQL_OPERATOR => {
                    sc.set_state(SCE_SQL_DEFAULT);
                }
                SCE_SQL_NUMBER => {
                    // We stop the number definition on non-numerical non-dot non-eE non-sign char
                    if !is_a_number_char(sc.ch, sc.ch_prev) {
                        sc.set_state(SCE_SQL_DEFAULT);
                    }
                }
                SCE_SQL_IDENTIFIER => {
                    if !is_a_word_char(sc.ch, self.options.sql_allow_dotted_word) {
                        let mut next_state = SCE_SQL_DEFAULT;
                        let mut s = sc.get_current_string(Transform::Lower);
                        s.truncate(999);
                        if self.keywords1.in_list(&s) {
                            sc.change_state(SCE_SQL_WORD);
                        } else if self.keywords2.in_list(&s) {
                            sc.change_state(SCE_SQL_WORD2);
                        } else if self.kw_sqlplus.in_list_abbreviated(&s, b'~') {
                            sc.change_state(SCE_SQL_SQLPLUS);
                            if s.starts_with(b"rem") {
                                next_state = SCE_SQL_SQLPLUS_COMMENT;
                            } else if s.starts_with(b"pro") {
                                next_state = SCE_SQL_SQLPLUS_PROMPT;
                            }
                        } else if self.kw_user1.in_list(&s) {
                            sc.change_state(SCE_SQL_USER1);
                        } else if self.kw_user2.in_list(&s) {
                            sc.change_state(SCE_SQL_USER2);
                        } else if self.kw_user3.in_list(&s) {
                            sc.change_state(SCE_SQL_USER3);
                        } else if self.kw_user4.in_list(&s) {
                            sc.change_state(SCE_SQL_USER4);
                        }
                        sc.set_state(next_state);
                    }
                }
                SCE_SQL_QUOTEDIDENTIFIER => {
                    if sc.ch == 0x60 {
                        if sc.ch_next == 0x60 {
                            sc.forward(); // Ignore it
                        } else {
                            sc.forward_set_state(SCE_SQL_DEFAULT);
                        }
                    }
                }
                SCE_SQL_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_SQL_DEFAULT);
                    }
                }
                SCE_SQL_COMMENTDOC => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_SQL_DEFAULT);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev) || sc.ch_prev == i32::from(b'*'))
                            && !is_a_space(sc.ch_next)
                        {
                            style_before_dc_keyword = SCE_SQL_COMMENTDOC;
                            sc.set_state(SCE_SQL_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_SQL_COMMENTLINE
                | SCE_SQL_COMMENTLINEDOC
                | SCE_SQL_SQLPLUS_COMMENT
                | SCE_SQL_SQLPLUS_PROMPT => {
                    if sc.at_line_start {
                        sc.set_state(SCE_SQL_DEFAULT);
                    }
                }
                SCE_SQL_COMMENTDOCKEYWORD => {
                    if style_before_dc_keyword == SCE_SQL_COMMENTDOC && sc.matches2(b'*', b'/') {
                        sc.change_state(SCE_SQL_COMMENTDOCKEYWORDERROR);
                        sc.forward();
                        sc.forward_set_state(SCE_SQL_DEFAULT);
                    } else if !is_a_doxygen_char(sc.ch) {
                        let mut s = sc.get_current_string(Transform::Lower);
                        s.truncate(99);
                        if !is_a_space(sc.ch) || !self.kw_pldoc.in_list(&s[1..]) {
                            sc.change_state(SCE_SQL_COMMENTDOCKEYWORDERROR);
                        }
                        sc.set_state(style_before_dc_keyword);
                    }
                }
                SCE_SQL_CHARACTER => {
                    if self.options.sql_backslash_escapes && sc.ch == i32::from(b'\\') {
                        sc.forward();
                    } else if sc.ch == i32::from(b'\'') {
                        if sc.ch_next == i32::from(b'\'') {
                            sc.forward();
                        } else {
                            sc.forward_set_state(SCE_SQL_DEFAULT);
                        }
                    }
                }
                SCE_SQL_STRING => {
                    if self.options.sql_backslash_escapes && sc.ch == i32::from(b'\\') {
                        // Escape sequence
                        sc.forward();
                    } else if sc.ch == i32::from(b'"') {
                        if sc.ch_next == i32::from(b'"') {
                            sc.forward();
                        } else {
                            sc.forward_set_state(SCE_SQL_DEFAULT);
                        }
                    }
                }
                SCE_SQL_QOPERATOR => {
                    if sc.matches2(q_complement as u8, b'\'') {
                        sc.forward();
                        sc.forward_set_state(SCE_SQL_DEFAULT);
                        self.q_complements.delete(sc.current_line);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_SQL_DEFAULT {
                if sc.matches2(b'q', b'\'') || sc.matches2(b'Q', b'\'') {
                    sc.set_state(SCE_SQL_QOPERATOR);
                    sc.forward();
                    q_complement = get_quote_complement(sc.ch_next);
                    self.q_complements.set(sc.current_line, q_complement);
                } else if is_a_digit(sc.ch)
                    || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    || ((sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+'))
                        && is_a_digit(sc.ch_next)
                        && !is_a_digit(sc.ch_prev))
                {
                    sc.set_state(SCE_SQL_NUMBER);
                } else if is_a_word_start(sc.ch) {
                    sc.set_state(SCE_SQL_IDENTIFIER);
                } else if sc.ch == 0x60 && self.options.sql_backticks_identifier {
                    sc.set_state(SCE_SQL_QUOTEDIDENTIFIER);
                } else if sc.matches2(b'/', b'*') {
                    if sc.matches(b"/**") || sc.matches(b"/*!") {
                        // Support of Doxygen doc. style
                        sc.set_state(SCE_SQL_COMMENTDOC);
                    } else {
                        sc.set_state(SCE_SQL_COMMENT);
                    }
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.matches2(b'-', b'-') {
                    // MySQL requires a space or control char after --
                    sc.set_state(SCE_SQL_COMMENTLINE);
                } else if sc.ch == i32::from(b'#') && self.options.sql_numbersign_comment {
                    sc.set_state(SCE_SQL_COMMENTLINEDOC);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_SQL_CHARACTER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_SQL_STRING);
                } else if crate::character_set::isoperator(sc.ch) {
                    sc.set_state(SCE_SQL_OPERATOR);
                }
            }
            sc.forward();
        }
        sc.complete();
    }

    fn fold_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }
        let mut styler = LexAccessor::new(doc);
        let mut end_pos = start_pos as SciPosition + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        let mut start_pos = start_pos as SciPosition;

        if line_current > 0 {
            // Backtrack to previous line in case need to fix its fold status for folding block of
            // single-line comments (i.e. '--').
            let mut last_nl_pos: SciPosition = -1;
            // And keep going back until we find an operator ';' followed
            // by white-space and/or comments. This will improve folding.
            loop {
                start_pos -= 1;
                if start_pos <= 0 {
                    break;
                }
                let ch = styler.char_at(start_pos);
                if ch == b'\n' || (ch == b'\r' && styler.char_at(start_pos + 1) != b'\n') {
                    last_nl_pos = start_pos;
                } else if ch == b';' && styler.style_at(start_pos) as i32 == SCE_SQL_OPERATOR {
                    let mut is_all_clear = true;
                    let mut temp_pos = start_pos + 1;
                    while temp_pos < last_nl_pos {
                        let temp_style = styler.style_at(temp_pos) as i32;
                        if !self.is_comment_style(temp_style) && temp_style != SCE_SQL_DEFAULT {
                            is_all_clear = false;
                            break;
                        }
                        temp_pos += 1;
                    }
                    if is_all_clear {
                        start_pos = last_nl_pos + 1;
                        break;
                    }
                }
            }
            line_current = styler.get_line(start_pos);
            if line_current > 0 {
                level_current = fold_level_start(styler.level_at(line_current - 1));
            }
        }
        // And because folding ends at ';', keep going until we find one
        // Otherwise if create ... view ... as is split over multiple
        // lines the folding won't always update immediately.
        let doc_length = styler.length();
        while end_pos < doc_length {
            if styler.safe_get_char_at(end_pos, b' ') == b';' {
                break;
            }
            end_pos += 1;
        }

        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos);
        let mut style_next = styler.style_at(start_pos) as i32;
        let mut style = init_style;
        let mut end_found = false;
        let mut is_unfolding_ignored = false;
        // this statementFound flag avoids to fold when the statement is on only one line by
        // ignoring ELSE or ELSIF
        // eg. "IF condition1 THEN ... ELSIF condition2 THEN ... ELSE ... END IF;"
        let mut statement_found = false;
        let mut sql_states_current_line: SqlState = 0;
        if !self.options.fold_only_begin {
            sql_states_current_line = self.sql_states.for_line(line_current);
        }
        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = styler.style_at(i + 1) as i32;
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if at_eol || (!self.is_comment_style(style) && ch == b';') {
                if end_found {
                    // Maybe this is the end of "EXCEPTION" BLOCK
                    // (eg. "BEGIN ... EXCEPTION ... END;")
                    sql_states_current_line = self
                        .sql_states
                        .into_exception_block(sql_states_current_line, false);
                }
                // set endFound and isUnfoldingIgnored to false if EOL is reached or ';' is found
                end_found = false;
                is_unfolding_ignored = false;
            }
            if !self.is_comment_style(style) && ch == b';' {
                if self
                    .sql_states
                    .is_into_merge_statement(sql_states_current_line)
                {
                    // This is the end of "MERGE" statement.
                    if !self
                        .sql_states
                        .is_case_merge_without_when_found(sql_states_current_line)
                    {
                        level_next -= 1;
                    }
                    sql_states_current_line = self
                        .sql_states
                        .into_merge_statement(sql_states_current_line, false);
                    level_next -= 1;
                }
                if self
                    .sql_states
                    .is_into_select_statement_or_assignment(sql_states_current_line)
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_select_statement_or_assignment(sql_states_current_line, false);
                }
                if self
                    .sql_states
                    .is_into_create_statement(sql_states_current_line)
                {
                    if self
                        .sql_states
                        .is_into_create_view_statement(sql_states_current_line)
                    {
                        if self
                            .sql_states
                            .is_into_create_view_as_statement(sql_states_current_line)
                        {
                            level_next -= 1;
                            sql_states_current_line = self
                                .sql_states
                                .into_create_view_as_statement(sql_states_current_line, false);
                        }
                        sql_states_current_line = self
                            .sql_states
                            .into_create_view_statement(sql_states_current_line, false);
                    }
                    sql_states_current_line = self
                        .sql_states
                        .into_create_statement(sql_states_current_line, false);
                }
            }
            if ch == b':' && ch_next == b'=' && !self.is_comment_style(style) {
                sql_states_current_line = self
                    .sql_states
                    .into_select_statement_or_assignment(sql_states_current_line, true);
            }

            if self.options.fold_comment && self.is_stream_comment_style(style) {
                if !self.is_stream_comment_style(style_prev) {
                    level_next += 1;
                } else if !self.is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_next -= 1;
                }
            }
            if self.options.fold_comment && (style == SCE_SQL_COMMENTLINE) {
                // MySQL needs -- comments to be followed by space or control char
                if (ch == b'-') && (ch_next == b'-') {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b' ');
                    let ch_next3 = styler.safe_get_char_at(i + 3, b' ');
                    if ch_next2 == b'{' || ch_next3 == b'{' {
                        level_next += 1;
                    } else if ch_next2 == b'}' || ch_next3 == b'}' {
                        level_next -= 1;
                    }
                }
            }
            // Fold block of single-line comments (i.e. '--').
            if self.options.fold_comment
                && at_eol
                && self.is_comment_line(line_current, &mut styler)
            {
                if !self.is_comment_line(line_current - 1, &mut styler)
                    && self.is_comment_line(line_current + 1, &mut styler)
                {
                    level_next += 1;
                } else if self.is_comment_line(line_current - 1, &mut styler)
                    && !self.is_comment_line(line_current + 1, &mut styler)
                {
                    level_next -= 1;
                }
            }
            if style == SCE_SQL_OPERATOR {
                if ch == b'(' {
                    if level_current > level_next {
                        level_current -= 1;
                    }
                    level_next += 1;
                } else if ch == b')' {
                    level_next -= 1;
                } else if !self.options.fold_only_begin && ch == b';' {
                    sql_states_current_line =
                        self.sql_states.ignore_when(sql_states_current_line, false);
                }
            }
            // If new keyword (cannot trigger on elseif or nullif, does less tests)
            if style == SCE_SQL_WORD && style_prev != SCE_SQL_WORD {
                const MAX_KW_LEN: usize = 9; // Maximum length of folding keywords
                let mut s: Vec<u8> = Vec::new();
                let mut j = 0usize;
                while j < MAX_KW_LEN + 1 {
                    if !iswordchar(i32::from(styler.char_at(i + j as SciPosition))) {
                        break;
                    }
                    s.push(make_lower_case(i32::from(styler.char_at(i + j as SciPosition))) as u8);
                    j += 1;
                }
                let too_long = j == MAX_KW_LEN + 1;
                if too_long {
                    // Keyword too long, don't test it
                    s.clear();
                }
                let s_str = String::from_utf8_lossy(&s).into_owned();
                if !too_long && !self.options.fold_only_begin && s_str == "select" {
                    sql_states_current_line = self
                        .sql_states
                        .into_select_statement_or_assignment(sql_states_current_line, true);
                } else if !too_long && s_str == "if" {
                    if end_found {
                        end_found = false;
                        if self.options.fold_only_begin && !is_unfolding_ignored {
                            // this end isn't for begin block, but for if block ("end if;")
                            // so ignore previous "end" by increment levelNext.
                            level_next += 1;
                        }
                    } else {
                        if !self.options.fold_only_begin {
                            sql_states_current_line = self
                                .sql_states
                                .into_condition(sql_states_current_line, true);
                        }
                        if level_current > level_next {
                            // doesn't include this line into the folding block
                            // because doesn't hide IF (eg "END; IF")
                            level_current = level_next;
                        }
                    }
                } else if !too_long
                    && !self.options.fold_only_begin
                    && s_str == "then"
                    && self.sql_states.is_into_condition(sql_states_current_line)
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_condition(sql_states_current_line, false);
                    if !self.options.fold_only_begin {
                        if level_current > level_next {
                            level_current = level_next;
                        }
                        if !statement_found {
                            level_next += 1;
                        }
                        statement_found = true;
                    } else if level_current > level_next {
                        // doesn't include this line into the folding block
                        // because doesn't hide LOOP or CASE (eg "END; LOOP" or "END; CASE")
                        level_current = level_next;
                    }
                } else if !too_long && (s_str == "loop" || s_str == "case") {
                    if end_found {
                        end_found = false;
                        if self.options.fold_only_begin && !is_unfolding_ignored {
                            // this end isn't for begin block, but for loop block ("end loop;")
                            // or case block ("end case;") so ignore previous "end" by increment
                            // levelNext.
                            level_next += 1;
                        }
                        if !self.options.fold_only_begin && s_str == "case" {
                            sql_states_current_line =
                                self.sql_states.end_case_block(sql_states_current_line);
                            if !self
                                .sql_states
                                .is_case_merge_without_when_found(sql_states_current_line)
                            {
                                level_next -= 1; // again for the "end case;" and block when
                            }
                        }
                    } else if !self.options.fold_only_begin {
                        if s_str == "case" {
                            sql_states_current_line =
                                self.sql_states.begin_case_block(sql_states_current_line);
                            sql_states_current_line = self
                                .sql_states
                                .case_merge_without_when_found(sql_states_current_line, true);
                        }
                        if level_current > level_next {
                            level_current = level_next;
                        }
                        if !statement_found {
                            level_next += 1;
                        }
                        statement_found = true;
                    } else if level_current > level_next {
                        // doesn't include this line into the folding block
                        // because doesn't hide LOOP or CASE (eg "END; LOOP" or "END; CASE")
                        level_current = level_next;
                    }
                } else if !too_long
                    && !self.options.fold_only_begin
                    && self.options.fold_at_else
                    && !statement_found
                    && s_str == "elsif"
                {
                    // folding for ELSE and ELSIF block only if foldAtElse is set
                    // and IF or CASE aren't on only one line with ELSE or ELSIF (with flag
                    // statementFound)
                    sql_states_current_line = self
                        .sql_states
                        .into_condition(sql_states_current_line, true);
                    level_current -= 1;
                    level_next -= 1;
                } else if !too_long
                    && !self.options.fold_only_begin
                    && self.options.fold_at_else
                    && !statement_found
                    && s_str == "else"
                {
                    // prevent also ELSE is on the same line (eg. "ELSE ... END IF;")
                    statement_found = true;
                    if self.sql_states.is_into_case_block(sql_states_current_line)
                        && self
                            .sql_states
                            .is_case_merge_without_when_found(sql_states_current_line)
                    {
                        sql_states_current_line = self
                            .sql_states
                            .case_merge_without_when_found(sql_states_current_line, false);
                        level_next += 1;
                    } else {
                        // we are in same case "} ELSE {" in C language
                        level_current -= 1;
                    }
                } else if !too_long && s_str == "begin" {
                    level_next += 1;
                    sql_states_current_line = self
                        .sql_states
                        .into_declare_block(sql_states_current_line, false);
                } else if !too_long && (s_str == "end" || s_str == "endif") {
                    // SQL Anywhere permits IF ... ELSE ... ENDIF
                    // will only be active if "endif" appears in the
                    // keyword list.
                    end_found = true;
                    level_next -= 1;
                    if self
                        .sql_states
                        .is_into_select_statement_or_assignment(sql_states_current_line)
                        && !self
                            .sql_states
                            .is_case_merge_without_when_found(sql_states_current_line)
                    {
                        level_next -= 1;
                    }
                    if level_next < SC_FOLDLEVELBASE {
                        level_next = SC_FOLDLEVELBASE;
                        is_unfolding_ignored = true;
                    }
                } else if !too_long
                    && !self.options.fold_only_begin
                    && s_str == "when"
                    && !self.sql_states.is_ignore_when(sql_states_current_line)
                    && !self
                        .sql_states
                        .is_into_exception_block(sql_states_current_line)
                    && (self.sql_states.is_into_case_block(sql_states_current_line)
                        || self
                            .sql_states
                            .is_into_merge_statement(sql_states_current_line))
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_condition(sql_states_current_line, true);

                    // Don't foldind when CASE and WHEN are on the same line (with flag
                    // statementFound) (eg. "CASE selector WHEN expression1 THEN
                    // sequence_of_statements1;\n") and same way for MERGE statement.
                    if !statement_found {
                        if !self
                            .sql_states
                            .is_case_merge_without_when_found(sql_states_current_line)
                        {
                            level_current -= 1;
                            level_next -= 1;
                        }
                        sql_states_current_line = self
                            .sql_states
                            .case_merge_without_when_found(sql_states_current_line, false);
                    }
                } else if !too_long && !self.options.fold_only_begin && s_str == "exit" {
                    sql_states_current_line =
                        self.sql_states.ignore_when(sql_states_current_line, true);
                } else if !too_long
                    && !self.options.fold_only_begin
                    && !self
                        .sql_states
                        .is_into_declare_block(sql_states_current_line)
                    && s_str == "exception"
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_exception_block(sql_states_current_line, true);
                } else if !too_long
                    && !self.options.fold_only_begin
                    && (s_str == "declare"
                        || s_str == "function"
                        || s_str == "procedure"
                        || s_str == "package")
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_declare_block(sql_states_current_line, true);
                } else if !too_long && !self.options.fold_only_begin && s_str == "merge" {
                    sql_states_current_line = self
                        .sql_states
                        .into_merge_statement(sql_states_current_line, true);
                    sql_states_current_line = self
                        .sql_states
                        .case_merge_without_when_found(sql_states_current_line, true);
                    level_next += 1;
                    statement_found = true;
                } else if !too_long && !self.options.fold_only_begin && s_str == "create" {
                    sql_states_current_line = self
                        .sql_states
                        .into_create_statement(sql_states_current_line, true);
                } else if !too_long
                    && !self.options.fold_only_begin
                    && s_str == "view"
                    && self
                        .sql_states
                        .is_into_create_statement(sql_states_current_line)
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_create_view_statement(sql_states_current_line, true);
                } else if !too_long
                    && !self.options.fold_only_begin
                    && s_str == "as"
                    && self
                        .sql_states
                        .is_into_create_view_statement(sql_states_current_line)
                    && !self
                        .sql_states
                        .is_into_create_view_as_statement(sql_states_current_line)
                {
                    sql_states_current_line = self
                        .sql_states
                        .into_create_view_as_statement(sql_states_current_line, true);
                    level_next += 1;
                }
            }
            if at_eol {
                let lev = fold_level_for_current_next(level_current, level_next)
                    | fold_level_flags(
                        level_current,
                        level_next,
                        visible_chars == 0 && self.options.fold_compact,
                        true,
                    );
                styler.set_level_if_different(line_current, lev);
                line_current += 1;
                level_current = level_next;
                visible_chars = 0;
                statement_found = false;
                if !self.options.fold_only_begin {
                    self.sql_states.set(line_current, sql_states_current_line);
                }
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerSql {
    fn property_names(&mut self) -> String {
        self.option_set.property_names().to_string()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.option_set.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.option_set.describe_property(name).to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.option_set.property_set(&mut self.options, key, val) {
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.option_set.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.option_set.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let word_list_n = match n {
            0 => Some(&mut self.keywords1),
            1 => Some(&mut self.keywords2),
            2 => Some(&mut self.kw_pldoc),
            3 => Some(&mut self.kw_sqlplus),
            4 => Some(&mut self.kw_user1),
            5 => Some(&mut self.kw_user2),
            6 => Some(&mut self.kw_user3),
            7 => Some(&mut self.kw_user4),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, true) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.lex_doc(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.fold_doc(start_pos, length, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        "sql".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SQL
    }
}

/// Module descriptor for the `sql` lexer.
pub static LM_SQL: LexerModule = LexerModule {
    language: SCLEX_SQL,
    language_name: "sql",
    word_list_descriptions: Some(&SQL_WORD_LIST_DESCRIPTION),
    lex_classes: &[],
    factory: || Box::new(LexerSql::new()),
};
