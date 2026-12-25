//! Lexer for the Zig language.
//!
//! Port of Lexilla's `lexers/LexZig.cxx` (based on Zufu Liu's Notepad4 Zig
//! lexer, modified for Scintilla by Jiri Techet): `//`, `///` and `//!` line
//! comments tracked in the line state, `\\` multiline strings, escape
//! sequences with `x`/`u{…}` digit counts, four keyword lists, `@builtin`
//! identifiers, `@"identifier strings"`, decimal numbers that keep going
//! through `e`/`E` signs and non-`..` dots, and brace folding that also
//! folds runs of line comments and multiline strings via the line state.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]
use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_a_graphic, is_a_hex_digit, is_alpha_numeric, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ZIG_WORD_LISTS: &[&str] = &[
    "Primary keywords",
    "Secondary keywords",
    "Tertiary keywords",
    "Global type definitions",
];

/// `IsIdentifierStart`.
fn is_identifier_start(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || ch == i32::from(b'_')
}

/// `IsIdentifierStartEx`.
fn is_identifier_start_ex(ch: i32) -> bool {
    is_identifier_start(ch) || ch >= 0x80
}

/// `IsNumberStart`.
fn is_number_start(ch: i32, ch_next: i32) -> bool {
    is_a_digit(ch) || (ch == i32::from(b'.') && is_a_digit(ch_next))
}

/// `IsIdentifierChar`.
fn is_identifier_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

/// `IsNumberContinue`.
fn is_number_continue(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    ((ch == i32::from(b'+') || ch == i32::from(b'-'))
        && (ch_prev == i32::from(b'e') || ch_prev == i32::from(b'E')))
        || (ch == i32::from(b'.') && ch_next != i32::from(b'.'))
}

/// `IsDecimalNumber`.
fn is_decimal_number(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    is_identifier_char(ch) || is_number_continue(ch_prev, ch, ch_next)
}

/// `IsIdentifierCharEx`.
fn is_identifier_char_ex(ch: i32) -> bool {
    is_identifier_char(ch) || ch >= 0x80
}

// https://ziglang.org/documentation/master/#Escape-Sequences
/// `EscapeSequence`.
#[derive(Default)]
struct EscapeSequence {
    outer_state: i32,
    digits_left: i32,
    brace: bool,
}

impl EscapeSequence {
    /// Highlight any character as escape sequence.
    fn reset_escape_state(&mut self, state: i32, ch_next: i32) {
        self.outer_state = state;
        self.digits_left = 1;
        self.brace = false;
        if ch_next == i32::from(b'x') {
            self.digits_left = 3;
        } else if ch_next == i32::from(b'u') {
            self.digits_left = 5;
        }
    }

    fn at_escape_end(&mut self, ch: i32) -> bool {
        self.digits_left -= 1;
        self.digits_left <= 0 || !is_a_hex_digit(ch)
    }
}

const ZIG_LINE_STATE_MASK_LINE_COMMENT: i32 = 1; // line comment
const ZIG_LINE_STATE_MASK_MULTILINE_STRING: i32 = 1 << 1; // multiline string

/// `FoldLineState`.
struct FoldLineState {
    line_comment: i32,
    multiline_string: i32,
}

impl FoldLineState {
    fn new(line_state: i32) -> Self {
        Self {
            line_comment: line_state & ZIG_LINE_STATE_MASK_LINE_COMMENT,
            multiline_string: (line_state >> 1) & 1,
        }
    }
}

/// `KeywordType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeywordType {
    None = SCE_ZIG_DEFAULT as isize,
    Function = SCE_ZIG_FUNCTION as isize,
}

/// Options used for LexerZig (`OptionsZig`).
#[derive(Default)]
struct OptionsZig {
    fold: bool,
}

fn make_option_set() -> OptionSet<OptionsZig> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsZig, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_word_list_sets(ZIG_WORD_LISTS);
    os
}

pub struct LexerZig {
    keywords: [WordList; 4],
    options: OptionsZig,
    option_set: OptionSet<OptionsZig>,
}

impl Default for LexerZig {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerZig {
    pub fn new() -> Self {
        Self {
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
            options: OptionsZig::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerZig::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let mut kw_type = KeywordType::None;
        let mut visible_chars = 0;
        let mut line_state = 0;
        let mut esc_seq = EscapeSequence::default();

        let mut init_style = init_style;
        if init_style == SCE_ZIG_STRINGEOL {
            init_style = SCE_ZIG_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length_doc, init_style, styler);

        while sc.more() {
            match sc.state {
                SCE_ZIG_OPERATOR => {
                    sc.set_state(SCE_ZIG_DEFAULT);
                }
                SCE_ZIG_NUMBER => {
                    if !is_decimal_number(sc.ch_prev, sc.ch, sc.ch_next) {
                        sc.set_state(SCE_ZIG_DEFAULT);
                    }
                }
                SCE_ZIG_IDENTIFIER | SCE_ZIG_BUILTIN_FUNCTION => {
                    if !is_identifier_char_ex(sc.ch) {
                        if sc.state == SCE_ZIG_IDENTIFIER {
                            let mut s = [0u8; 64];
                            sc.get_current(&mut s);
                            let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                            let word = &s[..len];

                            if kw_type != KeywordType::None {
                                sc.change_state(kw_type as i32);
                            } else if self.keywords[0].in_list(word) {
                                sc.change_state(SCE_ZIG_KW_PRIMARY);
                                kw_type = KeywordType::None;
                                if word == b"fn" {
                                    kw_type = KeywordType::Function;
                                }
                            } else if self.keywords[1].in_list(word) {
                                sc.change_state(SCE_ZIG_KW_SECONDARY);
                            } else if self.keywords[2].in_list(word) {
                                sc.change_state(SCE_ZIG_KW_TERTIARY);
                            } else if self.keywords[3].in_list(word) {
                                sc.change_state(SCE_ZIG_KW_TYPE);
                            }
                        }
                        if sc.state != SCE_ZIG_KW_PRIMARY {
                            kw_type = KeywordType::None;
                        }
                        sc.set_state(SCE_ZIG_DEFAULT);
                    }
                }
                SCE_ZIG_CHARACTER
                | SCE_ZIG_STRING
                | SCE_ZIG_MULTISTRING
                | SCE_ZIG_IDENTIFIER_STRING => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ZIG_DEFAULT);
                    } else if sc.at_line_end && sc.state != SCE_ZIG_MULTISTRING {
                        sc.change_state(SCE_ZIG_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') && sc.state != SCE_ZIG_MULTISTRING {
                        esc_seq.reset_escape_state(sc.state, sc.ch_next);
                        sc.set_state(SCE_ZIG_ESCAPECHAR);
                        sc.forward();
                        if sc.matches2(b'u', b'{') {
                            esc_seq.brace = true;
                            esc_seq.digits_left = 9;
                            sc.forward();
                        }
                    } else if (sc.ch == i32::from(b'\'') && sc.state == SCE_ZIG_CHARACTER)
                        || (sc.ch == i32::from(b'"')
                            && (sc.state == SCE_ZIG_STRING
                                || sc.state == SCE_ZIG_IDENTIFIER_STRING))
                    {
                        sc.forward_set_state(SCE_ZIG_DEFAULT);
                    }
                }
                SCE_ZIG_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ZIG_DEFAULT);
                    }
                }
                SCE_ZIG_ESCAPECHAR => {
                    if esc_seq.at_escape_end(sc.ch) {
                        if esc_seq.brace && sc.ch == i32::from(b'}') {
                            sc.forward();
                        }
                        sc.set_state(esc_seq.outer_state);
                        continue;
                    }
                }
                SCE_ZIG_COMMENTLINE | SCE_ZIG_COMMENTLINEDOC | SCE_ZIG_COMMENTLINETOP => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ZIG_DEFAULT);
                    }
                }
                _ => {}
            }

            if sc.state == SCE_ZIG_DEFAULT {
                if sc.matches2(b'/', b'/') {
                    if visible_chars == 0 {
                        line_state = ZIG_LINE_STATE_MASK_LINE_COMMENT;
                    }
                    sc.set_state(SCE_ZIG_COMMENTLINE);
                    sc.forward_by(2);
                    if sc.ch == i32::from(b'!') {
                        sc.change_state(SCE_ZIG_COMMENTLINETOP);
                    } else if sc.ch == i32::from(b'/') && sc.ch_next != i32::from(b'/') {
                        sc.change_state(SCE_ZIG_COMMENTLINEDOC);
                    }
                } else if sc.matches2(b'\\', b'\\') {
                    line_state = ZIG_LINE_STATE_MASK_MULTILINE_STRING;
                    sc.set_state(SCE_ZIG_MULTISTRING);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_ZIG_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_ZIG_CHARACTER);
                } else if is_number_start(sc.ch, sc.ch_next) {
                    sc.set_state(SCE_ZIG_NUMBER);
                } else if (sc.ch == i32::from(b'@') && is_identifier_start_ex(sc.ch_next))
                    || is_identifier_start_ex(sc.ch)
                {
                    sc.set_state(if sc.ch == i32::from(b'@') {
                        SCE_ZIG_BUILTIN_FUNCTION
                    } else {
                        SCE_ZIG_IDENTIFIER
                    });
                } else if sc.ch == i32::from(b'@') && sc.ch_next == i32::from(b'"') {
                    sc.set_state(SCE_ZIG_IDENTIFIER_STRING);
                    sc.forward();
                } else if is_a_graphic(sc.ch) {
                    sc.set_state(SCE_ZIG_OPERATOR);
                }
            }

            if visible_chars == 0 && !isspacechar(sc.ch) {
                visible_chars += 1;
            }
            if sc.at_line_end {
                sc.styler.set_line_state(sc.current_line, line_state);
                line_state = 0;
                kw_type = KeywordType::None;
                visible_chars = 0;
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `LexerZig::Fold`.
    fn fold_zig(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start_pos as isize;
        let end_pos = start_pos + length_doc;
        let mut line_current = styler.get_line(start_pos);
        while line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
            let init_style = if start_pos > 0 {
                styler.style_index_at(start_pos)
            } else {
                0
            };
            if !crate::AnyOf!(
                init_style,
                SCE_ZIG_MULTISTRING,
                SCE_ZIG_COMMENTLINE,
                SCE_ZIG_COMMENTLINEDOC,
                SCE_ZIG_COMMENTLINETOP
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
        let mut line_start_next = styler.line_start(line_current + 1).min(end_pos);

        while start_pos < end_pos {
            let init_style = styler.style_index_at(start_pos);

            if init_style == SCE_ZIG_OPERATOR {
                let ch = styler.char_at(start_pos);
                if ch == b'{' || ch == b'[' || ch == b'(' {
                    level_next += 1;
                } else if ch == b'}' || ch == b']' || ch == b')' {
                    level_next -= 1;
                }
            }

            start_pos += 1;
            if start_pos == line_start_next {
                let fold_next = FoldLineState::new(styler.get_line_state(line_current + 1));
                level_next = level_next.max(SC_FOLDLEVELBASE);
                if fold_current.line_comment != 0 {
                    level_next += fold_next.line_comment - fold_prev.line_comment;
                } else if fold_current.multiline_string != 0 {
                    level_next += fold_next.multiline_string - fold_prev.multiline_string;
                }

                let level_use = level_current;
                let mut lev = level_use | (level_next << 16);
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                styler.set_level(line_current, lev);

                line_current += 1;
                line_start_next = styler.line_start(line_current + 1).min(end_pos);
                level_current = level_next;
                fold_prev = fold_current;
                fold_current = fold_next;
            }
        }
    }
}

impl Lexer5 for LexerZig {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold_zig(start_pos, length_doc, init_style, doc);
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
        let mut first_modification = -1;
        if (0..4).contains(&n) {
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
        "zig".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ZIG
    }
}

/// Module descriptor for the `zig` lexer.
const LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: 0,
        name: "SCE_ZIG_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_ZIG_COMMENTLINE",
        tags: "comment line",
        description: "Comment: //",
    },
    LexicalClass {
        value: 2,
        name: "SCE_ZIG_COMMENTLINEDOC",
        tags: "comment line documentation",
        description: "Comment: ///",
    },
    LexicalClass {
        value: 3,
        name: "SCE_ZIG_COMMENTLINETOP",
        tags: "comment line documentation",
        description: "Comment: //!",
    },
    LexicalClass {
        value: 4,
        name: "SCE_ZIG_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 5,
        name: "SCE_ZIG_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 6,
        name: "SCE_ZIG_CHARACTER",
        tags: "literal string character",
        description: "Single quoted string",
    },
    LexicalClass {
        value: 7,
        name: "SCE_ZIG_STRING",
        tags: "literal string",
        description: "Double quoted string",
    },
    LexicalClass {
        value: 8,
        name: "SCE_ZIG_MULTISTRING",
        tags: "literal string multiline",
        description: "Multiline string introduced by two backslashes",
    },
    LexicalClass {
        value: 9,
        name: "SCE_ZIG_ESCAPECHAR",
        tags: "literal string escapesequence",
        description: "Escape sequence",
    },
    LexicalClass {
        value: 10,
        name: "SCE_ZIG_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 11,
        name: "SCE_ZIG_FUNCTION",
        tags: "identifier",
        description: "Function definition",
    },
    LexicalClass {
        value: 12,
        name: "SCE_ZIG_BUILTIN_FUNCTION",
        tags: "identifier",
        description: "Builtin function",
    },
    LexicalClass {
        value: 13,
        name: "SCE_ZIG_KW_PRIMARY",
        tags: "keyword",
        description: "Primary keywords",
    },
    LexicalClass {
        value: 14,
        name: "SCE_ZIG_KW_SECONDARY",
        tags: "identifier",
        description: "Secondary keywords",
    },
    LexicalClass {
        value: 15,
        name: "SCE_ZIG_KW_TERTIARY",
        tags: "identifier",
        description: "Tertiary keywords",
    },
    LexicalClass {
        value: 16,
        name: "SCE_ZIG_KW_TYPE",
        tags: "identifier",
        description: "Global types",
    },
    LexicalClass {
        value: 17,
        name: "SCE_ZIG_IDENTIFIER_STRING",
        tags: "identifier",
        description: "Identifier using @\"\" syntax",
    },
    LexicalClass {
        value: 18,
        name: "SCE_ZIG_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
];

pub static LM_ZIG: LexerModule = LexerModule {
    language: SCLEX_ZIG,
    language_name: "zig",
    word_list_descriptions: Some(ZIG_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerZig::new()),
};
