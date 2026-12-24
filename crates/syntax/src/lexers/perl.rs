//! Lexer for Perl.
//!
//! Port of Lexilla's `lexers/LexPerl.cxx`: keywords, bareword disambiguation,
//! scalars/arrays/hashes/symbol tables, numbers (incl. vectors, hex floats,
//! octal/binary with invalid detection), quote-like operators (`q qq qw qx
//! qr m s tr y`), regexes with modifier tails, here-docs (incl. indented
//! `<<~`), POD blocks with verbatim paragraphs and headings, formats, sub
//! prototypes, `__DATA__`/`__END__` sections, interpolated variable segments,
//! and POD/package/comment/heredoc folding.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::len_zero,
    clippy::identity_op,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

use crate::alloc_compat::*;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_digit_in_base, is_a_space, is_a_space_or_tab,
    is_ascii_char, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPositionU;
use crate::lex_accessor::{
    FOLD_LEVEL_SHIFT, LexAccessor, SciPosition, fold_level_flags, fold_level_start,
};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const HERE_DELIM_MAX: usize = 256; // maximum length of HERE doc delimiter
const HERE_DELIM_CHAR_MAX: usize = 4; // maximum number of bytes appended to the delimiter per character

// order is significant: 1-3 cannot have a dot
const PERLNUM_BINARY: i32 = 1;
const PERLNUM_OCTAL: i32 = 2;
const PERLNUM_FLOAT_EXP: i32 = 3; // exponent part only
const PERLNUM_HEX: i32 = 4; // may be a hex float
const PERLNUM_DECIMAL: i32 = 5; // 1-5 are numbers; 6-7 are strings
const PERLNUM_VECTOR: i32 = 6;
const PERLNUM_V_VECTOR: i32 = 7;
const PERLNUM_BAD: i32 = 8;

// lookback state for bareword disambiguation:
const BACK_NONE: i32 = 0; // whitespace/comments are insignificant
const BACK_OPERATOR: i32 = 1; // operators are needed for disambiguation
const BACK_KEYWORD: i32 = 2; // keywords are needed for disambiguation

// states for subroutine prototype scan:
const SUB_BEGIN: i32 = 0;
const SUB_HAS_PROTO: i32 = 1; // only 'prototype' attribute allows prototypes
const SUB_HAS_ATTRIB: i32 = 2; // other attributes can exist leftward
const SUB_HAS_MODULE: i32 = 3; // sub name can have a ::identifier part
const SUB_HAS_SUB: i32 = 4; // 'sub' (or 'method') keyword

// all interpolated styles are different from their parent styles by a constant difference
// we also assume SCE_PL_STRING_VAR is the interpolated style with the smallest value
const INTERPOLATE_SHIFT: i32 = SCE_PL_STRING_VAR - SCE_PL_STRING;

fn is_perl_keyword(
    start: SciPositionU,
    end: SciPositionU,
    keywords: &WordList,
    styler: &mut LexAccessor<'_>,
) -> bool {
    // old-style keyword matcher; needed because GetCurrent() needs
    // current segment to be committed, but we may abandon early...
    const MAX_KEYWORD_LEN: SciPositionU = 30;
    let len = (end - start).min(MAX_KEYWORD_LEN);
    let mut s = Vec::with_capacity(len + 1);
    for pos in (start..).take(len) {
        s.push(styler.char_at(pos as SciPosition));
    }
    keywords.in_list(&s)
}

fn disambiguate_bareword(
    styler: &mut LexAccessor<'_>,
    bk: SciPositionU,
    fw: SciPositionU,
    back_flag: i32,
    back_pos: SciPositionU,
    end_pos: SciPositionU,
) -> i32 {
    // identifiers are recognized by Perl as barewords under some
    // conditions, the following attempts to do the disambiguation
    // by looking backward and forward; result in 2 LSB
    let mut result = 0;
    let mut moreback = false; // true if passed newline/comments
    let mut brace = false; // true if opening brace found
    // if BACK_NONE, neither operator nor keyword, so skip test
    if back_flag == BACK_NONE {
        return result;
    }
    // first look backwards past whitespace/comments to set EOL flag
    // (some disambiguation patterns must be on a single line)
    if back_pos <= styler.line_start(styler.get_line(bk as SciPosition)) as SciPositionU {
        moreback = true;
    }
    // look backwards at last significant lexed item for disambiguation
    let bk = back_pos - 1;
    let ch = styler.safe_get_char_at(bk as SciPosition, b' ') as i32;
    if ch == i32::from(b'{') && !moreback {
        // {bareword: possible variable spec
        brace = true;
    } else if (ch == i32::from(b'&')
        && styler.safe_get_char_at(bk as SciPosition - 1, b' ') != b'&')
        // &bareword: subroutine call
        || styler.matches(bk as SciPosition - 1, b"->")
        // ->bareword: part of variable spec
        || styler.matches(bk as SciPosition - 1, b"::")
        // ::bareword: part of module spec
        || styler.matches(bk as SciPosition - 2, b"sub")
        || styler.matches(bk as SciPosition - 5, b"method")
    {
        // 'sub' or 'method' bareword: subroutine declaration
        // (implied BACK_KEYWORD, no keywords end in 'sub'!)
        result |= 1;
    }
    // next, scan forward after word past tab/spaces only;
    // if ch isn't one of '[{(,' we can skip the test
    if (crate::AnyOf!(
        ch,
        i32::from(b'{'),
        i32::from(b'('),
        i32::from(b'['),
        i32::from(b',')
    )) && fw < end_pos
    {
        let mut fw = fw;
        let mut ch;
        loop {
            ch = styler.safe_get_char_at(fw as SciPosition, b' ') as i32;
            if !is_a_space_or_tab(ch) || fw >= end_pos {
                break;
            }
            fw += 1;
        }
        if (ch == i32::from(b'}') && brace)
            // {bareword}: variable spec
            || styler.matches(fw as SciPosition, b"=>")
        {
            // [{(, bareword=>: hash literal
            result |= 2;
        }
    }
    result
}

fn skip_whitespace_comment(styler: &LexAccessor<'_>, p: &mut SciPositionU) {
    // when backtracking, we need to skip whitespace and comments
    while *p > 0 {
        let style = styler.style_at(*p as SciPosition) as i32;
        if style != SCE_PL_DEFAULT && style != SCE_PL_COMMENTLINE {
            break;
        }
        *p -= 1;
    }
}

fn find_prev_lexeme(styler: &LexAccessor<'_>, bk: &mut SciPositionU, style: &mut i32) -> i32 {
    // scan backward past whitespace and comments to find a lexeme
    skip_whitespace_comment(styler, bk);
    if *bk == 0 {
        return 0;
    }
    let mut sz = 1;
    *style = styler.style_at(*bk as SciPosition) as i32;
    while *bk > 0 {
        // find extent of lexeme
        if styler.style_at((*bk - 1) as SciPosition) as i32 == *style {
            *bk -= 1;
            sz += 1;
        } else {
            break;
        }
    }
    sz
}

fn style_before_brace_pair(styler: &mut LexAccessor<'_>, bk: SciPositionU) -> i32 {
    // backtrack to find open '{' corresponding to a '}', balanced
    // return significant style to be tested for '/' disambiguation
    let mut brace_count = 1;
    let mut bk = bk;
    if bk == 0 {
        return SCE_PL_DEFAULT;
    }
    loop {
        bk -= 1;
        if bk == 0 {
            break;
        }
        if styler.style_at(bk as SciPosition) as i32 == SCE_PL_OPERATOR {
            let bkch = styler.safe_get_char_at(bk as SciPosition, b' ') as i32;
            if bkch == i32::from(b';') {
                // early out
                break;
            } else if bkch == i32::from(b'}') {
                brace_count += 1;
            } else if bkch == i32::from(b'{') {
                brace_count -= 1;
                if brace_count == 0 {
                    break;
                }
            }
        }
    }
    if bk > 0 && brace_count == 0 {
        // balanced { found, bk > 0, skip more whitespace/comments
        bk -= 1;
        skip_whitespace_comment(styler, &mut bk);
        return styler.style_at(bk as SciPosition) as i32;
    }
    SCE_PL_DEFAULT
}

fn style_check_identifier(styler: &mut LexAccessor<'_>, bk: SciPositionU) -> i32 {
    // backtrack to classify sub-styles of identifier under test
    // return sub-style to be tested for '/' disambiguation
    let mut bk = bk;
    if styler.safe_get_char_at(bk as SciPosition, b' ') == b'>' {
        // inputsymbol, like <foo>
        return 1;
    }
    // backtrack to check for possible "->" or "::" before identifier
    while bk > 0 && styler.style_at(bk as SciPosition) as i32 == SCE_PL_IDENTIFIER {
        bk -= 1;
    }
    while bk > 0 {
        let bkstyle = styler.style_at(bk as SciPosition) as i32;
        if bkstyle == SCE_PL_DEFAULT || bkstyle == SCE_PL_COMMENTLINE {
            // skip whitespace, comments
        } else if bkstyle == SCE_PL_OPERATOR {
            // test for "->" and "::"
            if styler.matches(bk as SciPosition - 1, b"->")
                || styler.matches(bk as SciPosition - 1, b"::")
            {
                return 2;
            }
        } else {
            return 3; // bare identifier
        }
        bk -= 1;
    }
    0
}

fn pod_line_scan(
    styler: &mut LexAccessor<'_>,
    pos: &mut SciPositionU,
    end_pos: SciPositionU,
) -> i32 {
    // forward scan the current line to classify line for POD style
    let mut state: i32 = -1;
    while *pos < end_pos {
        let ch = styler.safe_get_char_at(*pos as SciPosition, b' ') as i32;
        if ch == i32::from(b'\n') || ch == i32::from(b'\r') {
            if ch == i32::from(b'\r')
                && styler.safe_get_char_at(*pos as SciPosition + 1, b' ') == b'\n'
            {
                *pos += 1;
            }
            break;
        }
        if is_a_space_or_tab(ch) {
            // whitespace, take note
            if state == -1 {
                state = SCE_PL_DEFAULT;
            }
        } else if state == SCE_PL_DEFAULT {
            // verbatim POD line
            state = SCE_PL_POD_VERB;
        } else if state != SCE_PL_POD_VERB {
            // regular POD line
            state = SCE_PL_POD;
        }
        *pos += 1;
    }
    if state == -1 {
        state = SCE_PL_DEFAULT;
    }
    state
}

fn style_check_sub_prototype(styler: &mut LexAccessor<'_>, bk: SciPositionU) -> bool {
    // backtrack to identify if we're starting a subroutine prototype
    // we also need to ignore whitespace/comments, format is like:
    //     sub abc::pqr :const :prototype(...)
    // lexemes are tested in pairs, e.g. '::'+'pqr', ':'+'const', etc.
    // and a state machine generates legal subroutine syntax matches
    styler.flush();
    let mut state = SUB_BEGIN;
    let mut bk = bk;
    loop {
        // find two lexemes, lexeme 2 follows lexeme 1
        let mut style2 = SCE_PL_DEFAULT;
        let mut pos2 = bk;
        let len2 = find_prev_lexeme(styler, &mut pos2, &mut style2);
        let mut style1 = SCE_PL_DEFAULT;
        let mut pos1 = pos2.saturating_sub(1);
        let len1 = find_prev_lexeme(styler, &mut pos1, &mut style1);
        if len1 == 0 || len2 == 0 {
            // lexeme pair must exist
            break;
        }

        // match parts of syntax, if invalid subroutine syntax, break off
        if style1 == SCE_PL_OPERATOR
            && len1 == 1
            && styler.safe_get_char_at(pos1 as SciPosition, b' ') == b':'
        {
            // ':'
            if style2 == SCE_PL_IDENTIFIER || style2 == SCE_PL_WORD {
                if len2 == 9 && styler.matches(pos2 as SciPosition, b"prototype") {
                    // ':' 'prototype'
                    if state == SUB_BEGIN {
                        state = SUB_HAS_PROTO;
                    } else {
                        break;
                    }
                } else {
                    // ':' <attribute>
                    if state == SUB_HAS_PROTO || state == SUB_HAS_ATTRIB {
                        state = SUB_HAS_ATTRIB;
                    } else {
                        break;
                    }
                }
            } else {
                break;
            }
        } else if style1 == SCE_PL_OPERATOR
            && len1 == 2
            && styler.matches(pos1 as SciPosition, b"::")
        {
            // '::'
            if style2 == SCE_PL_IDENTIFIER {
                // '::' <identifier>
                state = SUB_HAS_MODULE;
            } else {
                break;
            }
        } else if (style1 == SCE_PL_WORD || style1 == SCE_PL_IDENTIFIER)
            && ((len1 == 3 && styler.matches(pos1 as SciPosition, b"sub"))
                // 'sub'
                || (len1 == 6 && styler.matches(pos1 as SciPosition, b"method")))
        // or 'method
        {
            if style2 == SCE_PL_IDENTIFIER {
                // ('sub' | 'method') <identifier>
                state = SUB_HAS_SUB;
            } else {
                break;
            }
        } else {
            break;
        }
        bk = pos1; // set position for finding next lexeme pair
        bk = bk.saturating_sub(1);
        if state == SUB_HAS_SUB {
            break;
        }
    }
    state == SUB_HAS_SUB
}

fn actual_num_style(number_style: i32) -> i32 {
    if number_style == PERLNUM_VECTOR || number_style == PERLNUM_V_VECTOR {
        return SCE_PL_STRING;
    }
    if number_style == PERLNUM_BAD {
        return SCE_PL_ERROR;
    }
    SCE_PL_NUMBER
}

fn opposite(ch: i32) -> i32 {
    if ch == i32::from(b'(') {
        return i32::from(b')');
    }
    if ch == i32::from(b'[') {
        return i32::from(b']');
    }
    if ch == i32::from(b'{') {
        return i32::from(b'}');
    }
    if ch == i32::from(b'<') {
        return i32::from(b'>');
    }
    ch
}

fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = styler.style_at(i) as i32;
        if ch == b'#' && style == SCE_PL_COMMENTLINE {
            return true;
        }
        if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
        i += 1;
    }
    false
}

fn is_package_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let style = styler.style_at(pos) as i32;
    style == SCE_PL_WORD && styler.matches(pos, b"package")
}

fn pod_heading_level(pos: SciPosition, styler: &mut LexAccessor<'_>) -> i32 {
    let lvl = styler.safe_get_char_at(pos + 5, b' ') as i32;
    if (b'1' as i32) <= lvl && lvl <= (b'4' as i32) {
        return lvl - i32::from(b'0');
    }
    0
}

/// Options used for LexerPerl (`OptionsPerl`).
#[derive(Clone, Copy)]
struct OptionsPerl {
    fold: bool,
    fold_comment: bool,
    fold_compact: bool,
    /// Custom folding of POD and packages.
    fold_pod: bool, // fold.perl.pod
    fold_package: bool, // fold.perl.package
    fold_comment_explicit: bool,
    fold_at_else: bool,
}

impl Default for OptionsPerl {
    fn default() -> Self {
        Self {
            fold: false,
            fold_comment: false,
            fold_compact: true,
            fold_pod: true,
            fold_package: true,
            fold_comment_explicit: true,
            fold_at_else: false,
        }
    }
}

const PERL_WORD_LIST_DESC: [&str; 1] = ["Keywords"];

fn make_option_set() -> OptionSet<OptionsPerl> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.perl.pod",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold_pod, v),
        "Set to 0 to disable folding Pod blocks when using the Perl lexer.",
    );
    os.define_property_bool(
        "fold.perl.package",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold_package, v),
        "Set to 0 to disable folding packages when using the Perl lexer.",
    );
    os.define_property_bool(
        "fold.perl.comment.explicit",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold_comment_explicit, v),
        "Set to 0 to disable explicit folding.",
    );
    os.define_property_bool(
        "fold.perl.at.else",
        |o: &mut OptionsPerl, v| set_option_value_bool(&mut o.fold_at_else, v),
        "This option enables Perl folding on a \"} else {\" line of an if statement.",
    );
    os.define_word_list_sets(&PERL_WORD_LIST_DESC);
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_PL_DEFAULT",
        tags: "default",
        description: "white space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_PL_ERROR",
        tags: "error",
        description: "error",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_PL_COMMENTLINE",
        tags: "comment line",
        description: "comment",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_PL_POD",
        tags: "data",
        description: "pod: = at beginning of line",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_PL_NUMBER",
        tags: "literal numeric",
        description: "number",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_PL_WORD",
        tags: "keyword",
        description: "keyword",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_PL_STRING",
        tags: "literal string interpolated",
        description: "double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_PL_CHARACTER",
        tags: "literal string",
        description: "single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_PL_PUNCTUATION",
        tags: "operator",
        description: "symbols / punctuation. currently not used",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_PL_PREPROCESSOR",
        tags: "preprocessor unused",
        description: "preprocessor. currently not used",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_PL_OPERATOR",
        tags: "operator",
        description: "operators",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_PL_IDENTIFIER",
        tags: "identifier",
        description: "identifiers (functions, etc.)",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_PL_SCALAR",
        tags: "identifier",
        description: "scalars: $var",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_PL_ARRAY",
        tags: "identifier",
        description: "array: @var",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_PL_HASH",
        tags: "identifier",
        description: "hash: %var",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_PL_SYMBOLTABLE",
        tags: "identifier",
        description: "symbol table: *var",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_PL_VARIABLE_INDEXER",
        tags: "identifier unused",
        description: "sce_pl_variable_indexer allocated but unused",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_PL_REGEX",
        tags: "literal regex",
        description: "regex: /re/ or m{re}",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_PL_REGSUBST",
        tags: "literal regex",
        description: "substitution: s/re/ore/",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_PL_LONGQUOTE",
        tags: "literal string",
        description: "long quote (qq, qr, qw, qx) -- obsolete: replaced by qq, qx, qr, qw",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_PL_BACKTICKS",
        tags: "literal string interpolated",
        description: "back ticks",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_PL_DATASECTION",
        tags: "data",
        description: "data section: __data__ or __end__ at beginning of line",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_PL_HERE_DELIM",
        tags: "here-doc literal string",
        description: "here-doc (delimiter)",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_PL_HERE_Q",
        tags: "here-doc literal string",
        description: "here-doc (single quoted, q)",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_PL_HERE_QQ",
        tags: "here-doc literal string interpolated",
        description: "here-doc (double quoted, qq)",
    },
    crate::character_category::LexicalClass {
        value: 25,
        name: "SCE_PL_HERE_QX",
        tags: "here-doc literal interpolated",
        description: "here-doc (back ticks, qx)",
    },
    crate::character_category::LexicalClass {
        value: 26,
        name: "SCE_PL_STRING_Q",
        tags: "literal string",
        description: "single quoted string, generic",
    },
    crate::character_category::LexicalClass {
        value: 27,
        name: "SCE_PL_STRING_QQ",
        tags: "literal string interpolated",
        description: "qq = double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 28,
        name: "SCE_PL_STRING_QX",
        tags: "literal string interpolated",
        description: "qx = back ticks",
    },
    crate::character_category::LexicalClass {
        value: 29,
        name: "SCE_PL_STRING_QR",
        tags: "literal regex",
        description: "qr = regex",
    },
    crate::character_category::LexicalClass {
        value: 30,
        name: "SCE_PL_STRING_QW",
        tags: "literal string interpolated",
        description: "qw = array",
    },
    crate::character_category::LexicalClass {
        value: 31,
        name: "SCE_PL_POD_VERB",
        tags: "data",
        description: "pod: verbatim paragraphs",
    },
    crate::character_category::LexicalClass {
        value: 32,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 33,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 34,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 35,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 36,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 37,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 38,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 39,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 40,
        name: "SCE_PL_SUB_PROTOTYPE",
        tags: "identifier",
        description: "subroutine prototype",
    },
    crate::character_category::LexicalClass {
        value: 41,
        name: "SCE_PL_FORMAT_IDENT",
        tags: "identifier",
        description: "format identifier",
    },
    crate::character_category::LexicalClass {
        value: 42,
        name: "SCE_PL_FORMAT",
        tags: "literal string",
        description: "format body",
    },
    crate::character_category::LexicalClass {
        value: 43,
        name: "SCE_PL_STRING_VAR",
        tags: "identifier interpolated",
        description: "double quoted string (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 44,
        name: "SCE_PL_XLAT",
        tags: "literal string",
        description: "translation: tr{}{} y{}{}",
    },
    crate::character_category::LexicalClass {
        value: 45,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 46,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 47,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 48,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 49,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 50,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 51,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 52,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 53,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 54,
        name: "SCE_PL_REGEX_VAR",
        tags: "identifier interpolated",
        description: "regex: /re/ or m{re} (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 55,
        name: "SCE_PL_REGSUBST_VAR",
        tags: "identifier interpolated",
        description: "substitution: s/re/ore/ (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 56,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 57,
        name: "SCE_PL_BACKTICKS_VAR",
        tags: "identifier interpolated",
        description: "back ticks (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 58,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 59,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 60,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 61,
        name: "SCE_PL_HERE_QQ_VAR",
        tags: "identifier interpolated",
        description: "here-doc (double quoted, qq) (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 62,
        name: "SCE_PL_HERE_QX_VAR",
        tags: "identifier interpolated",
        description: "here-doc (back ticks, qx) (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 63,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 64,
        name: "SCE_PL_STRING_QQ_VAR",
        tags: "identifier interpolated",
        description: "qq = double quoted string (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 65,
        name: "SCE_PL_STRING_QX_VAR",
        tags: "identifier interpolated",
        description: "qx = back ticks (interpolated variable)",
    },
    crate::character_category::LexicalClass {
        value: 66,
        name: "SCE_PL_STRING_QR_VAR",
        tags: "identifier interpolated",
        description: "qr = regex (interpolated variable)",
    },
];

/// Class to manage HERE doc sequence (`HereDocCls`).
#[derive(Default)]
struct HereDocCls {
    /// 0: '<<' encountered
    /// 1: collect the delimiter
    /// 2: here doc text (lines after the delimiter)
    state: i32,
    /// the char after '<<'
    quote: i32,
    /// true if quote in ('\'','"','`')
    quoted: bool,
    /// true if '<<~' requested to strip leading whitespace
    strip_indent: bool,
    /// strlen(Delimiter)
    delimiter_length: usize,
    /// the delimiter
    delimiter: Vec<u8>,
}

impl HereDocCls {
    fn append(&mut self, ch: i32) {
        self.delimiter.push(ch as u8);
        self.delimiter_length += 1;
    }
}

/// Class to manage quote pairs (`QuoteCls`).
#[derive(Clone, Copy)]
struct QuoteCls {
    rep: i32,
    count: i32,
    up: i32,
    down: i32,
}

impl Default for QuoteCls {
    fn default() -> Self {
        Self::new(1)
    }
}

impl QuoteCls {
    fn new(r: i32) -> Self {
        Self {
            rep: r,
            count: 0,
            up: 0,
            down: 0,
        }
    }

    fn open(&mut self, u: i32) {
        self.count += 1;
        self.up = u;
        self.down = opposite(self.up);
    }
}

/// The Perl lexer (`LexerPerl`).
pub struct LexerPerl {
    set_word_start: CharacterSet,
    set_word: CharacterSet,
    set_special_var: CharacterSet,
    set_control_var: CharacterSet,
    keywords: WordList,
    options: OptionsPerl,
    option_set: OptionSet<OptionsPerl>,
}

impl Default for LexerPerl {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPerl {
    /// Create the `perl` lexer.
    pub fn new() -> Self {
        Self {
            set_word_start: CharacterSet::new(SetBase::Alpha, "_", true),
            set_word: CharacterSet::new(SetBase::AlphaNum, "_", true),
            set_special_var: CharacterSet::from_str("\"$;<>&`'+,./\\%:=~!?@[]"),
            set_control_var: CharacterSet::from_str("ACDEFHILMNOPRSTVWX"),
            keywords: WordList::new(false),
            options: OptionsPerl::default(),
            option_set: make_option_set(),
        }
    }

    fn input_symbol_scan(&self, sc: &mut StyleContext<'_>) -> i32 {
        // forward scan for matching > on same line; file handles
        let mut s_len: i32 = 0;
        loop {
            s_len += 1;
            let c = sc.get_relative_character(s_len as SciPosition);
            if c == 0 {
                return 0;
            }
            if c == i32::from(b'\r') || c == i32::from(b'\n') {
                return 0;
            }
            if c == i32::from(b'>') {
                if sc.matches(b"<=>") {
                    // '<=>' case
                    return 0;
                }
                return s_len;
            }
        }
    }

    fn interpolate_segment(&self, sc: &mut StyleContext<'_>, mut max_seg: i32, is_pattern: bool) {
        // interpolate a segment (with no active backslashes or delimiters within)
        // switch in or out of an interpolation style or continue current style
        // commit variable patterns if found, trim segment, repeat until done
        while max_seg > 0 {
            let mut is_var = false;
            let mut s_len: i32 = 0;
            if (max_seg > 1) && (sc.ch == i32::from(b'$') || sc.ch == i32::from(b'@')) {
                // $#[$]*word [$@][$]*word (where word or {word} is always present)
                let mut braces = false;
                s_len = 1;
                if sc.ch == i32::from(b'$') && sc.ch_next == i32::from(b'#') {
                    // starts with $#
                    s_len += 1;
                }
                while (max_seg > s_len)
                    && sc.get_relative_character(s_len as SciPosition) == i32::from(b'$')
                {
                    // >0 $ dereference within
                    s_len += 1;
                }
                if (max_seg > s_len)
                    && sc.get_relative_character(s_len as SciPosition) == i32::from(b'{')
                {
                    // { start for {word}
                    s_len += 1;
                    braces = true;
                }
                if max_seg > s_len {
                    let c = sc.get_relative_character(s_len as SciPosition);
                    if self.set_word_start.contains(c) {
                        // word (various)
                        s_len += 1;
                        is_var = true;
                        while max_seg > s_len {
                            if !self
                                .set_word
                                .contains(sc.get_relative_character(s_len as SciPosition))
                            {
                                break;
                            }
                            s_len += 1;
                        }
                    } else if braces && is_a_digit(c) && (s_len == 2) {
                        // digit for ${digit}
                        s_len += 1;
                        is_var = true;
                    }
                }
                if braces {
                    if (max_seg > s_len)
                        && sc.get_relative_character(s_len as SciPosition) == i32::from(b'}')
                    {
                        // } end for {word}
                        s_len += 1;
                    } else {
                        is_var = false;
                    }
                }
            }
            if !is_var && (max_seg > 1) {
                // $- or @-specific variable patterns
                let c = sc.ch_next;
                if sc.ch == i32::from(b'$') {
                    s_len = 1;
                    if is_a_digit(c) {
                        // $[0-9] and slurp trailing digits
                        s_len += 1;
                        is_var = true;
                        while (max_seg > s_len)
                            && is_a_digit(sc.get_relative_character(s_len as SciPosition))
                        {
                            s_len += 1;
                        }
                    } else if self.set_special_var.contains(c) {
                        // $ special variables
                        s_len += 1;
                        is_var = true;
                    } else if !is_pattern
                        && crate::AnyOf!(c, i32::from(b'('), i32::from(b')'), i32::from(b'|'))
                    {
                        // $ additional
                        s_len += 1;
                        is_var = true;
                    } else if c == i32::from(b'^') {
                        // $^A control-char style
                        s_len += 1;
                        if (max_seg > s_len)
                            && self
                                .set_control_var
                                .contains(sc.get_relative_character(s_len as SciPosition))
                        {
                            s_len += 1;
                            is_var = true;
                        }
                    }
                } else if sc.ch == i32::from(b'@') {
                    s_len = 1;
                    if !is_pattern && crate::AnyOf!(c, i32::from(b'+'), i32::from(b'-')) {
                        // @ specials non-pattern
                        s_len += 1;
                        is_var = true;
                    }
                }
            }
            if is_var {
                // commit as interpolated variable or normal character
                if sc.state < SCE_PL_STRING_VAR {
                    sc.set_state(sc.state + INTERPOLATE_SHIFT);
                }
                sc.forward_by(s_len as SciPosition);
                max_seg -= s_len;
            } else {
                if sc.state >= SCE_PL_STRING_VAR {
                    sc.set_state(sc.state - INTERPOLATE_SHIFT);
                }
                sc.forward();
                max_seg -= 1;
            }
        }
        if sc.state >= SCE_PL_STRING_VAR {
            sc.set_state(sc.state - INTERPOLATE_SHIFT);
        }
    }

    fn colourise(
        &mut self,
        start_pos_u: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        // keywords that forces /PATTERN/ at all times; should track vim's behaviour
        let mut re_words = WordList::new(false);
        re_words.set(b"elsif if split while", false);

        // charset classes
        let set_single_char_op = CharacterSet::from_str("rwxoRWXOezsfdlpSbctugkTBMAC");
        // lexing of "%*</" operators is non-trivial; these are missing in the set below
        let set_perl_operator = CharacterSet::from_str("^&\\()-+=|{}[]:;>,?!.~");
        let set_q_delim = CharacterSet::from_str("qrwx");
        let set_modifiers = CharacterSet::new(SetBase::Alpha, "", false);
        let set_prefer_re = CharacterSet::from_str("*/<%");
        // setArray and setHash also accepts chars for special vars like $_,
        // which are then truncated when the next char does not match setVar
        let set_var = CharacterSet::new(SetBase::AlphaNum, "#$_'", true);
        let set_array = CharacterSet::new(SetBase::Alpha, "#$_+-", true);
        let set_hash = CharacterSet::new(SetBase::Alpha, "#$_!^+-", true);
        let set_pod = &set_modifiers;
        let set_non_here_doc = CharacterSet::new(SetBase::Digits, "=$@", false);
        let set_here_doc_delim = CharacterSet::new(SetBase::AlphaNum, "_", false);
        let set_sub_prototype = CharacterSet::from_str("\\[$@%&*+];_ \t");
        let set_repetition = CharacterSet::new(SetBase::Digits, ")\"'", false);
        // for format identifiers
        let set_format_start = CharacterSet::new(SetBase::Alpha, "_=", false);
        let set_format = &set_here_doc_delim;

        let mut here_doc = HereDocCls::default();
        let mut quote = QuoteCls::default();

        // additional state for number lexing
        let mut num_state = PERLNUM_DECIMAL;
        let mut dot_count = 0;

        let mut start_pos = start_pos_u as SciPositionU;
        let end_pos = start_pos + length as SciPositionU;
        let mut init_style = init_style;

        // Backtrack to beginning of style if required...
        // If in a long distance lexical state, backtrack to find quote characters.
        // Includes strings (may be multi-line), numbers (additional state), format
        // bodies, as well as POD sections.
        if init_style == SCE_PL_HERE_Q
            || init_style == SCE_PL_HERE_QQ
            || init_style == SCE_PL_HERE_QX
            || init_style == SCE_PL_FORMAT
            || init_style == SCE_PL_HERE_QQ_VAR
            || init_style == SCE_PL_HERE_QX_VAR
        {
            // backtrack through multiple styles to reach the delimiter start
            let delim = if init_style == SCE_PL_FORMAT {
                SCE_PL_FORMAT_IDENT
            } else {
                SCE_PL_HERE_DELIM
            };
            while (start_pos > 1) && (styler.style_at(start_pos as SciPosition) as i32 != delim) {
                start_pos -= 1;
            }
            start_pos =
                styler.line_start(styler.get_line(start_pos as SciPosition)) as SciPositionU;
            init_style = styler.style_at(start_pos as SciPosition - 1) as i32;
        }
        if init_style == SCE_PL_STRING
            || init_style == SCE_PL_STRING_QQ
            || init_style == SCE_PL_BACKTICKS
            || init_style == SCE_PL_STRING_QX
            || init_style == SCE_PL_REGEX
            || init_style == SCE_PL_STRING_QR
            || init_style == SCE_PL_REGSUBST
            || init_style == SCE_PL_STRING_VAR
            || init_style == SCE_PL_STRING_QQ_VAR
            || init_style == SCE_PL_BACKTICKS_VAR
            || init_style == SCE_PL_STRING_QX_VAR
            || init_style == SCE_PL_REGEX_VAR
            || init_style == SCE_PL_STRING_QR_VAR
            || init_style == SCE_PL_REGSUBST_VAR
        {
            // for interpolation, must backtrack through a mix of two different styles
            let other_style = if init_style >= SCE_PL_STRING_VAR {
                init_style - INTERPOLATE_SHIFT
            } else {
                init_style + INTERPOLATE_SHIFT
            };
            while start_pos > 1 {
                let st = styler.style_at(start_pos as SciPosition - 1) as i32;
                if (st != init_style) && (st != other_style) {
                    break;
                }
                start_pos -= 1;
            }
            init_style = SCE_PL_DEFAULT;
        } else if init_style == SCE_PL_STRING_Q
            || init_style == SCE_PL_STRING_QW
            || init_style == SCE_PL_XLAT
            || init_style == SCE_PL_CHARACTER
            || init_style == SCE_PL_NUMBER
            || init_style == SCE_PL_IDENTIFIER
            || init_style == SCE_PL_ERROR
            || init_style == SCE_PL_SUB_PROTOTYPE
        {
            while (start_pos > 1)
                && (styler.style_at(start_pos as SciPosition - 1) as i32 == init_style)
            {
                start_pos -= 1;
            }
            init_style = SCE_PL_DEFAULT;
        } else if init_style == SCE_PL_POD || init_style == SCE_PL_POD_VERB {
            // POD backtracking finds preceding blank lines and goes back past them
            let mut ln = styler.get_line(start_pos as SciPosition);
            if ln > 0 {
                ln -= 1;
                init_style = styler.style_at(styler.line_start(ln)) as i32;
                if init_style == SCE_PL_POD || init_style == SCE_PL_POD_VERB {
                    while ln > 0 && styler.get_line_state(ln) == SCE_PL_DEFAULT {
                        ln -= 1;
                    }
                }
                ln += 1;
                start_pos = styler.line_start(ln) as SciPositionU;
                init_style = styler.style_at(start_pos as SciPosition - 1) as i32;
            } else {
                start_pos = 0;
                init_style = SCE_PL_DEFAULT;
            }
        }

        // backFlag, backPos are additional state to aid identifier corner cases.
        // Look backwards past whitespace and comments in order to detect either
        // operator or keyword. Later updated as we go along.
        let mut back_flag = BACK_NONE;
        let mut back_pos = start_pos;
        if back_pos > 0 {
            back_pos -= 1;
            skip_whitespace_comment(&styler, &mut back_pos);
            if styler.style_at(back_pos as SciPosition) as i32 == SCE_PL_OPERATOR {
                back_flag = BACK_OPERATOR;
            } else if styler.style_at(back_pos as SciPosition) as i32 == SCE_PL_WORD {
                back_flag = BACK_KEYWORD;
            }
            back_pos += 1;
        }

        let mut sc = StyleContext::new(
            start_pos,
            (end_pos - start_pos) as isize,
            init_style,
            styler,
        );

        while sc.more() {
            // Determine if the current state should terminate.
            match sc.state {
                SCE_PL_OPERATOR => {
                    sc.set_state(SCE_PL_DEFAULT);
                    back_flag = BACK_OPERATOR;
                    back_pos = sc.current_pos;
                }
                SCE_PL_IDENTIFIER => {
                    // identifier, bareword, inputsymbol
                    if (!self.set_word.contains(sc.ch) && sc.ch != i32::from(b'\''))
                        || sc.matches(b"..")
                        || sc.ch_prev == i32::from(b'>')
                    {
                        // end of inputsymbol
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                }
                SCE_PL_WORD => {
                    // keyword, plus special cases
                    if !self.set_word.contains(sc.ch) {
                        let mut s = sc.get_current_string(crate::style_context::Transform::None);
                        s.truncate(99);
                        if s == b"__DATA__" || s == b"__END__" {
                            sc.change_state(SCE_PL_DATASECTION);
                        } else {
                            if s == b"format" {
                                sc.set_state(SCE_PL_FORMAT_IDENT);
                                here_doc.state = 0;
                            } else {
                                sc.set_state(SCE_PL_DEFAULT);
                            }
                            back_flag = BACK_KEYWORD;
                            back_pos = sc.current_pos;
                        }
                    }
                }
                SCE_PL_SCALAR | SCE_PL_ARRAY | SCE_PL_HASH | SCE_PL_SYMBOLTABLE => {
                    if sc.matches2(b':', b':') {
                        // skip ::
                        sc.forward();
                    } else if !set_var.contains(sc.ch) {
                        if sc.length_current() == 1 {
                            // Special variable: $(, $_ etc.
                            sc.forward();
                        }
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                }
                SCE_PL_NUMBER => {
                    // if no early break, number style is terminated at "(go through)"
                    'number: {
                        if sc.ch == i32::from(b'.') {
                            if sc.ch_next == i32::from(b'.') {
                                // double dot is always an operator (go through)
                            } else if num_state <= PERLNUM_FLOAT_EXP {
                                // non-decimal number or float exponent, consume next dot
                                sc.set_state(SCE_PL_OPERATOR);
                                break 'number;
                            } else {
                                // decimal or vectors allows dots
                                dot_count += 1;
                                if num_state == PERLNUM_DECIMAL {
                                    if dot_count <= 1 {
                                        // number with one dot in it
                                        break 'number;
                                    }
                                    if is_a_digit(sc.ch_next) {
                                        // really a vector
                                        num_state = PERLNUM_VECTOR;
                                        break 'number;
                                    }
                                    // number then dot (go through)
                                } else if num_state == PERLNUM_HEX {
                                    if dot_count <= 1 && is_a_digit_in_base(sc.ch_next, 16) {
                                        break 'number; // hex with one dot is a hex float
                                    }
                                    sc.set_state(SCE_PL_OPERATOR);
                                    break 'number;
                                    // hex then dot (go through)
                                } else if is_a_digit(sc.ch_next) {
                                    // vectors
                                    break 'number;
                                }
                                // vector then dot (go through)
                            }
                        } else if sc.ch == i32::from(b'_') {
                            // permissive underscoring for number and vector literals
                            break 'number;
                        } else if num_state == PERLNUM_DECIMAL {
                            if sc.ch == i32::from(b'E') || sc.ch == i32::from(b'e') {
                                // exponent, sign
                                num_state = PERLNUM_FLOAT_EXP;
                                if sc.ch_next == i32::from(b'+') || sc.ch_next == i32::from(b'-') {
                                    sc.forward();
                                }
                                break 'number;
                            } else if is_a_digit(sc.ch) {
                                break 'number;
                            }
                            // number then word (go through)
                        } else if num_state == PERLNUM_HEX {
                            if sc.ch == i32::from(b'P') || sc.ch == i32::from(b'p') {
                                // hex float exponent, sign
                                num_state = PERLNUM_FLOAT_EXP;
                                if sc.ch_next == i32::from(b'+') || sc.ch_next == i32::from(b'-') {
                                    sc.forward();
                                }
                                break 'number;
                            } else if is_a_digit_in_base(sc.ch, 16) {
                                break 'number;
                            }
                            // hex or hex float then word (go through)
                        } else if num_state == PERLNUM_VECTOR || num_state == PERLNUM_V_VECTOR {
                            if is_a_digit(sc.ch) {
                                // vector
                                break 'number;
                            }
                            if self.set_word.contains(sc.ch) && dot_count == 0 {
                                // change to word
                                sc.change_state(SCE_PL_IDENTIFIER);
                                break 'number;
                            }
                            // vector then word (go through)
                        } else if is_a_digit(sc.ch) {
                            if num_state == PERLNUM_FLOAT_EXP {
                                break 'number;
                            } else if num_state == PERLNUM_OCTAL {
                                if sc.ch <= i32::from(b'7') {
                                    break 'number;
                                }
                            } else if num_state == PERLNUM_BINARY {
                                if sc.ch <= i32::from(b'1') {
                                    break 'number;
                                }
                            }
                            // mark invalid octal, binary numbers (go through)
                            num_state = PERLNUM_BAD;
                            break 'number;
                        }
                        // complete current number or vector
                        sc.change_state(actual_num_style(num_state));
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                }
                SCE_PL_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                }
                SCE_PL_HERE_DELIM => {
                    if here_doc.state == 0 {
                        // '<<' encountered
                        let mut delim_ch = sc.ch_next;
                        let mut ws_skip: SciPosition = 0;
                        here_doc.state = 1; // pre-init HERE doc class
                        here_doc.quote = sc.ch_next;
                        here_doc.quoted = false;
                        here_doc.strip_indent = false;
                        here_doc.delimiter_length = 0;
                        here_doc.delimiter.clear();
                        if delim_ch == i32::from(b'~') {
                            // was actually '<<~'
                            sc.forward();
                            here_doc.strip_indent = true;
                            delim_ch = sc.ch_next;
                            here_doc.quote = delim_ch;
                        }
                        if is_a_space_or_tab(delim_ch) {
                            // skip whitespace; legal only for quoted delimiters
                            let mut i = sc.current_pos + 1;
                            while (i < end_pos) && is_a_space_or_tab(delim_ch) {
                                i += 1;
                                delim_ch =
                                    sc.styler.safe_get_char_at(i as SciPosition, b' ') as i32;
                            }
                            ws_skip = i as SciPosition - sc.current_pos as SciPosition - 1;
                        }
                        if delim_ch == i32::from(b'\'')
                            || delim_ch == i32::from(b'"')
                            || delim_ch == i32::from(b'`')
                        {
                            // a quoted here-doc delimiter; skip any whitespace
                            sc.forward_by(ws_skip + 1);
                            here_doc.quote = delim_ch;
                            here_doc.quoted = true;
                        } else if (ws_skip == 0 && set_non_here_doc.contains(sc.ch_next))
                            || ws_skip > 0
                        {
                            // left shift << or <<= operator cases
                            // restore position if operator
                            sc.change_state(SCE_PL_OPERATOR);
                            sc.forward_set_state(SCE_PL_DEFAULT);
                            back_flag = BACK_OPERATOR;
                            back_pos = sc.current_pos;
                            here_doc.state = 0;
                        } else {
                            // specially handle initial '\' for identifier
                            if ws_skip == 0 && here_doc.quote == i32::from(b'\\') {
                                sc.forward();
                            }
                            // an unquoted here-doc delimiter, no special handling
                            // (cannot be prefixed by spaces/tabs), or
                            // symbols terminates; deprecated zero-length delimiter
                        }
                    } else if here_doc.state == 1 {
                        // collect the delimiter
                        back_flag = BACK_NONE;
                        if here_doc.quoted {
                            // a quoted here-doc delimiter
                            if sc.ch == here_doc.quote {
                                // closing quote => end of delimiter
                                sc.forward_set_state(SCE_PL_DEFAULT);
                            } else if !sc.at_line_end {
                                if sc.matches2(b'\\', here_doc.quote as u8) {
                                    // escaped quote
                                    sc.forward();
                                }
                                if sc.ch != i32::from(b'\r') {
                                    // skip CR if CRLF
                                    let mut i = 0; // else append char, possibly an extended char
                                    while i < sc.width {
                                        here_doc.append(sc.styler.safe_get_char_at(
                                            sc.current_pos as SciPosition + i,
                                            b' ',
                                        )
                                            as i32);
                                        i += 1;
                                    }
                                }
                            }
                        } else {
                            // an unquoted here-doc delimiter, no extended charsets
                            if set_here_doc_delim.contains(sc.ch) {
                                here_doc.append(sc.ch);
                            } else {
                                sc.set_state(SCE_PL_DEFAULT);
                            }
                        }
                        if here_doc.delimiter_length >= HERE_DELIM_MAX - HERE_DELIM_CHAR_MAX - 1 {
                            sc.set_state(SCE_PL_ERROR);
                            here_doc.state = 0;
                        }
                    }
                }
                SCE_PL_HERE_Q | SCE_PL_HERE_QQ | SCE_PL_HERE_QX => 'here_case: {
                    // also implies HereDoc.State == 2
                    sc.complete();
                    if here_doc.strip_indent {
                        // skip whitespace
                        while is_a_space_or_tab(sc.ch) && !sc.at_line_end {
                            sc.forward();
                        }
                    }
                    if here_doc.delimiter_length == 0 || sc.matches(&here_doc.delimiter) {
                        let c = sc.get_relative(here_doc.delimiter_length as SciPosition, 0);
                        if c == i32::from(b'\r') || c == i32::from(b'\n') {
                            // peek first, do not consume match
                            sc.forward_bytes(here_doc.delimiter_length as SciPosition);
                            sc.set_state(SCE_PL_DEFAULT);
                            back_flag = BACK_NONE;
                            here_doc.state = 0;
                            if !sc.at_line_end {
                                sc.forward();
                            }
                            break 'here_case;
                        }
                    }
                    if sc.state == SCE_PL_HERE_Q {
                        // \EOF and 'EOF' non-interpolated
                        while !sc.at_line_end {
                            sc.forward();
                        }
                        break 'here_case;
                    }
                    while !sc.at_line_end {
                        // "EOF" and `EOF` interpolated
                        let mut s_len: i32 = 0;
                        let mut end_type: i32 = 0;
                        loop {
                            let c = sc.get_relative_character(s_len as SciPosition);
                            if c == 0 {
                                break;
                            }
                            // scan to break string into segments
                            if c == i32::from(b'\\') {
                                end_type = 1;
                                break;
                            } else if c == i32::from(b'\r') || c == i32::from(b'\n') {
                                end_type = 2;
                                break;
                            }
                            s_len += 1;
                        }
                        if s_len > 0 {
                            // process non-empty segments
                            self.interpolate_segment(&mut sc, s_len, false);
                        }
                        if end_type == 1 {
                            sc.forward();
                            // \ at end-of-line does not appear to have any effect, skip
                            if sc.ch != i32::from(b'\r') && sc.ch != i32::from(b'\n') {
                                sc.forward();
                            }
                        } else {
                            // endType 2 (line break) or 0 (NUL byte): step over it; without this a NUL byte was never consumed
                            if !sc.at_line_end {
                                sc.forward();
                            }
                        }
                    }
                }
                SCE_PL_POD | SCE_PL_POD_VERB => 'pod_case: {
                    let mut fw = sc.current_pos;
                    let ln = sc.styler.get_line(fw as SciPosition);
                    if sc.at_line_start && sc.matches(b"=cut") {
                        // end of POD
                        sc.set_state(SCE_PL_POD);
                        sc.forward_by(4);
                        sc.set_state(SCE_PL_DEFAULT);
                        sc.styler.set_line_state(ln, SCE_PL_POD);
                        break 'pod_case;
                    }
                    let mut pod = pod_line_scan(&mut sc.styler, &mut fw, end_pos); // classify POD line
                    sc.styler.set_line_state(ln, pod);
                    if pod == SCE_PL_DEFAULT {
                        if sc.state == SCE_PL_POD_VERB {
                            let mut fw2 = fw;
                            while fw2 < (end_pos - 1) && pod == SCE_PL_DEFAULT {
                                fw = fw2; // penultimate line (last blank line)
                                fw2 += 1;
                                pod = pod_line_scan(&mut sc.styler, &mut fw2, end_pos);
                                sc.styler
                                    .set_line_state(sc.styler.get_line(fw2 as SciPosition), pod);
                            }
                            if pod == SCE_PL_POD {
                                // truncate verbatim POD early
                                sc.set_state(SCE_PL_POD);
                            } else {
                                fw = fw2;
                            }
                        }
                    } else {
                        if pod == SCE_PL_POD_VERB
                            // still part of current paragraph
                            && sc.styler.get_line_state(ln - 1) == SCE_PL_POD
                        {
                            pod = SCE_PL_POD;
                            sc.styler.set_line_state(ln, pod);
                        } else if pod == SCE_PL_POD
                            && sc.styler.get_line_state(ln - 1) == SCE_PL_POD_VERB
                        {
                            pod = SCE_PL_POD_VERB;
                            sc.styler.set_line_state(ln, pod);
                        }
                        sc.set_state(pod);
                    }
                    sc.forward_bytes(fw as SciPosition - sc.current_pos as SciPosition); // commit style
                }
                SCE_PL_REGEX | SCE_PL_STRING_QR => {
                    if quote.rep <= 0 {
                        if !set_modifiers.contains(sc.ch) {
                            sc.set_state(SCE_PL_DEFAULT);
                        }
                    } else if quote.up == 0 && !is_a_space(sc.ch) {
                        quote.open(sc.ch);
                    } else {
                        let mut s_len: i32 = 0;
                        let mut end_type: i32 = 0;
                        loop {
                            let c = sc.get_relative_character(s_len as SciPosition);
                            if c == 0 {
                                break;
                            }
                            // scan to break string into segments
                            if is_a_space(c) {
                                break;
                            } else if c == i32::from(b'\\') && quote.up != i32::from(b'\\') {
                                end_type = 1;
                                break;
                            } else if c == quote.down {
                                quote.count -= 1;
                                if quote.count == 0 {
                                    quote.rep -= 1;
                                    break;
                                }
                            } else if c == quote.up {
                                quote.count += 1;
                            }
                            s_len += 1;
                        }
                        if s_len > 0 {
                            // process non-empty segments
                            if quote.up != i32::from(b'\'') {
                                self.interpolate_segment(&mut sc, s_len, true);
                            } else {
                                // non-interpolated path
                                sc.forward_by(s_len as SciPosition);
                            }
                        }
                        if end_type == 1 {
                            sc.forward();
                        }
                    }
                }
                SCE_PL_REGSUBST | SCE_PL_XLAT => {
                    if quote.rep <= 0 {
                        if !set_modifiers.contains(sc.ch) {
                            sc.set_state(SCE_PL_DEFAULT);
                        }
                    } else if quote.up == 0 && !is_a_space(sc.ch) {
                        quote.open(sc.ch);
                    } else {
                        let mut s_len: i32 = 0;
                        let mut end_type: i32 = 0;
                        let is_pattern = quote.rep == 2;
                        loop {
                            let c = sc.get_relative_character(s_len as SciPosition);
                            if c == 0 {
                                break;
                            }
                            // scan to break string into segments
                            if c == i32::from(b'\\') && quote.up != i32::from(b'\\') {
                                end_type = 2;
                                break;
                            } else if quote.count == 0 && quote.rep == 1 {
                                // We matched something like s(...) or tr{...}, Perl 5.10
                                // appears to allow almost any character for use as the
                                // next delimiters. Whitespace and comments are accepted in
                                // between, but we'll limit to whitespace here.
                                // For '#', if no whitespace in between, it's a delimiter.
                                if is_a_space(c) {
                                    // Keep going
                                } else if c == i32::from(b'#')
                                    && is_a_space_or_tab(
                                        sc.get_relative_character(s_len as SciPosition - 1),
                                    )
                                {
                                    end_type = 3;
                                } else {
                                    quote.open(c);
                                }
                                break;
                            } else if c == quote.down {
                                quote.count -= 1;
                                if quote.count == 0 {
                                    quote.rep -= 1;
                                    end_type = 1;
                                }
                                if quote.up == quote.down {
                                    quote.count += 1;
                                }
                                if end_type == 1 {
                                    break;
                                }
                            } else if c == quote.up {
                                quote.count += 1;
                            } else if is_a_space(c) {
                                break;
                            }
                            s_len += 1;
                        }
                        if s_len > 0 {
                            // process non-empty segments
                            if sc.state == SCE_PL_REGSUBST && quote.up != i32::from(b'\'') {
                                self.interpolate_segment(&mut sc, s_len, is_pattern);
                            } else {
                                // non-interpolated path
                                sc.forward_by(s_len as SciPosition);
                            }
                        }
                        if end_type == 2 {
                            sc.forward();
                        } else if end_type == 3 {
                            sc.set_state(SCE_PL_DEFAULT);
                        }
                    }
                }
                SCE_PL_STRING_Q | SCE_PL_STRING_QQ | SCE_PL_STRING_QX | SCE_PL_STRING_QW
                | SCE_PL_STRING | SCE_PL_CHARACTER | SCE_PL_BACKTICKS => {
                    if quote.down == 0 && !is_a_space(sc.ch) {
                        quote.open(sc.ch);
                    } else {
                        let mut s_len: i32 = 0;
                        let mut end_type: i32 = 0;
                        loop {
                            let c = sc.get_relative_character(s_len as SciPosition);
                            if c == 0 {
                                break;
                            }
                            // scan to break string into segments
                            if is_a_space(c) {
                                break;
                            } else if c == i32::from(b'\\') && quote.up != i32::from(b'\\') {
                                end_type = 2;
                                break;
                            } else if c == quote.down {
                                quote.count -= 1;
                                if quote.count == 0 {
                                    end_type = 3;
                                    break;
                                }
                            } else if c == quote.up {
                                quote.count += 1;
                            }
                            s_len += 1;
                        }
                        if s_len > 0 {
                            // process non-empty segments
                            match sc.state {
                                SCE_PL_STRING | SCE_PL_STRING_QQ | SCE_PL_BACKTICKS => {
                                    self.interpolate_segment(&mut sc, s_len, false);
                                }
                                SCE_PL_STRING_QX => {
                                    if quote.up != i32::from(b'\'') {
                                        self.interpolate_segment(&mut sc, s_len, false);
                                    } else {
                                        // non-interpolated path (for ' delim)
                                        sc.forward_by(s_len as SciPosition);
                                    }
                                }
                                _ => {
                                    // non-interpolated path
                                    sc.forward_by(s_len as SciPosition);
                                }
                            }
                        }
                        if end_type == 2 {
                            sc.forward();
                        } else if end_type == 3 {
                            sc.forward_set_state(SCE_PL_DEFAULT);
                        }
                    }
                }
                SCE_PL_SUB_PROTOTYPE => {
                    let mut i: i32 = 0;
                    // forward scan; must all be valid proto characters
                    while set_sub_prototype.contains(sc.get_relative(i as SciPosition, b' ')) {
                        i += 1;
                    }
                    if sc.get_relative(i as SciPosition, b' ') == i32::from(b')') {
                        // valid sub prototype
                        sc.forward_bytes(i as SciPosition);
                        sc.forward_set_state(SCE_PL_DEFAULT);
                    } else {
                        // abandon prototype, restart from '('
                        sc.change_state(SCE_PL_OPERATOR);
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                }
                SCE_PL_FORMAT => {
                    sc.complete();
                    if sc.matches(b".") {
                        sc.forward();
                        if sc.at_line_end
                            || (sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n'))
                        {
                            sc.set_state(SCE_PL_DEFAULT);
                        }
                    }
                    while !sc.at_line_end {
                        sc.forward();
                    }
                }
                SCE_PL_ERROR => {
                    if sc.match_line_end() {
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                }
                _ => {}
            }
            // Needed for specific continuation styles (one follows the other)
            if sc.state == SCE_PL_FORMAT_IDENT {
                // occupies HereDoc state 3 to avoid clashing with HERE docs
                if is_a_space_or_tab(sc.ch) {
                    // skip whitespace
                    sc.change_state(SCE_PL_DEFAULT);
                    while is_a_space_or_tab(sc.ch) && !sc.at_line_end {
                        sc.forward();
                    }
                    sc.set_state(SCE_PL_FORMAT_IDENT);
                }
                if set_format_start.contains(sc.ch) {
                    // identifier or '='
                    if sc.ch != i32::from(b'=') {
                        loop {
                            sc.forward();
                            if !set_format.contains(sc.ch) {
                                break;
                            }
                        }
                    }
                    while is_a_space_or_tab(sc.ch) && !sc.at_line_end {
                        sc.forward();
                    }
                    if sc.ch == i32::from(b'=') {
                        sc.forward_set_state(SCE_PL_DEFAULT);
                        here_doc.state = 3;
                    } else {
                        // invalid identifier; inexact fallback, but hey
                        sc.change_state(SCE_PL_IDENTIFIER);
                        sc.set_state(SCE_PL_DEFAULT);
                    }
                } else {
                    sc.change_state(SCE_PL_DEFAULT); // invalid identifier
                }
                back_flag = BACK_NONE;
            }

            // Must check end of HereDoc states here before default state is handled
            if here_doc.state == 1 && sc.match_line_end() {
                // Begin of here-doc (the line after the here-doc delimiter):
                // Lexically, the here-doc starts from the next line after the >>, but the
                // first line of here-doc seem to follow the style of the last EOL sequence
                let mut st_new = SCE_PL_HERE_QQ;
                here_doc.state = 2;
                if here_doc.quoted {
                    if sc.state == SCE_PL_HERE_DELIM {
                        // Missing quote at end of string! We are stricter than perl.
                        // Colour here-doc anyway while marking this bit as an error.
                        sc.change_state(SCE_PL_ERROR);
                    }
                    match here_doc.quote {
                        i if i == i32::from(b'\'') => {
                            st_new = SCE_PL_HERE_Q;
                        }
                        i if i == i32::from(b'"') => {
                            st_new = SCE_PL_HERE_QQ;
                        }
                        i if i == i32::from(b'`') => {
                            st_new = SCE_PL_HERE_QX;
                        }
                        _ => {}
                    }
                } else if here_doc.quote == i32::from(b'\\') {
                    st_new = SCE_PL_HERE_Q;
                }
                sc.set_state(st_new);
            }
            if here_doc.state == 3 && sc.match_line_end() {
                // Start of format body.
                here_doc.state = 0;
                sc.set_state(SCE_PL_FORMAT);
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_PL_DEFAULT {
                let sc_ch = sc.ch;
                if is_a_digit(sc_ch)
                    || (is_a_digit(sc.ch_next)
                        && (sc_ch == i32::from(b'.') || sc_ch == i32::from(b'v')))
                {
                    sc.set_state(SCE_PL_NUMBER);
                    back_flag = BACK_NONE;
                    num_state = PERLNUM_DECIMAL;
                    dot_count = 0;
                    if sc_ch == i32::from(b'0') {
                        // hex,bin,octal
                        if sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X') {
                            num_state = PERLNUM_HEX;
                        } else if sc.ch_next == i32::from(b'b') || sc.ch_next == i32::from(b'B') {
                            num_state = PERLNUM_BINARY;
                        } else if is_a_digit(sc.ch_next) {
                            num_state = PERLNUM_OCTAL;
                        }
                        if num_state != PERLNUM_DECIMAL {
                            sc.forward();
                        }
                    } else if sc_ch == i32::from(b'v') {
                        // vector
                        num_state = PERLNUM_V_VECTOR;
                    }
                } else if self.set_word.contains(sc_ch) {
                    // if immediately prefixed by '::', always a bareword
                    sc.set_state(SCE_PL_WORD);
                    if sc.ch_prev == i32::from(b':')
                        && sc.get_relative_character(-2) == i32::from(b':')
                    {
                        sc.change_state(SCE_PL_IDENTIFIER);
                    }
                    let bk = sc.current_pos;
                    let mut fw = sc.current_pos + 1;
                    // first check for possible quote-like delimiter
                    if sc_ch == i32::from(b's') && !self.set_word.contains(sc.ch_next) {
                        sc.change_state(SCE_PL_REGSUBST);
                        quote = QuoteCls::new(2);
                    } else if sc_ch == i32::from(b'm') && !self.set_word.contains(sc.ch_next) {
                        sc.change_state(SCE_PL_REGEX);
                        quote = QuoteCls::new(1);
                    } else if sc_ch == i32::from(b'q') && !self.set_word.contains(sc.ch_next) {
                        sc.change_state(SCE_PL_STRING_Q);
                        quote = QuoteCls::new(1);
                    } else if sc_ch == i32::from(b'y') && !self.set_word.contains(sc.ch_next) {
                        sc.change_state(SCE_PL_XLAT);
                        quote = QuoteCls::new(2);
                    } else if sc.matches2(b't', b'r')
                        && !self.set_word.contains(sc.get_relative(2, b' '))
                    {
                        sc.change_state(SCE_PL_XLAT);
                        quote = QuoteCls::new(2);
                        sc.forward();
                        fw += 1;
                    } else if sc_ch == i32::from(b'q')
                        && set_q_delim.contains(sc.ch_next)
                        && !self.set_word.contains(sc.get_relative(2, b' '))
                    {
                        if sc.ch_next == i32::from(b'q') {
                            sc.change_state(SCE_PL_STRING_QQ);
                        } else if sc.ch_next == i32::from(b'x') {
                            sc.change_state(SCE_PL_STRING_QX);
                        } else if sc.ch_next == i32::from(b'r') {
                            sc.change_state(SCE_PL_STRING_QR);
                        } else {
                            sc.change_state(SCE_PL_STRING_QW); // sc.chNext == 'w'
                        }
                        quote = QuoteCls::new(1);
                        sc.forward();
                        fw += 1;
                    } else if sc_ch == i32::from(b'x')
                        && (sc.ch_next == i32::from(b'=')
                            // repetition
                            || !self.set_word.contains(sc.ch_next)
                            || (set_repetition.contains(sc.ch_prev) && is_a_digit(sc.ch_next)))
                    {
                        sc.change_state(SCE_PL_OPERATOR);
                    }
                    // if potentially a keyword, scan forward and grab word, then check
                    // if it's really one; if yes, disambiguation test is performed
                    // otherwise it is always a bareword and we skip a lot of scanning
                    if sc.state == SCE_PL_WORD {
                        while self.set_word.contains(i32::from(
                            sc.styler.safe_get_char_at(fw as SciPosition, b' '),
                        )) {
                            fw += 1;
                        }
                        if !is_perl_keyword(
                            sc.styler.get_start_segment() as SciPositionU,
                            fw,
                            &self.keywords,
                            &mut sc.styler,
                        ) {
                            sc.change_state(SCE_PL_IDENTIFIER);
                        }
                    }
                    // if already SCE_PL_IDENTIFIER, then no ambiguity, skip this
                    // for quote-like delimiters/keywords, attempt to disambiguate
                    // to select for bareword, change state -> SCE_PL_IDENTIFIER
                    if sc.state != SCE_PL_IDENTIFIER && bk > 0 {
                        if disambiguate_bareword(
                            &mut sc.styler,
                            bk,
                            fw,
                            back_flag,
                            back_pos,
                            end_pos,
                        ) != 0
                        {
                            sc.change_state(SCE_PL_IDENTIFIER);
                        }
                    }
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'#') {
                    sc.set_state(SCE_PL_COMMENTLINE);
                } else if sc_ch == i32::from(b'"') {
                    sc.set_state(SCE_PL_STRING);
                    quote = QuoteCls::new(1);
                    quote.open(sc_ch);
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'\'') {
                    if sc.ch_prev == i32::from(b'&') && self.set_word_start.contains(sc.ch_next) {
                        // Archaic call
                        sc.set_state(SCE_PL_IDENTIFIER);
                    } else {
                        sc.set_state(SCE_PL_CHARACTER);
                        quote = QuoteCls::new(1);
                        quote.open(sc_ch);
                    }
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'`') {
                    sc.set_state(SCE_PL_BACKTICKS);
                    quote = QuoteCls::new(1);
                    quote.open(sc_ch);
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'$') {
                    sc.set_state(SCE_PL_SCALAR);
                    if sc.ch_next == i32::from(b'{') {
                        sc.forward_set_state(SCE_PL_OPERATOR);
                    } else if is_a_space(sc.ch_next) {
                        sc.forward_set_state(SCE_PL_DEFAULT);
                    } else {
                        sc.forward();
                        if sc.matches2(b'`', b'`') || sc.matches2(b':', b':') {
                            sc.forward();
                        }
                    }
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'@') {
                    sc.set_state(SCE_PL_ARRAY);
                    if set_array.contains(sc.ch_next) {
                        // no special treatment
                    } else if sc.ch_next == i32::from(b':')
                        && sc.get_relative(2, b' ') == i32::from(b':')
                    {
                        sc.forward_bytes(2);
                    } else if sc.ch_next == i32::from(b'{') || sc.ch_next == i32::from(b'[') {
                        sc.forward_set_state(SCE_PL_OPERATOR);
                    } else {
                        sc.change_state(SCE_PL_OPERATOR);
                    }
                    back_flag = BACK_NONE;
                } else if set_prefer_re.contains(sc_ch) {
                    // Explicit backward peeking to set a consistent preferRE for
                    // any slash found, so no longer need to track preferRE state.
                    // Find first previous significant lexed element and interpret.
                    // A few symbols shares this code for disambiguation.
                    let mut prefer_re = false;
                    let is_here_doc = sc.matches2(b'<', b'<');
                    let mut here_doc_space = false; // for: SCALAR [whitespace] '<<'
                    let mut bk = if sc.current_pos > 0 {
                        sc.current_pos - 1
                    } else {
                        0
                    };
                    sc.complete();
                    sc.styler.flush();
                    if sc.styler.style_at(bk as SciPosition) as i32 == SCE_PL_DEFAULT {
                        here_doc_space = true;
                    }
                    skip_whitespace_comment(&sc.styler, &mut bk);
                    if bk == 0 {
                        // avoid backward scanning breakage
                        prefer_re = true;
                    } else {
                        let mut bkstyle = sc.styler.style_at(bk as SciPosition) as i32;
                        let bkch = sc.styler.safe_get_char_at(bk as SciPosition, b' ') as i32;
                        match bkstyle {
                            SCE_PL_OPERATOR => {
                                prefer_re = true;
                                if bkch == i32::from(b')') || bkch == i32::from(b']') {
                                    prefer_re = false;
                                } else if bkch == i32::from(b'}') {
                                    // backtrack by counting balanced brace pairs
                                    // needed to test for variables like ${}, @{} etc.
                                    bkstyle = style_before_brace_pair(&mut sc.styler, bk);
                                    if bkstyle == SCE_PL_SCALAR
                                        || bkstyle == SCE_PL_ARRAY
                                        || bkstyle == SCE_PL_HASH
                                        || bkstyle == SCE_PL_SYMBOLTABLE
                                        || bkstyle == SCE_PL_OPERATOR
                                    {
                                        prefer_re = false;
                                    }
                                } else if bkch == i32::from(b'+') || bkch == i32::from(b'-') {
                                    if bkch
                                        == sc.styler.safe_get_char_at(bk as SciPosition - 1, b' ')
                                            as i32
                                        && bkch
                                            != sc
                                                .styler
                                                .safe_get_char_at(bk as SciPosition - 2, b' ')
                                                as i32
                                    {
                                        // exceptions for operators: unary suffixes ++, --
                                        prefer_re = false;
                                    }
                                }
                            }
                            SCE_PL_IDENTIFIER => {
                                prefer_re = true;
                                bkstyle = style_check_identifier(&mut sc.styler, bk);
                                if bkstyle == 1 || bkstyle == 2 {
                                    // inputsymbol or var with "->" or "::" before identifier
                                    prefer_re = false;
                                } else if bkstyle == 3 {
                                    // bare identifier, test cases follows:
                                    if sc_ch == i32::from(b'/') {
                                        // if '/', /PATTERN/ unless digit/space immediately after '/'
                                        // if '//', always expect defined-or operator to follow identifier
                                        if is_a_space(sc.ch_next)
                                            || is_a_digit(sc.ch_next)
                                            || sc.ch_next == i32::from(b'/')
                                        {
                                            prefer_re = false;
                                        }
                                    } else if sc_ch == i32::from(b'*') || sc_ch == i32::from(b'%') {
                                        if is_a_space(sc.ch_next)
                                            || is_a_digit(sc.ch_next)
                                            || sc.matches2(b'*', b'*')
                                        {
                                            prefer_re = false;
                                        }
                                    } else if sc_ch == i32::from(b'<') {
                                        if is_a_space(sc.ch_next) || sc.ch_next == i32::from(b'=') {
                                            prefer_re = false;
                                        }
                                    }
                                }
                            }
                            SCE_PL_SCALAR => {
                                // for $var<< case:
                                if is_here_doc && here_doc_space {
                                    // if SCALAR whitespace '<<', *always* a HERE doc
                                    prefer_re = true;
                                }
                            }
                            SCE_PL_WORD => {
                                prefer_re = true;
                                // for HERE docs, always true
                                if sc_ch == i32::from(b'/') {
                                    // adopt heuristics similar to vim-style rules:
                                    // keywords always forced as /PATTERN/: split, if, elsif, while
                                    // everything else /PATTERN/ unless digit/space immediately after '/'
                                    // for '//', defined-or favoured unless special keywords
                                    let bkend = bk + 1;
                                    while bk > 0
                                        && sc.styler.style_at(bk as SciPosition - 1) as i32
                                            == SCE_PL_WORD
                                    {
                                        bk -= 1;
                                    }
                                    if is_perl_keyword(bk, bkend, &re_words, &mut sc.styler) {
                                        // (matched: break out of the style switch)
                                    } else if is_a_space(sc.ch_next)
                                        || is_a_digit(sc.ch_next)
                                        || sc.ch_next == i32::from(b'/')
                                    {
                                        prefer_re = false;
                                    }
                                } else if sc_ch == i32::from(b'*') || sc_ch == i32::from(b'%') {
                                    if is_a_space(sc.ch_next)
                                        || is_a_digit(sc.ch_next)
                                        || sc.matches2(b'*', b'*')
                                    {
                                        prefer_re = false;
                                    }
                                } else if sc_ch == i32::from(b'<') {
                                    if is_a_space(sc.ch_next) || sc.ch_next == i32::from(b'=') {
                                        prefer_re = false;
                                    }
                                }
                            }
                            // other styles uses the default, preferRE=false
                            SCE_PL_POD | SCE_PL_HERE_Q | SCE_PL_HERE_QQ | SCE_PL_HERE_QX => {
                                prefer_re = true;
                            }
                            _ => {}
                        }
                    }
                    back_flag = BACK_NONE;
                    if is_here_doc {
                        // handle '<<', HERE doc
                        if sc.matches(b"<<>>") {
                            // double-diamond operator (5.22)
                            sc.set_state(SCE_PL_OPERATOR);
                            sc.forward_by(3);
                        } else if prefer_re {
                            sc.set_state(SCE_PL_HERE_DELIM);
                            here_doc.state = 0;
                        } else {
                            // << operator
                            sc.set_state(SCE_PL_OPERATOR);
                            sc.forward();
                        }
                    } else if sc_ch == i32::from(b'*') {
                        // handle '*', typeglob
                        if prefer_re {
                            sc.set_state(SCE_PL_SYMBOLTABLE);
                            if sc.ch_next == i32::from(b':')
                                && sc.get_relative(2, b' ') == i32::from(b':')
                            {
                                sc.forward_bytes(2);
                            } else if sc.ch_next == i32::from(b'{') {
                                sc.forward_set_state(SCE_PL_OPERATOR);
                            } else {
                                sc.forward();
                            }
                        } else {
                            sc.set_state(SCE_PL_OPERATOR);
                            if sc.ch_next == i32::from(b'*') {
                                // exponentiation
                                sc.forward();
                            }
                        }
                    } else if sc_ch == i32::from(b'%') {
                        // handle '%', hash
                        if prefer_re {
                            sc.set_state(SCE_PL_HASH);
                            if set_hash.contains(sc.ch_next) {
                                sc.forward();
                            } else if sc.ch_next == i32::from(b':')
                                && sc.get_relative(2, b' ') == i32::from(b':')
                            {
                                sc.forward_bytes(2);
                            } else if sc.ch_next == i32::from(b'{') {
                                sc.forward_set_state(SCE_PL_OPERATOR);
                            } else {
                                sc.change_state(SCE_PL_OPERATOR);
                            }
                        } else {
                            sc.set_state(SCE_PL_OPERATOR);
                        }
                    } else if sc_ch == i32::from(b'<') {
                        // handle '<', inputsymbol
                        if prefer_re {
                            // forward scan
                            let i = self.input_symbol_scan(&mut sc);
                            if i > 0 {
                                sc.set_state(SCE_PL_IDENTIFIER);
                                sc.forward_by(i as SciPosition);
                            } else {
                                sc.set_state(SCE_PL_OPERATOR);
                            }
                        } else {
                            sc.set_state(SCE_PL_OPERATOR);
                        }
                    } else {
                        // handle '/', regexp
                        if prefer_re {
                            sc.set_state(SCE_PL_REGEX);
                            quote = QuoteCls::new(1);
                            quote.open(sc_ch);
                        } else {
                            // / and // operators
                            sc.set_state(SCE_PL_OPERATOR);
                            if sc.ch_next == i32::from(b'/') {
                                sc.forward();
                            }
                        }
                    }
                } else if sc_ch == i32::from(b'=')
                    // POD
                    && set_pod.contains(sc.ch_next)
                    && sc.at_line_start
                {
                    sc.set_state(SCE_PL_POD);
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'-') && self.set_word_start.contains(sc.ch_next) {
                    // extended '-' cases
                    let bk = sc.current_pos;
                    let mut fw: SciPositionU = 2;
                    if set_single_char_op.contains(sc.ch_next)
                        // file test operators
                        && !self.set_word.contains(sc.get_relative(2, b' '))
                    {
                        sc.set_state(SCE_PL_WORD);
                    } else {
                        // nominally a minus and bareword; find extent of bareword
                        while self
                            .set_word
                            .contains(sc.get_relative(fw as SciPosition, b' '))
                        {
                            fw += 1;
                        }
                        sc.set_state(SCE_PL_OPERATOR);
                    }
                    // force to bareword for hash key => or {variable literal} cases
                    if (disambiguate_bareword(
                        &mut sc.styler,
                        bk,
                        bk + fw,
                        back_flag,
                        back_pos,
                        end_pos,
                    ) & 2)
                        != 0
                    {
                        sc.change_state(SCE_PL_IDENTIFIER);
                    }
                    back_flag = BACK_NONE;
                } else if sc_ch == i32::from(b'(') && sc.current_pos > 0 {
                    // '(' or subroutine prototype
                    sc.complete();
                    if style_check_sub_prototype(&mut sc.styler, sc.current_pos - 1) {
                        sc.set_state(SCE_PL_SUB_PROTOTYPE);
                        back_flag = BACK_NONE;
                    } else {
                        sc.set_state(SCE_PL_OPERATOR);
                    }
                } else if set_perl_operator.contains(sc_ch) {
                    // operators
                    sc.set_state(SCE_PL_OPERATOR);
                    if sc.matches2(b'.', b'.') {
                        // .. and ...
                        sc.forward();
                        if sc.ch_next == i32::from(b'.') {
                            sc.forward();
                        }
                    }
                } else if sc_ch == 4 || sc_ch == 26 {
                    // ^D and ^Z ends valid perl source
                    sc.set_state(SCE_PL_DATASECTION);
                } else {
                    // keep colouring defaults
                    sc.complete();
                }
            }
            sc.forward();
        }
        sc.complete();
        if sc.state == SCE_PL_HERE_Q
            || sc.state == SCE_PL_HERE_QQ
            || sc.state == SCE_PL_HERE_QX
            || sc.state == SCE_PL_FORMAT
        {
            sc.styler
                .change_lexer_state(sc.current_pos as SciPosition, sc.styler.length());
        }
        sc.complete();
    }
}

const PERL_HEADFOLD_SHIFT: i32 = 4;
const PERL_HEADFOLD_MASK: i32 = 0xF0;

impl LexerPerl {
    #[allow(clippy::too_many_lines)]
    fn fold(&mut self, start_pos_u: usize, length: isize, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos_u as SciPositionU + length as SciPositionU;
        let mut visible_chars: i32 = 0;
        let mut line_current = styler.get_line(start_pos_u as SciPosition);

        let mut start_pos = start_pos_u as SciPosition;
        // Backtrack to previous line in case need to fix its fold status
        if start_pos > 0 {
            if line_current > 0 {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
            }
        }

        let mut level_prev = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_prev = fold_level_start(styler.level_at(line_current - 1));
        }
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos);
        let mut ch_prev = styler.safe_get_char_at(start_pos - 1, b' ');
        let mut style_next = styler.style_at(start_pos) as i32;
        // Used at end of line to determine if the line was a package definition
        let mut was_package_line = false;
        let mut pod_heading = 0;
        let mut i = start_pos;
        while (i as SciPositionU) < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style = style_next;
            style_next = styler.style_at(i + 1) as i32;
            let style_prev_ch = if i != 0 {
                styler.style_at(i - 1) as i32
            } else {
                SCE_PL_DEFAULT
            };
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            let at_line_start = ch_prev == b'\r' || ch_prev == b'\n' || i == 0;
            // Comment folding
            if self.options.fold_comment && at_eol && is_comment_line(line_current, &mut styler) {
                if !is_comment_line(line_current - 1, &mut styler)
                    && is_comment_line(line_current + 1, &mut styler)
                {
                    level_current += 1;
                } else if is_comment_line(line_current - 1, &mut styler)
                    && !is_comment_line(line_current + 1, &mut styler)
                {
                    level_current -= 1;
                }
            }
            // {} [] block folding
            if style == SCE_PL_OPERATOR {
                if ch == b'{' {
                    if self.options.fold_at_else && level_current < level_prev {
                        level_prev -= 1;
                    }
                    level_current += 1;
                } else if ch == b'}' {
                    level_current -= 1;
                }
                if ch == b'[' {
                    if self.options.fold_at_else && level_current < level_prev {
                        level_prev -= 1;
                    }
                    level_current += 1;
                } else if ch == b']' {
                    level_current -= 1;
                }
            } else if style == SCE_PL_STRING_QW {
                // qw
                if style_prev_ch != style {
                    level_current += 1;
                } else if style_next != style {
                    level_current -= 1;
                }
            }
            // POD folding
            if self.options.fold_pod && at_line_start {
                if style == SCE_PL_POD {
                    if style_prev_ch != SCE_PL_POD && style_prev_ch != SCE_PL_POD_VERB {
                        level_current += 1;
                    } else if styler.matches(i, b"=cut") {
                        level_current = (level_current & !PERL_HEADFOLD_MASK) - 1;
                    } else if styler.matches(i, b"=head") {
                        pod_heading = pod_heading_level(i, &mut styler);
                    }
                } else if style == SCE_PL_DATASECTION {
                    if ch == b'='
                        && is_ascii_char(i32::from(ch_next))
                        && is_upper_or_lower_case(i32::from(ch_next))
                        && level_current == SC_FOLDLEVELBASE
                    {
                        level_current += 1;
                    } else if styler.matches(i, b"=cut") && level_current > SC_FOLDLEVELBASE {
                        level_current = (level_current & !PERL_HEADFOLD_MASK) - 1;
                    } else if styler.matches(i, b"=head") {
                        pod_heading = pod_heading_level(i, &mut styler);
                    } else if style_prev_ch != SCE_PL_DATASECTION {
                        // if package used or unclosed brace, level > SC_FOLDLEVELBASE!
                        // reset needed as level test is vs. SC_FOLDLEVELBASE
                        level_current = SC_FOLDLEVELBASE;
                    }
                }
            }
            // package folding
            if self.options.fold_package && at_line_start {
                if is_package_line(line_current, &mut styler)
                    && !is_package_line(line_current + 1, &mut styler)
                {
                    was_package_line = true;
                }
            }

            //heredoc folding
            match style {
                SCE_PL_HERE_QQ | SCE_PL_HERE_Q | SCE_PL_HERE_QX => match style_prev_ch {
                    SCE_PL_HERE_QQ | SCE_PL_HERE_Q | SCE_PL_HERE_QX => {
                        //do nothing;
                    }
                    _ => {
                        level_current += 1;
                    }
                },
                _ => match style_prev_ch {
                    SCE_PL_HERE_QQ | SCE_PL_HERE_Q | SCE_PL_HERE_QX => {
                        level_current -= 1;
                    }
                    _ => {
                        //do nothing;
                    }
                },
            }

            //explicit folding
            if self.options.fold_comment_explicit && style == SCE_PL_COMMENTLINE && ch == b'#' {
                if ch_next == b'{' {
                    level_current += 1;
                } else if level_current > SC_FOLDLEVELBASE && ch_next == b'}' {
                    level_current -= 1;
                }
            }

            if at_eol {
                let mut lev = level_prev;
                // POD headings occupy bits 7-4, leaving some breathing room for
                // non-standard practice -- POD sections stuck in blocks, etc.
                if pod_heading > 0 {
                    level_current =
                        (lev & !PERL_HEADFOLD_MASK) | (pod_heading << PERL_HEADFOLD_SHIFT);
                    lev = level_current - 1;
                    lev |= SC_FOLDLEVELHEADERFLAG;
                    pod_heading = 0;
                }
                // Check if line was a package declaration
                // because packages need "special" treatment
                if was_package_line {
                    lev = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
                    level_current = SC_FOLDLEVELBASE + 1;
                    was_package_line = false;
                }
                lev |= level_current << FOLD_LEVEL_SHIFT;
                lev |= fold_level_flags(
                    level_prev,
                    level_current,
                    visible_chars == 0 && self.options.fold_compact,
                    visible_chars > 0,
                );
                styler.set_level_if_different(line_current, lev);
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            ch_prev = ch;
            i += 1;
        }
        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerPerl {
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
        self.colourise(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        self.fold(start_pos, length, doc);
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
        "perl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PERL
    }
}

/// Module descriptor for the `perl` lexer.
pub static LM_PERL: LexerModule = LexerModule {
    language: SCLEX_PERL,
    language_name: "perl",
    word_list_descriptions: Some(&PERL_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerPerl::new()),
};
