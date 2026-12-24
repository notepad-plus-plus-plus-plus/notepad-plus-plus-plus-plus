//! Lexer for Visual Prolog.
//!
//! Port of Lexilla's `lexers/LexVisualProlog.cxx` (by Thomas Linder Puls,
//! based on the C++/Java lexers): major/minor/directive/documentation keyword
//! lists, `%` line and nested `/* */` block comments with `@doc` keywords,
//! `[| ... |]` embedded syntax with `{| ... |}:ident` place holders,
//! identifiers/variables/anonymous variables classified by Unicode category,
//! `@`-verbatim and quoted strings with escape validation, and `{`/`}` fold
//! levels derived from the operator style. The line state packs the string
//! verbatim flag, the closing quote and a stack of comment/embedded/placeholder
//! nesting kinds. The `end` keyword takes the colour of the following
//! lower-case keyword (the `endLookAhead` quirk). The reference lexer is a
//! DefaultLexer, so folding is performed whenever the host calls it (not gated
//! on the `fold` property) and the lexical-class table drives the named-style
//! queries.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::character_category::{CharacterCategory, LexicalClass, categorise_character};
use crate::character_set::{CharacterSet, SetBase, is_a_digit_in_base, isoperator};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// Word list descriptors (`visualPrologWordLists`).
const VISUALPROLOG_WORD_LISTS: &[&str] = &[
    "Major keywords (class, predicates, ...)",
    "Minor keywords (if, then, try, ...)",
    "Directive keywords without the '#' (include, requires, ...)",
    "Documentation keywords without the '@' (short, detail, ...)",
];

/// Lexical classes (`lexicalClasses`); style 3 keeps the reference's
/// "Directove keyword" description typo.
const VISUALPROLOG_LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: 0,
        name: "SCE_VISUALPROLOG_DEFAULT",
        tags: "default",
        description: "Default style",
    },
    LexicalClass {
        value: 1,
        name: "SCE_VISUALPROLOG_KEY_MAJOR",
        tags: "keyword major",
        description: "Major keyword",
    },
    LexicalClass {
        value: 2,
        name: "SCE_VISUALPROLOG_KEY_MINOR",
        tags: "keyword minor",
        description: "Minor keyword",
    },
    LexicalClass {
        value: 3,
        name: "SCE_VISUALPROLOG_KEY_DIRECTIVE",
        tags: "keyword preprocessor",
        description: "Directove keyword",
    },
    LexicalClass {
        value: 4,
        name: "SCE_VISUALPROLOG_COMMENT_BLOCK",
        tags: "comment",
        description: "Multiline comment /* */",
    },
    LexicalClass {
        value: 5,
        name: "SCE_VISUALPROLOG_COMMENT_LINE",
        tags: "comment line",
        description: "Line comment % ...",
    },
    LexicalClass {
        value: 6,
        name: "SCE_VISUALPROLOG_COMMENT_KEY",
        tags: "comment documentation keyword",
        description: "Doc keyword in comment % @short ...",
    },
    LexicalClass {
        value: 7,
        name: "SCE_VISUALPROLOG_COMMENT_KEY_ERROR",
        tags: "comment",
        description: "A non recognized doc keyword % @qqq ...",
    },
    LexicalClass {
        value: 8,
        name: "SCE_VISUALPROLOG_IDENTIFIER",
        tags: "identifier",
        description: "Identifier (black)",
    },
    LexicalClass {
        value: 9,
        name: "SCE_VISUALPROLOG_VARIABLE",
        tags: "variable identifier",
        description: "Variable (green)",
    },
    LexicalClass {
        value: 10,
        name: "SCE_VISUALPROLOG_ANONYMOUS",
        tags: "variable anonymous identifier",
        description: "Anonymous Variable _XXX (dimmed green)",
    },
    LexicalClass {
        value: 11,
        name: "SCE_VISUALPROLOG_NUMBER",
        tags: "numeric",
        description: "Number",
    },
    LexicalClass {
        value: 12,
        name: "SCE_VISUALPROLOG_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 13,
        name: "SCE_VISUALPROLOG_UNUSED1",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 14,
        name: "SCE_VISUALPROLOG_UNUSED2",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 15,
        name: "SCE_VISUALPROLOG_UNUSED3",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 16,
        name: "SCE_VISUALPROLOG_STRING_QUOTE",
        tags: "literal string quote",
        description: "Quotes surrounding string literals",
    },
    LexicalClass {
        value: 17,
        name: "SCE_VISUALPROLOG_STRING_ESCAPE",
        tags: "literal string escapesequence",
        description: "Escape sequence in string literal",
    },
    LexicalClass {
        value: 18,
        name: "SCE_VISUALPROLOG_STRING_ESCAPE_ERROR",
        tags: "error literal string escapesequence",
        description: "Error in escape sequence in string literal",
    },
    LexicalClass {
        value: 19,
        name: "SCE_VISUALPROLOG_UNUSED4",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 20,
        name: "SCE_VISUALPROLOG_STRING",
        tags: "literal string",
        description: "String literal",
    },
    LexicalClass {
        value: 21,
        name: "SCE_VISUALPROLOG_UNUSED5",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 22,
        name: "SCE_VISUALPROLOG_STRING_EOL",
        tags: "literal string multiline raw escapesequence",
        description: "Verbatim/multiline string literal EOL",
    },
    LexicalClass {
        value: 23,
        name: "SCE_VISUALPROLOG_EMBEDDED",
        tags: "literal string embedded",
        description: "Embedded syntax [| ... |]",
    },
    LexicalClass {
        value: 24,
        name: "SCE_VISUALPROLOG_PLACEHOLDER",
        tags: "operator embedded",
        description: "Syntax place holder {| ... |}:ident in embedded syntax",
    },
];

/// `getLexicalClass` — table lookup with the `unused` fallback.
fn get_lexical_class(style: i32) -> LexicalClass {
    for lc in VISUALPROLOG_LEXICAL_CLASSES {
        if style == lc.value {
            return LexicalClass {
                value: lc.value,
                name: lc.name,
                tags: lc.tags,
                description: lc.description,
            };
        }
    }
    LexicalClass {
        value: style,
        name: "",
        tags: "unused",
        description: "",
    }
}

/// Options used for LexerVisualProlog (`OptionsVisualProlog`).
#[derive(Default)]
struct OptionsVisualProlog {
    verbatim_strings: bool,
    back_quoted_strings: bool,
}

impl OptionsVisualProlog {
    /// The reference constructor sets these defaults.
    fn new() -> Self {
        Self {
            verbatim_strings: true,
            back_quoted_strings: false,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsVisualProlog> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.visualprolog.verbatim.strings",
        |o: &mut OptionsVisualProlog, v| set_option_value_bool(&mut o.verbatim_strings, v),
        "Set to 0 to disable highlighting verbatim strings using '@'.",
    );
    os.define_property_bool(
        "lexer.visualprolog.backquoted.strings",
        |o: &mut OptionsVisualProlog, v| set_option_value_bool(&mut o.back_quoted_strings, v),
        "Set to 1 to enable using back quotes (``) to delimit strings.",
    );
    os.define_word_list_sets(VISUALPROLOG_WORD_LISTS);
    os
}

/// `isLowerLetter`.
fn is_lower_letter(ch: i32) -> bool {
    categorise_character(ch) == CharacterCategory::Ll
}

/// `isUpperLetter`.
fn is_upper_letter(ch: i32) -> bool {
    categorise_character(ch) == CharacterCategory::Lu
}

/// `isAlphaNum`.
fn is_alpha_num_vp(ch: i32) -> bool {
    matches!(
        categorise_character(ch),
        CharacterCategory::Lu
            | CharacterCategory::Ll
            | CharacterCategory::Lt
            | CharacterCategory::Lm
            | CharacterCategory::Lo
            | CharacterCategory::Nd
            | CharacterCategory::Nl
            | CharacterCategory::No
    )
}

/// `isStringVerbatimOpenClose`.
fn is_string_verbatim_open_close(ch: i32) -> bool {
    let cc = categorise_character(ch);
    (CharacterCategory::Pc as i32..=CharacterCategory::So as i32).contains(&(cc as i32))
}

/// `isIdChar`.
fn is_id_char_vp(ch: i32) -> bool {
    ch == i32::from(b'_') || is_alpha_num_vp(ch)
}

/// `endLookAhead` — look ahead to see which colour `end` should have (it
/// takes the colour of the following keyword).
fn end_look_ahead_into(styler: &mut LexAccessor<'_>, start: SciPosition, s: &mut [u8]) -> usize {
    // The reference reads into a plain `char`, which is signed on the
    // reference platforms: bytes >= 0x80 become negative and therefore
    // categorise as `Cc`/`Cn` (never letters).
    let signed = |b: u8| i32::from(b as i8);
    let mut ch = signed(styler.safe_get_char_at(start, b'\n'));
    let mut start = start;
    while ch == i32::from(b' ') {
        start += 1;
        ch = signed(styler.safe_get_char_at(start, b'\n'));
    }
    let mut i = 0usize;
    while i < 100 && i < s.len() && is_lower_letter(ch) {
        s[i] = ch as u8;
        i += 1;
        ch = signed(styler.safe_get_char_at(start + i as SciPosition, b'\n'));
    }
    i
}

/// Nesting kind of the `lineState` stack (`lineState::kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    None = 0,
    Comment = 1,
    Embedded = 2,
    Placeholder = 3,
}

impl Kind {
    fn from_bits(bits: i32) -> Self {
        match bits {
            1 => Self::Comment,
            2 => Self::Embedded,
            3 => Self::Placeholder,
            _ => Self::None,
        }
    }
}

/// `lineState` — verbatim string flag, closing quote and a stack of nesting
/// kinds (two bits per level).
#[derive(Default)]
struct LineState {
    verbatim: bool,
    closing_quote: i32,
    kind_stack: i32,
}

impl LineState {
    /// `isOpenStringVerbatim`.
    fn is_open_string_verbatim(&mut self, next: i32) -> bool {
        if next > 0x7FFF {
            return false;
        }
        match next {
            x if x == i32::from(b'<') => {
                self.closing_quote = i32::from(b'>');
                true
            }
            x if x == i32::from(b'>') => {
                self.closing_quote = i32::from(b'<');
                true
            }
            x if x == i32::from(b'(') => {
                self.closing_quote = i32::from(b')');
                true
            }
            x if x == i32::from(b')') => {
                self.closing_quote = i32::from(b'(');
                true
            }
            x if x == i32::from(b'[') => {
                self.closing_quote = i32::from(b']');
                true
            }
            x if x == i32::from(b']') => {
                self.closing_quote = i32::from(b'[');
                true
            }
            x if x == i32::from(b'{') => {
                self.closing_quote = i32::from(b'}');
                true
            }
            x if x == i32::from(b'}') => {
                self.closing_quote = i32::from(b'{');
                true
            }
            x if crate::AnyOf!(
                x,
                i32::from(b'_'),
                i32::from(b'.'),
                i32::from(b','),
                i32::from(b';')
            ) =>
            {
                false
            }
            _ => {
                if is_string_verbatim_open_close(next) {
                    self.closing_quote = next;
                    true
                } else {
                    false
                }
            }
        }
    }

    /// `setState`.
    fn set_state(&mut self, state: i32) {
        self.verbatim = (state >> 31) != 0;
        self.closing_quote = (state >> 16) & 0x7FFF;
        self.kind_stack = state & 0xFFFF;
    }

    /// `getState`.
    fn get_state(&self) -> i32 {
        (i32::from(self.verbatim) << 31) | (self.closing_quote << 16) | (self.kind_stack & 0xFFFF)
    }

    /// `enter` — two bits per level; more than 15 levels would set the sign
    /// bit and make `stateKind2` recurse forever, hence the `1 << 28` gate.
    fn enter(&mut self, k: Kind) {
        if self.kind_stack < (1 << 28) {
            self.kind_stack = (self.kind_stack << 2) | (k as i32);
        }
    }

    /// `leave`.
    fn leave(&mut self, k: Kind) {
        if k == self.current_kind() {
            self.kind_stack >>= 2;
        }
    }

    /// `currentKind`.
    fn current_kind(&self) -> Kind {
        Kind::from_bits(self.kind_stack & 0x3)
    }

    /// `stateKind2` — a `comment` nested inside `embedded` folds back to the
    /// embedding kind.
    fn state_kind2(&self, ks: i32) -> Kind {
        if ks == 0 {
            Kind::None
        } else {
            let k1 = self.state_kind2(ks >> 2);
            let k2 = Kind::from_bits(ks & 0x3);
            if k1 == Kind::Embedded && k2 == Kind::Comment {
                Kind::Embedded
            } else {
                k2
            }
        }
    }

    /// `stateKind`.
    fn state_kind(&self) -> Kind {
        self.state_kind2(self.kind_stack)
    }
}

pub struct LexerVisualProlog {
    major_keywords: WordList,
    minor_keywords: WordList,
    directive_keywords: WordList,
    doc_keywords: WordList,
    options: OptionsVisualProlog,
    option_set: OptionSet<OptionsVisualProlog>,
}

impl Default for LexerVisualProlog {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerVisualProlog {
    pub fn new() -> Self {
        Self {
            major_keywords: WordList::new(false),
            minor_keywords: WordList::new(false),
            directive_keywords: WordList::new(false),
            doc_keywords: WordList::new(false),
            options: OptionsVisualProlog::new(),
            option_set: make_option_set(),
        }
    }

    /// `LexerVisualProlog::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let set_doxygen = CharacterSet::new(SetBase::Alpha, "", false);
        let set_number = CharacterSet::new(SetBase::None, "0123456789abcdefABCDEFxoXO_", false);

        let mut sc = StyleContext::new_masked(start_pos, length, init_style, styler, 0x7f);

        let mut style_before_doc_keyword = SCE_VISUALPROLOG_DEFAULT;

        let mut ls = LineState::default();
        if sc.current_line >= 1 {
            ls.set_state(sc.styler.get_line_state(sc.current_line - 1));
        }

        let mut new_state = false;

        while sc.more() {
            let current_line_entry = sc.current_line;

            if new_state {
                new_state = false;
                let state = match ls.state_kind() {
                    Kind::Comment => SCE_VISUALPROLOG_COMMENT_BLOCK,
                    Kind::Embedded => SCE_VISUALPROLOG_EMBEDDED,
                    Kind::Placeholder => SCE_VISUALPROLOG_PLACEHOLDER,
                    _ => SCE_VISUALPROLOG_DEFAULT,
                };
                sc.set_state(state);
            }

            // Determine if the current state should terminate.
            match sc.state {
                SCE_VISUALPROLOG_OPERATOR => {
                    sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                }
                SCE_VISUALPROLOG_NUMBER => {
                    // We accept almost anything because of hex, '.' and number
                    // suffixes
                    if !set_number.contains(sc.ch)
                        || (sc.matches_char(b'.') && is_a_digit_in_base(sc.ch_next, 10))
                    {
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    }
                }
                SCE_VISUALPROLOG_IDENTIFIER => {
                    if !is_id_char_vp(sc.ch) {
                        // The reference's `GetCurrent`/`std::string` word is
                        // short-string optimised; these stack buffers give
                        // the same zero-allocation word path.
                        let mut buf = [0u8; 1000];
                        sc.get_current(&mut buf);
                        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        let mut s: &[u8] = &buf[..len];
                        let mut end_buf = [0u8; 100];
                        if s == b"end" {
                            let n = end_look_ahead_into(
                                &mut sc.styler,
                                sc.current_pos as SciPosition,
                                &mut end_buf,
                            );
                            s = &end_buf[..n];
                        }
                        if self.major_keywords.in_list(s) {
                            sc.change_state(SCE_VISUALPROLOG_KEY_MAJOR);
                        } else if self.minor_keywords.in_list(s) {
                            sc.change_state(SCE_VISUALPROLOG_KEY_MINOR);
                        }
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    }
                }
                SCE_VISUALPROLOG_VARIABLE | SCE_VISUALPROLOG_ANONYMOUS => {
                    if !is_id_char_vp(sc.ch) {
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    }
                }
                SCE_VISUALPROLOG_KEY_DIRECTIVE => {
                    if !is_lower_letter(sc.ch) {
                        let mut buf = [0u8; 1000];
                        sc.get_current(&mut buf);
                        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        let s = &buf[..len];
                        let body = if s.len() > 1 { &s[1..] } else { &[][..] };
                        if !self.directive_keywords.in_list(body) {
                            sc.change_state(SCE_VISUALPROLOG_IDENTIFIER);
                        }
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    }
                }
                SCE_VISUALPROLOG_COMMENT_LINE => {
                    if sc.match_line_end() {
                        let next_state = if Kind::Comment == ls.current_kind() {
                            SCE_VISUALPROLOG_COMMENT_BLOCK
                        } else {
                            SCE_VISUALPROLOG_DEFAULT
                        };
                        sc.set_state(next_state);
                    } else if sc.matches_char(b'@') {
                        style_before_doc_keyword = SCE_VISUALPROLOG_COMMENT_LINE;
                        sc.set_state(SCE_VISUALPROLOG_COMMENT_KEY_ERROR);
                    }
                }
                SCE_VISUALPROLOG_COMMENT_BLOCK => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        ls.leave(Kind::Comment);
                        new_state = true;
                    } else if sc.matches2(b'/', b'*') {
                        sc.forward();
                        ls.enter(Kind::Comment);
                    } else if sc.matches_char(b'@') {
                        style_before_doc_keyword = SCE_VISUALPROLOG_COMMENT_BLOCK;
                        sc.set_state(SCE_VISUALPROLOG_COMMENT_KEY_ERROR);
                    }
                }
                SCE_VISUALPROLOG_COMMENT_KEY_ERROR => {
                    if !set_doxygen.contains(sc.ch) || sc.match_line_end() {
                        let mut buf = [0u8; 1000];
                        sc.get_current(&mut buf);
                        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        let s = &buf[..len];
                        let body = if s.len() > 1 { &s[1..] } else { &[][..] };
                        if self.doc_keywords.in_list(body) {
                            sc.change_state(SCE_VISUALPROLOG_COMMENT_KEY);
                        }
                        if SCE_VISUALPROLOG_COMMENT_LINE == style_before_doc_keyword
                            && sc.match_line_end()
                        {
                            // end line comment
                            let next_state = if Kind::Comment == ls.current_kind() {
                                SCE_VISUALPROLOG_COMMENT_BLOCK
                            } else {
                                SCE_VISUALPROLOG_DEFAULT
                            };
                            sc.set_state(next_state);
                        } else {
                            sc.set_state(style_before_doc_keyword);
                            if SCE_VISUALPROLOG_COMMENT_BLOCK == style_before_doc_keyword
                                && sc.matches2(b'*', b'/')
                            {
                                // we have consumed the '*' if it comes
                                // immediately after the docKeyword
                                sc.forward();
                                ls.leave(Kind::Comment);
                                new_state = true;
                            }
                        }
                    }
                }
                SCE_VISUALPROLOG_STRING_ESCAPE_ERROR
                | SCE_VISUALPROLOG_STRING_ESCAPE
                | SCE_VISUALPROLOG_STRING_QUOTE
                | SCE_VISUALPROLOG_STRING_EOL
                | SCE_VISUALPROLOG_STRING => {
                    if sc.state == SCE_VISUALPROLOG_STRING_ESCAPE_ERROR && sc.at_line_start {
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    } else {
                        if sc.state != SCE_VISUALPROLOG_STRING {
                            // return to SCE_VISUALPROLOG_STRING and treat as
                            // such (the reference fallthrough chain)
                            sc.set_state(SCE_VISUALPROLOG_STRING);
                        }
                        if sc.match_line_end() || sc.at_line_end {
                            if ls.verbatim {
                                sc.set_state(SCE_VISUALPROLOG_STRING_EOL);
                            } else {
                                ls.closing_quote = 0;
                                sc.set_state(SCE_VISUALPROLOG_STRING_ESCAPE_ERROR);
                            }
                        } else if sc.ch == ls.closing_quote {
                            if ls.verbatim && ls.closing_quote == sc.ch_next {
                                sc.set_state(SCE_VISUALPROLOG_STRING_ESCAPE);
                                sc.forward();
                            } else {
                                ls.closing_quote = 0;
                                sc.set_state(SCE_VISUALPROLOG_STRING_QUOTE);
                                sc.forward_set_state(SCE_VISUALPROLOG_DEFAULT);
                            }
                        } else if !ls.verbatim && sc.matches_char(b'\\') {
                            sc.set_state(SCE_VISUALPROLOG_STRING_ESCAPE_ERROR);
                            sc.forward();
                            if sc.match_line_end() {
                                sc.forward_set_state(SCE_VISUALPROLOG_DEFAULT);
                            } else {
                                if crate::AnyOf!(
                                    sc.ch,
                                    i32::from(b'"'),
                                    i32::from(b'\''),
                                    i32::from(b'\\'),
                                    i32::from(b'n'),
                                    i32::from(b'l'),
                                    i32::from(b'r'),
                                    i32::from(b't')
                                ) {
                                    sc.change_state(SCE_VISUALPROLOG_STRING_ESCAPE);
                                } else if sc.matches_char(b'u') {
                                    if is_a_digit_in_base(sc.ch_next, 16) {
                                        sc.forward();
                                        if is_a_digit_in_base(sc.ch_next, 16) {
                                            sc.forward();
                                            if is_a_digit_in_base(sc.ch_next, 16) {
                                                sc.forward();
                                                if is_a_digit_in_base(sc.ch_next, 16) {
                                                    sc.forward();
                                                    sc.change_state(SCE_VISUALPROLOG_STRING_ESCAPE);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                SCE_VISUALPROLOG_EMBEDDED => {
                    if sc.matches2(b'|', b']') {
                        sc.forward();
                        ls.leave(Kind::Embedded);
                        new_state = true;
                    } else if sc.matches2(b'[', b'|') {
                        sc.forward();
                        ls.enter(Kind::Embedded);
                    } else if sc.matches2(b'{', b'|') && Kind::Comment != ls.current_kind() {
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    } else if sc.matches2(b'/', b'*') {
                        sc.forward();
                        ls.enter(Kind::Comment);
                    } else if sc.matches2(b'*', b'/') {
                        sc.forward();
                        ls.leave(Kind::Comment);
                        new_state = true;
                    }
                }
                SCE_VISUALPROLOG_PLACEHOLDER => {
                    if Kind::Embedded == ls.current_kind() {
                        sc.set_state(SCE_VISUALPROLOG_EMBEDDED);
                    } else {
                        sc.set_state(SCE_VISUALPROLOG_DEFAULT);
                    }
                }
                _ => {}
            }

            if current_line_entry != sc.current_line {
                sc.styler.set_line_state(current_line_entry, ls.get_state());
            }
            if sc.match_line_end() || sc.at_line_end {
                if sc.more() {
                    // currentLine can be outside the document
                    sc.styler.set_line_state(sc.current_line, ls.get_state());
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_VISUALPROLOG_DEFAULT {
                if self.options.verbatim_strings
                    && sc.matches_char(b'@')
                    && ls.is_open_string_verbatim(sc.ch_next)
                {
                    ls.verbatim = true;
                    sc.set_state(SCE_VISUALPROLOG_STRING_QUOTE);
                    sc.forward();
                } else if is_a_digit_in_base(sc.ch, 10)
                    || (sc.matches_char(b'.') && is_a_digit_in_base(sc.ch_next, 10))
                {
                    sc.set_state(SCE_VISUALPROLOG_NUMBER);
                } else if is_lower_letter(sc.ch) {
                    sc.set_state(SCE_VISUALPROLOG_IDENTIFIER);
                } else if is_upper_letter(sc.ch) {
                    sc.set_state(SCE_VISUALPROLOG_VARIABLE);
                } else if sc.matches_char(b'_') {
                    sc.set_state(SCE_VISUALPROLOG_ANONYMOUS);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_VISUALPROLOG_COMMENT_BLOCK);
                    ls.enter(Kind::Comment);
                    sc.forward();
                } else if sc.matches_char(b'%') {
                    sc.set_state(SCE_VISUALPROLOG_COMMENT_LINE);
                } else if sc.matches2(b'[', b'|') {
                    sc.set_state(SCE_VISUALPROLOG_EMBEDDED);
                    ls.enter(Kind::Embedded);
                    sc.forward();
                } else if sc.matches2(b'{', b'|') {
                    sc.set_state(SCE_VISUALPROLOG_PLACEHOLDER);
                    ls.enter(Kind::Placeholder);
                    sc.forward();
                } else if sc.matches2(b'|', b'}') {
                    sc.set_state(SCE_VISUALPROLOG_PLACEHOLDER);
                    sc.forward();
                    if i32::from(b':') == sc.ch_next {
                        sc.forward();
                        while is_id_char_vp(sc.ch_next) {
                            sc.forward();
                        }
                    }
                    ls.leave(Kind::Placeholder);
                    new_state = true;
                } else if sc.matches_char(b'\'') {
                    ls.verbatim = false;
                    ls.closing_quote = i32::from(b'\'');
                    sc.set_state(SCE_VISUALPROLOG_STRING_QUOTE);
                } else if sc.matches_char(b'"') {
                    ls.verbatim = false;
                    ls.closing_quote = i32::from(b'"');
                    sc.set_state(SCE_VISUALPROLOG_STRING_QUOTE);
                } else if self.options.back_quoted_strings && sc.matches_char(b'`') {
                    ls.verbatim = false;
                    ls.closing_quote = i32::from(b'`');
                    sc.set_state(SCE_VISUALPROLOG_STRING_QUOTE);
                } else if sc.matches_char(b'#') {
                    sc.set_state(SCE_VISUALPROLOG_KEY_DIRECTIVE);
                } else if isoperator(i32::from(sc.ch as u8))
                    || sc.matches_char(b'\\')
                    || (!self.options.verbatim_strings && sc.matches_char(b'@'))
                {
                    sc.set_state(SCE_VISUALPROLOG_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `LexerVisualProlog::Fold` — store both the current line's fold level
    /// and the next line's in the level store.
    #[allow(unused_assignments, unused_variables)]
    fn fold_visualprolog(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos.wrapping_add(length as usize);
        let mut current_line = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if current_line > 0 {
            level_current = styler.level_at(current_line - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = i32::from(styler.char_at(start_pos as SciPosition));
        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        let mut style = init_style;
        for i in start_pos..end_pos {
            let ch = ch_next;
            ch_next = i32::from(styler.safe_get_char_at(i as SciPosition + 1, 0));
            style = style_next;
            style_next = i32::from(styler.style_at(i as SciPosition + 1));
            let at_eol =
                (ch == i32::from(b'\r') && ch_next != i32::from(b'\n')) || (ch == i32::from(b'\n'));
            if style == SCE_VISUALPROLOG_OPERATOR {
                if ch == i32::from(b'{') {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == i32::from(b'}') {
                    level_next -= 1;
                }
            }
            if at_eol || (i == end_pos - 1) {
                let level_use = level_current;
                let mut lev = level_use | level_next << 16;
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(current_line) {
                    styler.set_level(current_line, lev);
                }
                current_line += 1;
                level_current = level_next;
                level_min_current = level_current;
                if at_eol && (i as SciPosition == styler.length() - 1) {
                    // There is an empty line at end of file so give it same
                    // level and empty
                    styler.set_level(
                        current_line,
                        (level_current | level_current << 16) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerVisualProlog {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // The reference DefaultLexer Fold runs whenever called (the gate is
        // the host's `fold` property, applied by the caller).
        self.fold_visualprolog(start_pos, length_doc, init_style, doc);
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
            0 => Some(&mut self.major_keywords),
            1 => Some(&mut self.minor_keywords),
            2 => Some(&mut self.directive_keywords),
            3 => Some(&mut self.doc_keywords),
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
        let mut named_styles = 0;
        for lc in VISUALPROLOG_LEXICAL_CLASSES {
            if named_styles < lc.value {
                named_styles = lc.value;
            }
        }
        named_styles
    }

    fn name_of_style(&mut self, style: i32) -> String {
        get_lexical_class(style).name.to_string()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        get_lexical_class(style).tags.to_string()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        get_lexical_class(style).description.to_string()
    }

    fn get_name(&mut self) -> String {
        "visualprolog".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_VISUALPROLOG
    }
}

/// Module descriptor for the `visualprolog` lexer.
pub static LM_VISUALPROLOG: LexerModule = LexerModule {
    language: SCLEX_VISUALPROLOG,
    language_name: "visualprolog",
    word_list_descriptions: Some(VISUALPROLOG_WORD_LISTS),
    lex_classes: VISUALPROLOG_LEXICAL_CLASSES,
    factory: || Box::new(LexerVisualProlog::new()),
};
