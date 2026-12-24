//! Lexer for Raku (formerly Perl 6).
//!
//! Port of Lexilla's `lexers/LexRaku.cxx`: `#` line comments and `#`( … `)`
//! embedded multi-line comments with repeated delimiters, `=begin pod` …
//! `=end pod` POD blocks, `'`/`"`/curly-quote strings with `q`-family
//! interpolation, the Q language (`Q :adverb :adverb //` with `q`/`qq`/`qw`/
//! `qx`/`qqw`/`qqx`/`qqww` and `<…>` word quotes), regexes (`rx`/`s`/`m`/`tr`/
//! `y`/`/`/bare `regex`/`rule`/`token` with `:sym<name>` identifiers) with
//! twin-capture second halves, `:to`/`:heredoc` heredocs with `qq` variable
//! highlighting, numbers (binary/octal/hex/decimal/version with multiple
//! dots), sigil variables with twigils/special vars, `$*dynamic` variables,
//! adverbs against the word list, `class`/`grammar` name highlighting, and
//! folding of `{}` code blocks, POD blocks, line-comment runs and
//! multi-line embedded comments. Note: the reference builds its character
//! sets with `valueAfter = 0x80`, so all of them contain every non-ASCII
//! code point, and `IsOperatorChar` treats every code point above `0x7F`
//! as an operator.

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

use crate::character_category::{CharacterCategory, categorise_character};
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit_in_base, is_a_space_or_tab, is_alpha_numeric, isspacechar,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

// Number types
// order is significant: 1-3 cannot have a dot
const RAKUNUM_BINARY: i32 = 1;
const RAKUNUM_OCTAL: i32 = 2;
const RAKUNUM_FLOAT_EXP: i32 = 3; // exponent part only
const RAKUNUM_HEX: i32 = 4; // may be a hex float
const RAKUNUM_DECIMAL: i32 = 5; // 1-5 are numbers; 6-7 are strings
// The reference defines these number types but its state machine never
// assigns them; kept for parity with the upstream `#define` list.
#[allow(dead_code)]
const RAKUNUM_VECTOR: i32 = 6;
#[allow(dead_code)]
const RAKUNUM_V_VECTOR: i32 = 7;
const RAKUNUM_VERSION: i32 = 8; // can contain multiple '.'s
#[allow(dead_code)]
const RAKUNUM_BAD: i32 = 9;

// Regex / Q string types
const RAKUTYPE_REGEX_NORM: i32 = 0; // 0 char ident
// order is significant:
const RAKUTYPE_REGEX_S: i32 = 1; // 1 char ident
const RAKUTYPE_REGEX_M: i32 = 2; // 1 char ident
const RAKUTYPE_REGEX_Y: i32 = 3; // 1 char ident
const RAKUTYPE_REGEX: i32 = 4; // > RAKUTYPE_REGEX == 2 char identifiers
const RAKUTYPE_REGEX_RX: i32 = 5; // 2 char ident
const RAKUTYPE_REGEX_TR: i32 = 6; // 2 char ident
const RAKUTYPE_QLANG: i32 = 7; // < RAKUTYPE_QLANG == RAKUTYPE_REGEX_?
const RAKUTYPE_STR_WQ: i32 = 8; // 0 char ident < word quote >
const RAKUTYPE_STR_Q: i32 = 9; // 1 char ident
const RAKUTYPE_STR_QX: i32 = 10; // 2 char ident
const RAKUTYPE_STR_QW: i32 = 11; // 2 char ident
const RAKUTYPE_STR_QQ: i32 = 12; // 2 char ident
const RAKUTYPE_STR_QQX: i32 = 13; // 3 char ident
const RAKUTYPE_STR_QQW: i32 = 14; // 3 char ident
const RAKUTYPE_STR_QQWW: i32 = 15; // 4 char ident

// Delimiter types
const RAKUDELIM_BRACKET: i32 = 0; // bracket: regex, Q language
const RAKUDELIM_QUOTE: i32 = 1; // quote: normal string

const RAKU_WORD_LISTS: &[&str] = &[
    "Keywords and identifiers",
    "Functions",
    "Types basic",
    "Types composite",
    "Types domain-specific",
    "Types exception",
    "Adverbs",
];

/// `OptionsRaku`.
#[derive(Clone)]
struct OptionsRaku {
    fold: bool,
    fold_compact: bool,
    fold_comment: bool,
    fold_comment_multiline: bool,
    fold_comment_pod: bool,
}

impl Default for OptionsRaku {
    fn default() -> Self {
        Self {
            fold: true,
            fold_compact: false,
            fold_comment: true,
            fold_comment_multiline: true,
            fold_comment_pod: true,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsRaku> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsRaku, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.raku.comment.multiline",
        |o, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
        "Set this property to 0 to disable folding multi-line comments when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.raku.comment.pod",
        |o, v| set_option_value_bool(&mut o.fold_comment_pod, v),
        "Set this property to 0 to disable folding POD comments when fold.comment=1.",
    );
    os.define_word_list_sets(RAKU_WORD_LISTS);
    os
}

/// Delimiter pair (`DelimPair`).
#[derive(Clone, Copy, Default)]
struct DelimPair {
    /// Opener char.
    opener: i32,
    /// Closer chars.
    closer: [i32; 2],
    /// Can variables be interpolated?
    interpol: bool,
    /// Delimiter char count.
    count: i32,
}

impl DelimPair {
    fn is_closer(&self, ch: i32) -> bool {
        ch == self.closer[0] || ch == self.closer[1]
    }
}

/// `IsANewLine`.
fn is_a_new_line(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

/// `IsAWhitespace`.
fn is_a_whitespace(ch: i32) -> bool {
    is_a_space_or_tab(ch) || is_a_new_line(ch)
}

/// `IsAlphabet`.
fn is_alphabet(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
}

/// `IsCommentLine`
/// - modified from LexPerl.cxx.
fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>, type_: i32) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = i32::from(styler.style_at(i));
        if type_ == SCE_RAKU_COMMENTEMBED {
            if i == eol_pos - 1 && style == type_ {
                return true;
            }
        } else {
            // make sure the line is NOT a SCE_RAKU_COMMENTEMBED
            if ch == b'#' && style == type_ && styler.char_at(i + 1) != b'`' {
                return true;
            } else if !is_a_space_or_tab(i32::from(ch)) {
                return false;
            }
        }
        i += 1;
    }
    false
}

/// `ContainsQTo`
/// - returns true if this range contains ":to" in style SCE_RAKU_ADVERB
///   indicating the start of a SCE_RAKU_HEREDOC_Q or SCE_RAKU_HEREDOC_QQ.
fn contains_q_to(start: SciPosition, end: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let mut adverb: Vec<u8> = Vec::new();
    for i in start..end {
        if i32::from(styler.style_at(i)) == SCE_RAKU_ADVERB {
            adverb.push(styler.char_at(i));
        }
    }
    // std::string::find(":to") != npos
    if adverb.len() < 3 {
        return false;
    }
    let last = adverb.len() - 3;
    let mut i = 0;
    while i <= last {
        let p = match adverb[i..=last].iter().position(|&b| b == b':') {
            Some(p) => p,
            None => return false,
        };
        i += p;
        if adverb[i..].starts_with(b":to") {
            return true;
        }
        i += 1;
    }
    false
}

/// `GetBracketCloseChar`
/// - returns the end bracket char: opposite of start
///   - see: http://www.unicode.org/Public/5.1.0/ucd/BidiMirroring.txt (first section)
/// - Categories are general matches for valid BiDi types
/// - Most closer chars are opener + 1
fn get_bracket_close_char(ch: i32) -> i32 {
    let cc = categorise_character(ch);
    match cc {
        CharacterCategory::Sm => match ch {
            0x3C => return 0x3E,     // LESS-THAN SIGN
            0x2208 => return 0x220B, // ELEMENT OF
            0x2209 => return 0x220C, // NOT AN ELEMENT OF
            0x220A => return 0x220D, // SMALL ELEMENT OF
            0x2215 => return 0x29F5, // DIVISION SLASH
            0x2243 => return 0x22CD, // ASYMPTOTICALLY EQUAL TO
            0x2298 => return 0x29B8, // CIRCLED DIVISION SLASH
            0x22A6 => return 0x2ADE, // ASSERTION
            0x22A8 => return 0x2AE4, // TRUE
            0x22A9 => return 0x2AE3, // FORCES
            0x22AB => return 0x2AE5, // DOUBLE VERTICAL BAR DOUBLE RIGHT TURNSTILE
            0x22F2 => return 0x22FA, // ELEMENT OF WITH LONG HORIZONTAL STROKE
            0x22F3 => return 0x22FB, // ELEMENT OF WITH VERTICAL BAR AT END OF HORIZONTAL STROKE
            0x22F4 => return 0x22FC, // SMALL ELEMENT OF WITH VERTICAL BAR AT END OF HORIZONTAL STROKE
            0x22F6 => return 0x22FD, // ELEMENT OF WITH OVERBAR
            0x22F7 => return 0x22FE, // SMALL ELEMENT OF WITH OVERBAR
            0xFF1C => return 0xFF1E, // FULLWIDTH LESS-THAN SIGN
            _ => {}
        },
        CharacterCategory::Ps => match ch {
            0x5B => return 0x5D,     // LEFT SQUARE BRACKET
            0x7B => return 0x7D,     // LEFT CURLY BRACKET
            0x298D => return 0x2990, // LEFT SQUARE BRACKET WITH TICK IN TOP CORNER
            0x298F => return 0x298E, // LEFT SQUARE BRACKET WITH TICK IN BOTTOM CORNER
            0xFF3B => return 0xFF3D, // FULLWIDTH LEFT SQUARE BRACKET
            0xFF5B => return 0xFF5D, // FULLWIDTH LEFT CURLY BRACKET
            _ => {}
        },
        CharacterCategory::Pi => {}
        _ => return 0,
    }
    ch + 1
}

/// `IsValidQuoteOpener`.
fn is_valid_quote_opener(ch: i32, dp: &mut DelimPair, type_: i32) -> bool {
    dp.closer[0] = 0;
    dp.closer[1] = 0;
    dp.interpol = true;
    if type_ == RAKUDELIM_QUOTE {
        match ch {
            // Opener                Closer                       Description
            c if c == i32::from(b'\'') => {
                dp.closer[0] = i32::from(b'\''); // APOSTROPHE
                dp.interpol = false;
            }
            c if c == i32::from(b'"') => {
                dp.closer[0] = i32::from(b'"'); // QUOTATION MARK
            }
            0x2018 => {
                dp.closer[0] = 0x2019; // LEFT SINGLE QUOTATION MARK
                dp.interpol = false;
            }
            0x201C => {
                dp.closer[0] = 0x201D; // LEFT DOUBLE QUOTATION MARK
            }
            0x201D => {
                dp.closer[0] = 0x201C; // RIGHT DOUBLE QUOTATION MARK
            }
            0x201E => {
                dp.closer[0] = 0x201C; // DOUBLE LOW-9 QUOTATION MARK
                dp.closer[1] = 0x201D;
            }
            0xFF62 => {
                dp.closer[0] = 0xFF63; // HALFWIDTH LEFT CORNER BRACKET
                dp.interpol = false;
            }
            _ => return false,
        }
    } else if type_ == RAKUDELIM_BRACKET {
        dp.closer[0] = get_bracket_close_char(ch);
    }
    dp.opener = ch;
    dp.count = 1;
    dp.closer[0] > 0
}

/// `IsBracketOpenChar`
/// - true if this is a valid start bracket character.
fn is_bracket_open_char(ch: i32) -> bool {
    get_bracket_close_char(ch) > 0
}

/// `IsValidRegOrQAdjacent`
/// - returns true if ch is a valid character to put directly after Q / q
///   * ref: Q Language: https://docs.raku.org/language/quoting
fn is_valid_reg_or_q_adjacent(ch: i32) -> bool {
    !(is_alpha_numeric(ch)
        || ch == i32::from(b'_')
        || ch == i32::from(b'(')
        || ch == i32::from(b')')
        || ch == i32::from(b'\''))
}

/// `IsValidRegOrQPrecede`
/// - returns true if ch is a valid preceding character to put directly before Q / q
///   * ref: Q Language: https://docs.raku.org/language/quoting
fn is_valid_reg_or_q_precede(ch: i32) -> bool {
    !(is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `MatchCharInRange`
/// - returns true if the match character is found in range (of length)
/// - ignoreDelim (default false)
fn match_char_in_range(sc: &mut StyleContext<'_>, length: SciPosition, match_: i32) -> bool {
    let mut len: SciPosition = 0;
    let ch_prev = sc.ch_prev;
    loop {
        len += 1;
        if len >= length {
            break;
        }
        let ch = sc.get_relative_character(len);
        if ch == match_ && ch_prev != i32::from(b'\\') {
            return true;
        }
    }
    false
}

/// `PrevNonWhitespaceChar`
/// - returns the last non-whitespace char.
fn prev_non_whitespace_char(sc: &mut StyleContext<'_>) -> i32 {
    let mut rel: SciPosition = 0;
    let max_back = -(sc.current_pos as SciPosition);
    loop {
        rel -= 1;
        if rel <= max_back {
            break;
        }
        let ch = sc.get_relative_character(rel);
        if !is_a_whitespace(ch) {
            return ch;
        }
    }
    0 // no matching char
}

/// `IsQLangStartAtScPos`
/// - returns true if this is a valid Q Language sc position
///   - ref: https://docs.raku.org/language/quoting
///   - Q :adverb :adverb //;
///   - q,qx,qw,qq,qqx,qqw,qqww :adverb /:adverb /;
fn is_q_lang_start_at_sc_pos(
    sc: &mut StyleContext<'_>,
    type_: &mut i32,
    length: SciPosition,
) -> bool {
    let valid_adj = is_valid_reg_or_q_adjacent(sc.ch_next);
    let ch_fw2 = sc.get_relative_character(2);
    let ch_fw3 = sc.get_relative_character(3);
    *type_ = -1;
    if is_valid_reg_or_q_precede(sc.ch_prev) {
        if sc.ch == i32::from(b'Q') && valid_adj {
            *type_ = RAKUTYPE_QLANG;
        } else if sc.ch == i32::from(b'q') {
            match sc.ch_next {
                c if c == i32::from(b'x') => *type_ = RAKUTYPE_STR_QX,
                c if c == i32::from(b'w') => *type_ = RAKUTYPE_STR_QW,
                c if c == i32::from(b'q') => {
                    if ch_fw2 == i32::from(b'x') {
                        *type_ = RAKUTYPE_STR_QQX;
                    } else if ch_fw2 == i32::from(b'w') {
                        if ch_fw3 == i32::from(b'w') {
                            *type_ = RAKUTYPE_STR_QQWW;
                        } else {
                            *type_ = RAKUTYPE_STR_QQW;
                        }
                    } else {
                        *type_ = RAKUTYPE_STR_QQ;
                    }
                }
                _ => *type_ = RAKUTYPE_STR_Q,
            }
        } else if sc.ch == i32::from(b'<') && match_char_in_range(sc, length, i32::from(b'>')) {
            *type_ = RAKUTYPE_STR_WQ; // < word quote >
        }
    }
    *type_ >= 0
}

/// `IsRegexStartAtScPos`
/// - returns true if this is a valid Regex sc position
///   ref: https://docs.raku.org/language/regexes
/// - Regex: (rx/s/m/tr/y) :adverb /:adverb /;
///   regex R :adverb //;
///   /:adverb /;
fn is_regex_start_at_sc_pos(
    sc: &mut StyleContext<'_>,
    type_: &mut i32,
    set: &CharacterSet,
) -> bool {
    let valid_adj = is_valid_reg_or_q_adjacent(sc.ch_next);
    *type_ = -1;
    if is_valid_reg_or_q_precede(sc.ch_prev) {
        match sc.ch {
            c if c == i32::from(b'r') => {
                if sc.ch_next == i32::from(b'x') {
                    *type_ = RAKUTYPE_REGEX_RX;
                }
            }
            c if c == i32::from(b't') || c == i32::from(b'T') => {
                if sc.ch_next == i32::from(b'r') || sc.ch_next == i32::from(b'R') {
                    *type_ = RAKUTYPE_REGEX_TR;
                }
            }
            c if c == i32::from(b'm') => {
                if valid_adj {
                    *type_ = RAKUTYPE_REGEX_M;
                }
            }
            c if c == i32::from(b's') || c == i32::from(b'S') => {
                if valid_adj {
                    *type_ = RAKUTYPE_REGEX_S;
                }
            }
            c if c == i32::from(b'y') => {
                if valid_adj {
                    *type_ = RAKUTYPE_REGEX_Y;
                }
            }
            c if c == i32::from(b'/') => {
                if set.contains(prev_non_whitespace_char(sc)) {
                    *type_ = RAKUTYPE_REGEX_NORM;
                }
            }
            _ => {}
        }
    }
    *type_ >= 0
}

/// `IsValidIdentPrecede`
/// - returns if ch is a valid preceding char to put directly before an identifier.
fn is_valid_ident_precede(ch: i32) -> bool {
    !(is_alpha_numeric(ch)
        || ch == i32::from(b'_')
        || ch == i32::from(b'@')
        || ch == i32::from(b'$')
        || ch == i32::from(b'%'))
}

/// `IsValidDelimiter`
/// - returns if ch is a valid delimiter (most chars are valid)
///   * ref: Q Language: https://docs.raku.org/language/quoting
fn is_valid_delimiter(ch: i32) -> bool {
    !(is_alpha_numeric(ch) || ch == i32::from(b':'))
}

/// `GetDelimiterCloseChar`
/// - returns the corresponding close char for a given delimiter (could be the same char).
fn get_delimiter_close_char(ch: i32) -> i32 {
    let ch_end = get_bracket_close_char(ch);
    if ch_end == 0 && is_valid_delimiter(ch) {
        ch
    } else {
        ch_end
    }
}

/// `GetRepeatCharCount`
/// - returns the occurrence count of match.
fn get_repeat_char_count(sc: &mut StyleContext<'_>, ch_match: i32, length: SciPosition) -> i32 {
    let mut cnt: SciPosition = 0;
    while cnt < length {
        if sc.get_relative_character(cnt) != ch_match {
            break;
        }
        cnt += 1;
    }
    cnt as i32
}

/// `LengthToDelimiter`
/// - returns the length until the end of a delimited string section
///   - Ignores nested delimiters (if opener != closer)
///   - no trailing char after last closer (default false)
fn length_to_delimiter(
    sc: &mut StyleContext<'_>,
    dp: &DelimPair,
    length: SciPosition,
    no_trailing: bool,
) -> SciPosition {
    let mut cnt_open: i32 = 0; // count open bracket
    let mut cnt_close: i32 = 0; // count close bracket
    let mut is_escape = false; // has been escaped using '\'?
    let mut len: SciPosition = 0; // count characters
    let mut ch_opener = dp.opener; // look for nested opener / closer
    if dp.opener == dp.closer[0] {
        ch_opener = 0; // no opening delimiter (no nesting possible)
    }

    while len < length {
        let ch_prev = sc.get_relative_character(len - 1);
        let ch = sc.get_relative_character(len);
        let ch_next = sc.get_relative_character(len + 1);

        if cnt_open == 0 && cnt_close == dp.count {
            return len; // end condition has been met
        } else if is_escape {
            is_escape = false;
        } else if ch == i32::from(b'\\') {
            is_escape = true;
        } else {
            if ch == ch_opener {
                cnt_open += 1; // open nested bracket
            } else if dp.is_closer(ch) {
                if cnt_open > 0 {
                    cnt_open -= 1; // close nested bracket
                } else if dp.count > 1 && cnt_close < (dp.count - 1) {
                    if cnt_close > 1 {
                        if dp.is_closer(ch_prev) {
                            cnt_close += 1;
                        } else {
                            // reset if previous char was not close
                            cnt_close = 0;
                        }
                    } else {
                        cnt_close += 1;
                    }
                } else if !no_trailing || is_a_whitespace(ch_next) {
                    cnt_close += 1; // found last close
                    if cnt_close > 1 && !dp.is_closer(ch_prev) {
                        cnt_close = 0; // reset if previous char was not close
                    }
                } else {
                    cnt_close = 0; // non handled close: reset
                }
            } else if is_a_new_line(ch) {
                cnt_open = 0; // reset after each line
                cnt_close = 0;
            }
        }
        len += 1;
    }
    -1 // end condition has NOT been met
}

/// `LengthToEndHeredoc`
/// - returns the length until the end of a heredoc section
///   - delimiter string MUST begin on a new line
fn length_to_end_heredoc(
    sc: &mut StyleContext<'_>,
    length: SciPosition,
    delim: &[u8],
) -> SciPosition {
    // The reference passes `delim.c_str()`, so a NUL byte terminates it.
    let end = delim.iter().position(|&b| b == 0).unwrap_or(delim.len());
    let delim = &delim[..end];
    let mut on_new_ln = false;
    let mut i = 0usize; // str index
    let current_pos = sc.current_pos as SciPosition;
    for n in 0..length {
        let ch = sc.styler.safe_get_char_at(current_pos + n, 0);
        if on_new_ln {
            if i >= delim.len() {
                return n; // at end of str, match found!
            }
            if ch != delim[i] {
                i = 0; // no char match, reset 'i'ndex
            } else {
                i += 1;
            }
        }
        if i == 0 {
            // detect new line
            on_new_ln = is_a_new_line(i32::from(ch));
        }
    }
    -1 // no match found
}

/// `LengthToNextChar`
/// - returns the length until the next character.
fn length_to_next_char(sc: &mut StyleContext<'_>, length: SciPosition) -> SciPosition {
    let mut len: SciPosition = 0;
    loop {
        len += 1;
        if len >= length {
            break;
        }
        let ch = sc.get_relative_character(len);
        if !is_a_space_or_tab(ch) && !is_a_new_line(ch) {
            break;
        }
    }
    len
}

/// `GetRelativeString`
/// - gets a relative string and sets it in `str`
///   - resets string before setting.
fn get_relative_string(
    sc: &mut StyleContext<'_>,
    offset: SciPosition,
    length: SciPosition,
) -> Vec<u8> {
    let mut pos = offset;
    let mut str = Vec::new();
    while pos < length {
        str.push(sc.get_relative_character(pos) as u8);
        pos += 1;
    }
    str
}

/// The Raku lexer (`LexerRaku`).
pub struct LexerRaku {
    set_word: CharacterSet,
    set_sigil: CharacterSet,
    set_twigil: CharacterSet,
    set_operator: CharacterSet,
    set_special_var: CharacterSet,
    /// identifiers that specify a regex.
    regex_ident: WordList,
    options: OptionsRaku,
    option_set: OptionSet<OptionsRaku>,
    keywords: WordList,
    functions: WordList,
    types_basic: WordList,
    types_composite: WordList,
    types_domain_specific: WordList,
    types_exceptions: WordList,
    adverbs: WordList,
}

impl Default for LexerRaku {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerRaku {
    pub fn new() -> Self {
        let mut regex_ident = WordList::new(false);
        regex_ident.set_str("regex rule token", false);
        // The reference builds all five sets with `valueAfter` FALSE:
        // `setWord(CharacterSet::setAlphaNum, "-_", 0x80)` uses the legacy
        // constructor whose ignored third argument is the table size
        // (asserted equal to 128), not the `valueAfter` flag — the other
        // four use the plain two-argument form. `true` here would make
        // every code point >= 0x80 match every set: a stray invalid-UTF-8
        // or multi-byte byte then passes the sigil-branch gate, whose
        // identifier capture advances the StyleContext without styling
        // (swallowing the byte after the high byte whole-file but not
        // per-line — the campaign's raku:8 restart divergence).
        Self {
            set_word: CharacterSet::new(SetBase::AlphaNum, "-_", false),
            set_sigil: CharacterSet::new(SetBase::None, "$&%@", false),
            set_twigil: CharacterSet::new(SetBase::None, "!*.:<=?^~", false),
            set_operator: CharacterSet::new(SetBase::None, "^&\\()-+=|{}[]:;<>,?!.~", false),
            set_special_var: CharacterSet::new(SetBase::None, "_/!", false),
            regex_ident,
            options: OptionsRaku::default(),
            option_set: make_option_set(),
            keywords: WordList::new(false),
            functions: WordList::new(false),
            types_basic: WordList::new(false),
            types_composite: WordList::new(false),
            types_domain_specific: WordList::new(false),
            types_exceptions: WordList::new(false),
            adverbs: WordList::new(false),
        }
    }

    /// `LexerRaku::IsOperatorChar`
    /// - Test for both ASCII and Unicode operators
    ///   see: https://docs.raku.org/language/unicode_entry
    fn is_operator_char(&self, ch: i32) -> bool {
        if ch > 0x7F {
            match ch {
                //   Unicode    ASCII Equiv.
                0x2208   // (elem)
                | 0x2209 // !(elem)
                | 0x220B // (cont)
                | 0x220C // !(cont)
                | 0x2216 // (-)
                | 0x2229 // (&)
                | 0x222A // (|)
                | 0x2282 // (<)
                | 0x2283 // (>)
                | 0x2284 // !(<)
                | 0x2285 // !(>)
                | 0x2286 // (<=)
                | 0x2287 // (>=)
                | 0x2288 // !(<=)
                | 0x2289 // !(>=)
                | 0x228D // (.)
                | 0x228E // (+)
                | 0x2296 => return true, // (^)
                _ => {}
            }
        }
        self.set_operator.contains(ch)
    }

    /// `LexerRaku::IsWordChar`
    /// - Test for both ASCII and Unicode identifier characters
    ///   see: https://docs.raku.org/language/unicode_ascii
    ///   also: ftp://ftp.unicode.org/Public/UCD/latest/ucd/UnicodeData.txt
    ///   FIXME: *still* may not contain all valid characters
    fn is_word_char(&self, ch: i32, allow_number: bool) -> bool {
        // Unicode numbers should not appear in word identifiers
        if ch > 0x7F {
            let cc = categorise_character(ch);
            // Letters
            matches!(
                cc,
                CharacterCategory::Lu
                    | CharacterCategory::Ll
                    | CharacterCategory::Lt
                    | CharacterCategory::Lm
                    | CharacterCategory::Lo
            )
        } else {
            if allow_number && is_a_digit_in_base(ch, 10) {
                return true; // an ASCII number type
            }
            self.set_word.contains(ch)
        }
    }

    /// `LexerRaku::IsWordStartChar`
    /// - Test for both ASCII and Unicode identifier "start / first" characters
    fn is_word_start_char(&self, ch: i32) -> bool {
        ch != i32::from(b'-') && self.is_word_char(ch, false) // no numbers allowed
    }

    /// `LexerRaku::IsNumberChar`
    /// - Test for both ASCII and Unicode identifier number characters
    ///   see: https://docs.raku.org/language/unicode_ascii
    ///   also: ftp://ftp.unicode.org/Public/UCD/latest/ucd/UnicodeData.txt
    ///   FILTERED by Unicode letters that are NUMBER
    ///   and NOT PARENTHESIZED or CIRCLED
    ///   FIXME: *still* may not contain all valid number characters
    fn is_number_char(&self, ch: i32, base: i32) -> bool {
        if ch > 0x7F {
            let cc = categorise_character(ch);
            // Numbers
            matches!(
                cc,
                CharacterCategory::Nd | CharacterCategory::Nl | CharacterCategory::No
            )
        } else {
            is_a_digit_in_base(ch, base)
        }
    }

    /// `LexerRaku::ProcessRegexTwinCapture`
    /// - processes the transition between a regex pair (two sets of delimiters)
    /// - moves to first new delimiter, if a bracket
    /// - returns true when valid delimiter start found (if bracket)
    fn process_regex_twin_capture(
        &self,
        sc: &mut StyleContext<'_>,
        length: SciPosition,
        type_: &mut i32,
        dp: &DelimPair,
    ) -> bool {
        if *type_ == RAKUTYPE_REGEX_S || *type_ == RAKUTYPE_REGEX_TR || *type_ == RAKUTYPE_REGEX_Y {
            *type_ = -1; // clear type

            // move past chRegQClose if it was the previous char
            if dp.is_closer(sc.ch_prev) {
                sc.forward();
            }

            // no processing needed for non-bracket
            if dp.is_closer(dp.opener) {
                return true;
            }

            // move to next opening bracket
            let len = length_to_next_char(sc, length);
            if sc.get_relative_character(len) == dp.opener {
                sc.forward_by(len);
                return true;
            }
        }
        false
    }

    /// `LexerRaku::ProcessStringVars`
    /// - processes a string and highlights any valid variables
    fn process_string_vars(&self, sc: &mut StyleContext<'_>, length: SciPosition, var_state: i32) {
        let state = sc.state;
        for _pos in 0..length {
            if sc.state == var_state && !self.is_word_char(sc.ch, true) {
                sc.set_state(state);
            } else if sc.ch_prev != i32::from(b'\\')
                && (sc.ch == i32::from(b'$') || sc.ch == i32::from(b'@'))
                && self.is_word_start_char(sc.ch_next)
            {
                sc.set_state(var_state);
            }
            sc.forward(); // Next character
        }
    }

    /// `LexerRaku::ProcessValidRegQlangStart`
    /// - processes a section of the document range from after a Regex / Q delimiter
    /// - returns true on success
    ///   - sets: adverbs, chOpen, chClose, chCount
    ///     ref: https://docs.raku.org/language/regexes
    #[allow(clippy::too_many_lines)]
    fn process_valid_reg_qlang_start(
        &self,
        sc: &mut StyleContext<'_>,
        mut length: SciPosition,
        type_: i32,
        words_adverbs: &mut WordList,
        dp: &mut DelimPair,
    ) -> bool {
        let start_pos = sc.current_pos as SciPosition;
        let start_len = length;
        let target_state = sc.state;
        let mut state = SCE_RAKU_DEFAULT;
        let mut str = String::new();

        // find our opening delimiter (and occurrences) / save any adverbs
        dp.opener = 0; // adverbs can be after the first delimiter
        let mut got_all_adverbs = false; // in Regex statements
        let mut got_ident = false; // regex can have an identifier: 'regex R'
        sc.set_state(state); // set state default to avoid pre-highlights
        while (dp.opener == 0 || !got_all_adverbs) && sc.more() {
            // move to the next non-space character
            let was_space = is_a_whitespace(sc.ch);
            if !got_all_adverbs && was_space {
                let len = length_to_next_char(sc, length);
                sc.forward_by(len);
            }
            length = start_len - (sc.current_pos as SciPosition - start_pos); // update length remaining

            // parse / eat an identifier (if type == RAKUTYPE_REGEX)
            if dp.opener == 0 && !got_ident && type_ == RAKUTYPE_REGEX && is_alphabet(sc.ch) {
                // eat identifier / account for special adverb :sym<name>
                let mut got_sym = false;
                while sc.more() {
                    sc.set_state(SCE_RAKU_IDENTIFIER);
                    while sc.more()
                        && (is_alpha_numeric(sc.ch_next)
                            || sc.ch_next == i32::from(b'_')
                            || sc.ch_next == i32::from(b'-'))
                    {
                        sc.forward();
                    }
                    sc.forward();
                    if got_sym && sc.ch == i32::from(b'>') {
                        sc.set_state(SCE_RAKU_OPERATOR); // '>'
                        sc.forward();
                        break;
                    } else if type_ == RAKUTYPE_REGEX && sc.matches(b":sym<") {
                        sc.set_state(SCE_RAKU_ADVERB); // ':sym'
                        sc.forward_by(4);
                        sc.set_state(SCE_RAKU_OPERATOR); // '<'
                        sc.forward();
                        got_sym = true;
                    } else {
                        break;
                    }
                }
                sc.set_state(state);
                got_ident = true;
            }
            // parse / save an adverb: RAKUTYPE_REGEX only has adverbs after delim
            //                      >= RAKUTYPE_QLANG only has adverbs before delim
            else if !got_all_adverbs
                && sc.ch == i32::from(b':')
                && !(dp.opener == 0 && got_ident)
                && !(dp.opener > 0 && type_ >= RAKUTYPE_QLANG)
            {
                sc.set_state(SCE_RAKU_ADVERB);
                while is_alpha_numeric(sc.ch_next) && sc.more() {
                    sc.forward();
                    str.push(sc.ch as u8 as char);
                }
                str.push(' ');
                sc.forward();
                sc.set_state(state);
            }
            // find starting delimiter
            else if dp.opener == 0
                && (was_space || is_valid_reg_or_q_adjacent(sc.ch))
                && is_valid_delimiter(sc.ch)
            {
                // make sure the delimiter is legal (most are)
                state = target_state;
                sc.set_state(state); // start state here...
                dp.opener = sc.ch; // this is our delimiter, get count
                if type_ < RAKUTYPE_QLANG {
                    // type is Regex
                    dp.count = 1; // has only one delimiter
                } else {
                    dp.count = get_repeat_char_count(sc, dp.opener, length);
                }
                sc.forward_by(dp.count as SciPosition);
            }
            // we must have all the adverbs by now...
            else {
                if got_all_adverbs {
                    break; // prevent infinite loop: occurs on missing open char
                }
                got_all_adverbs = true;
            }
        }

        // set word list / find a valid closing delimiter (or bomb!)
        words_adverbs.set(str.as_bytes(), false);
        dp.closer[0] = get_delimiter_close_char(dp.opener);
        dp.closer[1] = 0; // no other closer char
        dp.closer[0] > 0
    }

    /// `LexerRaku::LengthToNonWordChar`
    /// - returns the length until the next non "word" character: AlphaNum + '_'
    ///   - also sets all the parsed chars in `s`
    fn length_to_non_word_char(
        &self,
        sc: &mut StyleContext<'_>,
        length: SciPosition,
        s: &mut [u8; 100],
        offset: SciPosition,
    ) -> SciPosition {
        let mut len: SciPosition = 0;
        let max_length = if (s.len() as SciPosition - 1) < length {
            s.len() as SciPosition - 1
        } else {
            length
        };
        while len < max_length {
            let ch = sc.get_relative_character(len + offset);
            if !self.is_word_char(ch, true) {
                s[len as usize] = 0;
                break;
            }
            s[len as usize] = ch as u8;
            len += 1;
        }
        s[len as usize] = 0;
        len
    }

    /// `LexerRaku::Lex` - Main lexer method.
    fn colourise(
        &mut self,
        mut start_pos: usize,
        mut length: isize,
        mut init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut dp_embeded = DelimPair::default(); // delimiter pair: embedded comments
        let mut dp_string = DelimPair::default(); // delimiter pair: string
        let mut dp_reg_q = DelimPair::default(); // delimiter pair: Regex / Q Lang
        let mut here_delim: Vec<u8> = Vec::new(); // heredoc delimiter (if in heredoc)
        let mut here_state = 0; // heredoc state to use (Q / QQ)
        let mut num_state = 0; // number state / type
        let mut cnt_decimal: i16 = 0; // number decimal count
        let mut word_last: Vec<u8> = Vec::new(); // last word seen
        let mut ident_last: Vec<u8> = Vec::new(); // last identifier seen
        let mut adverb_last: Vec<u8> = Vec::new(); // last (single) adverb seen
        let mut last_adverbs = WordList::new(false); // last adverbs seen
        let mut type_detect = -1; // temp type detected (for regex and Q lang)

        // Backtrack to safe start position before complex quoted elements
        let mut new_start_pos = start_pos as SciPosition;
        if init_style != SCE_RAKU_DEFAULT {
            // Backtrack to last SCE_RAKU_DEFAULT or 0
            while new_start_pos > 0 {
                new_start_pos -= 1;
                if i32::from(styler.style_at(new_start_pos)) == SCE_RAKU_DEFAULT {
                    break;
                }
            }
            // Backtrack to start of line before SCE_RAKU_HEREDOC_Q?
            if init_style == SCE_RAKU_HEREDOC_Q || init_style == SCE_RAKU_HEREDOC_QQ {
                if new_start_pos > 0 {
                    new_start_pos = styler.line_start(styler.get_line(new_start_pos));
                }
            }
        } else {
            let line = styler.get_line(new_start_pos);
            if line > 0 {
                // If the previous line is a start of a q or qq heredoc, backtrack to start of line
                let start_previous_line = styler.line_start(line - 1);
                if contains_q_to(start_previous_line, new_start_pos, &mut styler) {
                    new_start_pos = start_previous_line;
                }
            }
        }

        // Re-calculate (any) changed startPos, length and initStyle state
        if new_start_pos < start_pos as SciPosition {
            init_style = SCE_RAKU_DEFAULT;
            length += start_pos as isize - new_start_pos as isize;
            start_pos = new_start_pos as usize;
        }

        // init StyleContext
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        // StyleContext Loop
        while sc.more() {
            let length_to_end = length - (sc.current_pos as SciPosition - start_pos as SciPosition); // end of range

            /* *** Determine if the current state should terminate ************** *
             * Everything within the 'switch' statement processes characters up
             * until the end of a syntax highlight section / state.
             * ****************************************************************** */
            match sc.state {
                SCE_RAKU_OPERATOR => {
                    sc.set_state(SCE_RAKU_DEFAULT);
                    // FIXME: better valid operator sequences needed?
                }
                SCE_RAKU_COMMENTLINE => {
                    if is_a_new_line(sc.ch) {
                        sc.set_state(SCE_RAKU_DEFAULT);
                    }
                }
                SCE_RAKU_COMMENTEMBED => {
                    let len = length_to_delimiter(&mut sc, &dp_embeded, length_to_end, false);
                    if len >= 0 {
                        sc.forward_by(len); // Move to end delimiter
                        sc.set_state(SCE_RAKU_DEFAULT);
                    } else {
                        sc.forward_by(length_to_end); // no end delimiter found
                    }
                }
                SCE_RAKU_POD => {
                    if sc.at_line_start && sc.matches(b"=end pod") {
                        sc.forward_by(8);
                        sc.set_state(SCE_RAKU_DEFAULT);
                    }
                }
                SCE_RAKU_STRING => {
                    // Process the string for variables: move to end delimiter
                    let len = length_to_delimiter(&mut sc, &dp_string, length_to_end, false);
                    if len >= 0 {
                        if dp_string.interpol {
                            self.process_string_vars(&mut sc, len, SCE_RAKU_STRING_VAR);
                        } else {
                            sc.forward_by(len);
                        }
                        sc.set_state(SCE_RAKU_DEFAULT);
                    } else {
                        sc.forward_by(length_to_end); // no end delimiter found
                    }
                }
                SCE_RAKU_STRING_Q | SCE_RAKU_STRING_QQ | SCE_RAKU_STRING_Q_LANG => {
                    // No string: previous char was the delimiter
                    if dp_reg_q.count == 1 && dp_reg_q.is_closer(sc.ch_prev) {
                        sc.set_state(SCE_RAKU_DEFAULT);
                    }
                    // Process the string for variables: move to end delimiter
                    else {
                        let len = length_to_delimiter(&mut sc, &dp_reg_q, length_to_end, false);
                        if len >= 0 {
                            // set (any) heredoc delimiter string
                            if last_adverbs.in_list(b"to") {
                                here_delim = get_relative_string(
                                    &mut sc,
                                    -1,
                                    len - dp_reg_q.count as SciPosition,
                                );
                                here_state = SCE_RAKU_HEREDOC_Q; // default heredoc state
                            }

                            // select variable identifiers
                            if sc.state == SCE_RAKU_STRING_QQ || last_adverbs.in_list(b"qq") {
                                self.process_string_vars(&mut sc, len, SCE_RAKU_STRING_VAR);
                                here_state = SCE_RAKU_HEREDOC_QQ; // potential heredoc state
                            } else {
                                sc.forward_by(len);
                            }
                            sc.set_state(SCE_RAKU_DEFAULT);
                        } else {
                            sc.forward_by(length_to_end); // no end delimiter found
                        }
                    }
                }
                SCE_RAKU_HEREDOC_Q | SCE_RAKU_HEREDOC_QQ => {
                    let len = length_to_end_heredoc(&mut sc, length_to_end, &here_delim);
                    if len >= 0 {
                        // select variable identifiers
                        if sc.state == SCE_RAKU_HEREDOC_QQ {
                            self.process_string_vars(&mut sc, len, SCE_RAKU_STRING_VAR);
                        } else {
                            sc.forward_by(len);
                        }
                        sc.set_state(SCE_RAKU_DEFAULT);
                    } else {
                        sc.forward_by(length_to_end); // no end delimiter found
                    }
                    here_delim.clear(); // clear heredoc delimiter
                }
                SCE_RAKU_REGEX => {
                    // account for typeDetect = RAKUTYPE_REGEX_S/TR/Y
                    while sc.state == SCE_RAKU_REGEX {
                        // No string: previous char was the delimiter
                        if dp_reg_q.count == 1 && dp_reg_q.is_closer(sc.ch_prev) {
                            if self.process_regex_twin_capture(
                                &mut sc,
                                length_to_end,
                                &mut type_detect,
                                &dp_reg_q,
                            ) {
                                continue;
                            }
                            sc.set_state(SCE_RAKU_DEFAULT);
                            break;
                        }
                        // Process the string for variables: move to end delimiter
                        else {
                            let len = length_to_delimiter(&mut sc, &dp_reg_q, length_to_end, false);
                            if len >= 0 {
                                self.process_string_vars(&mut sc, len, SCE_RAKU_REGEX_VAR);
                                if self.process_regex_twin_capture(
                                    &mut sc,
                                    length_to_end,
                                    &mut type_detect,
                                    &dp_reg_q,
                                ) {
                                    continue;
                                }
                                sc.set_state(SCE_RAKU_DEFAULT);
                                break;
                            } else {
                                sc.forward_by(length_to_end); // no end delimiter found
                                break;
                            }
                        }
                    }
                }
                SCE_RAKU_NUMBER => {
                    // The reference `break`s out of the whole state switch for
                    // the interval operator and the too-many-decimals cases,
                    // skipping the number type validation below.
                    let mut skip_type_check = false;
                    if sc.ch == i32::from(b'.') {
                        if sc.ch_next == i32::from(b'.') {
                            // '..' is an operator
                            sc.set_state(SCE_RAKU_OPERATOR);
                            sc.forward();
                            if sc.ch_next == i32::from(b'.') {
                                // '...' is also an operator
                                sc.forward();
                            }
                            skip_type_check = true;
                        } else if num_state > RAKUNUM_FLOAT_EXP
                            && (cnt_decimal < 1 || num_state == RAKUNUM_VERSION)
                        {
                            cnt_decimal += 1;
                            sc.forward();
                        } else {
                            sc.set_state(SCE_RAKU_DEFAULT);
                            skip_type_check = true; // too many decimal places
                        }
                    }
                    if !skip_type_check {
                        match num_state {
                            RAKUNUM_BINARY => {
                                if !self.is_number_char(sc.ch, 2) {
                                    sc.set_state(SCE_RAKU_DEFAULT);
                                }
                            }
                            RAKUNUM_OCTAL => {
                                if !self.is_number_char(sc.ch, 8) {
                                    sc.set_state(SCE_RAKU_DEFAULT);
                                }
                            }
                            RAKUNUM_HEX => {
                                if !self.is_number_char(sc.ch, 16) {
                                    sc.set_state(SCE_RAKU_DEFAULT);
                                }
                            }
                            RAKUNUM_DECIMAL | RAKUNUM_VERSION => {
                                if !self.is_number_char(sc.ch, 10) {
                                    sc.set_state(SCE_RAKU_DEFAULT);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                SCE_RAKU_WORD | SCE_RAKU_FUNCTION | SCE_RAKU_TYPEDEF | SCE_RAKU_ADVERB => {
                    sc.set_state(SCE_RAKU_DEFAULT);
                }
                SCE_RAKU_MU | SCE_RAKU_POSITIONAL | SCE_RAKU_ASSOCIATIVE | SCE_RAKU_CALLABLE
                | SCE_RAKU_IDENTIFIER | SCE_RAKU_GRAMMAR | SCE_RAKU_CLASS => {
                    sc.set_state(SCE_RAKU_DEFAULT);
                }
                _ => {}
            }

            /* *** Determine if a new state should be entered ******************* *
             * Everything below here identifies the beginning of a state, all or part
             * of the characters within this state are processed here, the rest are
             * completed above in the terminate state section.
             * ****************************************************************** */
            if sc.state == SCE_RAKU_DEFAULT {
                // --- Single line comment
                if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_RAKU_COMMENTLINE);
                }
                // --- POD block
                else if sc.at_line_start && sc.matches(b"=begin pod") {
                    sc.set_state(SCE_RAKU_POD);
                    sc.forward_by(10);
                }
                // --- String (normal)
                else if sc.ch_prev != i32::from(b'\\')
                    && is_valid_quote_opener(sc.ch, &mut dp_string, RAKUDELIM_QUOTE)
                {
                    sc.set_state(SCE_RAKU_STRING);
                }
                // --- String (Q Language) ----------------------------------------
                //   - https://docs.raku.org/language/quoting
                //   - Q :adverb :adverb //;
                //   - q,qx,qw,qq,qqx,qqw,qqww :adverb :adverb //;
                else if is_q_lang_start_at_sc_pos(&mut sc, &mut type_detect, length_to_end) {
                    let mut state = SCE_RAKU_STRING_Q_LANG;
                    let mut forward: SciPosition = 1; // single char ident (default)
                    if type_detect > RAKUTYPE_QLANG {
                        state = SCE_RAKU_STRING_Q;
                        if type_detect == RAKUTYPE_STR_WQ {
                            forward = 0; // no char ident
                        }
                    }
                    if type_detect > RAKUTYPE_STR_Q {
                        if type_detect == RAKUTYPE_STR_QQ {
                            state = SCE_RAKU_STRING_QQ;
                        }
                        forward += 1; // two char ident
                    }
                    if type_detect > RAKUTYPE_STR_QQ {
                        forward += 1; // three char ident
                    }
                    if type_detect == RAKUTYPE_STR_QQWW {
                        forward += 1; // four char ident
                    }

                    // Proceed: check for a valid character after statement
                    if is_valid_reg_or_q_adjacent(sc.get_relative(forward, 0))
                        || type_detect == RAKUTYPE_QLANG
                    {
                        sc.set_state(state);
                        sc.forward_by(forward);
                        last_adverbs.clear();

                        // Process: adverbs / opening delimiter / adverbs after delim
                        if self.process_valid_reg_qlang_start(
                            &mut sc,
                            length_to_end,
                            type_detect,
                            &mut last_adverbs,
                            &mut dp_reg_q,
                        ) {
                            sc.set_state(state);
                        }
                    }
                }
                // --- Regex (rx/s/m/tr/y) ----------------------------------------
                //   - https://docs.raku.org/language/regexes
                else if is_regex_start_at_sc_pos(&mut sc, &mut type_detect, &self.set_operator)
                    || self.regex_ident.in_list(&word_last)
                {
                    if type_detect == -1 {
                        // must be a regex identifier word
                        word_last.clear();
                        type_detect = RAKUTYPE_REGEX;
                    }
                    let mut forward: SciPosition = 0; // no ident (RAKUTYPE_REGEX, RAKUTYPE_REGEX_NORM)
                    if type_detect > 0 && type_detect != RAKUTYPE_REGEX {
                        forward += 1; // single char ident
                    }
                    if type_detect > RAKUTYPE_REGEX {
                        forward += 1; // two char ident
                    }

                    // Proceed: check for a valid character after statement
                    if is_valid_reg_or_q_adjacent(sc.get_relative(forward, 0))
                        || type_detect == RAKUTYPE_REGEX_NORM
                    {
                        sc.set_state(SCE_RAKU_REGEX);
                        sc.forward_by(forward);
                        last_adverbs.clear();

                        // Process: adverbs / opening delimiter / adverbs after delim
                        if self.process_valid_reg_qlang_start(
                            &mut sc,
                            length_to_end,
                            type_detect,
                            &mut last_adverbs,
                            &mut dp_reg_q,
                        ) {
                            sc.set_state(SCE_RAKU_REGEX);
                        }
                    }
                }
                // --- Numbers ----------------------------------------------------
                else if is_valid_ident_precede(sc.ch_prev)
                    && (self.is_number_char(sc.ch, 10)
                        || (sc.ch == i32::from(b'v')
                            && self.is_number_char(sc.ch_next, 10)
                            && word_last == b"use"))
                {
                    num_state = RAKUNUM_DECIMAL; // default: decimal (base 10)
                    cnt_decimal = 0;
                    sc.set_state(SCE_RAKU_NUMBER);
                    if sc.ch == i32::from(b'v') {
                        // forward past 'v'
                        sc.forward();
                    }
                    if word_last == b"use" {
                        // package version number
                        num_state = RAKUNUM_VERSION;
                    } else if sc.ch == i32::from(b'0') {
                        // other type of number
                        match sc.ch_next {
                            c if c == i32::from(b'b') => num_state = RAKUNUM_BINARY, // binary (base 2)
                            c if c == i32::from(b'o') => num_state = RAKUNUM_OCTAL, // octal (base 8)
                            c if c == i32::from(b'x') => num_state = RAKUNUM_HEX, // hexadecimal (base 16)
                            _ => {}
                        }
                        if num_state != RAKUNUM_DECIMAL {
                            sc.forward(); // forward to number type char
                        }
                    }
                }
                // --- Keywords / functions / types / barewords -------------------
                else if (sc.current_pos == 0
                    || sc.at_line_start
                    || is_valid_ident_precede(sc.ch_prev))
                    && self.is_word_start_char(sc.ch)
                {
                    let mut s = [0u8; 100];
                    let len = self.length_to_non_word_char(&mut sc, length_to_end, &mut s, 0);
                    let word = &s[..len as usize];
                    if self.keywords.in_list(word) {
                        sc.set_state(SCE_RAKU_WORD); // Keywords
                    } else if self.functions.in_list(word) {
                        sc.set_state(SCE_RAKU_FUNCTION); // Functions
                    } else if self.types_basic.in_list(word) {
                        sc.set_state(SCE_RAKU_TYPEDEF); // Types (basic)
                    } else if self.types_composite.in_list(word) {
                        sc.set_state(SCE_RAKU_TYPEDEF); // Types (composite)
                    } else if self.types_domain_specific.in_list(word) {
                        sc.set_state(SCE_RAKU_TYPEDEF); // Types (domain-specific)
                    } else if self.types_exceptions.in_list(word) {
                        sc.set_state(SCE_RAKU_TYPEDEF); // Types (exceptions)
                    } else {
                        if word_last == b"class" {
                            sc.set_state(SCE_RAKU_CLASS); // a Class ident
                        } else if word_last == b"grammar" {
                            sc.set_state(SCE_RAKU_GRAMMAR); // a Grammar ident
                        } else {
                            sc.set_state(SCE_RAKU_IDENTIFIER); // Bareword
                        }
                        ident_last = word.to_vec(); // save identifier
                    }
                    if adverb_last == b"sym" {
                        // special adverb ":sym"
                        sc.set_state(SCE_RAKU_IDENTIFIER); // treat as identifier
                        ident_last = word.to_vec(); // save identifier
                    }
                    if sc.state != SCE_RAKU_IDENTIFIER {
                        word_last = word.to_vec(); // save word
                    }
                    sc.forward_by(len - 1); // ...forward past word
                }
                // --- Adverbs ----------------------------------------------------
                else if sc.ch == i32::from(b':') && self.is_word_start_char(sc.ch_next) {
                    let mut s = [0u8; 100];
                    let len = self.length_to_non_word_char(&mut sc, length_to_end, &mut s, 1);
                    let word = &s[..len as usize];
                    if self.adverbs.in_list(word) {
                        sc.set_state(SCE_RAKU_ADVERB); // Adverbs (begin with ':')
                        adverb_last = word.to_vec(); // save word
                        sc.forward_by(len); // ...forward past word (less offset: 1)
                    }
                }
                // --- Identifiers: $mu / @positional / %associative / &callable --
                //     see: https://docs.raku.org/language/variables
                else if self.set_sigil.contains(sc.ch)
                    && (self.set_twigil.contains(sc.ch_next)
                        || self.set_special_var.contains(sc.ch_next)
                        || self.is_word_start_char(sc.ch_next))
                {
                    // State based on sigil
                    match sc.ch {
                        c if c == i32::from(b'$') => sc.set_state(SCE_RAKU_MU),
                        c if c == i32::from(b'@') => sc.set_state(SCE_RAKU_POSITIONAL),
                        c if c == i32::from(b'%') => sc.set_state(SCE_RAKU_ASSOCIATIVE),
                        c if c == i32::from(b'&') => sc.set_state(SCE_RAKU_CALLABLE),
                        _ => {}
                    }
                    let state = sc.state;
                    sc.forward();
                    let mut ch_delim: i32 = 0;
                    if self.set_special_var.contains(sc.ch) && !self.set_word.contains(sc.ch_next) {
                        // Process Special Var
                        ch_delim = -1;
                    } else if self.set_twigil.contains(sc.ch) {
                        // Process Twigil
                        sc.set_state(SCE_RAKU_OPERATOR);
                        if sc.ch == i32::from(b'<') && self.set_word.contains(sc.ch_next) {
                            ch_delim = i32::from(b'>');
                        }
                        sc.forward();
                        sc.set_state(state);
                    }

                    // Process (any) identifier
                    if ch_delim >= 0 {
                        let mut s = [0u8; 100];
                        let len = self.length_to_non_word_char(&mut sc, length_to_end, &mut s, 0);
                        sc.forward_by(len - 1);
                        if ch_delim > 0 && sc.ch_next == ch_delim {
                            sc.forward();
                            sc.set_state(SCE_RAKU_OPERATOR);
                        }
                        ident_last = s[..len as usize].to_vec(); // save identifier
                    }
                }
                // --- Operators --------------------------------------------------
                else if self.is_operator_char(sc.ch) {
                    // FIXME: better valid operator sequences needed?
                    sc.set_state(SCE_RAKU_OPERATOR);
                }
                // --- Heredoc: begin ---------------------------------------------
                else if !here_delim.is_empty() && sc.at_line_end {
                    if is_a_new_line(sc.ch) {
                        sc.forward(); // skip a possible CRLF situation
                    }
                    sc.set_state(here_state);
                }

                // Reset words: on operator semi-colon OR '}' (end of statement)
                if sc.state == SCE_RAKU_OPERATOR
                    && (sc.ch == i32::from(b';') || sc.ch == i32::from(b'}'))
                {
                    word_last.clear();
                    ident_last.clear();
                    adverb_last.clear();
                }
            }
            /* *** Determine if an "embedded comment" is to be entered ********** *
             * This type of embedded comment section, or multi-line comment comes
             * after a normal comment has begun... e.g: #`[ ... ]
             * ****************************************************************** */
            else if sc.state == SCE_RAKU_COMMENTLINE
                && sc.ch_prev == i32::from(b'#')
                && sc.ch == i32::from(b'`')
            {
                if is_bracket_open_char(sc.ch_next) {
                    sc.forward(); // Condition met for "embedded comment"
                    dp_embeded.opener = sc.ch;

                    // Find the opposite (termination) closing bracket (if any)
                    dp_embeded.closer[0] = get_bracket_close_char(dp_embeded.opener);
                    if dp_embeded.closer[0] > 0 {
                        // Enter "embedded comment"
                        // Find multiple opening character occurrence
                        dp_embeded.count =
                            get_repeat_char_count(&mut sc, dp_embeded.opener, length_to_end);
                        sc.set_state(SCE_RAKU_COMMENTEMBED);
                        sc.forward_by(dp_embeded.count as SciPosition - 1); // incremented in the next loop
                    }
                }
            }

            sc.forward();
        }

        // And we're done...
        sc.complete();
    }

    /// `LexerRaku::Fold`
    /// - Main fold method
    ///   NOTE: although Raku uses and supports UNICODE characters, we're only looking
    ///   at normal chars here, using 'SafeGetCharAt' - for folding purposes
    ///   that is all we need.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // init LexAccessor / return if fold option is off
        if !self.options.fold {
            return;
        }
        let mut styler = LexAccessor::new(doc);

        // init char and line positions
        let end_pos = start_pos as isize + length;
        let mut start_pos = start_pos as isize;
        let mut line_current = styler.get_line(start_pos);

        // Backtrack to last SCE_RAKU_DEFAULT line
        if start_pos > 0 && line_current > 0 {
            while line_current > 0 && i32::from(styler.style_at(start_pos)) != SCE_RAKU_DEFAULT {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
            }
            line_current = styler.get_line(start_pos);
        }
        let mut line_start_next = styler.line_start(line_current + 1);
        // The reference also tracks `lineStart` (starts at startPos, then the
        // previous `lineStartNext` at each EOL) for the atLineStart test.
        let mut line_start = start_pos;

        // init line folding level
        let mut level_prev = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_prev = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_current = level_prev;

        // init char and style variables
        let mut ch_next = styler.char_at(start_pos);
        let mut style_prev = if start_pos > 0 {
            i32::from(styler.style_at(start_pos - 1))
        } else {
            0
        };
        let mut style_next = i32::from(styler.style_at(start_pos));
        let mut style_next_start_line = i32::from(styler.style_at(line_start_next));
        let mut visible_chars = 0;
        let mut was_comment_multi = false;

        // main loop
        let mut i = start_pos;
        while i < end_pos {
            // next char, style and flags
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = i == line_start_next - 1;
            let at_line_start = i == line_start;

            // --- Comments / Multi-line / POD ------------------------------------
            if self.options.fold_comment {
                // Multi-line
                if self.options.fold_comment_multiline {
                    if style == SCE_RAKU_COMMENTLINE
                        && at_line_start
                        && ch == b'#'
                        && ch_next == b'`'
                        && style_next_start_line == SCE_RAKU_COMMENTEMBED
                    {
                        level_current += 1;
                        was_comment_multi = true; // don't confuse line comments
                    } else if style == SCE_RAKU_COMMENTEMBED
                        && at_line_start
                        && style_next_start_line != SCE_RAKU_COMMENTEMBED
                    {
                        level_current -= 1;
                    }
                }

                // Line comments
                if !was_comment_multi
                    && at_eol
                    && style_prev == SCE_RAKU_COMMENTLINE
                    && is_comment_line(line_current, &mut styler, SCE_RAKU_COMMENTLINE)
                {
                    if !is_comment_line(line_current - 1, &mut styler, SCE_RAKU_COMMENTLINE)
                        && is_comment_line(line_current + 1, &mut styler, SCE_RAKU_COMMENTLINE)
                    {
                        level_current += 1;
                    } else if is_comment_line(line_current - 1, &mut styler, SCE_RAKU_COMMENTLINE)
                        && !is_comment_line(line_current + 1, &mut styler, SCE_RAKU_COMMENTLINE)
                    {
                        level_current -= 1;
                    }
                }

                // POD
                if self.options.fold_comment_pod && at_line_start && style == SCE_RAKU_POD {
                    if styler.matches(i, b"=begin") {
                        level_current += 1;
                    } else if styler.matches(i, b"=end") {
                        level_current -= 1;
                    }
                }
            }

            // --- Code block -----------------------------------------------------
            if style == SCE_RAKU_OPERATOR {
                if ch == b'{' {
                    if level_current < level_prev {
                        level_prev -= 1;
                    }
                    level_current += 1;
                } else if ch == b'}' {
                    level_current -= 1;
                }
            }

            // --- at end of line / range / apply fold ----------------------------
            if at_eol {
                let mut level = level_prev;

                // set level flags
                level |= level_current << 16;
                if visible_chars == 0 && self.options.fold_compact {
                    level |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
                    level |= SC_FOLDLEVELHEADERFLAG;
                }
                if level != styler.level_at(line_current) {
                    styler.set_level(line_current, level);
                }
                line_current += 1;
                line_start = line_start_next;
                line_start_next = styler.line_start(line_current + 1);
                style_next_start_line = i32::from(styler.style_at(line_start_next));
                level_prev = level_current;
                visible_chars = 0;
                was_comment_multi = false;
            }

            // increment visibleChars / set previous char
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            style_prev = style;
            i += 1;
        }

        // Done: set real level of the next line
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerRaku {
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
            1 => Some(&mut self.functions),
            2 => Some(&mut self.types_basic),
            3 => Some(&mut self.types_composite),
            4 => Some(&mut self.types_domain_specific),
            5 => Some(&mut self.types_exceptions),
            6 => Some(&mut self.adverbs),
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

    fn get_name(&mut self) -> String {
        "raku".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_RAKU
    }
}

/// Module descriptor for the `raku` lexer.
pub static LM_RAKU: LexerModule = LexerModule {
    language: SCLEX_RAKU,
    language_name: "raku",
    word_list_descriptions: Some(RAKU_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerRaku::new()),
};
