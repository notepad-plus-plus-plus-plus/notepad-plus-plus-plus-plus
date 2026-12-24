//! Lexer for F# 5.0.
//!
//! Port of Lexilla's `lexers/LexFSharp.cxx` (by Robert Di Pardo; the `Lex`
//! machinery adapted from LexCaml.cxx by Robert Roessler, the `Fold` machinery
//! from LexBash.cxx): five keyword lists classified by identifier prefix rules
//! (no `_` unless the `__LINE__`/`__SOURCE_DIRECTORY__`/`__SOURCE_FILE__`
//! macros), `(* *)` stream comments with nesting carried in the line state,
//! `//` and `#!` line comments, `#line`/preprocessor directives, `[<…>]`
//! attributes, `<@…@>` quotations, `` ``…`` `` quoted identifiers, `'c'`
//! characters with Unicode escapes validated by notation, plain/`@`-verbatim/
//! `$`-interpolated and `"""`/`@$`-raw strings with `%` format specs, byte
//! literals (`'B'`/`"B"` suffixes) and based numbers. `Lex` drives
//! `ColourTo` manually (RR-style) rather than through `SetState`. `Fold`
//! groups line comments and `open` imports, folds stream comments by nesting,
//! quotes and preprocessor directives behind their respective options.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_digit_in_base, is_a_space, is_a_space_or_tab,
    iswordstart,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// `WORDLIST_SIZE`.
const WORDLIST_SIZE: usize = 5;

/// Word list descriptors (`fsharpWordLists`).
const FSHARP_WORD_LISTS: &[&str] = &[
    "standard language keywords",
    "core functions, including those in the FSharp.Collections namespace",
    "built-in types, core namespaces, modules",
    "optional",
    "optional",
];

/// `keywordClasses` — style per keyword list.
const KEYWORD_CLASSES: [i32; WORDLIST_SIZE] = [
    SCE_FSHARP_KEYWORD,
    SCE_FSHARP_KEYWORD2,
    SCE_FSHARP_KEYWORD3,
    SCE_FSHARP_KEYWORD4,
    SCE_FSHARP_KEYWORD5,
];

/// `rawStringMask`.
const RAW_STRING_MASK: i32 = 0x10000;
/// `interpolatedStringMask`.
const INTERPOLATED_STRING_MASK: i32 = 0x20000;

/// Options used for LexerFSharp (`OptionsFSharp`).
#[derive(Clone, Copy)]
struct OptionsFSharp {
    fold: bool,
    fold_compact: bool,
    fold_comment: bool,
    fold_comment_stream: bool,
    fold_comment_multi_line: bool,
    fold_preprocessor: bool,
    fold_quotes: bool,
    fold_imports: bool,
}

impl Default for OptionsFSharp {
    fn default() -> Self {
        Self {
            fold: true,
            fold_compact: true,
            fold_comment: true,
            fold_comment_stream: true,
            fold_comment_multi_line: true,
            fold_preprocessor: false,
            fold_quotes: false,
            fold_imports: true,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsFSharp> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_comment, v),
        "Setting this option to 0 disables comment folding in F# files.",
    );
    os.define_property_bool(
        "fold.fsharp.comment.stream",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_comment_stream, v),
        "Setting this option to 0 disables folding of ML-style comments in F# files when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.fsharp.comment.multiline",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_comment_multi_line, v),
        "Setting this option to 0 disables folding of grouped line comments in F# files when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.fsharp.preprocessor",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_preprocessor, v),
        "Setting this option to 1 enables folding of F# compiler directives.",
    );
    os.define_property_bool(
        "fold.fsharp.quotes",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_quotes, v),
        "Setting this option to 1 enables folding of multi-line strings in F# files.",
    );
    os.define_property_bool(
        "fold.fsharp.imports",
        |o: &mut OptionsFSharp, v| set_option_value_bool(&mut o.fold_imports, v),
        "Setting this option to 0 disables folding of F# import declarations.",
    );
    os.define_word_list_sets(FSHARP_WORD_LISTS);
    os
}

/// `UnicodeChar` notation kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notation {
    None,
    AsciiDec,
    AsciiHex,
    Utf16,
    Utf32,
}

/// `UnicodeChar` — single-byte and multi-byte escape validation.
#[derive(Clone, Copy)]
struct UnicodeChar {
    kind: Notation,
    ascii_digits: [i32; 3],
    max_digit: i32,
    to_end: i32,
    invalid: bool,
}

impl Default for UnicodeChar {
    fn default() -> Self {
        Self {
            kind: Notation::None,
            ascii_digits: [0; 3],
            max_digit: i32::from(b'9'),
            to_end: 0,
            invalid: false,
        }
    }
}

impl UnicodeChar {
    fn new(prefix: i32) -> Self {
        let mut this = Self::default();
        if is_a_digit(prefix) {
            this.ascii_digits[0] = prefix;
            if (i32::from(b'0')..=i32::from(b'2')).contains(&this.ascii_digits[0]) {
                this.kind = Notation::AsciiDec;
                // count first digit as "prefix"
                this.to_end = 2;
            }
        } else if prefix == i32::from(b'x')
            || prefix == i32::from(b'u')
            || prefix == i32::from(b'U')
        {
            match prefix {
                x if x == i32::from(b'x') => {
                    this.kind = Notation::AsciiHex;
                    this.to_end = 2;
                }
                x if x == i32::from(b'u') => {
                    this.kind = Notation::Utf16;
                    this.to_end = 4;
                }
                _ => {
                    this.kind = Notation::Utf32;
                    this.to_end = 8;
                }
            }
        }
        this
    }

    /// `Parse`.
    fn parse(&mut self, ch: i32) {
        self.invalid = false;
        match self.kind {
            Notation::AsciiDec => {
                self.max_digit = if self.ascii_digits[0] < i32::from(b'2') {
                    i32::from(b'9')
                } else if self.ascii_digits[1] <= i32::from(b'4') {
                    i32::from(b'9')
                } else {
                    i32::from(b'5')
                };
                if is_a_digit(ch) && self.ascii_digits[1] <= self.max_digit && ch <= self.max_digit
                {
                    self.ascii_digits[1] = ch;
                    self.to_end -= 1;
                } else {
                    self.invalid = true;
                }
            }
            Notation::AsciiHex | Notation::Utf16 => {
                if is_a_digit_in_base(ch, 16) {
                    self.to_end -= 1;
                } else {
                    self.invalid = true;
                }
            }
            Notation::Utf32 => {
                if (self.to_end > 6 && ch == i32::from(b'0'))
                    || (self.to_end <= 6 && is_a_digit_in_base(ch, 16))
                {
                    self.to_end -= 1;
                } else {
                    self.invalid = true;
                }
            }
            Notation::None => {}
        }
    }

    /// `AtEnd`.
    fn at_end(&self) -> bool {
        self.invalid
            || self.kind == Notation::None
            || (self.kind != Notation::None && self.to_end < 0)
    }
}

/// `MatchStreamCommentStart` — match `(* ... *)`, but allow point-free usage
/// of the `*` operator, e.g. `List.fold (*) 1 [ 1; 2; 3 ]`.
fn match_stream_comment_start(cxt: &mut StyleContext<'_>) -> bool {
    cxt.matches2(b'(', b'*') && cxt.get_relative(2, 0) != i32::from(b')')
}

/// `MatchStreamCommentEnd`.
fn match_stream_comment_end(cxt: &StyleContext<'_>) -> bool {
    cxt.ch == i32::from(b')') && cxt.ch_prev == i32::from(b'*')
}

/// `MatchLineComment` — style shebang lines as comments in F# scripts.
fn match_line_comment(cxt: &StyleContext<'_>) -> bool {
    cxt.matches2(b'/', b'/') || cxt.matches2(b'#', b'!')
}

/// `MatchLineNumberStart`.
fn match_line_number_start(cxt: &mut StyleContext<'_>) -> bool {
    cxt.at_line_start
        && (cxt.matches_ignore_case(b"#line")
            || (cxt.ch == i32::from(b'#')
                && (is_a_digit(cxt.ch_next) || is_a_digit(cxt.get_relative(2, 0)))))
}

/// `MatchPPDirectiveStart`.
fn match_pp_directive_start(cxt: &StyleContext<'_>) -> bool {
    cxt.at_line_start && cxt.ch == i32::from(b'#') && iswordstart(cxt.ch_next)
}

/// `MatchTypeAttributeStart`.
fn match_type_attribute_start(cxt: &StyleContext<'_>) -> bool {
    cxt.matches2(b'[', b'<')
}

/// `MatchTypeAttributeEnd`.
fn match_type_attribute_end(cxt: &StyleContext<'_>) -> bool {
    cxt.ch == i32::from(b']') && cxt.ch_prev == i32::from(b'>')
}

/// `MatchQuotedExpressionStart`.
fn match_quoted_expression_start(cxt: &StyleContext<'_>) -> bool {
    cxt.matches2(b'<', b'@')
}

/// `MatchQuotedExpressionEnd`.
fn match_quoted_expression_end(cxt: &StyleContext<'_>) -> bool {
    cxt.ch == i32::from(b'>') && cxt.ch_prev == i32::from(b'@')
}

/// `MatchStringStart`.
fn match_string_start(cxt: &mut StyleContext<'_>) -> bool {
    cxt.ch == i32::from(b'"')
        || (cxt.ch_next == i32::from(b'"')
            && crate::AnyOf!(cxt.ch, i32::from(b'@'), i32::from(b'$')))
        || (cxt.get_relative(2, b'"') != 0
            && (cxt.matches2(b'@', b'$') || cxt.matches2(b'$', b'@')))
}

/// `FollowsEscapedBackslash`.
fn follows_escaped_backslash(cxt: &mut StyleContext<'_>) -> bool {
    let mut count = 0;
    let mut offset = 1;
    while cxt.get_relative(-offset, 0) == i32::from(b'\\') {
        count += 1;
        offset += 1;
    }
    count % 2 != 0
}

/// `MatchStringEnd`.
fn match_string_end(cxt: &mut StyleContext<'_>, raw_string: &mut bool) -> bool {
    let mut result = false;
    match cxt.state {
        SCE_FSHARP_STRING => {
            result = (*raw_string && cxt.matches(b"\"\"\"") && cxt.ch_prev != i32::from(b'$'))
                || (!*raw_string
                    && cxt.ch == i32::from(b'"')
                    && (cxt.ch_prev != i32::from(b'\\')
                        || (cxt.get_relative(-2, 0) == i32::from(b'\\')
                            && !follows_escaped_backslash(cxt))));
        }
        SCE_FSHARP_VERBATIM => {
            // embedded quotes must be in pairs
            result = cxt.ch == i32::from(b'"')
                && cxt.ch_next != i32::from(b'"')
                && (cxt.ch_prev != i32::from(b'"')
                    || (crate::AnyOf!(cxt.get_relative(-2, 0), i32::from(b'@'), i32::from(b'$'))
                        // pair of quotes at end of verbatim string?
                        || (cxt.get_relative(-2, 0) == i32::from(b'"')
                            && !crate::AnyOf!(
                                cxt.get_relative(-3, 0),
                                i32::from(b'@'),
                                i32::from(b'$')
                            ))));
        }
        _ => {}
    }
    if *raw_string && result {
        *raw_string = false;
    }
    result
}

/// `MatchCharacterStart` — don't style generic type parameters: `'a`, `'b`,
/// `'T`, etc.
fn match_character_start(cxt: &mut StyleContext<'_>) -> bool {
    cxt.ch == i32::from(b'\'')
        && !(cxt.ch_prev == i32::from(b':') || cxt.get_relative(-2, 0) == i32::from(b':'))
}

/// `IsLineEnd`.
fn is_line_end(cxt: &mut StyleContext<'_>, offset: SciPosition) -> bool {
    let ch = cxt.get_relative(offset, b'\n');
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

/// `numericPrefixes` — `0b`/`0o`/`0x`.
fn numeric_prefix(ch: i32) -> Option<i32> {
    match ch {
        x if x == i32::from(b'b') => Some(2),
        x if x == i32::from(b'o') => Some(8),
        x if x == i32::from(b'x') => Some(16),
        _ => None,
    }
}

/// `LineContains` — whether the line starting at `start` contains `word`.
/// Quirk: a style match is required only when `chAttr` is positive, and the
/// search stops at the first occurrence either way.
fn line_contains(
    styler: &mut LexAccessor<'_>,
    word: &[u8],
    start: SciPosition,
    ch_attr: i32,
) -> bool {
    let mut found = false;
    let require_style = ch_attr > SCE_FSHARP_DEFAULT;
    let line_end = styler.line_start(styler.get_line(start) + 1) - 1;
    let mut i = start;
    while i < line_end {
        if styler.matches(i, word) {
            found = if require_style {
                i32::from(styler.style_at(i)) == ch_attr
            } else {
                true
            };
            break;
        }
        i += 1;
    }
    found
}

/// `FoldLexicalGroup` — fold runs of lines containing `word`.
fn fold_lexical_group(
    styler: &mut LexAccessor<'_>,
    level_next: &mut i32,
    line_current: SciPosition,
    word: &[u8],
    ch_attr: i32,
) {
    let line_prev = styler.line_start(line_current - 1);
    let line_next = styler.line_start(line_current + 1);
    let follows = line_current > 0 && line_contains(styler, word, line_prev, ch_attr);
    let is_followed = line_contains(styler, word, line_next, ch_attr);

    if is_followed && !follows {
        *level_next += 1;
    } else if !is_followed && follows && *level_next > SC_FOLDLEVELBASE {
        *level_next -= 1;
    }
}

pub struct LexerFSharp {
    keywords: Vec<WordList>,
    options: OptionsFSharp,
    option_set: OptionSet<OptionsFSharp>,
    set_operators: CharacterSet,
    set_format_specs: CharacterSet,
    set_dot_net_format_specs: CharacterSet,
    set_format_flags: CharacterSet,
    numeric_meta_chars1: CharacterSet,
    numeric_meta_chars2: CharacterSet,
}

impl Default for LexerFSharp {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerFSharp {
    pub fn new() -> Self {
        Self {
            keywords: (0..WORDLIST_SIZE).map(|_| WordList::new(false)).collect(),
            options: OptionsFSharp::default(),
            option_set: make_option_set(),
            set_operators: CharacterSet::new(SetBase::None, "~^'-+*/%=@|&<>()[]{};,:!?", false),
            set_format_specs: CharacterSet::new(
                SetBase::None,
                ".%aAbBcdeEfFgGiMoOstuxX0123456789",
                false,
            ),
            set_dot_net_format_specs: CharacterSet::new(SetBase::None, "cCdDeEfFgGnNpPxX", false),
            set_format_flags: CharacterSet::new(SetBase::None, ".-+0 ", false),
            numeric_meta_chars1: CharacterSet::new(SetBase::None, "_uU", false),
            numeric_meta_chars2: CharacterSet::new(SetBase::None, "fFIlLmMnsy", false),
        }
    }

    /// `IsNumber`.
    fn is_number(&self, cxt: &mut StyleContext<'_>, base: i32) -> bool {
        is_a_digit_in_base(cxt.ch, base)
            || (is_a_digit_in_base(cxt.ch_prev, base) && self.numeric_meta_chars1.contains(cxt.ch))
            || (is_a_digit_in_base(cxt.get_relative(-2, 0), base)
                && self.numeric_meta_chars2.contains(cxt.ch))
    }

    /// `IsFloat` — note the reference advances the context on an `e+`/`e-`
    /// match.
    fn is_float(&self, cxt: &mut StyleContext<'_>) -> bool {
        if cxt.matches_ignore_case(b"e+") || cxt.matches_ignore_case(b"e-") {
            cxt.forward();
            return true;
        }
        (cxt.ch_prev == i32::from(b'.') && is_a_digit(cxt.ch))
            || (is_a_digit(cxt.ch_prev)
                && (cxt.ch == i32::from(b'.') || self.numeric_meta_chars2.contains(cxt.ch)))
    }

    /// `LexerFSharp::Lex`.
    #[allow(clippy::too_many_lines)]
    fn colourise(&mut self, start: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start, length, init_style, styler);
        let mut line_current = sc.styler.get_line(start as SciPosition);
        let mut cursor = 0usize;
        let mut uni_ch = UnicodeChar::default();
        const MAX_WORD_LEN: usize = 64;
        const SPACE: i32 = b' ' as i32;
        let mut current_base = 10;
        let mut string_resume_state = SCE_FSHARP_STRING;
        let line_state = if line_current >= 1 {
            sc.styler.get_line_state(line_current - 1)
        } else {
            0
        };
        let mut level_nesting = line_state & 0xff;
        let mut is_raw_string = (line_state & RAW_STRING_MASK) != 0;
        let mut can_interpolate = (line_state & INTERPOLATED_STRING_MASK) != 0;
        let mut is_interpolated = false;

        while sc.more() {
            let mut color_span = sc.current_pos.wrapping_sub(1);
            let mut state: i32 = -1;
            let mut advance = true;

            match sc.state & 0xff {
                SCE_FSHARP_DEFAULT => {
                    cursor = sc.current_pos;

                    if match_line_number_start(&mut sc) {
                        state = SCE_FSHARP_LINENUM;
                    } else if match_pp_directive_start(&sc) {
                        state = SCE_FSHARP_PREPROCESSOR;
                    } else if match_line_comment(&sc) {
                        state = SCE_FSHARP_COMMENTLINE;
                        sc.forward();
                        sc.ch = SPACE;
                    } else if match_stream_comment_start(&mut sc) {
                        state = SCE_FSHARP_COMMENT;
                        sc.forward();
                        sc.ch = SPACE;
                    } else if match_type_attribute_start(&sc) {
                        state = SCE_FSHARP_ATTRIBUTE;
                        sc.forward();
                    } else if match_quoted_expression_start(&sc) {
                        state = SCE_FSHARP_QUOTATION;
                        sc.forward();
                    } else if match_character_start(&mut sc) {
                        state = SCE_FSHARP_CHARACTER;
                    } else if match_string_start(&mut sc) {
                        let is_verb = sc.ch == i32::from(b'@') || sc.matches2(b'$', b'@');
                        can_interpolate = sc.ch == i32::from(b'$') || sc.matches2(b'@', b'$');
                        // allow unescaped double quotes inside literal or
                        // interpolated raw strings
                        is_raw_string = sc.matches(b"$\"\"\"")
                            || sc.matches(b"\"\"\"")
                            || sc.matches(b"@$\"\"\"")
                            || sc.matches(b"$@\"\"\"");
                        state = if is_verb {
                            SCE_FSHARP_VERBATIM
                        } else {
                            SCE_FSHARP_STRING
                        };
                    } else if is_a_digit_in_base(sc.ch, current_base)
                        || ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                            && is_a_digit(sc.ch_next))
                    {
                        state = SCE_FSHARP_NUMBER;
                    } else if self.set_operators.contains(sc.ch)
                        // don't use operator style in async keywords (e.g. `return!`)
                        && !(sc.ch == i32::from(b'!') && iswordstart(sc.ch_prev))
                        // don't use operator style in member access, array/string indexing
                        && !(sc.ch == i32::from(b'.')
                            && (sc.ch_prev == i32::from(b'"') || iswordstart(sc.ch_prev))
                            && (iswordstart(sc.ch_next) || sc.ch_next == i32::from(b'[')))
                    {
                        state = SCE_FSHARP_OPERATOR;
                    } else if sc.matches2(b'`', b'`') {
                        sc.forward();
                        state = SCE_FSHARP_QUOT_IDENTIFIER;
                    } else if iswordstart(sc.ch) {
                        state = SCE_FSHARP_IDENTIFIER;
                    } else {
                        state = SCE_FSHARP_DEFAULT;
                    }
                }
                SCE_FSHARP_LINENUM | SCE_FSHARP_PREPROCESSOR => {
                    if sc.match_line_end() {
                        state = SCE_FSHARP_DEFAULT;
                    }
                }
                SCE_FSHARP_COMMENTLINE => {
                    if sc.at_line_start {
                        state = SCE_FSHARP_DEFAULT;
                        advance = false;
                    }
                }
                SCE_FSHARP_COMMENT => {
                    if match_stream_comment_start(&mut sc) {
                        sc.forward();
                        sc.ch = SPACE;
                        level_nesting += 1;
                    } else if match_stream_comment_end(&sc) {
                        if level_nesting > 0 {
                            level_nesting -= 1;
                        } else {
                            state = SCE_FSHARP_DEFAULT;
                            color_span = color_span.wrapping_add(1);
                        }
                    }
                }
                SCE_FSHARP_ATTRIBUTE | SCE_FSHARP_QUOTATION => {
                    if match_type_attribute_end(&sc) || match_quoted_expression_end(&sc) {
                        state = SCE_FSHARP_DEFAULT;
                        color_span = color_span.wrapping_add(1);
                    }
                }
                SCE_FSHARP_CHARACTER => {
                    if sc.ch_prev == i32::from(b'\\') && sc.get_relative(-2, 0) != i32::from(b'\\')
                    {
                        uni_ch = UnicodeChar::new(sc.ch);
                    } else if sc.ch == i32::from(b'\'')
                        && ((sc.ch_prev == SPACE && sc.get_relative(-2, 0) == i32::from(b'\''))
                            || sc.ch_prev != i32::from(b'\\')
                            || (sc.ch_prev == i32::from(b'\\')
                                && sc.get_relative(-2, 0) == i32::from(b'\\')))
                    {
                        // byte literal?
                        if sc.matches2(b'\'', b'B') {
                            sc.forward();
                            color_span = color_span.wrapping_add(1);
                        }
                        if !sc.at_line_end {
                            color_span = color_span.wrapping_add(1);
                        } else {
                            sc.change_state(SCE_FSHARP_IDENTIFIER);
                        }
                        state = SCE_FSHARP_DEFAULT;
                    } else {
                        uni_ch.parse(sc.ch);
                        if uni_ch.at_end() && (sc.current_pos - cursor) >= 2 {
                            // terminate now, since we left the char behind
                            sc.change_state(SCE_FSHARP_IDENTIFIER);
                            advance = false;
                        }
                    }
                }
                SCE_FSHARP_STRING | SCE_FSHARP_VERBATIM => {
                    if match_string_end(&mut sc, &mut is_raw_string) {
                        let str_len = (sc.current_pos - cursor) as SciPosition;
                        // backtrack to start of string
                        let mut i = -str_len;
                        while i < 0 {
                            let start_quote = sc.get_relative(i, 0);
                            if start_quote == i32::from(b'"') {
                                // byte array?
                                if sc.matches2(b'"', b'B') {
                                    sc.forward();
                                    color_span = color_span.wrapping_add(1);
                                }
                                if !sc.at_line_end {
                                    color_span = color_span.wrapping_add(1);
                                } else {
                                    sc.change_state(SCE_FSHARP_IDENTIFIER);
                                }
                                state = SCE_FSHARP_DEFAULT;
                                can_interpolate = false;
                                break;
                            }
                            i += 1;
                        }
                    } else if sc.ch == i32::from(b'%')
                        && !(sc.matches(b"%  ") || sc.matches(b"% \""))
                        && (self.set_format_specs.contains(sc.ch_next)
                            || self.set_format_flags.contains(sc.ch_next))
                    {
                        if can_interpolate && sc.ch_next != i32::from(b'%') {
                            let mut i = 2;
                            while (i as isize) < length && !is_line_end(&mut sc, i as SciPosition) {
                                if sc.get_relative(i as SciPosition, 0) == i32::from(b'{') {
                                    state = if self
                                        .set_format_specs
                                        .contains(sc.get_relative(i as SciPosition - 1, 0))
                                    {
                                        SCE_FSHARP_FORMAT_SPEC
                                    } else {
                                        state
                                    };
                                    break;
                                }
                                i += 1;
                            }
                        } else {
                            state = SCE_FSHARP_FORMAT_SPEC;
                        }
                    } else if is_interpolated {
                        if sc.ch == i32::from(b',') {
                            // .NET alignment specifier?
                            state = if sc.ch_next == i32::from(b'+')
                                || sc.ch_next == i32::from(b'-')
                                || is_a_digit(sc.ch_next)
                            {
                                SCE_FSHARP_FORMAT_SPEC
                            } else {
                                state
                            };
                        } else if sc.ch == i32::from(b':') {
                            // .NET format specifier?
                            state = if self.set_dot_net_format_specs.contains(sc.ch_next) {
                                SCE_FSHARP_FORMAT_SPEC
                            } else {
                                state
                            };
                        } else if sc.ch_next == i32::from(b'}') {
                            is_interpolated = false;
                            sc.forward();
                        }
                    } else if can_interpolate && sc.ch == i32::from(b'{') {
                        is_interpolated = true;
                    }
                }
                SCE_FSHARP_QUOT_IDENTIFIER => {
                    if sc.ch == i32::from(b'`') && sc.ch_prev == i32::from(b'`') {
                        color_span = color_span.wrapping_add(1);
                        state = SCE_FSHARP_DEFAULT;
                    }
                }
                SCE_FSHARP_IDENTIFIER => {
                    if !(iswordstart(sc.ch)
                        || crate::AnyOf!(sc.ch, i32::from(b'\''), i32::from(b'!')))
                    {
                        let word_len = sc.current_pos - cursor;
                        if word_len < MAX_WORD_LEN {
                            // wordLength is believable as keyword,
                            // [re-]construct token - RR
                            let token = sc.styler.get_range(
                                (sc.current_pos - word_len) as SciPosition,
                                sc.current_pos as SciPosition,
                            );
                            // except for the standard source file macros, a
                            // snake_case_identifier can never be a keyword
                            if !token.contains(&b'_') {
                                for i in 0..WORDLIST_SIZE {
                                    if self.keywords[i].in_list(&token) {
                                        sc.change_state(KEYWORD_CLASSES[i]);
                                        break;
                                    }
                                }
                            } else if token == b"__LINE__"
                                || token == b"__SOURCE_DIRECTORY__"
                                || token == b"__SOURCE_FILE__"
                            {
                                sc.change_state(SCE_FSHARP_KEYWORD);
                            }
                        }
                        state = SCE_FSHARP_DEFAULT;
                        advance = false;
                    }
                }
                SCE_FSHARP_OPERATOR => {
                    // special-case "()" and "[]" tokens as KEYWORDS - RR
                    if (sc.ch == i32::from(b')') && sc.ch_prev == i32::from(b'('))
                        || (sc.ch == i32::from(b']') && sc.ch_prev == i32::from(b'['))
                    {
                        sc.change_state(SCE_FSHARP_KEYWORD);
                        color_span = color_span.wrapping_add(1);
                    } else {
                        advance = false;
                    }
                    state = SCE_FSHARP_DEFAULT;
                }
                SCE_FSHARP_NUMBER => {
                    if (self.set_operators.contains(sc.ch_prev) || is_a_space_or_tab(sc.ch_prev))
                        && sc.ch == i32::from(b'0')
                    {
                        if let Some(base) = numeric_prefix(sc.ch_next) {
                            current_base = base;
                            sc.forward_by(2);
                        }
                    } else if (self.set_operators.contains(sc.get_relative(-2, 0))
                        || is_a_space_or_tab(sc.get_relative(-2, 0)))
                        && sc.ch_prev == i32::from(b'0')
                    {
                        if let Some(base) = numeric_prefix(sc.ch) {
                            current_base = base;
                            sc.forward();
                        }
                    }
                    state = if self.is_number(&mut sc, current_base) || self.is_float(&mut sc) {
                        SCE_FSHARP_NUMBER
                        // change style even when operators aren't spaced
                    } else if self.set_operators.contains(sc.ch) {
                        SCE_FSHARP_OPERATOR
                    } else {
                        SCE_FSHARP_DEFAULT
                    };
                    current_base = if state == SCE_FSHARP_NUMBER {
                        current_base
                    } else {
                        10
                    };
                }
                SCE_FSHARP_FORMAT_SPEC => {
                    if !(is_interpolated && is_a_digit(sc.ch_next))
                        && (!self.set_format_specs.contains(sc.ch_next)
                            || !(self.set_format_flags.contains(sc.ch) || is_a_digit(sc.ch))
                            || (self.set_format_flags.contains(sc.ch) && sc.ch == sc.ch_next))
                    {
                        color_span = color_span.wrapping_add(1);
                        state = string_resume_state;
                    }
                }
                _ => {}
            }

            if sc.match_line_end() {
                let mut line_state = if sc.state == SCE_FSHARP_COMMENT {
                    level_nesting
                } else {
                    0
                };
                if sc.state == SCE_FSHARP_STRING || sc.state == SCE_FSHARP_VERBATIM {
                    line_state |= sc.state << 8;
                }
                if is_raw_string {
                    line_state |= RAW_STRING_MASK;
                }
                if can_interpolate {
                    line_state |= INTERPOLATED_STRING_MASK;
                }
                sc.styler.set_line_state(line_current, line_state);
                line_current += 1;
                advance = true;
            }

            if state >= SCE_FSHARP_DEFAULT {
                if state == SCE_FSHARP_FORMAT_SPEC {
                    string_resume_state = sc.state;
                }
                sc.styler.colour_to(color_span, sc.state);
                sc.change_state(state);
            }

            if advance {
                sc.forward();
            }
        }

        sc.complete();
    }

    /// `LexerFSharp::Fold`.
    fn fold_fsharp(
        &mut self,
        start: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start as SciPosition;
        let end_pos = start.wrapping_add(length as usize);
        let mut line_current = styler.get_line(start_pos);
        let mut init_style = init_style;
        if line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
            init_style = if start_pos > 0 {
                i32::from(styler.style_at(start_pos - 1))
            } else {
                SCE_FSHARP_DEFAULT
            };
        }
        let mut line_start_next = styler.line_start(line_current + 1);
        let mut style = init_style;
        let mut style_next = i32::from(styler.style_at(start_pos));
        let mut ch_next = i32::from(styler.char_at(start_pos));
        let mut level_current = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_next = level_current;
        let mut visible_chars = 0;

        for i in start_pos as usize..end_pos {
            let current_pos = i as SciPosition;
            let at_eol = current_pos == line_start_next - 1;
            let at_line_or_doc_end = at_eol || (i == end_pos - 1);
            let style_prev = style;
            let ch = ch_next;
            let in_line_comment = style_prev == SCE_FSHARP_COMMENTLINE;
            style = style_next;
            style_next = i32::from(styler.style_at(current_pos + 1));
            ch_next = i32::from(styler.safe_get_char_at(current_pos + 1, 0));

            if self.options.fold_comment {
                if self.options.fold_comment_multi_line && in_line_comment && at_eol {
                    fold_lexical_group(
                        &mut styler,
                        &mut level_next,
                        line_current,
                        b"//",
                        SCE_FSHARP_COMMENTLINE,
                    );
                }

                if self.options.fold_comment_stream
                    && style == SCE_FSHARP_COMMENT
                    && !in_line_comment
                {
                    if style_prev != SCE_FSHARP_COMMENT
                        || (styler.matches(current_pos, b"(*")
                            && !line_contains(
                                &mut styler,
                                b"*)",
                                current_pos + 2,
                                SCE_FSHARP_COMMENT,
                            ))
                    {
                        level_next += 1;
                    } else {
                        let closes = if style_next != SCE_FSHARP_COMMENT {
                            true
                        } else {
                            let line_start = styler.line_start(line_current);
                            styler.matches(current_pos, b"*)")
                                && !line_contains(
                                    &mut styler,
                                    b"(*",
                                    line_start,
                                    SCE_FSHARP_COMMENT,
                                )
                                && styler.get_line_state(line_current - 1) > 0
                        };
                        if closes && !at_eol {
                            level_next -= 1;
                        }
                    }
                }
            }

            if self.options.fold_quotes && at_eol {
                let line_state = (styler.get_line_state(if line_current > 0 {
                    line_current - 1
                } else {
                    line_current
                }) >> 8)
                    & 0xff;
                let is_quoted =
                    line_state == SCE_FSHARP_STRING || line_state == SCE_FSHARP_VERBATIM;
                let is_stringlike = style == SCE_FSHARP_STRING || style == SCE_FSHARP_VERBATIM;
                if is_stringlike && (!is_quoted || line_current == 0) {
                    level_next += 1;
                } else if !is_stringlike && is_quoted {
                    level_next -= 1;
                }
            }

            if self.options.fold_preprocessor && style == SCE_FSHARP_PREPROCESSOR {
                if styler.matches(current_pos, b"#if") {
                    level_next += 1;
                } else if styler.matches(current_pos, b"#endif") {
                    level_next -= 1;
                }
            }

            if self.options.fold_imports
                && styler.matches(current_pos, b"open ")
                && style_next == SCE_FSHARP_KEYWORD
            {
                fold_lexical_group(
                    &mut styler,
                    &mut level_next,
                    line_current,
                    b"open ",
                    SCE_FSHARP_KEYWORD,
                );
            }

            if at_line_or_doc_end {
                let level_use = level_current;
                let mut lev = level_use | level_next << 16;

                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_use < level_next) && (visible_chars > 0) {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                visible_chars = 0;
                line_current += 1;
                line_start_next = styler.line_start(line_current + 1);
                level_current = level_next;
            }

            if !is_a_space(ch) {
                visible_chars += 1;
            }
        }
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_current | flags_next);
    }
}

impl Lexer5 for LexerFSharp {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold_fsharp(start_pos, length_doc, init_style, doc);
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
        if (n as usize) < WORDLIST_SIZE {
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
        "fsharp".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_FSHARP
    }
}

/// Module descriptor for the `fsharp` lexer.
pub static LM_FSHARP: LexerModule = LexerModule {
    language: SCLEX_FSHARP,
    language_name: "fsharp",
    word_list_descriptions: Some(FSHARP_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerFSharp::new()),
};
