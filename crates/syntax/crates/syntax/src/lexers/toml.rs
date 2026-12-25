//! Lexer for TOML configuration files.
//!
//! Port of Lexilla's `lexers/LexTOML.cxx` (based on the Notepad4 TOML lexer):
//! table headers, dotted and quoted keys, bare identifiers, keywords,
//! numbers, ISO date/times, basic/literal strings (single and multi line)
//! with escape sequences, and comment/table-aware folding.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_alpha_numeric, is_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::{Document, SciPosition, SciPositionU};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::OptionSet;
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

#[derive(Default)]
struct OptionsTOML {}

const TOML_WORD_LIST_DESC: [&str; 1] = ["Keywords"];

fn make_option_set() -> OptionSet<OptionsTOML> {
    let mut os = OptionSet::new();
    os.define_word_list_sets(&TOML_WORD_LIST_DESC);
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer toml SCLEX_TOML SCE_TOML_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_TOML_DEFAULT",
        tags: "default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_TOML_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_TOML_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_TOML_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_TOML_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_TOML_TABLE",
        tags: "section",
        description: "Table header",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_TOML_KEY",
        tags: "identifier",
        description: "Key",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_TOML_ERROR",
        tags: "error",
        description: "Error",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_TOML_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_TOML_STRING_SQ",
        tags: "literal string",
        description: "Literal string",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_TOML_STRING_DQ",
        tags: "literal string",
        description: "Basic string",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_TOML_TRIPLE_STRING_SQ",
        tags: "literal string",
        description: "Multi-line literal string",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_TOML_TRIPLE_STRING_DQ",
        tags: "literal string",
        description: "Multi-line basic string",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_TOML_ESCAPECHAR",
        tags: "literal string escaped",
        description: "Escape sequence",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_TOML_DATETIME",
        tags: "literal date",
        description: "Date/time",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_TOML_STRINGEOL",
        tags: "error literal string",
        description: "Unterminated string",
    },
];

fn is_eol_char(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

fn is_identifier_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

fn is_number_continue(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    ((ch == i32::from(b'+') || ch == i32::from(b'-'))
        && (ch_prev == i32::from(b'e') || ch_prev == i32::from(b'E')))
        || (ch == i32::from(b'.') && ch_next != i32::from(b'.'))
}

fn is_decimal_number(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    is_identifier_char(ch) || is_number_continue(ch_prev, ch, ch_next)
}

fn is_iso_date_time(ch: i32, ch_next: i32) -> bool {
    ((ch == i32::from(b'+')
        || ch == i32::from(b'-')
        || ch == i32::from(b':')
        || ch == i32::from(b'.'))
        && is_a_digit(ch_next))
        || (ch == i32::from(b' ')
            && (ch_next == i32::from(b'+') || ch_next == i32::from(b'-') || is_a_digit(ch_next)))
}

struct EscapeSequence {
    outer_state: i32,
    digits_left: i32,
}

impl Default for EscapeSequence {
    fn default() -> Self {
        Self {
            outer_state: SCE_TOML_DEFAULT,
            digits_left: 0,
        }
    }
}

impl EscapeSequence {
    // highlight any character as escape sequence.
    fn reset_escape_state(&mut self, state: i32, ch_next: i32) -> bool {
        if is_eol_char(ch_next) {
            return false;
        }
        self.outer_state = state;
        self.digits_left = 1;
        if ch_next == i32::from(b'x') {
            self.digits_left = 3;
        } else if ch_next == i32::from(b'u') {
            self.digits_left = 5;
        } else if ch_next == i32::from(b'U') {
            self.digits_left = 9;
        }
        true
    }

    fn at_escape_end(&mut self, ch: i32) -> bool {
        self.digits_left -= 1;
        self.digits_left <= 0 || !is_a_hex_digit(ch)
    }
}

fn is_triple_string(state: i32) -> bool {
    state == SCE_TOML_TRIPLE_STRING_SQ || state == SCE_TOML_TRIPLE_STRING_DQ
}

fn is_double_quoted(state: i32) -> bool {
    state == SCE_TOML_STRING_DQ || state == SCE_TOML_TRIPLE_STRING_DQ
}

fn get_string_quote(state: i32) -> i32 {
    if is_double_quoted(state) {
        i32::from(b'"')
    } else {
        i32::from(b'\'')
    }
}

fn is_toml_operator(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b','),
        i32::from(b'='),
        i32::from(b'.'),
        i32::from(b'+'),
        i32::from(b'-')
    )
}

fn is_toml_unquoted_key(ch: i32) -> bool {
    is_identifier_char(ch) || ch == i32::from(b'-')
}

fn is_white_space(ch: i32) -> bool {
    (ch == i32::from(b' ')) || (0x09..=0x0d).contains(&ch)
}

fn get_line_next_char(sc: &mut StyleContext<'_>) -> i32 {
    if !is_white_space(sc.ch) {
        return sc.ch;
    }
    if sc.current_pos as SciPosition + 1 == sc.line_start_next {
        return 0;
    }
    if !is_white_space(sc.ch_next) {
        return sc.ch_next;
    }
    let mut pos: SciPosition = 2;
    while pos < sc.line_start_next {
        let ch_pos = sc.get_relative(pos, 0);
        if !is_white_space(ch_pos) {
            return ch_pos;
        }
        pos += 1;
    }
    0
}

fn is_toml_key(sc: &mut StyleContext<'_>, brace_count: i32, kw_list: Option<&WordList>) -> bool {
    if brace_count != 0 {
        let ch_next = get_line_next_char(sc);
        if crate::AnyOf!(ch_next, i32::from(b'='), i32::from(b'.'), i32::from(b'-')) {
            sc.change_state(SCE_TOML_KEY);
            return true;
        }
    }
    if sc.state == SCE_TOML_IDENTIFIER {
        let mut s = [0u8; 8];
        sc.get_current_lowered(&mut s);
        if let Some(kw_list) = kw_list {
            if kw_list.in_list(&s) {
                sc.change_state(SCE_TOML_KEYWORD);
            }
        }
    }
    sc.set_state(SCE_TOML_DEFAULT);
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineType {
    None = 0,
    Table = 1,
    CommentLine = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyState {
    Unquoted = 0,
    Literal = 1,
    Quoted = 2,
    End = 3,
}

fn get_line_type(line_state: i32) -> LineType {
    match line_state & 3 {
        1 => LineType::Table,
        2 => LineType::CommentLine,
        _ => LineType::None,
    }
}

fn get_table_level(line_state: i32) -> i32 {
    (line_state >> 2) & 0xff
}

fn colourise_doc(
    _options: &OptionsTOML,
    keywords: &WordList,
    start_pos: usize,
    length_doc: isize,
    mut init_style: i32,
    doc: &mut dyn Document,
) {
    let mut visible_chars = 0i32;
    let mut ch_prev_non_white = 0i32;
    let mut table_level = 0i32;
    let mut brace_count = 0i32;
    let mut line_type = LineType::None;
    let mut key_state = KeyState::Unquoted;
    let mut esc_seq = EscapeSequence::default();

    if init_style == SCE_TOML_STRINGEOL {
        init_style = SCE_TOML_DEFAULT;
    }

    let styler = LexAccessor::new(doc);
    let mut sc = StyleContext::new(start_pos as SciPositionU, length_doc, init_style, styler);
    if sc.current_line > 0 {
        let line_state = sc.styler.get_line_state(sc.current_line - 1);
        // 2: lineType
        // 8: tableLevel
        // 8: braceCount
        brace_count = (line_state >> 10) & 0xff;
    }

    while sc.more() {
        match sc.state {
            SCE_TOML_OPERATOR => {
                sc.set_state(SCE_TOML_DEFAULT);
            }

            SCE_TOML_NUMBER => {
                if !is_decimal_number(sc.ch_prev, sc.ch, sc.ch_next) {
                    if is_iso_date_time(sc.ch, sc.ch_next) {
                        sc.change_state(SCE_TOML_DATETIME);
                    } else if is_toml_key(&mut sc, brace_count, None) {
                        key_state = KeyState::Unquoted;
                        continue;
                    }
                }
            }

            SCE_TOML_DATETIME => {
                if !(is_identifier_char(sc.ch) || is_iso_date_time(sc.ch, sc.ch_next)) {
                    if is_toml_key(&mut sc, brace_count, None) {
                        key_state = KeyState::Unquoted;
                        continue;
                    }
                }
            }

            SCE_TOML_IDENTIFIER => {
                if !is_identifier_char(sc.ch) {
                    if is_toml_key(&mut sc, brace_count, Some(keywords)) {
                        key_state = KeyState::Unquoted;
                        continue;
                    }
                }
            }

            SCE_TOML_TABLE | SCE_TOML_KEY => {
                if sc.at_line_start {
                    sc.set_state(SCE_TOML_DEFAULT);
                } else {
                    match key_state {
                        KeyState::Literal => {
                            if sc.ch == i32::from(b'\'') {
                                key_state = KeyState::Unquoted;
                                sc.forward();
                            }
                        }
                        KeyState::Quoted => {
                            if sc.ch == i32::from(b'\\') {
                                sc.forward();
                            } else if sc.ch == i32::from(b'"') {
                                key_state = KeyState::Unquoted;
                                sc.forward();
                            }
                        }
                        _ => {}
                    }
                    if key_state == KeyState::Unquoted {
                        if sc.ch == i32::from(b'\'') {
                            key_state = KeyState::Literal;
                        } else if sc.ch == i32::from(b'"') {
                            key_state = KeyState::Quoted;
                        } else if sc.ch == i32::from(b'.') {
                            if sc.state == SCE_TOML_TABLE {
                                table_level += 1;
                            } else {
                                ch_prev_non_white = i32::from(b'.');
                                sc.set_state(SCE_TOML_OPERATOR);
                                sc.forward_set_state(SCE_TOML_KEY);
                                // TODO: skip space after dot
                                continue;
                            }
                        } else if sc.state == SCE_TOML_TABLE && sc.ch == i32::from(b']') {
                            key_state = KeyState::End;
                            sc.forward();
                            if sc.ch == i32::from(b']') {
                                sc.forward();
                            }
                            let ch_next = get_line_next_char(&mut sc);
                            if ch_next == i32::from(b'#') {
                                sc.set_state(SCE_TOML_DEFAULT);
                            }
                        } else if sc.state == SCE_TOML_KEY && !is_toml_unquoted_key(sc.ch) {
                            let ch_next = get_line_next_char(&mut sc);
                            if ch_next == i32::from(b'=')
                                || (ch_next != i32::from(b'.')
                                    && ch_prev_non_white != i32::from(b'.'))
                            {
                                key_state = KeyState::End;
                                sc.set_state(SCE_TOML_DEFAULT);
                            }
                        }
                    }
                }
            }

            SCE_TOML_STRING_SQ
            | SCE_TOML_STRING_DQ
            | SCE_TOML_TRIPLE_STRING_SQ
            | SCE_TOML_TRIPLE_STRING_DQ => {
                if sc.at_line_start && !is_triple_string(sc.state) {
                    sc.set_state(SCE_TOML_DEFAULT);
                } else if sc.at_line_end && !is_triple_string(sc.state) {
                    sc.change_state(SCE_TOML_STRINGEOL);
                } else if sc.ch == i32::from(b'\\') && is_double_quoted(sc.state) {
                    if esc_seq.reset_escape_state(sc.state, sc.ch_next) {
                        sc.set_state(SCE_TOML_ESCAPECHAR);
                        sc.forward();
                    }
                } else if sc.ch == get_string_quote(sc.state)
                    && (!is_triple_string(sc.state)
                        || sc.matches(if is_double_quoted(sc.state) {
                            b"\"\"\""
                        } else {
                            b"'''"
                        }))
                {
                    while sc.ch == sc.ch_next {
                        sc.forward();
                    }
                    sc.forward();
                    if !is_triple_string(sc.state) && is_toml_key(&mut sc, brace_count, None) {
                        key_state = KeyState::Unquoted;
                        continue;
                    }
                    sc.set_state(SCE_TOML_DEFAULT);
                }
            }

            SCE_TOML_STRINGEOL => {
                if sc.at_line_start {
                    sc.set_state(SCE_TOML_DEFAULT);
                }
            }

            SCE_TOML_ESCAPECHAR => {
                if esc_seq.at_escape_end(sc.ch) {
                    sc.set_state(esc_seq.outer_state);
                    continue;
                }
            }

            SCE_TOML_ERROR => {
                if sc.at_line_start {
                    sc.set_state(SCE_TOML_DEFAULT);
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_TOML_COMMENT);
                }
            }

            SCE_TOML_COMMENT => {
                if sc.at_line_start {
                    sc.set_state(SCE_TOML_DEFAULT);
                }
            }

            _ => {}
        }

        if sc.state == SCE_TOML_DEFAULT {
            if sc.ch == i32::from(b'#') {
                sc.set_state(SCE_TOML_COMMENT);
                if visible_chars == 0 {
                    line_type = LineType::CommentLine;
                }
            } else if visible_chars == 0 && brace_count == 0 {
                if sc.ch == i32::from(b'[') {
                    table_level = 0;
                    sc.set_state(SCE_TOML_TABLE);
                    if sc.ch_next == i32::from(b'[') {
                        sc.forward();
                    }
                    key_state = KeyState::Unquoted;
                    line_type = LineType::Table;
                } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                    key_state = if sc.ch == i32::from(b'\'') {
                        KeyState::Literal
                    } else {
                        KeyState::Quoted
                    };
                    sc.set_state(SCE_TOML_KEY);
                } else if is_toml_unquoted_key(sc.ch) {
                    key_state = KeyState::Unquoted;
                    sc.set_state(SCE_TOML_KEY);
                } else if !isspacechar(sc.ch) {
                    // each line must be: key = value
                    sc.set_state(SCE_TOML_ERROR);
                }
            } else if sc.ch == i32::from(b'\'') {
                if sc.matches(b"'''") {
                    sc.set_state(SCE_TOML_TRIPLE_STRING_SQ);
                    sc.forward_by(2);
                } else {
                    sc.set_state(SCE_TOML_STRING_SQ);
                }
            } else if sc.ch == i32::from(b'"') {
                if sc.matches(b"\"\"\"") {
                    sc.set_state(SCE_TOML_TRIPLE_STRING_DQ);
                    sc.forward_by(2);
                } else {
                    sc.set_state(SCE_TOML_STRING_DQ);
                }
            } else if is_a_digit(sc.ch) {
                sc.set_state(SCE_TOML_NUMBER);
            } else if is_lower_case(sc.ch) {
                sc.set_state(SCE_TOML_IDENTIFIER);
            } else if is_toml_operator(sc.ch) {
                sc.set_state(SCE_TOML_OPERATOR);
                if sc.ch == i32::from(b'[') || sc.ch == i32::from(b'{') {
                    brace_count += 1;
                } else if sc.ch == i32::from(b']') || sc.ch == i32::from(b'}') {
                    if brace_count > 0 {
                        brace_count -= 1;
                    }
                }
            } else if brace_count != 0 && is_toml_unquoted_key(sc.ch) {
                // Inline Table
                key_state = KeyState::Unquoted;
                sc.set_state(SCE_TOML_KEY);
            }
        }

        if !isspacechar(sc.ch) {
            ch_prev_non_white = sc.ch;
            visible_chars += 1;
        }
        if sc.at_line_end {
            let line_state = (table_level << 2) | (brace_count << 10) | line_type as i32;
            sc.styler.set_line_state(sc.current_line, line_state);
            line_type = LineType::None;
            visible_chars = 0;
            ch_prev_non_white = 0;
            table_level = 0;
            key_state = KeyState::Unquoted;
        }
        sc.forward();
    }

    sc.complete();
}

// code folding based on LexProps
fn fold_doc(start_pos: usize, length_doc: isize, _init_style: i32, doc: &mut dyn Document) {
    let mut styler = LexAccessor::new(doc);
    let end_pos = start_pos as SciPosition + length_doc;
    let max_lines = styler.get_line(if end_pos == styler.length() {
        end_pos
    } else {
        end_pos - 1
    });

    let mut line_current = styler.get_line(start_pos as SciPosition);

    let mut prev_level = SC_FOLDLEVELBASE;
    let mut prev_type = LineType::None;
    let mut prev2_type = LineType::None;
    if line_current > 0 {
        prev_level = styler.level_at(line_current - 1);
        prev_type = get_line_type(styler.get_line_state(line_current - 1));
        if line_current >= 2 {
            prev2_type = get_line_type(styler.get_line_state(line_current - 2));
        }
    }

    let mut comment_head =
        (prev_type == LineType::CommentLine) && (prev_level & SC_FOLDLEVELHEADERFLAG) != 0;
    while line_current <= max_lines {
        let line_state = styler.get_line_state(line_current);
        let line_type = get_line_type(line_state);

        let mut next_level;
        if line_type == LineType::CommentLine {
            if (prev_level & SC_FOLDLEVELHEADERFLAG) != 0 {
                next_level = (prev_level & SC_FOLDLEVELNUMBERMASK) + 1;
            } else {
                next_level = prev_level;
            }
            comment_head = prev_type != LineType::CommentLine;
            next_level |= if comment_head {
                SC_FOLDLEVELHEADERFLAG
            } else {
                0
            };
        } else {
            if line_type == LineType::Table {
                next_level = SC_FOLDLEVELBASE + get_table_level(line_state);
                if (prev_type == LineType::CommentLine) && prev_level <= next_level {
                    // comment above nested table
                    comment_head = true;
                    prev_level = next_level - 1;
                } else if (prev_type == LineType::Table)
                    && (prev_level & SC_FOLDLEVELNUMBERMASK) >= next_level
                {
                    comment_head = true; // empty table
                }
                next_level |= SC_FOLDLEVELHEADERFLAG;
            } else if comment_head {
                next_level = prev_level & SC_FOLDLEVELNUMBERMASK;
            } else if (prev_level & SC_FOLDLEVELHEADERFLAG) != 0 {
                next_level = (prev_level & SC_FOLDLEVELNUMBERMASK) + 1;
            } else if (prev_type == LineType::CommentLine) && (prev2_type == LineType::CommentLine)
            {
                next_level = prev_level - 1;
            } else {
                next_level = prev_level;
            }

            if comment_head {
                comment_head = false;
                styler.set_level(line_current - 1, prev_level & SC_FOLDLEVELNUMBERMASK);
            }
        }

        styler.set_level(line_current, next_level);
        prev_level = next_level;
        prev2_type = prev_type;
        prev_type = line_type;
        line_current += 1;
    }
}

/// The TOML lexer (`LexerTOML`).
pub struct LexerTOML {
    options: OptionsTOML,
    option_set: OptionSet<OptionsTOML>,
    keywords: WordList,
    props: PropSet,
}

impl Default for LexerTOML {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTOML {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            options: OptionsTOML {},
            option_set: make_option_set(),
            keywords: WordList::new(false),
        }
    }
}

impl Lexer5 for LexerTOML {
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
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.option_set.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let word_list_n = if n == 0 {
            Some(&mut self.keywords)
        } else {
            None
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        colourise_doc(
            &self.options,
            &self.keywords,
            start_pos,
            length,
            init_style,
            doc,
        );
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        fold_doc(start_pos, length, init_style, doc);
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "toml".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TOML
    }
}

/// Module descriptor for the `toml` lexer.
pub static LM_TOML: LexerModule = LexerModule {
    language: SCLEX_TOML,
    language_name: "toml",
    word_list_descriptions: Some(&TOML_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerTOML::new()),
};
