//! Lexer for Julia.
//!
//! Port of Lexilla's `lexers/LexJulia.cxx`: four keyword lists with the
//! `begin`/`end` bounds-indexing demotion inside brackets, `#` line and
//! `#=`/`=#` nested block comments tracked through the line state,
//! `1.0e10`/`0x`/`0o`/`0b` numbers with `_` separators and the `..` interval
//! takeover, character literals with escape scanning plus the
//! `lexer.julia.highlight.lexerror` error reporting, strings, triple-quoted
//! docstrings, ``` `commands` ``` with triple-backtick forms, raw string
//! literal prefixes (`raw"..."`) that disable interpolation, `$var` and
//! `$(expr)` string interpolation with paren nesting, `:symbol`s, `@macros`,
//! `::` type annotations with the optional identifier highlighting,
//! transpose-aware `'` handling, Unicode identifiers and operators (the
//! Julia-specific `is_wc_cat_id_start`/`jl_op_suffix_char` tables), and
//! comment/keyword/docstring/bracket folding with list-comprehension
//! awareness.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_category::{CharacterCategory, LexicalClass, categorise_character};
use crate::character_set::{
    is_a_digit_in_base, is_a_space, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
};
use crate::constants::*;
use crate::document::{Document, SciPosition, SciPositionU};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const MAX_JULIA_IDENT_CHARS: usize = 1023;

const JULIA_WORD_LISTS: &[&str] = &[
    "Primary keywords and identifiers",
    "Built in types",
    "Other keywords",
    "Built in functions",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Julia SCLEX_JULIA SCE_JULIA_:
    LexicalClass {
        value: 0,
        name: "SCE_JULIA_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_JULIA_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_JULIA_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 3,
        name: "SCE_JULIA_KEYWORD1",
        tags: "keyword",
        description: "Reserved keywords",
    },
    LexicalClass {
        value: 4,
        name: "SCE_JULIA_KEYWORD2",
        tags: "identifier",
        description: "Builtin type names",
    },
    LexicalClass {
        value: 5,
        name: "SCE_JULIA_KEYWORD3",
        tags: "identifier",
        description: "Constants",
    },
    LexicalClass {
        value: 6,
        name: "SCE_JULIA_CHAR",
        tags: "literal string character",
        description: "Single quoted string",
    },
    LexicalClass {
        value: 7,
        name: "SCE_JULIA_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 8,
        name: "SCE_JULIA_BRACKET",
        tags: "bracket operator",
        description: "Bracket operator",
    },
    LexicalClass {
        value: 9,
        name: "SCE_JULIA_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 10,
        name: "SCE_JULIA_STRING",
        tags: "literal string",
        description: "Double quoted String",
    },
    LexicalClass {
        value: 11,
        name: "SCE_JULIA_SYMBOL",
        tags: "literal string symbol",
        description: "Symbol",
    },
    LexicalClass {
        value: 12,
        name: "SCE_JULIA_MACRO",
        tags: "macro preprocessor",
        description: "Macro",
    },
    LexicalClass {
        value: 13,
        name: "SCE_JULIA_STRINGINTERP",
        tags: "literal string interpolated",
        description: "String interpolation",
    },
    LexicalClass {
        value: 14,
        name: "SCE_JULIA_DOCSTRING",
        tags: "literal string documentation",
        description: "Docstring",
    },
    LexicalClass {
        value: 15,
        name: "SCE_JULIA_STRINGLITERAL",
        tags: "literal string",
        description: "String literal prefix",
    },
    LexicalClass {
        value: 16,
        name: "SCE_JULIA_COMMAND",
        tags: "literal string command",
        description: "Command",
    },
    LexicalClass {
        value: 17,
        name: "SCE_JULIA_COMMANDLITERAL",
        tags: "literal string command",
        description: "Command literal prefix",
    },
    LexicalClass {
        value: 18,
        name: "SCE_JULIA_TYPEANNOT",
        tags: "identifier type",
        description: "Type annotation identifier",
    },
    LexicalClass {
        value: 19,
        name: "SCE_JULIA_LEXERROR",
        tags: "lexer error",
        description: "Lexing error",
    },
    LexicalClass {
        value: 20,
        name: "SCE_JULIA_KEYWORD4",
        tags: "identifier",
        description: "Builtin function names",
    },
    LexicalClass {
        value: 21,
        name: "SCE_JULIA_TYPEOPERATOR",
        tags: "operator type",
        description: "Type annotation operator",
    },
];

/// `OptionsJulia`.
#[derive(Clone)]
struct OptionsJulia {
    fold: bool,
    fold_comment: bool,
    fold_compact: bool,
    fold_docstring: bool,
    fold_syntax_based: bool,
    highlight_typeannotation: bool,
    highlight_lexerror: bool,
}

impl Default for OptionsJulia {
    fn default() -> Self {
        Self {
            fold: true,
            fold_comment: true,
            fold_compact: false,
            fold_docstring: true,
            fold_syntax_based: true,
            highlight_typeannotation: false,
            highlight_lexerror: false,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsJulia> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsJulia, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.julia.docstring",
        |o, v| set_option_value_bool(&mut o.fold_docstring, v),
        "Fold multiline triple-doublequote strings, usually used to document a function or type above the definition.",
    );
    os.define_property_bool(
        "fold.julia.syntax.based",
        |o, v| set_option_value_bool(&mut o.fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding.",
    );
    os.define_property_bool(
        "lexer.julia.highlight.typeannotation",
        |o, v| set_option_value_bool(&mut o.highlight_typeannotation, v),
        "This option enables highlighting of the type identifier after `::`.",
    );
    os.define_property_bool(
        "lexer.julia.highlight.lexerror",
        |o, v| set_option_value_bool(&mut o.highlight_lexerror, v),
        "This option enables highlighting of syntax error int character or number definition.",
    );
    os.define_word_list_sets(JULIA_WORD_LISTS);
    os
}

/// `IsJuliaOperator`.
fn is_julia_operator(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'%'),
        i32::from(b'^'),
        i32::from(b'&'),
        i32::from(b'*'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'='),
        i32::from(b'|'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'/'),
        i32::from(b'~'),
        i32::from(b'\\')
    )
}

/// The list contains non-ascii unary operators (`IsJuliaUnaryOperator`).
fn is_julia_unary_operator(ch: i32) -> bool {
    crate::AnyOf!(ch, 0x00ac, 0x221a, 0x221b, 0x221c, 0x22c6, 0x00b1, 0x2213)
}

/// `IsJuliaParen`.
fn is_julia_paren(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'['),
        i32::from(b']')
    )
}

// Unicode parsing from Julia source code:
// https://github.com/JuliaLang/julia/blob/master/src/flisp/julia_extensions.c
// keep the same function name to be easy to find again
fn is_wc_cat_id_start(wc: i32) -> bool {
    let cat = categorise_character(wc);

    cat == CharacterCategory::Lu
        || cat == CharacterCategory::Ll
        || cat == CharacterCategory::Lt
        || cat == CharacterCategory::Lm
        || cat == CharacterCategory::Lo
        || cat == CharacterCategory::Nl
        || cat == CharacterCategory::Sc // allow currency symbols
        // other symbols, but not arrows or replacement characters
        || (cat == CharacterCategory::So
            && !(wc >= 0x2190 && wc <= 0x21FF)
            && wc != 0xfffc
            && wc != 0xfffd
            && wc != 0x233f // notslash
            && wc != 0x00a6) // broken bar

        // math symbol (category Sm) whitelist
        || (wc >= 0x2140
            && wc <= 0x2a1c
            && ((wc >= 0x2140 && wc <= 0x2144) || // ⅀, ⅁, ⅂, ⅃, ⅄
                wc == 0x223f || wc == 0x22be || wc == 0x22bf || // ∿, ⊾, ⊿
                wc == 0x22a4 || wc == 0x22a5 ||   // ⊤ ⊥

                (wc >= 0x2200
                    && wc <= 0x2233
                    && (wc == 0x2202 || wc == 0x2205 || wc == 0x2206 || // ∂, ∅, ∆
                        wc == 0x2207 || wc == 0x220e || wc == 0x220f || // ∇, ∎, ∏
                        wc == 0x2200 || wc == 0x2203 || wc == 0x2204 || // ∀, ∃, ∄
                        wc == 0x2210 || wc == 0x2211 || // ∐, ∑
                        wc == 0x221e || wc == 0x221f || // ∞, ∟
                        wc >= 0x222b)) || // ∫, ∬, ∭, ∮, ∯, ∰, ∱, ∲, ∳

                (wc >= 0x22c0 && wc <= 0x22c3) ||  // N-ary big ops: ⋀, ⋁, ⋂, ⋃
                (wc >= 0x25F8 && wc <= 0x25ff) ||  // ◸, ◹, ◺, ◻, ◼, ◽, ◾, ◿

                (wc >= 0x266f
                    && (wc == 0x266f || wc == 0x27d8 || wc == 0x27d9 || // ♯, ⟘, ⟙
                        (wc >= 0x27c0 && wc <= 0x27c1) ||  // ⟀, ⟁
                        (wc >= 0x29b0 && wc <= 0x29b4) ||  // ⦰, ⦱, ⦲, ⦳, ⦴
                        (wc >= 0x2a00 && wc <= 0x2a06) ||  // ⨀, ⨁, ⨂, ⨃, ⨄, ⨅, ⨆
                        (wc >= 0x2a09 && wc <= 0x2a16) ||  // ⨉, ⨊, ⨋, ⨌, ⨍, ⨎, ⨏, ⨐, ⨑, ⨒, ⨓, ⨔, ⨕, ⨖
                        wc == 0x2a1b || wc == 0x2a1c)))) || // ⨛, ⨜

        (wc >= 0x1d6c1 && // variants of \nabla and \partial
            (wc == 0x1d6c1 || wc == 0x1d6db ||
                wc == 0x1d6fb || wc == 0x1d715 ||
                wc == 0x1d735 || wc == 0x1d74f ||
                wc == 0x1d76f || wc == 0x1d789 ||
                wc == 0x1d7a9 || wc == 0x1d7c3)) ||

        // super- and subscript +-=()
        (wc >= 0x207a && wc <= 0x207e) ||
        (wc >= 0x208a && wc <= 0x208e) ||

        // angle symbols
        (wc >= 0x2220 && wc <= 0x2222) || // ∠, ∡, ∢
        (wc >= 0x299b && wc <= 0x29af) || // ⦛, ⦜, ⦝, ⦞, ⦟, ⦠, ⦡, ⦢, ⦣, ⦤, ⦥, ⦦, ⦧, ⦨, ⦩, ⦪, ⦫, ⦬, ⦭, ⦮, ⦯

        // Other_ID_Start
        wc == 0x2118 || wc == 0x212E || // ℘, ℮
        (wc >= 0x309B && wc <= 0x309C) || // katakana-hiragana sound marks

        // bold-digits and double-struck digits
        (wc >= 0x1D7CE && wc <= 0x1D7E1) // 𝟎 through 𝟗 (inclusive), 𝟘 through 𝟡 (inclusive)
}

/// `IsIdentifierFirstCharacter`.
fn is_identifier_first_character(ch: i32) -> bool {
    if is_ascii_char(ch) {
        return is_upper_or_lower_case(ch) || ch == i32::from(b'_');
    }
    if ch < 0xA1 || ch > 0x10ffff {
        return false;
    }

    is_wc_cat_id_start(ch)
}

/// `IsIdentifierCharacter`.
fn is_identifier_character(ch: i32) -> bool {
    if is_ascii_char(ch) {
        return is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'!');
    }
    if ch < 0xA1 || ch > 0x10ffff {
        return false;
    }

    if is_wc_cat_id_start(ch) {
        return true;
    }

    let cat = categorise_character(ch);

    cat == CharacterCategory::Mn
        || cat == CharacterCategory::Mc
        || cat == CharacterCategory::Nd
        || cat == CharacterCategory::Pc
        || cat == CharacterCategory::Sk
        || cat == CharacterCategory::Me
        || cat == CharacterCategory::No
        // primes (single, double, triple, their reverses, and quadruple)
        || (ch >= 0x2032 && ch <= 0x2037)
        || (ch == 0x2057)
}

// keep the same function name to be easy to find again
const OPSUFFS: &[i32] = &[
    0x00b2, // ²
    0x00b3, // ³
    0x00b9, // ¹
    0x02b0, // ʰ
    0x02b2, // ʲ
    0x02b3, // ʳ
    0x02b7, // ʷ
    0x02b8, // ʸ
    0x02e1, // ˡ
    0x02e2, // ˢ
    0x02e3, // ˣ
    0x1d2c, // ᴬ
    0x1d2e, // ᴮ
    0x1d30, // ᴰ
    0x1d31, // ᴱ
    0x1d33, // ᴳ
    0x1d34, // ᴴ
    0x1d35, // ᴵ
    0x1d36, // ᴶ
    0x1d37, // ᴷ
    0x1d38, // ᴸ
    0x1d39, // ᴹ
    0x1d3a, // ᴺ
    0x1d3c, // ᴼ
    0x1d3e, // ᴾ
    0x1d3f, // ᴿ
    0x1d40, // ᵀ
    0x1d41, // ᵁ
    0x1d42, // ᵂ
    0x1d43, // ᵃ
    0x1d47, // ᵇ
    0x1d48, // ᵈ
    0x1d49, // ᵉ
    0x1d4d, // ᵍ
    0x1d4f, // ᵏ
    0x1d50, // ᵐ
    0x1d52, // ᵒ
    0x1d56, // ᵖ
    0x1d57, // ᵗ
    0x1d58, // ᵘ
    0x1d5b, // ᵛ
    0x1d5d, // ᵝ
    0x1d5e, // ᵞ
    0x1d5f, // ᵟ
    0x1d60, // ᵠ
    0x1d61, // ᵡ
    0x1d62, // ᵢ
    0x1d63, // ᵣ
    0x1d64, // ᵤ
    0x1d65, // ᵥ
    0x1d66, // ᵦ
    0x1d67, // ᵧ
    0x1d68, // ᵨ
    0x1d69, // ᵩ
    0x1d6a, // ᵪ
    0x1d9c, // ᶜ
    0x1da0, // ᶠ
    0x1da5, // ᶥ
    0x1da6, // ᶦ
    0x1dab, // ᶫ
    0x1db0, // ᶰ
    0x1db8, // ᶸ
    0x1dbb, // ᶻ
    0x1dbf, // ᶿ
    0x2032, // ′
    0x2033, // ″
    0x2034, // ‴
    0x2035, // ‵
    0x2036, // ‶
    0x2037, // ‷
    0x2057, // ⁗
    0x2070, // ⁰
    0x2071, // ⁱ
    0x2074, // ⁴
    0x2075, // ⁵
    0x2076, // ⁶
    0x2077, // ⁷
    0x2078, // ⁸
    0x2079, // ⁹
    0x207a, // ⁺
    0x207b, // ⁻
    0x207c, // ⁼
    0x207d, // ⁽
    0x207e, // ⁾
    0x207f, // ⁿ
    0x2080, // ₀
    0x2081, // ₁
    0x2082, // ₂
    0x2083, // ₃
    0x2084, // ₄
    0x2085, // ₅
    0x2086, // ₆
    0x2087, // ₇
    0x2088, // ₈
    0x2089, // ₉
    0x208a, // ₊
    0x208b, // ₋
    0x208c, // ₌
    0x208d, // ₍
    0x208e, // ₎
    0x2090, // ₐ
    0x2091, // ₑ
    0x2092, // ₒ
    0x2093, // ₓ
    0x2095, // ₕ
    0x2096, // ₖ
    0x2097, // ₗ
    0x2098, // ₘ
    0x2099, // ₙ
    0x209a, // ₚ
    0x209b, // ₛ
    0x209c, // ₜ
    0x2c7c, // ⱼ
    0x2c7d, // ⱽ
    0xa71b, // ꜛ
    0xa71c, // ꜜ
    0xa71d, // ꜝ
];

// keep the same function name to be easy to find again
fn jl_op_suffix_char(wc: i32) -> bool {
    if wc < 0xA1 || wc > 0x10ffff {
        return false;
    }
    let cat = categorise_character(wc);
    if cat == CharacterCategory::Mn || cat == CharacterCategory::Mc || cat == CharacterCategory::Me
    {
        return true;
    }

    OPSUFFS.contains(&wc)
}

// keep the same function name to be easy to find again
fn never_id_char(wc: i32) -> bool {
    let cat = categorise_character(wc);
    // spaces and control characters:
    (cat == CharacterCategory::Zs
        || cat == CharacterCategory::Zl
        || cat == CharacterCategory::Zp
        || cat == CharacterCategory::Cc
        || cat == CharacterCategory::Cf
        || cat == CharacterCategory::Cs) ||

    // ASCII and Latin1 non-connector punctuation
    (wc < 0xff
        && (cat == CharacterCategory::Pd
            || cat == CharacterCategory::Ps
            || cat == CharacterCategory::Pe
            || cat == CharacterCategory::Pi
            || cat == CharacterCategory::Pf
            || cat == CharacterCategory::Po)) ||

    wc == i32::from(b'`') ||

    // mathematical brackets
    (wc >= 0x27e6 && wc <= 0x27ef) ||
    // angle, corner, and lenticular brackets
    (wc >= 0x3008 && wc <= 0x3011) ||
    // tortoise shell, square, and more lenticular brackets
    (wc >= 0x3014 && wc <= 0x301b) ||
    // fullwidth parens
    (wc == 0xff08 || wc == 0xff09) ||
    // fullwidth square brackets
    (wc == 0xff3b || wc == 0xff3d)
}

/// `IsOperatorFirstCharacter`.
fn is_operator_first_character(ch: i32) -> bool {
    if is_ascii_char(ch) {
        is_julia_operator(ch)
            || ch == i32::from(b'!')
            || ch == i32::from(b'?')
            || ch == i32::from(b':')
            || ch == i32::from(b';')
            || ch == i32::from(b',')
            || ch == i32::from(b'.')
    } else if is_wc_cat_id_start(ch) {
        false
    } else {
        is_julia_unary_operator(ch) || !never_id_char(ch)
    }
}

/// `IsOperatorCharacter`.
fn is_operator_character(ch: i32) -> bool {
    is_operator_first_character(ch) || (!is_ascii_char(ch) && jl_op_suffix_char(ch))
}

/// `CheckBoundsIndexing`.
fn check_bounds_indexing(s: &[u8]) -> bool {
    s == b"begin" || s == b"end"
}

/// `CheckKeywordFoldPoint`.
fn check_keyword_fold_point(s: &[u8]) -> i32 {
    if s == b"if"
        || s == b"for"
        || s == b"while"
        || s == b"try"
        || s == b"do"
        || s == b"begin"
        || s == b"let"
        || s == b"baremodule"
        || s == b"quote"
        || s == b"module"
        || s == b"struct"
        || s == b"type"
        || s == b"macro"
        || s == b"function"
    {
        return 1;
    }
    if s == b"end" {
        return -1;
    }
    0
}

/// `IsNumberExpon`.
fn is_number_expon(ch: i32, base: i32) -> bool {
    (base == 10 && (ch == i32::from(b'e') || ch == i32::from(b'E') || ch == i32::from(b'f')))
        || (base == 16 && (ch == i32::from(b'p') || ch == i32::from(b'P')))
}

/// Scans a sequence of digits, returning true if it found any
/// (`ScanDigits`).
fn scan_digits(sc: &mut StyleContext<'_>, base: i32, allow_sep: bool) -> bool {
    let mut found = false;
    loop {
        if is_a_digit_in_base(sc.ch_next, base) || (allow_sep && sc.ch_next == i32::from(b'_')) {
            found = true;
            sc.forward();
        } else {
            break;
        }
    }
    found
}

/// `ScanNHexas`.
fn scan_n_hexas(sc: &mut StyleContext<'_>, max: i32) -> bool {
    let mut n = 0;
    let mut error = false;

    sc.forward();
    if !is_a_digit_in_base(sc.ch, 16) {
        error = true;
    } else {
        while is_a_digit_in_base(sc.ch, 16) && n < max {
            sc.forward();
            n += 1;
        }
    }
    error
}

/// `resumeCharacter`.
fn resume_character(sc: &mut StyleContext<'_>, lexerror: bool) {
    let mut error = false;

    //  ''' case
    if sc.ch_prev == i32::from(b'\'') && sc.ch == i32::from(b'\'') && sc.ch_next == i32::from(b'\'')
    {
        sc.forward();
        sc.forward_set_state(SCE_JULIA_DEFAULT);
        return;
    } else if lexerror && sc.ch_prev == i32::from(b'\'') && sc.ch == i32::from(b'\'') {
        sc.change_state(SCE_JULIA_LEXERROR);
        sc.forward_set_state(SCE_JULIA_DEFAULT);

    // Escape characters
    } else if sc.ch == i32::from(b'\\') {
        sc.forward();
        if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'\\') {
            sc.forward();
        } else if crate::AnyOf!(
            sc.ch,
            i32::from(b'n'),
            i32::from(b't'),
            i32::from(b'a'),
            i32::from(b'b'),
            i32::from(b'e'),
            i32::from(b'f'),
            i32::from(b'r'),
            i32::from(b'v')
        ) {
            sc.forward();
        } else if sc.ch == i32::from(b'x') {
            error |= scan_n_hexas(sc, 2);
        } else if sc.ch == i32::from(b'u') {
            error |= scan_n_hexas(sc, 4);
        } else if sc.ch == i32::from(b'U') {
            error |= scan_n_hexas(sc, 8);
        } else if is_a_digit_in_base(sc.ch, 8) {
            let mut n = 1;
            let max = 3;
            sc.forward();
            while is_a_digit_in_base(sc.ch, 8) && n < max {
                sc.forward();
                n += 1;
            }
        }

        if lexerror {
            if sc.ch != i32::from(b'\'') {
                error = true;
                while sc.more()
                    && sc.ch != i32::from(b'\'')
                    && sc.ch != i32::from(b'\r')
                    && sc.ch != i32::from(b'\n')
                {
                    sc.forward();
                }
            }

            if error {
                sc.change_state(SCE_JULIA_LEXERROR);
                sc.forward_set_state(SCE_JULIA_DEFAULT);
            }
        }
    } else if lexerror {
        if sc.ch < 0x20 || sc.ch > 0x10ffff {
            error = true;
        } else {
            // single character
            sc.forward();

            if sc.ch != i32::from(b'\'') {
                error = true;
                while sc.more()
                    && sc.ch != i32::from(b'\'')
                    && sc.ch != i32::from(b'\r')
                    && sc.ch != i32::from(b'\n')
                {
                    sc.forward();
                }
            }
        }

        if error {
            sc.change_state(SCE_JULIA_LEXERROR);
            sc.forward_set_state(SCE_JULIA_DEFAULT);
        }
    }

    // closing quote
    if sc.ch == i32::from(b'\'') {
        if sc.ch_next == i32::from(b'\'') {
            sc.forward();
        } else {
            sc.forward_set_state(SCE_JULIA_DEFAULT);
        }
    }
}

/// `IsACharacter`.
fn is_a_character(sc: &StyleContext<'_>) -> bool {
    sc.ch_prev == i32::from(b'\'') && sc.ch_next == i32::from(b'\'')
}

/// `ScanParenInterpolation`.
fn scan_paren_interpolation(sc: &mut StyleContext<'_>) {
    // TODO: no syntax highlighting inside a string interpolation

    // Level of nested parenthesis
    let mut interp_level = 0;

    // If true, it is inside a string and parenthesis are not counted.
    let mut allow_paren_string = false;

    // check for end of states
    while sc.more() {
        // TODO: check corner cases for nested string interpolation
        // TODO: check corner cases with Command inside interpolation
        if sc.ch == i32::from(b'"') && sc.ch_prev != i32::from(b'\\') {
            // Toggle the string environment (parenthesis are not counted inside a string)
            allow_paren_string = !allow_paren_string;
        } else if !allow_paren_string {
            if sc.ch == i32::from(b'(') && !is_a_character(sc) {
                interp_level += 1;
            } else if sc.ch == i32::from(b')') && !is_a_character(sc) && interp_level > 0 {
                interp_level -= 1;
                if interp_level == 0 {
                    // Exit interpolation
                    return;
                }
            }
        }
        sc.forward();
    }
}

/// Start parsing a number, parse the base (`initNumber`).
fn init_number(sc: &mut StyleContext<'_>, base: &mut i32, with_dot: &mut bool) {
    *base = 10;
    *with_dot = false;
    sc.set_state(SCE_JULIA_NUMBER);
    if sc.ch == i32::from(b'0') {
        if sc.ch_next == i32::from(b'x') {
            sc.forward();
            *base = 16;
            if sc.ch_next == i32::from(b'.') {
                sc.forward();
                *with_dot = true;
            }
        } else if sc.ch_next == i32::from(b'o') {
            sc.forward();
            *base = 8;
        } else if sc.ch_next == i32::from(b'b') {
            sc.forward();
            *base = 2;
        }
    } else if sc.ch == i32::from(b'.') {
        *with_dot = true;
    }
}

/// Resume parsing a String or Command, bounded by the `quote` character
/// (`"` or `` ` ``) (`resumeStringLike`). The `triple` argument specifies if
/// it is a triple-quote String or Command. Interpolation is detected (with
/// `$`), and parsed if `allow_interp` is true.
fn resume_string_like(
    sc: &mut StyleContext<'_>,
    quote: i32,
    triple: bool,
    allow_interp: bool,
    full_highlight: bool,
) {
    let style_prev = sc.state;
    // The reference re-enters this routine through a tail call whenever the
    // character after an interpolation must be re-examined; a loop is the
    // same recursion.
    loop {
        let mut checkcurrent = false;

        // Escape characters
        if sc.ch == i32::from(b'\\') {
            if sc.ch_next == quote
                || sc.ch_next == i32::from(b'\\')
                || sc.ch_next == i32::from(b'$')
            {
                sc.forward();
            }
        } else if allow_interp && sc.ch == i32::from(b'$') {
            // If the interpolation is only of a variable, do not change state
            if sc.ch_next == i32::from(b'(') {
                if full_highlight {
                    sc.set_state(SCE_JULIA_STRINGINTERP);
                } else {
                    sc.forward_set_state(SCE_JULIA_STRINGINTERP);
                }
                scan_paren_interpolation(sc);
                sc.forward_set_state(style_prev);

                checkcurrent = true;
            } else if full_highlight && is_identifier_first_character(sc.ch_next) {
                sc.set_state(SCE_JULIA_STRINGINTERP);
                sc.forward();
                sc.forward();
                while sc.more() {
                    if !is_identifier_character(sc.ch) {
                        break;
                    }
                    sc.forward();
                }
                sc.set_state(style_prev);

                checkcurrent = true;
            }

            if checkcurrent {
                // Check that the current character is not a special char,
                // otherwise it will be skipped
                continue;
            }
        } else if sc.ch == quote {
            if triple {
                if sc.ch_next == quote && sc.get_relative_character(2) == quote {
                    // Move to the end of the triple quotes
                    let next_index = sc.current_pos + 2;
                    while next_index > sc.current_pos && sc.more() {
                        sc.forward();
                    }
                    sc.forward_set_state(SCE_JULIA_DEFAULT);
                }
            } else {
                sc.forward_set_state(SCE_JULIA_DEFAULT);
            }
        }
        break;
    }
}

/// `resumeCommand`.
fn resume_command(sc: &mut StyleContext<'_>, triple: bool, allow_interp: bool) {
    resume_string_like(sc, i32::from(b'`'), triple, allow_interp, true);
}

/// `resumeString`.
fn resume_string(sc: &mut StyleContext<'_>, triple: bool, allow_interp: bool) {
    resume_string_like(sc, i32::from(b'"'), triple, allow_interp, true);
}

/// `resumeNumber`.
fn resume_number(sc: &mut StyleContext<'_>, base: i32, with_dot: &mut bool, lexerror: bool) {
    if is_number_expon(sc.ch, base) {
        if is_a_digit_in_base(sc.ch_next, 10)
            || sc.ch_next == i32::from(b'+')
            || sc.ch_next == i32::from(b'-')
        {
            sc.forward();
            // Capture all digits
            scan_digits(sc, 10, false);
            sc.forward();
        }
        sc.set_state(SCE_JULIA_DEFAULT);
    } else if sc.ch == i32::from(b'.') && sc.ch_next == i32::from(b'.') {
        // Interval operator `..`
        sc.set_state(SCE_JULIA_OPERATOR);
        sc.forward();
        sc.forward_set_state(SCE_JULIA_DEFAULT);
    } else if sc.ch == i32::from(b'.') && !*with_dot {
        *with_dot = true;
        scan_digits(sc, base, true);
    } else if is_a_digit_in_base(sc.ch, base) || sc.ch == i32::from(b'_') {
        scan_digits(sc, base, true);
    } else if is_a_digit_in_base(sc.ch, 10) && !is_a_digit_in_base(sc.ch, base) {
        if lexerror {
            sc.change_state(SCE_JULIA_LEXERROR);
        }
        scan_digits(sc, 10, false);
        sc.forward_set_state(SCE_JULIA_DEFAULT);
    } else {
        sc.set_state(SCE_JULIA_DEFAULT);
    }
}

/// `resumeOperator`.
fn resume_operator(sc: &mut StyleContext<'_>) {
    if sc.ch_next == i32::from(b':')
        && (sc.ch == i32::from(b':')
            || sc.ch == i32::from(b'<')
            || (sc.ch == i32::from(b'>')
                && (sc.ch_prev != i32::from(b'-') && sc.ch_prev != i32::from(b'='))))
    {
        // Case `:a=>:b`
        sc.forward();
        sc.forward_set_state(SCE_JULIA_DEFAULT);
    } else if sc.ch == i32::from(b':') {
        // Case `foo(:baz,:baz)` or `:one+:two`
        // Let the default case switch decide if it is a symbol
        sc.set_state(SCE_JULIA_DEFAULT);
    } else if sc.ch == i32::from(b'\'') {
        sc.set_state(SCE_JULIA_DEFAULT);
    } else if (sc.ch == i32::from(b'.') && sc.ch_prev != i32::from(b'.'))
        || is_identifier_first_character(sc.ch)
        || (!(sc.ch_prev == i32::from(b'.') && is_operator_first_character(sc.ch))
            && !is_operator_character(sc.ch))
    {
        sc.set_state(SCE_JULIA_DEFAULT);
    }
}

/// The Julia lexer (`LexerJulia`).
pub struct LexerJulia {
    keywords: WordList,
    identifiers2: WordList,
    identifiers3: WordList,
    identifiers4: WordList,
    options: OptionsJulia,
    option_set: OptionSet<OptionsJulia>,
}

impl Default for LexerJulia {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerJulia {
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            identifiers2: WordList::new(false),
            identifiers3: WordList::new(false),
            identifiers4: WordList::new(false),
            options: OptionsJulia::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerJulia::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        // use the line state of each line to store block/multiline states
        let cur_line = styler.get_line(start_pos as SciPosition);
        // Default is false for everything and 0 counters.
        let line_state = if cur_line > 0 {
            styler.get_line_state(cur_line - 1)
        } else {
            0
        };

        let mut transpose = line_state & 0x01 != 0; // 1 bit to know if ' is allowed to mean transpose
        let mut istripledocstring = (line_state >> 1) & 0x01 != 0; // 1 bit to know if we are in a triple doublequotes string
        let mut triple_backtick = (line_state >> 2) & 0x01 != 0; // 1 bit to know if we are in a triple backtick command
        let mut israwstring = (line_state >> 3) & 0x01 != 0; // 1 bit to know if we are in a raw string
        let mut indexing_level = (line_state >> 4) & 0x0F; // 4 bits of bracket nesting counter
        let mut list_comprehension = (line_state >> 8) & 0x0F; // 4 bits of parenthesis nesting counter
        let mut comment_depth = (line_state >> 12) & 0x0F; // 4 bits of nested comment counter

        // base for parsing number
        let mut base: i32 = 10;
        // number has a float dot ?
        let mut with_dot = false;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // check for end of states
            match sc.state {
                SCE_JULIA_BRACKET => {
                    sc.set_state(SCE_JULIA_DEFAULT);
                }
                SCE_JULIA_OPERATOR => {
                    resume_operator(&mut sc);
                }
                SCE_JULIA_TYPEOPERATOR => {
                    sc.set_state(SCE_JULIA_DEFAULT);
                }
                SCE_JULIA_TYPEANNOT => {
                    if !is_identifier_character(sc.ch) {
                        sc.set_state(SCE_JULIA_DEFAULT);
                    }
                }
                SCE_JULIA_IDENTIFIER => {
                    // String literal
                    if sc.ch == i32::from(b'"') {
                        // If the string literal has a prefix, interpolation is disabled
                        israwstring = true;
                        sc.change_state(SCE_JULIA_STRINGLITERAL);
                        sc.set_state(SCE_JULIA_DEFAULT);
                    } else if sc.ch == i32::from(b'`') {
                        // If the string literal has a prefix, interpolation is disabled
                        israwstring = true;
                        sc.change_state(SCE_JULIA_COMMANDLITERAL);
                        sc.set_state(SCE_JULIA_DEFAULT);

                    // Continue if the character is an identifier character
                    } else if !is_identifier_character(sc.ch) {
                        let mut s = [0u8; MAX_JULIA_IDENT_CHARS + 1];
                        sc.get_current(&mut s);
                        let word = c_str(&s);

                        // Treat the keywords differently if we are indexing or not
                        if indexing_level > 0 && check_bounds_indexing(word) {
                            // Inside [], (), `begin` and `end` are numbers not block keywords
                            sc.change_state(SCE_JULIA_NUMBER);
                            transpose = false;
                        } else {
                            if self.keywords.in_list(word) {
                                sc.change_state(SCE_JULIA_KEYWORD1);
                                transpose = false;
                            } else if self.identifiers2.in_list(word) {
                                sc.change_state(SCE_JULIA_KEYWORD2);
                                transpose = false;
                            } else if self.identifiers3.in_list(word) {
                                sc.change_state(SCE_JULIA_KEYWORD3);
                                transpose = false;
                            } else if self.identifiers4.in_list(word) {
                                sc.change_state(SCE_JULIA_KEYWORD4);
                                // These identifiers can be used for variable names also,
                                // so transpose is not forbidden.
                                //transpose = false;
                            }
                        }
                        sc.set_state(SCE_JULIA_DEFAULT);

                        // TODO: recognize begin-end blocks inside list comprehension
                        // b = [(begin n%2; n*2 end) for n in 1:10]
                        // TODO: recognize better comprehension for-if to avoid problem with code-folding
                        // c = [(if isempty(a); missing else first(b) end) for (a, b) in zip(l1, l2)]
                    }
                }
                SCE_JULIA_NUMBER => {
                    resume_number(
                        &mut sc,
                        base,
                        &mut with_dot,
                        self.options.highlight_lexerror,
                    );
                }
                SCE_JULIA_CHAR => {
                    resume_character(&mut sc, self.options.highlight_lexerror);
                }
                SCE_JULIA_DOCSTRING => {
                    resume_string(&mut sc, true, !israwstring);
                    if sc.state == SCE_JULIA_DEFAULT && israwstring {
                        israwstring = false;
                    }
                }
                SCE_JULIA_STRING => {
                    resume_string(&mut sc, false, !israwstring);
                    if sc.state == SCE_JULIA_DEFAULT && israwstring {
                        israwstring = false;
                    }
                }
                SCE_JULIA_COMMAND => {
                    resume_command(&mut sc, triple_backtick, !israwstring);
                }
                SCE_JULIA_MACRO => {
                    if is_a_space(sc.ch) || !is_identifier_character(sc.ch) {
                        sc.set_state(SCE_JULIA_DEFAULT);
                    }
                }
                SCE_JULIA_SYMBOL => {
                    if !is_identifier_character(sc.ch) {
                        sc.set_state(SCE_JULIA_DEFAULT);
                    }
                }
                SCE_JULIA_COMMENT => {
                    if comment_depth > 0 {
                        // end or start of a nested a block comment
                        if sc.ch == i32::from(b'=') && sc.ch_next == i32::from(b'#') {
                            comment_depth -= 1;
                            sc.forward();

                            if comment_depth == 0 {
                                sc.forward_set_state(SCE_JULIA_DEFAULT);
                            }
                        } else if sc.ch == i32::from(b'#') && sc.ch_next == i32::from(b'=') {
                            comment_depth += 1;
                            sc.forward();
                        }
                    } else {
                        // single line comment
                        if sc.at_line_end || sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n')
                        {
                            sc.set_state(SCE_JULIA_DEFAULT);
                            transpose = false;
                        }
                    }
                }
                _ => {}
            }

            // check start of a new state
            if sc.state == SCE_JULIA_DEFAULT {
                if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_JULIA_COMMENT);
                    // increment depth if we are a block comment
                    if sc.ch_next == i32::from(b'=') {
                        comment_depth += 1;
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'!') {
                    sc.set_state(SCE_JULIA_OPERATOR);
                    transpose = false;
                } else if sc.ch == i32::from(b'\'') {
                    if transpose {
                        sc.set_state(SCE_JULIA_OPERATOR);
                    } else {
                        sc.set_state(SCE_JULIA_CHAR);
                    }
                } else if sc.ch == i32::from(b'"') {
                    istripledocstring = sc.ch_next == i32::from(b'"')
                        && sc.get_relative_character(2) == i32::from(b'"');
                    if istripledocstring {
                        sc.set_state(SCE_JULIA_DOCSTRING);
                        // Move to the end of the triple quotes
                        let next_index = sc.current_pos + 2;
                        while next_index > sc.current_pos && sc.more() {
                            sc.forward();
                        }
                    } else {
                        sc.set_state(SCE_JULIA_STRING);
                    }
                } else if sc.ch == i32::from(b'`') {
                    triple_backtick = sc.ch_next == i32::from(b'`')
                        && sc.get_relative_character(2) == i32::from(b'`');
                    sc.set_state(SCE_JULIA_COMMAND);
                    if triple_backtick {
                        // Move to the end of the triple backticks
                        let next_index = sc.current_pos + 2;
                        while next_index > sc.current_pos && sc.more() {
                            sc.forward();
                        }
                    }
                } else if is_a_digit_in_base(sc.ch, 10)
                    || (sc.ch == i32::from(b'.') && is_a_digit_in_base(sc.ch_next, 10))
                {
                    init_number(&mut sc, &mut base, &mut with_dot);
                } else if is_identifier_first_character(sc.ch) {
                    sc.set_state(SCE_JULIA_IDENTIFIER);
                    transpose = true;
                } else if sc.ch == i32::from(b'@') {
                    sc.set_state(SCE_JULIA_MACRO);
                    transpose = false;

                // Several parsing of operators, should keep the order of `if` blocks
                } else if (sc.ch == i32::from(b':')
                    || sc.ch == i32::from(b'<')
                    || sc.ch == i32::from(b'>'))
                    && sc.ch_next == i32::from(b':')
                {
                    sc.set_state(SCE_JULIA_TYPEOPERATOR);
                    sc.forward();
                    // Highlight the next identifier, if option is set
                    if self.options.highlight_typeannotation
                        && is_identifier_first_character(sc.ch_next)
                    {
                        sc.forward_set_state(SCE_JULIA_TYPEANNOT);
                    }
                } else if sc.ch == i32::from(b':') {
                    // TODO: improve detection of range
                    // should be solved with begin-end parsing
                    // `push!(arr, s1 :s2)` and `a[begin :end]
                    if is_identifier_first_character(sc.ch_next)
                        && !is_identifier_character(sc.ch_prev)
                        && sc.ch_prev != i32::from(b')')
                        && sc.ch_prev != i32::from(b']')
                    {
                        sc.set_state(SCE_JULIA_SYMBOL);
                    } else {
                        sc.set_state(SCE_JULIA_OPERATOR);
                    }
                } else if is_julia_paren(sc.ch) {
                    if sc.ch == i32::from(b'[') {
                        list_comprehension += 1;
                        indexing_level += 1;
                    } else if sc.ch == i32::from(b']') && indexing_level > 0 {
                        list_comprehension -= 1;
                        indexing_level -= 1;
                    } else if sc.ch == i32::from(b'(') {
                        list_comprehension += 1;
                    } else if sc.ch == i32::from(b')') && list_comprehension > 0 {
                        list_comprehension -= 1;
                    }

                    transpose = sc.ch == i32::from(b')')
                        || sc.ch == i32::from(b']')
                        || sc.ch == i32::from(b'}');
                    sc.set_state(SCE_JULIA_BRACKET);
                } else if is_operator_first_character(sc.ch) {
                    transpose = false;
                    sc.set_state(SCE_JULIA_OPERATOR);
                } else {
                    transpose = false;
                }
            }

            // update the line information (used for line-by-line lexing and folding)
            if sc.at_line_end {
                // set the line state to the current state
                let cur_line = sc.styler.get_line(sc.current_pos as SciPosition);

                let line_state = i32::from(transpose)
                    | (i32::from(istripledocstring) << 1)
                    | (i32::from(triple_backtick) << 2)
                    | (i32::from(israwstring) << 3)
                    | ((indexing_level & 0x0F) << 4)
                    | ((list_comprehension & 0x0F) << 8)
                    | ((comment_depth & 0x0F) << 12);
                sc.styler.set_line_state(cur_line, line_state);
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `LexerJulia::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as SciPositionU + length as SciPositionU;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        let mut line_state = 0;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
            line_state = styler.get_line_state(line_current - 1);
        }

        // level of nested brackets
        let mut indexing_level = (line_state >> 4) & 0x0F; // 4 bits of bracket nesting counter
        // level of nested parenthesis or brackets
        let mut list_comprehension = (line_state >> 8) & 0x0F; // 4 bits of parenthesis nesting counter

        let mut line_start_next = styler.line_start(line_current + 1);
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_prev = i32::from(styler.style_at(start_pos as SciPosition - 1));
        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        // The reference initialises `style` with initStyle but overwrites it
        // at the top of the loop before any read.
        let mut style;
        let mut word = [0u8; 100];
        let mut wordlen = 0usize;

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i as SciPosition + 1, 0);
            style = style_next;
            style_next = i32::from(styler.style_at(i as SciPosition + 1));
            let at_eol = i == (line_start_next as SciPositionU - 1);

            // a start/end of comment block
            if self.options.fold_comment && style == SCE_JULIA_COMMENT {
                // start of block comment
                if ch == b'#' && ch_next == b'=' {
                    level_next += 1;
                }
                // end of block comment
                if ch == b'=' && ch_next == b'#' && level_next > 0 {
                    level_next -= 1;
                }
            }

            // Syntax based folding, accounts for list comprehension
            if self.options.fold_syntax_based {
                // list comprehension allow `for`, `if` and `begin` without `end`
                if style == SCE_JULIA_BRACKET {
                    if ch == b'[' {
                        list_comprehension += 1;
                        indexing_level += 1;
                        level_next += 1;
                    } else if ch == b']' {
                        list_comprehension -= 1;
                        indexing_level -= 1;
                        level_next -= 1;
                    } else if ch == b'(' {
                        list_comprehension += 1;
                        level_next += 1;
                    } else if ch == b')' {
                        list_comprehension -= 1;
                        level_next -= 1;
                    }
                    // check non-negative
                    if indexing_level < 0 {
                        indexing_level = 0;
                    }
                    if list_comprehension < 0 {
                        list_comprehension = 0;
                    }
                }

                // keyword
                if style == SCE_JULIA_KEYWORD1 {
                    word[wordlen] = ch;
                    wordlen += 1;
                    if wordlen == 100 {
                        // prevent overflow
                        word[0] = 0;
                        wordlen = 1;
                    }
                    if style_next != SCE_JULIA_KEYWORD1 {
                        let word_len = wordlen;
                        word[wordlen] = 0;
                        wordlen = 0;
                        if list_comprehension <= 0 && indexing_level <= 0 {
                            level_next += check_keyword_fold_point(&word[..word_len]);
                        }
                    }
                }
            }

            // Docstring
            if self.options.fold_docstring {
                if style_prev != SCE_JULIA_DOCSTRING && style == SCE_JULIA_DOCSTRING {
                    level_next += 1;
                } else if style == SCE_JULIA_DOCSTRING && style_next != SCE_JULIA_DOCSTRING {
                    level_next -= 1;
                }
            }

            // check non-negative level
            if level_next < 0 {
                level_next = 0;
            }

            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            style_prev = style;

            if at_eol || i == end_pos - 1 {
                let level_use = level_current;
                let mut lev = level_use | level_next << 16;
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
                if at_eol && i == (styler.length() as SciPositionU).wrapping_sub(1) {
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
        styler.flush();
    }
}

/// The NUL-terminated prefix of a fixed-size C buffer.
fn c_str(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

impl Lexer5 for LexerJulia {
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
            1 => Some(&mut self.identifiers2),
            2 => Some(&mut self.identifiers3),
            3 => Some(&mut self.identifiers4),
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.name.to_string())
            .unwrap_or_default()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.tags.to_string())
            .unwrap_or_default()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.description.to_string())
            .unwrap_or_default()
    }

    fn get_name(&mut self) -> String {
        "julia".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_JULIA
    }
}

/// Module descriptor for the `julia` lexer.
pub static LM_JULIA: LexerModule = LexerModule {
    language: SCLEX_JULIA,
    language_name: "julia",
    word_list_descriptions: Some(JULIA_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerJulia::new()),
};
