//! Lexer for Hollywood.
//!
//! Port of Lexilla's `lexers/LexHollywood.cxx` (written by Andreas Falkenhahn,
//! based on the BlitzBasic/PureBasic/Lua lexers): the 128-entry character
//! classification table where `.` counts as an identifier (plugin commands
//! like `pdf.OpenDocument()`), `;` line comments and `/* */` block comments
//! that do not close inside strings, `[[ ]]` string blocks, `"` strings,
//! `$` and `0x` hex numbers, `.5` style numbers, `@` preprocessor tokens and
//! `#` constants. Four keyword lists classify identifiers with later lists
//! overwriting earlier ones. Folding on `function`/`endfunction` with the
//! `fold` and `fold.compact` options.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/* Bits:
 * 1  - whitespace
 * 2  - operator
 * 4  - identifier
 * 8  - decimal digit
 * 16 - hex digit
 * 32 - bin digit
 * 64 - letter
 */
const CHARACTER_CLASSIFICATION: [i32; 128] = [
    0, // NUL ($0)
    0, // SOH ($1)
    0, // STX ($2)
    0, // ETX ($3)
    0, // EOT ($4)
    0, // ENQ ($5)
    0, // ACK ($6)
    0, // BEL ($7)
    0, // BS ($8)
    1, // HT ($9)
    1, // LF ($A)
    0, // VT ($B)
    0, // FF ($C)
    1, // CR ($D)
    0, // SO ($E)
    0, // SI ($F)
    0, // DLE ($10)
    0, // DC1 ($11)
    0, // DC2 ($12)
    0, // DC3 ($13)
    0, // DC4 ($14)
    0, // NAK ($15)
    0, // SYN ($16)
    0, // ETB ($17)
    0, // CAN ($18)
    0, // EM ($19)
    0, // SUB ($1A)
    0, // ESC ($1B)
    0, // FS ($1C)
    0, // GS ($1D)
    0, // RS ($1E)
    0, // US ($1F)
    1, // space ($20)
    4, // ! ($21)
    0, // " ($22)
    0, // # ($23)
    4, // $ ($24)
    2, // % ($25)
    2, // & ($26)
    2, // ' ($27)
    2, // ( ($28)
    2, // ) ($29)
    2, // * ($2A)
    2, // + ($2B)
    2, // , ($2C)
    2, // - ($2D)
    // NB: we treat "." as an identifier although it is also an operator and a decimal digit
    // the reason why we treat it as an identifier is to support syntax highlighting for
    // plugin commands which always use a "." in their names, e.g. pdf.OpenDocument();
    // we handle the decimal digit case manually below so that 3.1415 and .123 is styled correctly
    // the collateral damage of treating "." as an identifier is that "." is never styled
    // SCE_HOLLYWOOD_OPERATOR
    4,  // . ($2E)
    2,  // / ($2F)
    28, // 0 ($30)
    28, // 1 ($31)
    28, // 2 ($32)
    28, // 3 ($33)
    28, // 4 ($34)
    28, // 5 ($35)
    28, // 6 ($36)
    28, // 7 ($37)
    28, // 8 ($38)
    28, // 9 ($39)
    2,  // : ($3A)
    2,  // ; ($3B)
    2,  // < ($3C)
    2,  // = ($3D)
    2,  // > ($3E)
    2,  // ? ($3F)
    0,  // @ ($40)
    84, // A ($41)
    84, // B ($42)
    84, // C ($43)
    84, // D ($44)
    84, // E ($45)
    84, // F ($46)
    68, // G ($47)
    68, // H ($48)
    68, // I ($49)
    68, // J ($4A)
    68, // K ($4B)
    68, // L ($4C)
    68, // M ($4D)
    68, // N ($4E)
    68, // O ($4F)
    68, // P ($50)
    68, // Q ($51)
    68, // R ($52)
    68, // S ($53)
    68, // T ($54)
    68, // U ($55)
    68, // V ($56)
    68, // W ($57)
    68, // X ($58)
    68, // Y ($59)
    68, // Z ($5A)
    2,  // [ ($5B)
    2,  // \ ($5C)
    2,  // ] ($5D)
    2,  // ^ ($5E)
    68, // _ ($5F)
    2,  // ` ($60)
    84, // a ($61)
    84, // b ($62)
    84, // c ($63)
    84, // d ($64)
    84, // e ($65)
    84, // f ($66)
    68, // g ($67)
    68, // h ($68)
    68, // i ($69)
    68, // j ($6A)
    68, // k ($6B)
    68, // l ($6C)
    68, // m ($6D)
    68, // n ($6E)
    68, // o ($6F)
    68, // p ($70)
    68, // q ($71)
    68, // r ($72)
    68, // s ($73)
    68, // t ($74)
    68, // u ($75)
    68, // v ($76)
    68, // w ($77)
    68, // x ($78)
    68, // y ($79)
    68, // z ($7A)
    2,  // { ($7B)
    2,  // | ($7C)
    2,  // } ($7D)
    2,  // ~ ($7E)
    0,  // &#127; ($7F)
];

/// `IsSpace`.
fn is_hollywood_space(c: i32) -> bool {
    crate::character_set::is_ascii_char(c) && (CHARACTER_CLASSIFICATION[c as usize] & 1) != 0
}

/// `IsOperator`.
fn is_hollywood_operator(c: i32) -> bool {
    crate::character_set::is_ascii_char(c) && (CHARACTER_CLASSIFICATION[c as usize] & 2) != 0
}

/// `IsIdentifier`.
fn is_hollywood_identifier(c: i32) -> bool {
    crate::character_set::is_ascii_char(c) && (CHARACTER_CLASSIFICATION[c as usize] & 4) != 0
}

/// `IsDigit`.
fn is_hollywood_digit(c: i32) -> bool {
    crate::character_set::is_ascii_char(c) && (CHARACTER_CLASSIFICATION[c as usize] & 8) != 0
}

/// `IsHexDigit`.
fn is_hollywood_hex_digit(c: i32) -> bool {
    crate::character_set::is_ascii_char(c) && (CHARACTER_CLASSIFICATION[c as usize] & 16) != 0
}

/// `LowerCase`.
fn lower_case(c: i32) -> i32 {
    if c >= i32::from(b'A') && c <= i32::from(b'Z') {
        return i32::from(b'a') + c - i32::from(b'A');
    }
    c
}

/// `CheckHollywoodFoldPoint`.
fn check_hollywood_fold_point(token: &[u8]) -> i32 {
    if token == b"function" {
        return 1;
    }
    if token == b"endfunction" {
        return -1;
    }
    0
}

const HOLLYWOOD_WORD_LISTS: &[&str] = &[
    "Hollywood keywords",
    "Hollywood standard API functions",
    "Hollywood plugin API functions",
    "Hollywood plugin methods",
];

/// Options used for LexerHollywood (`OptionsHollywood`).
#[derive(Default)]
struct OptionsHollywood {
    fold: bool,
    fold_compact: bool,
}

fn make_option_set() -> OptionSet<OptionsHollywood> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsHollywood, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsHollywood, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_word_list_sets(HOLLYWOOD_WORD_LISTS);
    os
}

pub struct LexerHollywood {
    keywordlists: Vec<WordList>,
    options: OptionsHollywood,
    option_set: OptionSet<OptionsHollywood>,
}

impl Default for LexerHollywood {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerHollywood {
    pub fn new() -> Self {
        Self {
            keywordlists: (0..4).map(|_| WordList::new(false)).collect(),
            options: OptionsHollywood {
                fold: false,
                fold_compact: false,
            },
            option_set: make_option_set(),
        }
    }

    /// `LexerHollywood::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        styler.start_at(start_pos);
        let mut in_string = false;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        // Can't use sc.More() here else we miss the last character
        loop {
            if sc.at_line_start {
                in_string = false;
            }

            if sc.ch == i32::from(b'"') && sc.ch_prev != i32::from(b'\\') {
                in_string = !in_string;
            }

            if sc.state == SCE_HOLLYWOOD_IDENTIFIER {
                if !is_hollywood_identifier(sc.ch) {
                    let mut s = [0u8; 100];
                    let kstates: [i32; 4] = [
                        SCE_HOLLYWOOD_KEYWORD,
                        SCE_HOLLYWOOD_STDAPI,
                        SCE_HOLLYWOOD_PLUGINAPI,
                        SCE_HOLLYWOOD_PLUGINMETHOD,
                    ];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    let word = &s[..len];
                    for i in 0..4 {
                        if self.keywordlists[i].in_list(word) {
                            sc.change_state(kstates[i]);
                        }
                    }
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_OPERATOR {
                // always reset to default on operators because otherwise
                // comments won't be recognized in sequences like "+/* Hello*/"
                // --> "+/*" would be recognized as a sequence of operators

                // if (!IsOperator(sc.ch)) sc.SetState(SCE_HOLLYWOOD_DEFAULT);
                sc.set_state(SCE_HOLLYWOOD_DEFAULT);
            } else if sc.state == SCE_HOLLYWOOD_PREPROCESSOR {
                if !is_hollywood_identifier(sc.ch) {
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_CONSTANT {
                if !is_hollywood_identifier(sc.ch) {
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_NUMBER {
                if !is_hollywood_digit(sc.ch) && sc.ch != i32::from(b'.') {
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_HEXNUMBER {
                if !is_hollywood_hex_digit(sc.ch) {
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_STRING {
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_HOLLYWOOD_DEFAULT);
                }
                if sc.at_line_end {
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_COMMENT {
                if sc.at_line_end {
                    sc.set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_COMMENTBLOCK {
                if sc.matches(b"*/") && !in_string {
                    sc.forward();
                    sc.forward_set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            } else if sc.state == SCE_HOLLYWOOD_STRINGBLOCK {
                if sc.matches(b"]]") && !in_string {
                    sc.forward();
                    sc.forward_set_state(SCE_HOLLYWOOD_DEFAULT);
                }
            }

            if sc.state == SCE_HOLLYWOOD_DEFAULT {
                if sc.matches_char(b';') {
                    sc.set_state(SCE_HOLLYWOOD_COMMENT);
                } else if sc.matches(b"/*") {
                    sc.set_state(SCE_HOLLYWOOD_COMMENTBLOCK);
                    sc.forward();
                } else if sc.matches(b"[[") {
                    sc.set_state(SCE_HOLLYWOOD_STRINGBLOCK);
                    sc.forward();
                } else if sc.matches_char(b'"') {
                    sc.set_state(SCE_HOLLYWOOD_STRING);
                } else if sc.matches_char(b'$') {
                    sc.set_state(SCE_HOLLYWOOD_HEXNUMBER);
                } else if sc.matches(b"0x") || sc.matches(b"0X") {
                    // must be before IsDigit() because of 0x
                    sc.set_state(SCE_HOLLYWOOD_HEXNUMBER);
                    sc.forward();
                } else if sc.ch == i32::from(b'.')
                    && (sc.ch_next >= i32::from(b'0') && sc.ch_next <= i32::from(b'9'))
                {
                    // ".1234" style numbers
                    sc.set_state(SCE_HOLLYWOOD_NUMBER);
                    sc.forward();
                } else if is_hollywood_digit(sc.ch) {
                    sc.set_state(SCE_HOLLYWOOD_NUMBER);
                } else if sc.matches_char(b'#') {
                    sc.set_state(SCE_HOLLYWOOD_CONSTANT);
                } else if sc.matches_char(b'@') {
                    sc.set_state(SCE_HOLLYWOOD_PREPROCESSOR);
                } else if is_hollywood_operator(sc.ch) {
                    sc.set_state(SCE_HOLLYWOOD_OPERATOR);
                } else if is_hollywood_identifier(sc.ch) {
                    sc.set_state(SCE_HOLLYWOOD_IDENTIFIER);
                }
            }

            if !sc.more() {
                break;
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `LexerHollywood::Fold`.
    fn fold_hollywood(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let length_doc = start_pos + length as usize;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut done = false;
        let mut word = [0u8; 256];
        let mut wordlen = 0usize;

        let mut i = start_pos;
        while i < length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i as isize + 1, b' ');
            let style = style_next;
            style_next = i32::from(styler.style_at(i as isize + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if !done {
                if wordlen != 0 {
                    // are we scanning a token already?
                    word[wordlen] = lower_case(i32::from(ch)) as u8;
                    if !is_hollywood_identifier(i32::from(ch)) {
                        // done with token
                        word[wordlen] = 0;
                        let len = wordlen;
                        level_current += check_hollywood_fold_point(&word[..len]);
                        done = true;
                    } else if wordlen < 255 {
                        wordlen += 1;
                    }
                } else {
                    // start scanning at first non-whitespace character
                    if !is_hollywood_space(i32::from(ch)) {
                        if style != SCE_HOLLYWOOD_COMMENTBLOCK
                            && is_hollywood_identifier(i32::from(ch))
                        {
                            word[0] = lower_case(i32::from(ch)) as u8;
                            wordlen = 1;
                        } else {
                            // done with this line
                            done = true;
                        }
                    }
                }
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev) && (visible_chars > 0) {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
                done = false;
                wordlen = 0;
            }
            if !is_hollywood_space(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later

        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerHollywood {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold_hollywood(start_pos, length_doc, init_style, doc);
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
        if crate::AnyOf!(n, 0, 1, 2, 3) {
            // The reference compares against a freshly built list so an
            // identical list reports no modification.
            if self.keywordlists[n as usize].set(wl, false) {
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
        "hollywood".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_HOLLYWOOD
    }
}

/// Module descriptor for the `hollywood` lexer.
pub static LM_HOLLYWOOD: LexerModule = LexerModule {
    language: SCLEX_HOLLYWOOD,
    language_name: "hollywood",
    word_list_descriptions: Some(HOLLYWOOD_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerHollywood::new()),
};
