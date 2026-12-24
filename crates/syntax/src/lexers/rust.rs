//! Lexer for Rust.
//!
//! Port of Lexilla's `lexers/LexRust.cxx`: keyword lists, raw identifiers,
//! byte/C strings and raw strings with hash counts, character literals vs
//! lifetimes, numeric escapes, operator classification, nested block doc
//! comments, and syntax/explicit/comment folding.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::too_many_arguments
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_digit_in_base, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPositionU;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool, set_option_value_int};
use crate::word_list::WordList;

const NUM_RUST_KEYWORD_LISTS: usize = 7;
const MAX_RUST_IDENT_CHARS: SciPosition = 1023;

/// The kind of string being scanned (`StringType`); values are the target
/// styles, matching the reference enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StringType {
    Str = SCE_RUST_STRING as isize,
    Bytestring = SCE_RUST_BYTESTRING as isize,
    Cstring = SCE_RUST_CSTRING as isize,
    RawString = SCE_RUST_STRINGR as isize,
    RawBytestring = SCE_RUST_BYTESTRINGR as isize,
    RawCstring = SCE_RUST_CSTRINGR as isize,
}

impl StringType {
    fn style(self) -> i32 {
        self as i32
    }
}

fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_RUST_COMMENTBLOCK || style == SCE_RUST_COMMENTBLOCKDOC
}

/// Options used for LexerRust (`OptionsRust`).
#[derive(Clone)]
struct OptionsRust {
    fold: bool,
    fold_syntax_based: bool,
    fold_comment: bool,
    fold_comment_multiline: bool,
    fold_comment_explicit: bool,
    fold_explicit_start: Vec<u8>,
    fold_explicit_end: Vec<u8>,
    fold_explicit_anywhere: bool,
    fold_compact: bool,
    fold_at_else_int: i32, // This variable is not used
    fold_at_else: bool,
}

impl Default for OptionsRust {
    fn default() -> Self {
        Self {
            fold: false,
            fold_syntax_based: true,
            fold_comment: false,
            fold_comment_multiline: true,
            fold_comment_explicit: true,
            fold_explicit_start: Vec::new(),
            fold_explicit_end: Vec::new(),
            fold_explicit_anywhere: false,
            fold_compact: true,
            fold_at_else_int: -1,
            fold_at_else: false,
        }
    }
}

const RUST_WORD_LISTS: [&str; NUM_RUST_KEYWORD_LISTS] = [
    "Primary keywords and identifiers",
    "Built in types",
    "Other keywords",
    "Keywords 4",
    "Keywords 5",
    "Keywords 6",
    "Keywords 7",
];

fn make_option_set() -> OptionSet<OptionsRust> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.at.else",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_at_else, v),
        "",
    );
    os.define_property_bool(
        "fold.rust.syntax.based",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding.",
    );
    os.define_property_bool(
        "fold.rust.comment.multiline",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
        "Set this property to 0 to disable folding multi-line comments when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.rust.comment.explicit",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_comment_explicit, v),
        "Set this property to 0 to disable folding explicit fold points when fold.comment=1.",
    );
    os.define_property_string(
        "fold.rust.explicit.start",
        |o: &mut OptionsRust, v| set_option_value_string_bytes(&mut o.fold_explicit_start, v),
        "The string to use for explicit fold start points, replacing the standard //{.",
    );
    os.define_property_string(
        "fold.rust.explicit.end",
        |o: &mut OptionsRust, v| set_option_value_string_bytes(&mut o.fold_explicit_end, v),
        "The string to use for explicit fold end points, replacing the standard //}.",
    );
    os.define_property_bool(
        "fold.rust.explicit.anywhere",
        |o: &mut OptionsRust, v| set_option_value_bool(&mut o.fold_explicit_anywhere, v),
        "Set this property to 1 to enable explicit fold points anywhere, not just in line comments.",
    );
    os.define_property_int(
        "lexer.rust.fold.at.else",
        |o: &mut OptionsRust, v| set_option_value_int(&mut o.fold_at_else_int, v),
        "This option enables Rust folding on a \"} else {\" line of an if statement.",
    );
    os.define_word_list_sets(&RUST_WORD_LISTS);
    os
}

fn set_option_value_string_bytes(current: &mut Vec<u8>, val: &[u8]) -> bool {
    *current = val.to_vec();
    true
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_RUST_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_RUST_COMMENTBLOCK",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_RUST_COMMENTLINE",
        tags: "comment line",
        description: "Line comment",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_RUST_COMMENTBLOCKDOC",
        tags: "comment documentation",
        description: "Doc comment",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_RUST_COMMENTLINEDOC",
        tags: "comment documentation line",
        description: "Doc comment line",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_RUST_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_RUST_WORD",
        tags: "keyword",
        description: "Keywords",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_RUST_WORD2",
        tags: "identifier",
        description: "Keywords 2",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_RUST_WORD3",
        tags: "identifier",
        description: "Keywords 3",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_RUST_WORD4",
        tags: "identifier",
        description: "Keywords 4",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_RUST_WORD5",
        tags: "identifier",
        description: "Keywords 5",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_RUST_WORD6",
        tags: "identifier",
        description: "Keywords 6",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_RUST_WORD7",
        tags: "identifier",
        description: "Keywords 7",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_RUST_STRING",
        tags: "literal string",
        description: "Regular string",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_RUST_STRINGR",
        tags: "literal string raw",
        description: "Raw string",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_RUST_CHARACTER",
        tags: "literal string character",
        description: "Character",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_RUST_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_RUST_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_RUST_LIFETIME",
        tags: "annotation",
        description: "Lifetime",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_RUST_MACRO",
        tags: "macro preprocessor",
        description: "Macro",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_RUST_LEXERROR",
        tags: "error",
        description: "Lexical error",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_RUST_BYTESTRING",
        tags: "literal string",
        description: "Byte string",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_RUST_BYTESTRINGR",
        tags: "literal string raw",
        description: "Raw byte string",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_RUST_BYTECHARACTER",
        tags: "literal string character",
        description: "Byte character",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_RUST_CSTRING",
        tags: "literal string",
        description: "C string",
    },
    crate::character_category::LexicalClass {
        value: 25,
        name: "SCE_RUST_CSTRINGR",
        tags: "literal string raw",
        description: "Raw C string",
    },
];

/// The Rust lexer (`LexerRust`).
pub struct LexerRust {
    keywords: [WordList; NUM_RUST_KEYWORD_LISTS],
    options: OptionsRust,
    option_set: OptionSet<OptionsRust>,
}

impl Default for LexerRust {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerRust {
    /// Create the `rust` lexer.
    pub fn new() -> Self {
        Self {
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
            options: OptionsRust::default(),
            option_set: make_option_set(),
        }
    }
}

fn is_whitespace(c: i32) -> bool {
    c == i32::from(b' ') || c == i32::from(b'\t') || c == i32::from(b'\r') || c == i32::from(b'\n')
}

/* This isn't quite right for Unicode identifiers */
fn is_identifier_start(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_upper_or_lower_case(ch) || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

/* This isn't quite right for Unicode identifiers */
fn is_identifier_continue(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))) || !is_ascii_char(ch)
}

fn grab_string(styler: &mut LexAccessor<'_>, start: SciPosition, len: SciPosition) -> Vec<u8> {
    let mut s = Vec::with_capacity(len as usize);
    for ii in 0..len {
        s.push(styler.char_at(ii + start));
    }
    s
}

fn scan_whitespace(styler: &mut LexAccessor<'_>, pos: &mut SciPosition, max: SciPosition) {
    while is_whitespace(i32::from(styler.safe_get_char_at(*pos, b'\0'))) && *pos < max {
        if *pos == styler.line_end(styler.get_line(*pos)) {
            styler.set_line_state(styler.get_line(*pos), 0);
        }
        *pos += 1;
    }
    styler.colour_to((*pos - 1) as usize, SCE_RUST_DEFAULT);
}

fn scan_raw_identifier(styler: &mut LexAccessor<'_>, pos: &mut SciPosition) {
    let start = *pos;
    while is_identifier_continue(i32::from(styler.safe_get_char_at(*pos, b'\0'))) {
        *pos += 1;
    }

    let mut len = *pos - start;
    len = if len > MAX_RUST_IDENT_CHARS {
        MAX_RUST_IDENT_CHARS
    } else {
        len
    };
    let s = grab_string(styler, start, len);
    // restricted values https://doc.rust-lang.org/reference/identifiers.html#raw-identifiers
    if s != b"crate" && s != b"self" && s != b"super" && s != b"Self" {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_IDENTIFIER);
    } else {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_LEXERROR);
    }
}

fn scan_identifier(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    keywords: &[WordList; NUM_RUST_KEYWORD_LISTS],
) {
    let start = *pos;
    while is_identifier_continue(i32::from(styler.safe_get_char_at(*pos, b'\0'))) {
        *pos += 1;
    }

    if styler.safe_get_char_at(*pos, b'\0') == b'!' {
        *pos += 1;
        styler.colour_to((*pos - 1) as usize, SCE_RUST_MACRO);
    } else {
        let mut len = *pos - start;
        len = if len > MAX_RUST_IDENT_CHARS {
            MAX_RUST_IDENT_CHARS
        } else {
            len
        };
        let s = grab_string(styler, start, len);
        let mut keyword = false;
        for (ii, list) in keywords.iter().enumerate() {
            if list.in_list(&s) {
                styler.colour_to((*pos - 1) as usize, SCE_RUST_WORD + ii as i32);
                keyword = true;
                break;
            }
        }
        if !keyword {
            styler.colour_to((*pos - 1) as usize, SCE_RUST_IDENTIFIER);
        }
    }
}

/* Scans a sequence of digits, returning true if it found any. */
fn scan_digits(styler: &mut LexAccessor<'_>, pos: &mut SciPosition, base: i32) -> bool {
    let old_pos = *pos;
    loop {
        let c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        if is_a_digit_in_base(c, base) || c == i32::from(b'_') {
            *pos += 1;
        } else {
            break;
        }
    }
    old_pos != *pos
}

/* Scans an integer and floating point literals. */
fn scan_number(styler: &mut LexAccessor<'_>, pos: &mut SciPosition) {
    let mut base = 10;
    let mut c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    let mut n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
    let mut error = false;
    /* Scan the prefix, thus determining the base.
     * 10 is default if there's no prefix. */
    if c == i32::from(b'0') && n == i32::from(b'x') {
        *pos += 2;
        base = 16;
    } else if c == i32::from(b'0') && n == i32::from(b'b') {
        *pos += 2;
        base = 2;
    } else if c == i32::from(b'0') && n == i32::from(b'o') {
        *pos += 2;
        base = 8;
    }

    /* Scan initial digits. The literal is malformed if there are none. */
    error |= !scan_digits(styler, pos, base);
    /* See if there's an integer suffix. We mimic the Rust's lexer
     * and munch it even if there was an error above. */
    c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    if c == i32::from(b'u') || c == i32::from(b'i') {
        *pos += 1;
        c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
        if c == i32::from(b'8') {
            *pos += 1;
        } else if c == i32::from(b'1') && n == i32::from(b'6') {
            *pos += 2;
        } else if c == i32::from(b'3') && n == i32::from(b'2') {
            *pos += 2;
        } else if c == i32::from(b'6') && n == i32::from(b'4') {
            *pos += 2;
        } else if styler.matches(*pos, b"128") {
            *pos += 3;
        } else if styler.matches(*pos, b"size") {
            *pos += 4;
        } else {
            error = true;
        }
    /* See if it's a floating point literal. These literals have to be base 10.
     */
    } else if !error {
        /* If there's a period, it's a floating point literal unless it's
         * followed by an identifier (meaning this is a method call, e.g.
         * `1.foo()`) or another period, in which case it's a range (e.g. 1..2)
         */
        n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
        if c == i32::from(b'.') && !(is_identifier_start(n) || n == i32::from(b'.')) {
            error |= base != 10;
            *pos += 1;
            /* It's ok to have no digits after the period. */
            scan_digits(styler, pos, 10);
        }

        /* Look for the exponentiation. */
        c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        if c == i32::from(b'e') || c == i32::from(b'E') {
            error |= base != 10;
            *pos += 1;
            c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
            if c == i32::from(b'-') || c == i32::from(b'+') {
                *pos += 1;
            }
            /* It is invalid to have no digits in the exponent. */
            error |= !scan_digits(styler, pos, 10);
        }

        /* Scan the floating point suffix. */
        c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        if c == i32::from(b'f') {
            error |= base != 10;
            *pos += 1;
            c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
            n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
            if c == i32::from(b'3') && n == i32::from(b'2') {
                *pos += 2;
            } else if c == i32::from(b'6') && n == i32::from(b'4') {
                *pos += 2;
            } else {
                error = true;
            }
        }
    }

    if error {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_LEXERROR);
    } else {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_NUMBER);
    }
}

fn is_one_char_operator(c: i32) -> bool {
    crate::AnyOf!(
        c,
        i32::from(b';'),
        i32::from(b','),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'@'),
        i32::from(b'#'),
        i32::from(b'~'),
        i32::from(b'+'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'^'),
        i32::from(b'%'),
        i32::from(b'.'),
        i32::from(b':'),
        i32::from(b'!'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'='),
        i32::from(b'-'),
        i32::from(b'&'),
        i32::from(b'|'),
        i32::from(b'$'),
        i32::from(b'?')
    )
}

fn is_two_char_operator(c: i32, n: i32) -> bool {
    (c == i32::from(b'.') && n == i32::from(b'.'))
        || (c == i32::from(b':') && n == i32::from(b':'))
        || (c == i32::from(b'!') && n == i32::from(b'='))
        || (c == i32::from(b'<') && n == i32::from(b'<'))
        || (c == i32::from(b'<') && n == i32::from(b'='))
        || (c == i32::from(b'>') && n == i32::from(b'>'))
        || (c == i32::from(b'>') && n == i32::from(b'='))
        || (c == i32::from(b'=') && n == i32::from(b'='))
        || (c == i32::from(b'=') && n == i32::from(b'>'))
        || (c == i32::from(b'-') && n == i32::from(b'>'))
        || (c == i32::from(b'&') && n == i32::from(b'&'))
        || (c == i32::from(b'|') && n == i32::from(b'|'))
        || (c == i32::from(b'-') && n == i32::from(b'='))
        || (c == i32::from(b'&') && n == i32::from(b'='))
        || (c == i32::from(b'|') && n == i32::from(b'='))
        || (c == i32::from(b'+') && n == i32::from(b'='))
        || (c == i32::from(b'*') && n == i32::from(b'='))
        || (c == i32::from(b'/') && n == i32::from(b'='))
        || (c == i32::from(b'^') && n == i32::from(b'='))
        || (c == i32::from(b'%') && n == i32::from(b'='))
}

fn is_three_char_operator(c: i32, n: i32, n2: i32) -> bool {
    (c == i32::from(b'<') && n == i32::from(b'<') && n2 == i32::from(b'='))
        || (c == i32::from(b'>') && n == i32::from(b'>') && n2 == i32::from(b'='))
}

fn is_valid_character_escape(c: i32) -> bool {
    crate::AnyOf!(
        c,
        i32::from(b'n'),
        i32::from(b'r'),
        i32::from(b't'),
        i32::from(b'\\'),
        i32::from(b'\''),
        i32::from(b'"'),
        i32::from(b'0')
    )
}

fn is_valid_string_escape(c: i32) -> bool {
    is_valid_character_escape(c) || c == i32::from(b'\n') || c == i32::from(b'\r')
}

fn scan_numeric_escape(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    mut num_digits: SciPosition,
    stop_asap: bool,
) -> bool {
    loop {
        let c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        if !is_a_digit_in_base(c, 16) {
            break;
        }
        num_digits -= 1;
        *pos += 1;
        if num_digits == 0 && stop_asap {
            return true;
        }
    }
    num_digits == 0
}

/* This is overly permissive for character literals in order to accept UTF-8 encoded
 * character literals. */
fn scan_character_literal_or_lifetime(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    ascii_only: bool,
) {
    *pos += 1;
    let mut c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    let mut n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
    let mut done = false;
    let mut valid_lifetime = !ascii_only && is_identifier_start(c);
    let mut valid_char = true;
    let mut first = true;
    while !done {
        match c {
            i if i == i32::from(b'\\') => {
                done = true;
                if is_valid_character_escape(n) {
                    *pos += 2;
                } else if n == i32::from(b'x') {
                    *pos += 2;
                    valid_char = scan_numeric_escape(styler, pos, 2, false);
                } else if n == i32::from(b'u') && !ascii_only {
                    *pos += 2;
                    if styler.safe_get_char_at(*pos, b'\0') != b'{' {
                        // old-style
                        valid_char = scan_numeric_escape(styler, pos, 4, false);
                    } else {
                        let mut n_digits = 0;
                        loop {
                            *pos += 1;
                            let ch = i32::from(styler.safe_get_char_at(*pos, b'\0'));
                            if !is_a_digit_in_base(ch, 16) || n_digits >= 6 {
                                break;
                            }
                            n_digits += 1;
                        }
                        if n_digits > 0 && styler.safe_get_char_at(*pos, b'\0') == b'}' {
                            *pos += 1;
                        } else {
                            valid_char = false;
                        }
                    }
                } else if n == i32::from(b'U') && !ascii_only {
                    *pos += 2;
                    valid_char = scan_numeric_escape(styler, pos, 8, false);
                } else {
                    valid_char = false;
                }
            }
            i if i == i32::from(b'\'') => {
                valid_char = !first;
                done = true;
            }
            i if i == i32::from(b'\t')
                || i == i32::from(b'\n')
                || i == i32::from(b'\r')
                || i == 0 =>
            {
                valid_char = false;
                done = true;
            }
            _ => {
                if ascii_only && !is_ascii_char(c) {
                    done = true;
                    valid_char = false;
                } else if !is_identifier_continue(c) && !first {
                    done = true;
                } else {
                    *pos += 1;
                }
            }
        }
        c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));

        first = false;
    }
    if styler.safe_get_char_at(*pos, b'\0') == b'\'' {
        valid_lifetime = false;
    } else {
        valid_char = false;
    }
    if valid_lifetime {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_LIFETIME);
    } else if valid_char {
        *pos += 1;
        styler.colour_to(
            (*pos - 1) as usize,
            if ascii_only {
                SCE_RUST_BYTECHARACTER
            } else {
                SCE_RUST_CHARACTER
            },
        );
    } else {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_LEXERROR);
    }
}

/// Comment doc state (`CommentState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
enum CommentState {
    UnknownComment,
    DocComment,
    NotDocComment,
}

/*
 * The rule for block-doc comments is as follows: /xxN and /x! (where x is an asterisk, N is a non-asterisk) start doc comments.
 * Otherwise it's a regular comment.
 */
fn resume_block_comment(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    max: SciPosition,
    state: CommentState,
    mut level: i32,
) {
    let mut c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    let mut maybe_doc_comment = false;
    if c == i32::from(b'*') {
        let n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
        if n != i32::from(b'*') && n != i32::from(b'/') {
            maybe_doc_comment = true;
        }
    } else if c == i32::from(b'!') {
        maybe_doc_comment = true;
    }

    loop {
        let n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
        if *pos == styler.line_end(styler.get_line(*pos)) {
            styler.set_line_state(styler.get_line(*pos), level);
        }
        if c == i32::from(b'*') {
            *pos += 1;
            if n == i32::from(b'/') {
                *pos += 1;
                level -= 1;
                if level == 0 {
                    styler.set_line_state(styler.get_line(*pos), 0);
                    if state == CommentState::DocComment
                        || (state == CommentState::UnknownComment && maybe_doc_comment)
                    {
                        styler.colour_to((*pos - 1) as usize, SCE_RUST_COMMENTBLOCKDOC);
                    } else {
                        styler.colour_to((*pos - 1) as usize, SCE_RUST_COMMENTBLOCK);
                    }
                    break;
                }
            }
        } else if c == i32::from(b'/') {
            *pos += 1;
            if n == i32::from(b'*') {
                *pos += 1;
                level += 1;
            }
        } else if *pos < max {
            *pos += 1;
        }
        if *pos >= max {
            if state == CommentState::DocComment
                || (state == CommentState::UnknownComment && maybe_doc_comment)
            {
                styler.colour_to((*pos - 1) as usize, SCE_RUST_COMMENTBLOCKDOC);
            } else {
                styler.colour_to((*pos - 1) as usize, SCE_RUST_COMMENTBLOCK);
            }
            break;
        }
        c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    }
}

/*
 * The rule for line-doc comments is as follows... ///N and //! (where N is a non slash) start doc comments.
 * Otherwise it's a normal line comment.
 */
fn resume_line_comment(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    max: SciPosition,
    state: CommentState,
) {
    let mut maybe_doc_comment = false;
    let mut c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    if c == i32::from(b'/') {
        if *pos < max {
            *pos += 1;
            c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
            if c != i32::from(b'/') {
                maybe_doc_comment = true;
            }
        }
    } else if c == i32::from(b'!') {
        maybe_doc_comment = true;
    }

    *pos = styler.line_end(styler.get_line(*pos));
    styler.set_line_state(styler.get_line(*pos), SCE_RUST_DEFAULT);

    if state == CommentState::DocComment
        || (state == CommentState::UnknownComment && maybe_doc_comment)
    {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_COMMENTLINEDOC);
    } else {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_COMMENTLINE);
    }
}

fn scan_comments(styler: &mut LexAccessor<'_>, pos: &mut SciPosition, max: SciPosition) {
    *pos += 1;
    let c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    *pos += 1;
    if c == i32::from(b'/') {
        resume_line_comment(styler, pos, max, CommentState::UnknownComment);
    } else if c == i32::from(b'*') {
        resume_block_comment(styler, pos, max, CommentState::UnknownComment, 1);
    }
}

fn resume_string(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    max: SciPosition,
    string_type: StringType,
) {
    let mut c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    let mut error = false;
    while c != i32::from(b'"') && !error {
        if *pos >= max {
            error = true;
            break;
        }
        if *pos == styler.line_end(styler.get_line(*pos)) {
            styler.set_line_state(styler.get_line(*pos), 0);
        }
        if c == i32::from(b'\\') {
            let n = i32::from(styler.safe_get_char_at(*pos + 1, b'\0'));
            if is_valid_string_escape(n) {
                *pos += 2;
            } else if n == i32::from(b'x') {
                *pos += 2;
                error = !scan_numeric_escape(styler, pos, 2, true);
            } else if n == i32::from(b'u') && (string_type != StringType::Bytestring) {
                *pos += 2;
                if styler.safe_get_char_at(*pos, b'\0') != b'{' {
                    // old-style
                    error = !scan_numeric_escape(styler, pos, 4, true);
                } else {
                    let mut n_digits = 0;
                    loop {
                        *pos += 1;
                        let ch = i32::from(styler.safe_get_char_at(*pos, b'\0'));
                        if !is_a_digit_in_base(ch, 16) || n_digits >= 6 {
                            break;
                        }
                        n_digits += 1;
                    }
                    if n_digits > 0 && styler.safe_get_char_at(*pos, b'\0') == b'}' {
                        *pos += 1;
                    } else {
                        error = true;
                    }
                }
            } else if n == i32::from(b'U') && (string_type != StringType::Bytestring) {
                *pos += 2;
                error = !scan_numeric_escape(styler, pos, 8, true);
            } else {
                *pos += 1;
                error = true;
            }
        } else {
            if string_type == StringType::Bytestring && !is_ascii_char(c) {
                error = true;
            } else {
                *pos += 1;
            }
        }
        c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
    }
    if !error {
        *pos += 1;
    }

    styler.colour_to((*pos - 1) as usize, string_type.style());
}

fn resume_raw_string(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    max: SciPosition,
    num_hashes: i32,
    string_type: StringType,
) {
    loop {
        if *pos == styler.line_end(styler.get_line(*pos)) {
            styler.set_line_state(styler.get_line(*pos), num_hashes);
        }

        let c = i32::from(styler.safe_get_char_at(*pos, b'\0'));
        if c == i32::from(b'"') {
            *pos += 1;
            let mut trailing_num_hashes = 0;
            while styler.safe_get_char_at(*pos, b'\0') == b'#' && trailing_num_hashes < num_hashes {
                trailing_num_hashes += 1;
                *pos += 1;
            }
            if trailing_num_hashes == num_hashes {
                styler.set_line_state(styler.get_line(*pos), 0);
                break;
            }
        } else if *pos >= max {
            break;
        } else {
            if string_type == StringType::RawBytestring && !is_ascii_char(c) {
                break;
            }
            *pos += 1;
        }
    }

    styler.colour_to((*pos - 1) as usize, string_type.style());
}

fn scan_raw_string(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPosition,
    max: SciPosition,
    string_type: StringType,
) {
    *pos += 1;
    let mut num_hashes = 0;
    while styler.safe_get_char_at(*pos, b'\0') == b'#' {
        num_hashes += 1;
        *pos += 1;
    }
    if styler.safe_get_char_at(*pos, b'\0') != b'"' {
        styler.colour_to((*pos - 1) as usize, SCE_RUST_LEXERROR);
    } else {
        *pos += 1;
        resume_raw_string(styler, pos, max, num_hashes, string_type);
    }
}

impl LexerRust {
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut pos = start_pos as SciPosition;
        let max = pos + length;

        styler.start_at(pos as usize);
        styler.start_segment(pos as usize);

        if init_style == SCE_RUST_COMMENTBLOCK || init_style == SCE_RUST_COMMENTBLOCKDOC {
            let level = styler.get_line_state(styler.get_line(pos) - 1);
            resume_block_comment(
                &mut styler,
                &mut pos,
                max,
                if init_style == SCE_RUST_COMMENTBLOCKDOC {
                    CommentState::DocComment
                } else {
                    CommentState::NotDocComment
                },
                level,
            );
        } else if init_style == SCE_RUST_COMMENTLINE || init_style == SCE_RUST_COMMENTLINEDOC {
            resume_line_comment(
                &mut styler,
                &mut pos,
                max,
                if init_style == SCE_RUST_COMMENTLINEDOC {
                    CommentState::DocComment
                } else {
                    CommentState::NotDocComment
                },
            );
        } else if init_style == SCE_RUST_STRING {
            resume_string(&mut styler, &mut pos, max, StringType::Str);
        } else if init_style == SCE_RUST_BYTESTRING {
            resume_string(&mut styler, &mut pos, max, StringType::Bytestring);
        } else if init_style == SCE_RUST_STRINGR {
            let hashes = styler.get_line_state(styler.get_line(pos) - 1);
            resume_raw_string(&mut styler, &mut pos, max, hashes, StringType::RawString);
        } else if init_style == SCE_RUST_BYTESTRINGR {
            let hashes = styler.get_line_state(styler.get_line(pos) - 1);
            resume_raw_string(
                &mut styler,
                &mut pos,
                max,
                hashes,
                StringType::RawBytestring,
            );
        } else if init_style == SCE_RUST_CSTRING {
            let hashes = styler.get_line_state(styler.get_line(pos) - 1);
            resume_raw_string(&mut styler, &mut pos, max, hashes, StringType::Cstring);
        } else if init_style == SCE_RUST_CSTRINGR {
            let hashes = styler.get_line_state(styler.get_line(pos) - 1);
            resume_raw_string(&mut styler, &mut pos, max, hashes, StringType::RawCstring);
        }
        while pos < max {
            let c = i32::from(styler.safe_get_char_at(pos, b'\0'));
            let n = i32::from(styler.safe_get_char_at(pos + 1, b'\0'));
            let n2 = i32::from(styler.safe_get_char_at(pos + 2, b'\0'));

            if pos == 0 && c == i32::from(b'#') && n == i32::from(b'!') && n2 != i32::from(b'[') {
                pos += 2;
                resume_line_comment(&mut styler, &mut pos, max, CommentState::NotDocComment);
            } else if is_whitespace(c) {
                scan_whitespace(&mut styler, &mut pos, max);
            } else if c == i32::from(b'/') && (n == i32::from(b'/') || n == i32::from(b'*')) {
                scan_comments(&mut styler, &mut pos, max);
            } else if c == i32::from(b'r') && (n == i32::from(b'#') && is_identifier_start(n2)) {
                pos += 2;
                scan_raw_identifier(&mut styler, &mut pos);
            } else if c == i32::from(b'r') && (n == i32::from(b'#') || n == i32::from(b'"')) {
                scan_raw_string(&mut styler, &mut pos, max, StringType::RawString);
            } else if c == i32::from(b'b')
                && n == i32::from(b'r')
                && (n2 == i32::from(b'#') || n2 == i32::from(b'"'))
            {
                pos += 1;
                scan_raw_string(&mut styler, &mut pos, max, StringType::RawBytestring);
            } else if c == i32::from(b'b') && n == i32::from(b'"') {
                pos += 2;
                resume_string(&mut styler, &mut pos, max, StringType::Bytestring);
            } else if c == i32::from(b'c')
                && n == i32::from(b'r')
                && (n2 == i32::from(b'#') || n2 == i32::from(b'"'))
            {
                pos += 1;
                scan_raw_string(&mut styler, &mut pos, max, StringType::RawCstring);
            } else if c == i32::from(b'c') && n == i32::from(b'"') {
                pos += 2;
                resume_string(&mut styler, &mut pos, max, StringType::Cstring);
            } else if c == i32::from(b'b') && n == i32::from(b'\'') {
                pos += 1;
                scan_character_literal_or_lifetime(&mut styler, &mut pos, true);
            } else if is_identifier_start(c) {
                scan_identifier(&mut styler, &mut pos, &self.keywords);
            } else if is_a_digit(c) {
                scan_number(&mut styler, &mut pos);
            } else if is_three_char_operator(c, n, n2) {
                pos += 3;
                styler.colour_to((pos - 1) as usize, SCE_RUST_OPERATOR);
            } else if is_two_char_operator(c, n) {
                pos += 2;
                styler.colour_to((pos - 1) as usize, SCE_RUST_OPERATOR);
            } else if is_one_char_operator(c) {
                pos += 1;
                styler.colour_to((pos - 1) as usize, SCE_RUST_OPERATOR);
            } else if c == i32::from(b'\'') {
                scan_character_literal_or_lifetime(&mut styler, &mut pos, false);
            } else if c == i32::from(b'"') {
                pos += 1;
                resume_string(&mut styler, &mut pos, max, StringType::Str);
            } else {
                pos += 1;
                styler.colour_to((pos - 1) as usize, SCE_RUST_LEXERROR);
            }
        }
        styler.colour_to((pos - 1) as usize, SCE_RUST_DEFAULT);
        styler.flush();
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as SciPositionU + length as SciPositionU;
        let mut visible_chars: i32 = 0;
        let mut in_line_comment = false;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut line_start_next = styler.line_start(line_current + 1);
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_next = styler.style_at(start_pos as SciPosition) as i32;
        let mut style = init_style;
        let user_defined_fold_markers = !self.options.fold_explicit_start.is_empty()
            && !self.options.fold_explicit_end.is_empty();
        let mut i = start_pos as SciPositionU;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i as SciPosition + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = styler.style_at(i as SciPosition + 1) as i32;
            let at_eol = i == (line_start_next - 1) as SciPositionU;
            if (style == SCE_RUST_COMMENTLINE) || (style == SCE_RUST_COMMENTLINEDOC) {
                in_line_comment = true;
            }
            if self.options.fold_comment
                && self.options.fold_comment_multiline
                && is_stream_comment_style(style)
                && !in_line_comment
            {
                if !is_stream_comment_style(style_prev) {
                    level_next += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_next -= 1;
                }
            }
            if self.options.fold_comment
                && self.options.fold_comment_explicit
                && ((style == SCE_RUST_COMMENTLINE) || self.options.fold_explicit_anywhere)
            {
                if user_defined_fold_markers {
                    if styler.matches(i as SciPosition, &self.options.fold_explicit_start.clone()) {
                        level_next += 1;
                    } else if styler
                        .matches(i as SciPosition, &self.options.fold_explicit_end.clone())
                    {
                        level_next -= 1;
                    }
                } else if (ch == b'/') && (ch_next == b'/') {
                    let ch_next2 = styler.safe_get_char_at(i as SciPosition + 2, b' ');
                    if ch_next2 == b'{' {
                        level_next += 1;
                    } else if ch_next2 == b'}' {
                        level_next -= 1;
                    }
                }
            }
            if self.options.fold_syntax_based && (style == SCE_RUST_OPERATOR) {
                if ch == b'{' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }
            if !crate::character_set::is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            if at_eol || (i == end_pos - 1) {
                let mut level_use = level_current;
                if self.options.fold_syntax_based && self.options.fold_at_else {
                    level_use = level_min_current;
                }
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                line_start_next = styler.line_start(line_current + 1);
                level_current = level_next;
                level_min_current = level_current;
                if at_eol && (i as SciPosition == styler.length() - 1) {
                    // There is an empty line at end of file so give it same level and empty
                    styler.set_level(
                        line_current,
                        (level_current | level_current << 16) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
                visible_chars = 0;
                in_line_comment = false;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerRust {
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
        if (n as usize) < NUM_RUST_KEYWORD_LISTS {
            let word_list_n = &mut self.keywords[n as usize];
            if word_list_n.set(wl, false) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.colourise(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.fold(start_pos, length, init_style, doc);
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
        "rust".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_RUST
    }
}

/// Module descriptor for the `rust` lexer.
pub static LM_RUST: LexerModule = LexerModule {
    language: SCLEX_RUST,
    language_name: "rust",
    word_list_descriptions: Some(&RUST_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerRust::new()),
};
