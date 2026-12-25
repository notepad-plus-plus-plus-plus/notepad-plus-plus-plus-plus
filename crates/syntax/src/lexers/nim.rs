//! Lexer for Nim.
//!
//! Port of Lexilla's `lexers/LexNim.cxx` (by Jad Altahan): nested `#[ ]` block
//! comments and `##[ ]##` doc block comments tracked through the line state,
//! `#` / `##` line comments, numbers with binary/octal/hex/exponent/decimal
//! tracking and format-error reporting (`SCE_NIM_NUMERROR`), type suffixes
//! like `'u8`, raw strings (`r"..."`, `R"""..."""`) and generalized raw
//! string identifiers (`customIdent"..."`, option-gated highlighting),
//! backtick operator definitions vs. function names after
//! `proc`/`func`/`macro`/`method`/`template`/`iterator`/`converter`, and the
//! triple-literal-aware indentation folder. The unused C++ member
//! `setWord` (`CharacterSet(setAlphaNum, "_", 0x80, true)`, never consulted)
//! is not carried over.
//!
//! Note on switch semantics: several `break` statements inside the number
//! case of the upstream colouriser only skip the trailing
//! `ChangeState(GetNumStyle(...)); SetState(SCE_NIM_DEFAULT);` pair; the
//! labeled block below records that, and the string-continuation `continue`
//! still runs the loop's `Forward()` increment like the C++ `for` does.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{is_a_digit, is_a_digit_in_base, is_alpha_numeric, iswordstart};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// Number literal kinds (`NumType`). Declaration order matters: upstream
/// compares `numType <= NumType::Exponent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NumType {
    Binary,
    Octal,
    Exponent,
    Hexadecimal,
    Decimal,
    FormatError,
}

/// `GetNumStyle`.
fn get_num_style(num_type: NumType) -> i32 {
    if num_type == NumType::FormatError {
        SCE_NIM_NUMERROR
    } else {
        SCE_NIM_NUMBER
    }
}

/// `IsLetter`.
fn is_letter(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
}

/// `IsAWordChar`.
fn is_nim_word_char(ch: i32) -> bool {
    ch < 0x80 && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'.'))
}

/// `IsNewline`.
fn is_newline(ch: i32) -> bool {
    ch == i32::from(b'\n') || ch == i32::from(b'\r')
}

/// `IsFuncName`.
fn is_func_name(s: &[u8]) -> bool {
    const IDENTIFIERS: [&[u8]; 7] = [
        b"proc",
        b"func",
        b"macro",
        b"method",
        b"template",
        b"iterator",
        b"converter",
    ];
    IDENTIFIERS.contains(&s)
}

/// `IsTripleLiteral`.
fn is_triple_literal(style: i32) -> bool {
    style == SCE_NIM_TRIPLE || style == SCE_NIM_TRIPLEDOUBLE
}

/// `IsLineComment`.
fn is_line_comment(style: i32) -> bool {
    style == SCE_NIM_COMMENTLINE || style == SCE_NIM_COMMENTLINEDOC
}

/// `IsStreamComment`.
fn is_stream_comment(style: i32) -> bool {
    style == SCE_NIM_COMMENT || style == SCE_NIM_COMMENTDOC
}

/// Operator characters (`strchr("()[]{}:=;-\\/&%$!+<>|^?,.*~@", ch)`). The
/// reference C `strchr` also matches the string terminator, so a NUL
/// character is an operator here too.
fn is_nim_operator_char(ch: i32) -> bool {
    ch == 0 || b"()[]{}:=;-\\/&%$!+<>|^?,.*~@".contains(&(ch as u8))
}

/// `GetIndent` — adopted from Accessor.cxx, skipping triple literals and
/// treating comments as foldable whitespace.
fn get_indent(styler: &mut LexAccessor<'_>, line: SciPosition) -> i32 {
    let mut start_pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;

    let mut ch = styler.char_at(start_pos);
    let mut style = styler.style_index_at(start_pos);

    let mut indent = 0;
    let mut in_prev_prefix = line > 0;
    let mut pos_prev = if in_prev_prefix {
        styler.line_start(line - 1)
    } else {
        0
    };

    // No fold points inside triple literals
    while (crate::character_set::is_a_space_or_tab(i32::from(ch)) || is_triple_literal(style))
        && (start_pos < eol_pos)
    {
        if in_prev_prefix {
            let ch_prev = styler.char_at(pos_prev);
            pos_prev += 1;
            if ch_prev != b' ' && ch_prev != b'\t' {
                in_prev_prefix = false;
            }
        }

        if ch == b'\t' {
            indent = (indent / 8 + 1) * 8;
        } else {
            indent += 1;
        }

        start_pos += 1;
        ch = styler.char_at(start_pos);
        style = styler.style_index_at(start_pos);
    }

    // Prevent creating fold lines for comments if indented
    if !(is_stream_comment(style) || is_line_comment(style)) {
        indent += SC_FOLDLEVELBASE;
    }

    if styler.line_start(line) == styler.length()
        || crate::character_set::is_a_space_or_tab(i32::from(ch))
        || is_newline(i32::from(ch))
        || is_stream_comment(style)
        || is_line_comment(style)
    {
        indent | SC_FOLDLEVELWHITEFLAG
    } else {
        indent
    }
}

/// `IndentAmount` — Nim's custom clamp around [`get_indent`].
fn indent_amount(styler: &mut LexAccessor<'_>, line: SciPosition) -> i32 {
    let indent = get_indent(styler, line);
    let indent_level = indent & SC_FOLDLEVELNUMBERMASK;
    if indent_level <= SC_FOLDLEVELBASE {
        indent
    } else {
        indent_level | (indent & !SC_FOLDLEVELNUMBERMASK)
    }
}

/// Options used for LexerNim (`OptionsNim`). Note that both `fold` and
/// `foldCompact` default to true, as upstream.
#[derive(Default)]
struct OptionsNim {
    fold: bool,
    fold_compact: bool,
    highlight_raw_str_ident: bool,
}

impl OptionsNim {
    fn new() -> Self {
        Self {
            fold: true,
            fold_compact: true,
            highlight_raw_str_ident: false,
        }
    }
}

/// Word list descriptors (`nimWordListDesc`).
const NIM_WORD_LIST_DESC: [&str; 1] = ["Keywords"];

fn make_option_set() -> OptionSet<OptionsNim> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.nim.raw.strings.highlight.ident",
        |o: &mut OptionsNim, v| set_option_value_bool(&mut o.highlight_raw_str_ident, v),
        "Set to 1 to enable highlighting generalized raw string identifiers. \
         Generalized raw string identifiers are anything other than r (or R).",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsNim, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsNim, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_word_list_sets(&NIM_WORD_LIST_DESC);
    os
}

/// Lexical classes (`lexicalClasses`).
const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Nim SCLEX_NIM SCE_NIM_:
    LexicalClass {
        value: 0,
        name: "SCE_NIM_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_NIM_COMMENT",
        tags: "comment block",
        description: "Block comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_NIM_COMMENTDOC",
        tags: "comment block doc",
        description: "Block doc comment",
    },
    LexicalClass {
        value: 3,
        name: "SCE_NIM_COMMENTLINE",
        tags: "comment line",
        description: "Line comment",
    },
    LexicalClass {
        value: 4,
        name: "SCE_NIM_COMMENTLINEDOC",
        tags: "comment doc",
        description: "Line doc comment",
    },
    LexicalClass {
        value: 5,
        name: "SCE_NIM_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 6,
        name: "SCE_NIM_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 7,
        name: "SCE_NIM_CHARACTER",
        tags: "literal string",
        description: "Single quoted string",
    },
    LexicalClass {
        value: 8,
        name: "SCE_NIM_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 9,
        name: "SCE_NIM_TRIPLE",
        tags: "literal string",
        description: "Triple quotes",
    },
    LexicalClass {
        value: 10,
        name: "SCE_NIM_TRIPLEDOUBLE",
        tags: "literal string",
        description: "Triple double quotes",
    },
    LexicalClass {
        value: 11,
        name: "SCE_NIM_BACKTICKS",
        tags: "operator definition",
        description: "Identifiers",
    },
    LexicalClass {
        value: 12,
        name: "SCE_NIM_FUNCNAME",
        tags: "identifier",
        description: "Function name definition",
    },
    LexicalClass {
        value: 13,
        name: "SCE_NIM_STRINGEOL",
        tags: "error literal string",
        description: "String is not closed",
    },
    LexicalClass {
        value: 14,
        name: "SCE_NIM_NUMERROR",
        tags: "numeric error",
        description: "Numeric format error",
    },
    LexicalClass {
        value: 15,
        name: "SCE_NIM_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    LexicalClass {
        value: 16,
        name: "SCE_NIM_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
];

/// The Nim lexer (`LexerNim`).
pub struct LexerNim {
    keywords: WordList,
    options: OptionsNim,
    option_set: OptionSet<OptionsNim>,
}

impl Default for LexerNim {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerNim {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            options: OptionsNim::new(),
            option_set: make_option_set(),
        }
    }
}

impl Lexer5 for LexerNim {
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
            0 => Some(&mut self.keywords),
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

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // No one likes a leaky string
        let mut init_style = init_style;
        if init_style == SCE_NIM_STRINGEOL {
            init_style = SCE_NIM_DEFAULT;
        }

        let styler = LexAccessor::new(doc);

        // Nim supports nested block comments!
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut comment_nest_level = if line_current > 0 {
            styler.get_line_state(line_current - 1)
        } else {
            0
        };

        let mut num_type = NumType::Decimal;
        let mut decimal_count = 0;

        let mut func_name_exists = false;
        let mut is_styling_raw_string = false;
        let mut is_styling_raw_string_ident = false;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_start {
                if sc.state == SCE_NIM_STRING {
                    sc.set_state(SCE_NIM_STRING);
                }

                line_current = sc.styler.get_line(sc.current_pos as SciPosition);
                sc.styler.set_line_state(line_current, comment_nest_level);
            }

            // Handle string line continuation
            if sc.ch == i32::from(b'\\')
                && (sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r'))
                && (sc.state == SCE_NIM_STRING || sc.state == SCE_NIM_CHARACTER)
                && !is_styling_raw_string
            {
                sc.forward();

                if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                    sc.forward();
                }

                // The C++ `continue` still runs the loop's `sc.Forward()`.
                sc.forward();
                continue;
            }

            match sc.state {
                SCE_NIM_OPERATOR => {
                    func_name_exists = false;
                    sc.set_state(SCE_NIM_DEFAULT);
                }

                SCE_NIM_NUMBER => {
                    // The `break` statements in the upstream number case only
                    // skip the trailing ChangeState/SetState pair (i.e. stay
                    // in SCE_NIM_NUMBER); the labeled block value records it.
                    let stays_in_number: bool = 'number_case: {
                        // For a type suffix, such as 0x80'u8
                        if sc.ch == i32::from(b'\'') {
                            if crate::AnyOf!(
                                sc.ch_next,
                                i32::from(b'i'),
                                i32::from(b'I'),
                                i32::from(b'u'),
                                i32::from(b'U'),
                                i32::from(b'f'),
                                i32::from(b'F'),
                                i32::from(b'd'),
                                i32::from(b'D')
                            ) {
                                sc.forward_by(2);
                            }
                        } else if sc.ch == i32::from(b'.') {
                            if is_a_digit(sc.ch_next) {
                                sc.forward();
                            } else if num_type <= NumType::Exponent {
                                sc.set_state(SCE_NIM_OPERATOR);
                                break 'number_case true;
                            } else {
                                decimal_count += 1;

                                if num_type == NumType::Decimal {
                                    if decimal_count <= 1 && !is_nim_word_char(sc.ch_next) {
                                        break 'number_case true;
                                    }
                                } else if num_type == NumType::Hexadecimal {
                                    if decimal_count <= 1 && is_a_digit_in_base(sc.ch_next, 16) {
                                        break 'number_case true;
                                    }

                                    sc.set_state(SCE_NIM_OPERATOR);
                                    break 'number_case true;
                                }
                            }
                        } else if sc.ch == i32::from(b'_') {
                            // Accept only one underscore between digits
                            if is_a_digit(sc.ch_next) {
                                sc.forward();
                            }
                        } else if num_type == NumType::Decimal {
                            if sc.ch_prev != i32::from(b'\'')
                                && (sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                            {
                                num_type = NumType::Exponent;

                                if sc.ch_next == i32::from(b'-') || sc.ch_next == i32::from(b'+') {
                                    sc.forward();
                                }

                                break 'number_case true;
                            }

                            if is_a_digit(sc.ch) {
                                break 'number_case true;
                            }
                        } else if num_type == NumType::Hexadecimal {
                            if is_a_digit_in_base(sc.ch, 16) {
                                break 'number_case true;
                            }
                        } else if is_a_digit(sc.ch) {
                            if num_type == NumType::Exponent {
                                break 'number_case true;
                            }

                            if num_type == NumType::Octal {
                                // Accept only 0-7
                                if sc.ch <= i32::from(b'7') {
                                    break 'number_case true;
                                }
                            } else if num_type == NumType::Binary {
                                // Accept only 0 and 1
                                if sc.ch <= i32::from(b'1') {
                                    break 'number_case true;
                                }
                            }

                            num_type = NumType::FormatError;
                            break 'number_case true;
                        }
                        false
                    };

                    if !stays_in_number {
                        sc.change_state(get_num_style(num_type));
                        sc.set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_IDENTIFIER => {
                    if sc.ch == i32::from(b'.') || !is_nim_word_char(sc.ch) {
                        let mut s = [0u8; 100];
                        sc.get_current(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        let word = &s[..len];
                        let mut style = SCE_NIM_IDENTIFIER;

                        if self.keywords.in_list(word) && !func_name_exists {
                            // Prevent styling keywords if they are sub-identifiers
                            let seg_start = sc.styler.get_start_segment() as SciPosition - 1;
                            if seg_start < 0 || sc.styler.safe_get_char_at(seg_start, 0) != b'.' {
                                style = SCE_NIM_WORD;
                            }
                        } else if func_name_exists {
                            style = SCE_NIM_FUNCNAME;
                        }

                        sc.change_state(style);
                        sc.set_state(SCE_NIM_DEFAULT);

                        if style == SCE_NIM_WORD {
                            func_name_exists = is_func_name(word);
                        } else {
                            func_name_exists = false;
                        }
                    }

                    if is_alpha_numeric(sc.ch) && sc.ch_next == i32::from(b'"') {
                        is_styling_raw_string_ident = true;

                        if self.options.highlight_raw_str_ident {
                            // The reference reads with SafeGetCharAt's default
                            // (' ') here.
                            if sc
                                .styler
                                .safe_get_char_at(sc.current_pos as SciPosition + 2, b' ')
                                == b'"'
                                && sc
                                    .styler
                                    .safe_get_char_at(sc.current_pos as SciPosition + 3, b' ')
                                    == b'"'
                            {
                                sc.change_state(SCE_NIM_TRIPLEDOUBLE);
                            } else {
                                sc.change_state(SCE_NIM_STRING);
                            }
                        }

                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_FUNCNAME => {
                    if sc.ch == i32::from(b'`') {
                        func_name_exists = false;
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    } else if sc.at_line_end {
                        // Prevent leaking the style to the next line if not closed
                        func_name_exists = false;

                        sc.change_state(SCE_NIM_STRINGEOL);
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_COMMENT => {
                    if sc.matches2(b']', b'#') {
                        if comment_nest_level > 0 {
                            comment_nest_level -= 1;
                        }
                        line_current = sc.styler.get_line(sc.current_pos as SciPosition);
                        sc.styler.set_line_state(line_current, comment_nest_level);
                        sc.forward();

                        if comment_nest_level == 0 {
                            sc.forward_set_state(SCE_NIM_DEFAULT);
                        }
                    } else if sc.matches2(b'#', b'[') {
                        comment_nest_level += 1;
                        line_current = sc.styler.get_line(sc.current_pos as SciPosition);
                        sc.styler.set_line_state(line_current, comment_nest_level);
                    }
                }

                SCE_NIM_COMMENTDOC => {
                    if sc.matches(b"]##") {
                        if comment_nest_level > 0 {
                            comment_nest_level -= 1;
                        }
                        line_current = sc.styler.get_line(sc.current_pos as SciPosition);
                        sc.styler.set_line_state(line_current, comment_nest_level);
                        sc.forward_by(2);

                        if comment_nest_level == 0 {
                            sc.forward_set_state(SCE_NIM_DEFAULT);
                        }
                    } else if sc.matches(b"##[") {
                        comment_nest_level += 1;
                        line_current = sc.styler.get_line(sc.current_pos as SciPosition);
                        sc.styler.set_line_state(line_current, comment_nest_level);
                    }
                }

                SCE_NIM_COMMENTLINE | SCE_NIM_COMMENTLINEDOC => {
                    if sc.at_line_start {
                        sc.set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_STRING => {
                    if !is_styling_raw_string_ident
                        && !is_styling_raw_string
                        && sc.ch == i32::from(b'\\')
                    {
                        if crate::AnyOf!(
                            sc.ch_next,
                            i32::from(b'"'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            sc.forward();
                        }
                    } else if is_styling_raw_string
                        && sc.ch == i32::from(b'"')
                        && sc.ch_next == i32::from(b'"')
                    {
                        // Forward in situations such as r"a""bc\" so that "bc\" wouldn't be
                        // considered a string of its own
                        sc.forward();
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_NIM_STRINGEOL);
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_CHARACTER => {
                    if sc.ch == i32::from(b'\\') {
                        if crate::AnyOf!(
                            sc.ch_next,
                            i32::from(b'"'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_NIM_STRINGEOL);
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_BACKTICKS => {
                    if sc.ch == i32::from(b'`') {
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_NIM_STRINGEOL);
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_TRIPLEDOUBLE => {
                    if sc.matches(b"\"\"\"") {
                        // Outright forward all " after the closing """ as a triple double
                        //
                        // A valid example where this is needed is: """8 double quotes->""""""""
                        // You can have as many """ at the end as you wish, as long as the actual
                        // closing literal is there
                        while sc.ch == i32::from(b'"') {
                            sc.forward();
                        }

                        sc.set_state(SCE_NIM_DEFAULT);
                    }
                }

                SCE_NIM_TRIPLE => {
                    if sc.matches(b"'''") {
                        sc.forward_by(2);
                        sc.forward_set_state(SCE_NIM_DEFAULT);
                    }
                }

                _ => {}
            }

            if sc.state == SCE_NIM_DEFAULT {
                // Number
                if is_a_digit(sc.ch) {
                    sc.set_state(SCE_NIM_NUMBER);

                    num_type = NumType::Decimal;
                    decimal_count = 0;

                    if sc.ch == i32::from(b'0') {
                        // IsNumHex
                        if sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X') {
                            num_type = NumType::Hexadecimal;
                        // IsNumBinary
                        } else if sc.ch_next == i32::from(b'b') || sc.ch_next == i32::from(b'B') {
                            num_type = NumType::Binary;
                        // IsNumOctal
                        } else if is_a_digit(sc.ch_next) || sc.ch_next == i32::from(b'o') {
                            num_type = NumType::Octal;
                        }

                        if num_type != NumType::Decimal {
                            sc.forward();
                        }
                    }
                }
                // Raw string
                else if is_alpha_numeric(sc.ch) && sc.ch_next == i32::from(b'"') {
                    is_styling_raw_string = true;

                    // Triple doubles can be raw strings too. How sweet
                    // (the reference reads with SafeGetCharAt's default
                    // (' ') here)
                    if sc
                        .styler
                        .safe_get_char_at(sc.current_pos as SciPosition + 2, b' ')
                        == b'"'
                        && sc
                            .styler
                            .safe_get_char_at(sc.current_pos as SciPosition + 3, b' ')
                            == b'"'
                    {
                        sc.set_state(SCE_NIM_TRIPLEDOUBLE);
                    } else {
                        sc.set_state(SCE_NIM_STRING);
                    }

                    let raw_str_style = if self.options.highlight_raw_str_ident {
                        is_letter(sc.ch)
                    } else {
                        sc.ch == i32::from(b'r') || sc.ch == i32::from(b'R')
                    };

                    if raw_str_style {
                        sc.forward();

                        if sc.state == SCE_NIM_TRIPLEDOUBLE {
                            sc.forward_by(2);
                        }
                    } else {
                        // Anything other than r/R is considered a general raw string identifier
                        is_styling_raw_string_ident = true;
                        sc.set_state(SCE_NIM_IDENTIFIER);
                    }
                }
                // String and triple double literal
                else if sc.ch == i32::from(b'"') {
                    is_styling_raw_string = false;

                    if sc.matches(b"\"\"\"") {
                        sc.set_state(SCE_NIM_TRIPLEDOUBLE);

                        // Keep forwarding until the total opening literal count is 5
                        // A valid example where this is needed is: """""<-5 double quotes"""
                        while sc.ch == i32::from(b'"') {
                            sc.forward();

                            if sc.matches(b"\"\"\"") {
                                sc.forward();
                                break;
                            }
                        }
                    } else {
                        sc.set_state(SCE_NIM_STRING);
                    }
                }
                // Character and triple literal
                else if sc.ch == i32::from(b'\'') {
                    if sc.matches(b"'''") {
                        sc.set_state(SCE_NIM_TRIPLE);
                    } else {
                        sc.set_state(SCE_NIM_CHARACTER);
                    }
                }
                // Operator definition
                else if sc.ch == i32::from(b'`') {
                    if func_name_exists {
                        sc.set_state(SCE_NIM_FUNCNAME);
                    } else {
                        sc.set_state(SCE_NIM_BACKTICKS);
                    }
                }
                // Keyword
                else if iswordstart(sc.ch) {
                    sc.set_state(SCE_NIM_IDENTIFIER);
                }
                // Comments
                else if sc.ch == i32::from(b'#') {
                    if sc.matches(b"##[") || sc.matches2(b'#', b'[') {
                        comment_nest_level += 1;
                        line_current = sc.styler.get_line(sc.current_pos as SciPosition);
                        sc.styler.set_line_state(line_current, comment_nest_level);
                    }

                    if sc.matches(b"##[") {
                        sc.set_state(SCE_NIM_COMMENTDOC);
                        sc.forward();
                    } else if sc.matches2(b'#', b'[') {
                        sc.set_state(SCE_NIM_COMMENT);
                        sc.forward();
                    } else if sc.matches2(b'#', b'#') {
                        sc.set_state(SCE_NIM_COMMENTLINEDOC);
                    } else {
                        sc.set_state(SCE_NIM_COMMENTLINE);
                    }
                }
                // Operators
                else if is_nim_operator_char(sc.ch) {
                    sc.set_state(SCE_NIM_OPERATOR);
                }
            }

            if sc.at_line_end {
                func_name_exists = false;
                is_styling_raw_string = false;
                is_styling_raw_string_ident = false;
            }

            sc.forward();
        }

        sc.complete();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let doc_lines = styler.get_line(styler.length());
        let max_pos = start_pos as SciPosition + length;
        let max_lines = styler.get_line(if max_pos == styler.length() {
            max_pos
        } else {
            max_pos - 1
        });

        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut indent_current = indent_amount(&mut styler, line_current);

        while line_current > 0 {
            line_current -= 1;
            indent_current = indent_amount(&mut styler, line_current);

            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                break;
            }
        }

        let mut indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;
        indent_current = indent_current_level | (indent_current & !SC_FOLDLEVELNUMBERMASK);

        while line_current <= doc_lines && line_current <= max_lines {
            let mut line_next = line_current + 1;
            let mut indent_next = indent_current;
            let mut lev = indent_current;

            if line_next <= doc_lines {
                indent_next = indent_amount(&mut styler, line_next);
            }

            if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                indent_next = SC_FOLDLEVELWHITEFLAG | indent_current_level;
            }

            while line_next < doc_lines && (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                line_next += 1;
                indent_next = indent_amount(&mut styler, line_next);
            }

            let indent_next_level = indent_next & SC_FOLDLEVELNUMBERMASK;
            indent_next = indent_next_level | (indent_next & !SC_FOLDLEVELNUMBERMASK);

            let level_before_comments = indent_current_level.max(indent_next_level);

            let mut skip_line = line_next;
            let mut skip_level = indent_next_level;

            loop {
                skip_line -= 1;
                if skip_line <= line_current {
                    break;
                }
                let skip_line_indent = indent_amount(&mut styler, skip_line);

                if self.options.fold_compact {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > indent_next_level {
                        skip_level = level_before_comments;
                    }

                    let white_flag = skip_line_indent & SC_FOLDLEVELWHITEFLAG;
                    styler.set_level(skip_line, skip_level | white_flag);
                } else {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > indent_next_level
                        && (skip_line_indent & SC_FOLDLEVELWHITEFLAG) == 0
                    {
                        skip_level = level_before_comments;
                    }

                    styler.set_level(skip_line, skip_level);
                }
            }

            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                if (indent_current & SC_FOLDLEVELNUMBERMASK)
                    < (indent_next & SC_FOLDLEVELNUMBERMASK)
                {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
            }

            styler.set_level(
                line_current,
                if self.options.fold_compact {
                    lev
                } else {
                    lev & !SC_FOLDLEVELWHITEFLAG
                },
            );

            indent_current = indent_next;
            indent_current_level = indent_next_level;
            line_current = line_next;
        }
    }

    fn private_call(&mut self, _operation: i32, _pointer: usize) -> usize {
        0
    }

    fn line_end_types_supported(&mut self) -> i32 {
        SC_LINE_END_TYPE_UNICODE
    }

    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        style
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
        "nim".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_NIM
    }
}

/// Module descriptor for the `nim` lexer.
pub static LM_NIM: LexerModule = LexerModule {
    language: SCLEX_NIM,
    language_name: "nim",
    word_list_descriptions: Some(&NIM_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerNim::new()),
};
