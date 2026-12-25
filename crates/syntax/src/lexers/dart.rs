//! Lexer for Dart.
//!
//! Port of Lexilla's `lexers/LexDart.cxx` (based on Zufu Liu's Notepad4 Dart
//! lexer, modified for Scintilla by Jiri Techet, 2024): `//` and nested `/* */`
//! (with `///`/`/** */` doc variants and the nesting level carried in the line
//! state), all eight string forms (single/double, raw `r'…'` and the triple
//! multiline variants), escape sequences including `\u{…}`, `$identifier` and
//! `${expr}` interpolation through a stack of (outer state, brace count) with
//! backtracking to the interpolation start line, `@metadata`, `#symbol`
//! identifiers and operators, map keys / named parameters before `:`, four
//! keyword lists, and a `fold` property gated folder that folds braces,
//! block comments, triple strings and consecutive line-comment/import lines.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_graphic, is_a_hex_digit, is_alpha_numeric, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// `IsEOLChar`.
fn is_eol_char(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

/// `IsIdentifierChar`.
fn is_identifier_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

/// `IsIdentifierStart`.
fn is_identifier_start(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || ch == i32::from(b'_')
}

/// `IsNumberContinue`.
fn is_number_continue(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    ((ch == i32::from(b'+') || ch == i32::from(b'-'))
        && (ch_prev == i32::from(b'e') || ch_prev == i32::from(b'E')))
        || (ch == i32::from(b'.') && ch_next != i32::from(b'.'))
}

/// `IsNumberStart`.
fn is_number_start(ch: i32, ch_next: i32) -> bool {
    is_a_digit(ch) || (ch == i32::from(b'.') && is_a_digit(ch_next))
}

/// `IsDecimalNumber`.
fn is_decimal_number(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    is_identifier_char(ch) || is_number_continue(ch_prev, ch, ch_next)
}

/// `EscapeSequence` — highlight any character as escape sequence.
#[derive(Default)]
struct EscapeSequence {
    outer_state: i32,
    digits_left: i32,
    brace: bool,
}

impl EscapeSequence {
    fn new() -> Self {
        Self {
            outer_state: SCE_DART_DEFAULT,
            digits_left: 0,
            brace: false,
        }
    }

    /// `resetEscapeState`.
    fn reset_escape_state(&mut self, state: i32, ch_next: i32) -> bool {
        if is_eol_char(ch_next) {
            return false;
        }
        self.outer_state = state;
        self.brace = false;
        self.digits_left = if ch_next == i32::from(b'x') {
            3
        } else if ch_next == i32::from(b'u') {
            5
        } else {
            1
        };
        true
    }

    /// `atEscapeEnd`.
    fn at_escape_end(&mut self, ch: i32) -> bool {
        self.digits_left -= 1;
        self.digits_left <= 0 || !is_a_hex_digit(ch)
    }
}

/// `IsDartIdentifierStart`.
fn is_dart_identifier_start(ch: i32) -> bool {
    is_identifier_start(ch) || ch == i32::from(b'$')
}

/// `IsDartIdentifierChar`.
fn is_dart_identifier_char(ch: i32) -> bool {
    is_identifier_char(ch) || ch == i32::from(b'$')
}

/// `IsDefinableOperator` — see
/// <https://github.com/dart-lang/sdk/blob/main/sdk/lib/core/symbol.dart>.
fn is_definable_operator(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'+'),
        i32::from(b'-'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'%'),
        i32::from(b'~'),
        i32::from(b'&'),
        i32::from(b'|'),
        i32::from(b'^'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'='),
        i32::from(b'['),
        i32::from(b']')
    )
}

/// `IsSpaceEquiv`.
fn is_space_equiv(state: i32) -> bool {
    state == SCE_DART_DEFAULT
        || state == SCE_DART_COMMENTLINE
        || state == SCE_DART_COMMENTLINEDOC
        || state == SCE_DART_COMMENTBLOCK
        || state == SCE_DART_COMMENTBLOCKDOC
}

/// `IsTripleString`.
fn is_triple_string(state: i32) -> bool {
    state == SCE_DART_TRIPLE_STRING_SQ
        || state == SCE_DART_TRIPLE_STRING_DQ
        || state == SCE_DART_TRIPLE_RAWSTRING_SQ
        || state == SCE_DART_TRIPLE_RAWSTRING_DQ
}

/// `IsDoubleQuoted`.
fn is_double_quoted(state: i32) -> bool {
    state == SCE_DART_STRING_DQ
        || state == SCE_DART_RAWSTRING_DQ
        || state == SCE_DART_TRIPLE_STRING_DQ
        || state == SCE_DART_TRIPLE_RAWSTRING_DQ
}

/// `IsRaw`.
fn is_raw(state: i32) -> bool {
    state == SCE_DART_RAWSTRING_SQ
        || state == SCE_DART_RAWSTRING_DQ
        || state == SCE_DART_TRIPLE_RAWSTRING_SQ
        || state == SCE_DART_TRIPLE_RAWSTRING_DQ
}

/// `GetStringQuote`.
fn get_string_quote(state: i32) -> i32 {
    if is_double_quoted(state) {
        i32::from(b'"')
    } else {
        i32::from(b'\'')
    }
}

/// Line-state bits (`DartLineStateMask*`).
const DART_LINE_STATE_MASK_LINE_COMMENT: i32 = 1; // line comment
const DART_LINE_STATE_MASK_IMPORT: i32 = 1 << 1; // import
const DART_LINE_STATE_MASK_INTERPOLATION: i32 = 1 << 2; // string interpolation

/// String interpolating state (`InterpolatingState`).
#[derive(Clone, Copy)]
struct InterpolatingState {
    state: i32,
    brace_count: i32,
}

/// `FoldLineState`.
#[derive(Clone, Copy)]
struct FoldLineState {
    line_comment: i32,
    package_import: i32,
}

impl FoldLineState {
    fn new(line_state: i32) -> Self {
        Self {
            line_comment: line_state & DART_LINE_STATE_MASK_LINE_COMMENT,
            package_import: (line_state >> 1) & 1,
        }
    }
}

/// Word list descriptors (`dartWordListDesc`).
const DART_WORD_LISTS: &[&str] = &[
    "Primary keywords",
    "Secondary keywords",
    "Tertiary keywords",
    "Global type definitions",
];

/// Lexical classes (`lexicalClasses`).
const DART_LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_DART_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_DART_COMMENTLINE",
        tags: "comment line",
        description: "Comment: //",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_DART_COMMENTLINEDOC",
        tags: "comment line documentation",
        description: "Comment: ///",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_DART_COMMENTBLOCK",
        tags: "comment",
        description: "Comment: /* */",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_DART_COMMENTBLOCKDOC",
        tags: "comment documentation",
        description: "Comment: /** */",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_DART_STRING_SQ",
        tags: "literal string",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_DART_STRING_DQ",
        tags: "literal string",
        description: "Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_DART_TRIPLE_STRING_SQ",
        tags: "literal string multiline",
        description: "Single quoted multiline string",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_DART_TRIPLE_STRING_DQ",
        tags: "literal string multiline",
        description: "Double quoted multiline string",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_DART_RAWSTRING_SQ",
        tags: "literal string raw",
        description: "Single quoted raw string",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_DART_RAWSTRING_DQ",
        tags: "literal string raw",
        description: "Double quoted raw string",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_DART_TRIPLE_RAWSTRING_SQ",
        tags: "literal string multiline raw",
        description: "Single quoted multiline raw string",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_DART_TRIPLE_RAWSTRING_DQ",
        tags: "literal string multiline raw",
        description: "Double quoted multiline raw string",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_DART_ESCAPECHAR",
        tags: "literal string escapesequence",
        description: "Escape sequence",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_DART_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_DART_IDENTIFIER_STRING",
        tags: "identifier interpolated",
        description: "Identifier following $ inside strings",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_DART_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_DART_OPERATOR_STRING",
        tags: "operator interpolated",
        description: "Braces following $ inside string",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_DART_SYMBOL_IDENTIFIER",
        tags: "identifier symbol",
        description: "Symbol name introduced by #",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_DART_SYMBOL_OPERATOR",
        tags: "operator symbol",
        description: "Operator introduced by #",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_DART_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_DART_KEY",
        tags: "key",
        description: "Keys preceding ':' and named parameters",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_DART_METADATA",
        tags: "preprocessor",
        description: "Metadata introduced by @",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_DART_KW_PRIMARY",
        tags: "keyword",
        description: "Primary keywords",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_DART_KW_SECONDARY",
        tags: "identifier",
        description: "Secondary keywords",
    },
    crate::character_category::LexicalClass {
        value: 25,
        name: "SCE_DART_KW_TERTIARY",
        tags: "identifier",
        description: "Tertiary keywords",
    },
    crate::character_category::LexicalClass {
        value: 26,
        name: "SCE_DART_KW_TYPE",
        tags: "identifier",
        description: "Global types",
    },
    crate::character_category::LexicalClass {
        value: 27,
        name: "SCE_DART_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
];

/// Options used for LexerDart (`OptionsDart`).
#[derive(Default)]
struct OptionsDart {
    fold: bool,
}

fn make_option_set() -> OptionSet<OptionsDart> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsDart, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_word_list_sets(DART_WORD_LISTS);
    os
}

/// `BacktrackToStart` — rewind to the line where interpolation starts.
fn backtrack_to_start(
    styler: &LexAccessor<'_>,
    state_mask: i32,
    start_pos: &mut usize,
    length_doc: &mut isize,
    init_style: &mut i32,
) {
    let current_line = styler.get_line(*start_pos as SciPosition);
    if current_line != 0 {
        let mut line = current_line - 1;
        let mut line_state = styler.get_line_state(line);
        while (line_state & state_mask) != 0 && line != 0 {
            line -= 1;
            line_state = styler.get_line_state(line);
        }
        if (line_state & state_mask) == 0 {
            line += 1;
        }
        if line != current_line {
            let end_pos = *start_pos as isize + *length_doc;
            *start_pos = if line == 0 {
                0
            } else {
                styler.line_start(line) as usize
            };
            *length_doc = end_pos - *start_pos as isize;
            *init_style = if *start_pos == 0 {
                0
            } else {
                styler.style_index_at(*start_pos as isize - 1)
            };
        }
    }
}

/// `LookbackNonWhite` — find the previous non-white-space character.
fn lookback_non_white(
    styler: &mut LexAccessor<'_>,
    start_pos: usize,
    ch_prev_non_white: &mut i32,
    style_prev_non_white: &mut i32,
) -> usize {
    let mut start_pos = start_pos;
    loop {
        start_pos -= 1;
        let style = i32::from(styler.style_at(start_pos as SciPosition));
        if !is_space_equiv(style) {
            *style_prev_non_white = style;
            *ch_prev_non_white = i32::from(styler.char_at(start_pos as SciPosition));
            break;
        }
        if start_pos == 0 {
            break;
        }
    }
    start_pos
}

pub struct LexerDart {
    keywords_primary: WordList,
    keywords_secondary: WordList,
    keywords_tertiary: WordList,
    keywords_types: WordList,
    options: OptionsDart,
    option_set: OptionSet<OptionsDart>,
}

impl Default for LexerDart {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerDart {
    pub fn new() -> Self {
        Self {
            keywords_primary: WordList::new(false),
            keywords_secondary: WordList::new(false),
            keywords_tertiary: WordList::new(false),
            keywords_types: WordList::new(false),
            options: OptionsDart::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerDart::Lex`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let mut line_state_line_type = 0;
        let mut comment_level = 0; // nested block comment level

        let mut interpolating_stack: Vec<InterpolatingState> = Vec::new();

        let mut visible_chars = 0;
        let mut ch_before = 0;
        let mut ch_prev_non_white = 0;
        let mut esc_seq = EscapeSequence::new();

        let mut init_style = init_style;
        if init_style == SCE_DART_STRINGEOL {
            init_style = SCE_DART_DEFAULT;
        }

        let mut start_pos = start_pos;
        let mut length_doc = length_doc;
        if start_pos != 0 {
            // backtrack to the line where interpolation starts
            backtrack_to_start(
                &styler,
                DART_LINE_STATE_MASK_INTERPOLATION,
                &mut start_pos,
                &mut length_doc,
                &mut init_style,
            );
        }

        let mut sc = StyleContext::new(start_pos, length_doc, init_style, styler);
        if sc.current_line > 0 {
            let line_state = sc.styler.get_line_state(sc.current_line - 1);
            comment_level = line_state >> 4;
        }
        if start_pos == 0 {
            if sc.matches2(b'#', b'!') {
                // Shell Shebang at beginning of file
                sc.set_state(SCE_DART_COMMENTLINE);
                sc.forward();
                line_state_line_type = DART_LINE_STATE_MASK_LINE_COMMENT;
            }
        } else if is_space_equiv(init_style) {
            let mut style_prev_non_white = init_style;
            lookback_non_white(
                &mut sc.styler,
                start_pos,
                &mut ch_prev_non_white,
                &mut style_prev_non_white,
            );
            ch_before = ch_prev_non_white;
        }

        while sc.more() {
            match sc.state {
                SCE_DART_OPERATOR | SCE_DART_OPERATOR_STRING => {
                    sc.set_state(SCE_DART_DEFAULT);
                }

                SCE_DART_NUMBER => {
                    if !is_decimal_number(sc.ch_prev, sc.ch, sc.ch_next) {
                        sc.set_state(SCE_DART_DEFAULT);
                    }
                }

                SCE_DART_IDENTIFIER
                | SCE_DART_IDENTIFIER_STRING
                | SCE_DART_METADATA
                | SCE_DART_SYMBOL_IDENTIFIER => {
                    if !is_dart_identifier_char(sc.ch)
                        || (sc.ch == i32::from(b'$') && sc.state == SCE_DART_IDENTIFIER_STRING)
                    {
                        if sc.state == SCE_DART_METADATA || sc.state == SCE_DART_SYMBOL_IDENTIFIER {
                            if sc.ch == i32::from(b'.') {
                                let state = sc.state;
                                sc.set_state(SCE_DART_OPERATOR);
                                sc.forward_set_state(state);
                                continue;
                            }
                        } else {
                            let mut s = [0u8; 64];
                            sc.get_current(&mut s);
                            let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                            let word = &s[..len];
                            let state = sc.state;
                            if state == SCE_DART_IDENTIFIER_STRING {
                                sc.set_state(esc_seq.outer_state);
                                continue;
                            } else if self.keywords_primary.in_list(word) {
                                sc.change_state(SCE_DART_KW_PRIMARY);
                                if word == b"import" || word == b"part" {
                                    if visible_chars == sc.length_current() as i32 {
                                        line_state_line_type = DART_LINE_STATE_MASK_IMPORT;
                                    }
                                }
                            } else if self.keywords_secondary.in_list(word) {
                                sc.change_state(SCE_DART_KW_SECONDARY);
                            } else if self.keywords_tertiary.in_list(word) {
                                sc.change_state(SCE_DART_KW_TERTIARY);
                            } else if self.keywords_types.in_list(word) {
                                sc.change_state(SCE_DART_KW_TYPE);
                            } else if state == SCE_DART_IDENTIFIER && sc.ch == i32::from(b':') {
                                if ch_before == i32::from(b',')
                                    || ch_before == i32::from(b'{')
                                    || ch_before == i32::from(b'(')
                                {
                                    sc.change_state(SCE_DART_KEY); // map key or named parameter
                                }
                            }
                        }

                        sc.set_state(SCE_DART_DEFAULT);
                    }
                }

                SCE_DART_SYMBOL_OPERATOR => {
                    if !is_definable_operator(sc.ch) {
                        sc.set_state(SCE_DART_DEFAULT);
                    }
                }

                SCE_DART_COMMENTLINE | SCE_DART_COMMENTLINEDOC => {
                    if sc.at_line_start {
                        sc.set_state(SCE_DART_DEFAULT);
                    }
                }

                SCE_DART_COMMENTBLOCK | SCE_DART_COMMENTBLOCKDOC => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        comment_level -= 1;
                        if comment_level == 0 {
                            sc.forward_set_state(SCE_DART_DEFAULT);
                        }
                    } else if sc.matches2(b'/', b'*') {
                        sc.forward();
                        comment_level += 1;
                    }
                }

                SCE_DART_STRING_SQ
                | SCE_DART_STRING_DQ
                | SCE_DART_TRIPLE_STRING_SQ
                | SCE_DART_TRIPLE_STRING_DQ
                | SCE_DART_RAWSTRING_SQ
                | SCE_DART_RAWSTRING_DQ
                | SCE_DART_TRIPLE_RAWSTRING_SQ
                | SCE_DART_TRIPLE_RAWSTRING_DQ => {
                    if sc.at_line_start && !is_triple_string(sc.state) {
                        sc.set_state(SCE_DART_DEFAULT);
                    } else if sc.at_line_end && !is_triple_string(sc.state) {
                        sc.change_state(SCE_DART_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') && !is_raw(sc.state) {
                        if esc_seq.reset_escape_state(sc.state, sc.ch_next) {
                            sc.set_state(SCE_DART_ESCAPECHAR);
                            sc.forward();
                            if sc.matches2(b'u', b'{') {
                                esc_seq.brace = true;
                                esc_seq.digits_left = 7; // Unicode code point
                                sc.forward();
                            }
                        }
                    } else if sc.ch == i32::from(b'$') && !is_raw(sc.state) {
                        esc_seq.outer_state = sc.state;
                        sc.set_state(SCE_DART_OPERATOR_STRING);
                        sc.forward();
                        if sc.ch == i32::from(b'{') {
                            interpolating_stack.push(InterpolatingState {
                                state: esc_seq.outer_state,
                                brace_count: 1,
                            });
                        } else if sc.ch != i32::from(b'$') && is_dart_identifier_start(sc.ch) {
                            sc.set_state(SCE_DART_IDENTIFIER_STRING);
                        } else {
                            // error
                            sc.set_state(esc_seq.outer_state);
                            continue;
                        }
                    } else if sc.ch == get_string_quote(sc.state)
                        && (!is_triple_string(sc.state)
                            || sc.matches(if is_double_quoted(sc.state) {
                                b"\"\"\""
                            } else {
                                b"'''"
                            }))
                    {
                        if is_triple_string(sc.state) {
                            sc.forward_by(2);
                        }
                        sc.forward();
                        sc.set_state(SCE_DART_DEFAULT);
                    }
                }

                SCE_DART_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_DART_DEFAULT);
                    }
                }

                SCE_DART_ESCAPECHAR => {
                    if esc_seq.at_escape_end(sc.ch) {
                        if esc_seq.brace && sc.ch == i32::from(b'}') {
                            sc.forward();
                        }
                        sc.set_state(esc_seq.outer_state);
                        continue;
                    }
                }

                _ => {}
            }

            if sc.state == SCE_DART_DEFAULT {
                if sc.ch == i32::from(b'/')
                    && (sc.ch_next == i32::from(b'/') || sc.ch_next == i32::from(b'*'))
                {
                    let ch_next = sc.ch_next;
                    sc.set_state(if ch_next == i32::from(b'/') {
                        SCE_DART_COMMENTLINE
                    } else {
                        SCE_DART_COMMENTBLOCK
                    });
                    sc.forward_by(2);
                    if sc.ch == ch_next && sc.ch_next != ch_next {
                        if sc.state == SCE_DART_COMMENTLINE {
                            sc.change_state(SCE_DART_COMMENTLINEDOC);
                        } else {
                            sc.change_state(SCE_DART_COMMENTBLOCKDOC);
                        }
                    }
                    if ch_next == i32::from(b'/') {
                        if visible_chars == 0 {
                            line_state_line_type = DART_LINE_STATE_MASK_LINE_COMMENT;
                        }
                    } else {
                        comment_level = 1;
                    }
                    continue;
                }
                if sc.ch == i32::from(b'r')
                    && (sc.ch_next == i32::from(b'\'') || sc.ch_next == i32::from(b'"'))
                {
                    sc.set_state(if sc.ch_next == i32::from(b'\'') {
                        SCE_DART_RAWSTRING_SQ
                    } else {
                        SCE_DART_RAWSTRING_DQ
                    });
                    sc.forward_by(2);
                    if sc.ch_prev == i32::from(b'\'') && sc.matches2(b'\'', b'\'') {
                        sc.change_state(SCE_DART_TRIPLE_RAWSTRING_SQ);
                        sc.forward_by(2);
                    } else if sc.ch_prev == i32::from(b'"') && sc.matches2(b'"', b'"') {
                        sc.change_state(SCE_DART_TRIPLE_RAWSTRING_DQ);
                        sc.forward_by(2);
                    }
                    continue;
                }
                if sc.ch == i32::from(b'"') {
                    if sc.matches(b"\"\"\"") {
                        sc.set_state(SCE_DART_TRIPLE_STRING_DQ);
                        sc.forward_by(2);
                    } else {
                        ch_before = ch_prev_non_white;
                        sc.set_state(SCE_DART_STRING_DQ);
                    }
                } else if sc.ch == i32::from(b'\'') {
                    if sc.matches(b"'''") {
                        sc.set_state(SCE_DART_TRIPLE_STRING_SQ);
                        sc.forward_by(2);
                    } else {
                        ch_before = ch_prev_non_white;
                        sc.set_state(SCE_DART_STRING_SQ);
                    }
                } else if is_number_start(sc.ch, sc.ch_next) {
                    sc.set_state(SCE_DART_NUMBER);
                } else if (sc.ch == i32::from(b'@') || sc.ch == i32::from(b'#'))
                    && is_dart_identifier_start(sc.ch_next)
                {
                    sc.set_state(if sc.ch == i32::from(b'@') {
                        SCE_DART_METADATA
                    } else {
                        SCE_DART_SYMBOL_IDENTIFIER
                    });
                } else if is_dart_identifier_start(sc.ch) {
                    ch_before = ch_prev_non_white;
                    sc.set_state(SCE_DART_IDENTIFIER);
                } else if sc.ch == i32::from(b'#') && is_definable_operator(sc.ch_next) {
                    sc.set_state(SCE_DART_SYMBOL_OPERATOR);
                } else if is_a_graphic(sc.ch) {
                    sc.set_state(SCE_DART_OPERATOR);
                    if !interpolating_stack.is_empty()
                        && crate::AnyOf!(sc.ch, i32::from(b'{'), i32::from(b'}'))
                    {
                        let current = interpolating_stack.last_mut().expect("checked non-empty");
                        if sc.ch == i32::from(b'{') {
                            current.brace_count += 1;
                        } else {
                            current.brace_count -= 1;
                            if current.brace_count == 0 {
                                let state = current.state;
                                sc.change_state(SCE_DART_OPERATOR_STRING);
                                sc.forward_set_state(state);
                                interpolating_stack.pop();
                                continue;
                            }
                        }
                    }
                }
            }

            if !isspacechar(sc.ch) {
                visible_chars += 1;
                if !is_space_equiv(sc.state) {
                    ch_prev_non_white = sc.ch;
                }
            }
            if sc.at_line_end {
                let mut line_state = (comment_level << 4) | line_state_line_type;
                if !interpolating_stack.is_empty() {
                    line_state |= DART_LINE_STATE_MASK_INTERPOLATION;
                }
                sc.styler.set_line_state(sc.current_line, line_state);
                line_state_line_type = 0;
                visible_chars = 0;
            }
            sc.forward();
        }

        sc.complete();
    }

    /// `LexerDart::Fold`.
    fn fold_dart(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos.wrapping_add(length_doc as usize);
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut start_pos = start_pos;
        let mut init_style = init_style;
        while line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current) as usize;
            init_style = if start_pos > 0 {
                styler.style_index_at(start_pos as SciPosition)
            } else {
                0
            };
            if !crate::AnyOf!(
                init_style,
                SCE_DART_COMMENTBLOCKDOC,
                SCE_DART_COMMENTBLOCK,
                SCE_DART_TRIPLE_RAWSTRING_SQ,
                SCE_DART_TRIPLE_RAWSTRING_DQ,
                SCE_DART_TRIPLE_STRING_SQ,
                SCE_DART_TRIPLE_STRING_DQ
            ) {
                break;
            }
        }
        let mut fold_prev = FoldLineState::new(0);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
            fold_prev = FoldLineState::new(styler.get_line_state(line_current - 1));
        }

        let mut level_next = level_current;
        let mut fold_current = FoldLineState::new(styler.get_line_state(line_current));
        let mut line_start_next = (styler.line_start(line_current + 1) as usize).min(end_pos);

        let mut ch_next = i32::from(styler.char_at(start_pos as SciPosition));
        let mut style_next = styler.style_index_at(start_pos as SciPosition);
        let mut style = init_style;

        while start_pos < end_pos {
            let ch = ch_next;
            let style_prev = style;
            style = style_next;
            start_pos += 1;
            ch_next = i32::from(styler.char_at(start_pos as SciPosition));
            style_next = styler.style_index_at(start_pos as SciPosition);

            match style {
                SCE_DART_COMMENTBLOCKDOC | SCE_DART_COMMENTBLOCK => {
                    let level = if ch == i32::from(b'/') && ch_next == i32::from(b'*') {
                        1
                    } else if ch == i32::from(b'*') && ch_next == i32::from(b'/') {
                        -1
                    } else {
                        0
                    };
                    if level != 0 {
                        level_next += level;
                        start_pos += 1;
                        ch_next = i32::from(styler.char_at(start_pos as SciPosition));
                        style_next = styler.style_index_at(start_pos as SciPosition);
                    }
                }

                SCE_DART_TRIPLE_RAWSTRING_SQ
                | SCE_DART_TRIPLE_RAWSTRING_DQ
                | SCE_DART_TRIPLE_STRING_SQ
                | SCE_DART_TRIPLE_STRING_DQ => {
                    if style != style_prev
                        && !crate::AnyOf!(
                            style_prev,
                            SCE_DART_ESCAPECHAR,
                            SCE_DART_OPERATOR_STRING,
                            SCE_DART_IDENTIFIER_STRING
                        )
                    {
                        level_next += 1;
                    }
                    if style != style_next
                        && !crate::AnyOf!(
                            style_next,
                            SCE_DART_ESCAPECHAR,
                            SCE_DART_OPERATOR_STRING,
                            SCE_DART_IDENTIFIER_STRING
                        )
                    {
                        level_next -= 1;
                    }
                }

                SCE_DART_OPERATOR | SCE_DART_OPERATOR_STRING => {
                    if ch == i32::from(b'{') || ch == i32::from(b'[') || ch == i32::from(b'(') {
                        level_next += 1;
                    } else if ch == i32::from(b'}')
                        || ch == i32::from(b']')
                        || ch == i32::from(b')')
                    {
                        level_next -= 1;
                    }
                }

                _ => {}
            }

            if start_pos == line_start_next {
                let fold_next = FoldLineState::new(styler.get_line_state(line_current + 1));
                level_next = level_next.max(SC_FOLDLEVELBASE);
                if fold_current.line_comment != 0 {
                    level_next += fold_next.line_comment - fold_prev.line_comment;
                } else if fold_current.package_import != 0 {
                    level_next += fold_next.package_import - fold_prev.package_import;
                }

                let level_use = level_current;
                let mut lev = level_use | (level_next << 16);
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                styler.set_level(line_current, lev);

                line_current += 1;
                line_start_next = (styler.line_start(line_current + 1) as usize).min(end_pos);
                level_current = level_next;
                fold_prev = fold_current;
                fold_current = fold_next;
            }
        }
    }
}

impl Lexer5 for LexerDart {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold_dart(start_pos, length_doc, init_style, doc);
    }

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
            0 => Some(&mut self.keywords_primary),
            1 => Some(&mut self.keywords_secondary),
            2 => Some(&mut self.keywords_tertiary),
            3 => Some(&mut self.keywords_types),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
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

    fn named_styles(&mut self) -> i32 {
        DART_LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < DART_LEXICAL_CLASSES.len() {
            DART_LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < DART_LEXICAL_CLASSES.len() {
            DART_LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < DART_LEXICAL_CLASSES.len() {
            DART_LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "dart".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_DART
    }
}

/// Module descriptor for the `dart` lexer.
pub static LM_DART: LexerModule = LexerModule {
    language: SCLEX_DART,
    language_name: "dart",
    word_list_descriptions: Some(DART_WORD_LISTS),
    lex_classes: DART_LEXICAL_CLASSES,
    factory: || Box::new(LexerDart::new()),
};
