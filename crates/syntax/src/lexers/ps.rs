//! Lexer for PostScript.
//!
//! Port of Lexilla's `lexers/LexPS.cxx`: `%` comments with the `%%` DSC
//! machinery (`%%Header:` values, `%%+` continuation values), numbers with
//! radix syntax (`16#FF`), exponent and point detection falling back to
//! names, `/literal` and `//immediately-evaluated` names, `[ ]` `{ }`
//! `<< >>` delimiters, `(text)` strings with nested parens riding the line
//! state, `<hex>` strings and `<~Base85~>` strings with bad-character
//! styling, the `ps.level` property gating keyword sets 1-3, and `{ }`
//! procedure folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const PS_WORD_LIST_DESC: &[&str] = &[
    "PS Level 1 operators",
    "PS Level 2 operators",
    "PS Level 3 operators",
    "RIP-specific operators",
    "User-defined operators",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer PS SCLEX_PS SCE_PS_:
    LexicalClass {
        value: 0,
        name: "SCE_PS_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_PS_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_PS_DSC_COMMENT",
        tags: "comment line dsc",
        description: "DSC comment",
    },
    LexicalClass {
        value: 3,
        name: "SCE_PS_DSC_VALUE",
        tags: "comment line dsc",
        description: "DSC comment value",
    },
    LexicalClass {
        value: 4,
        name: "SCE_PS_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 5,
        name: "SCE_PS_NAME",
        tags: "identifier",
        description: "Name",
    },
    LexicalClass {
        value: 6,
        name: "SCE_PS_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 7,
        name: "SCE_PS_LITERAL",
        tags: "identifier",
        description: "Literal",
    },
    LexicalClass {
        value: 8,
        name: "SCE_PS_IMMEVAL",
        tags: "identifier",
        description: "Immediately evaluated literal",
    },
    LexicalClass {
        value: 9,
        name: "SCE_PS_PAREN_ARRAY",
        tags: "operator",
        description: "Array parenthesis",
    },
    LexicalClass {
        value: 10,
        name: "SCE_PS_PAREN_DICT",
        tags: "operator",
        description: "Dictionary parenthesis",
    },
    LexicalClass {
        value: 11,
        name: "SCE_PS_PAREN_PROC",
        tags: "operator",
        description: "Procedure parenthesis",
    },
    LexicalClass {
        value: 12,
        name: "SCE_PS_TEXT",
        tags: "literal string",
        description: "Text",
    },
    LexicalClass {
        value: 13,
        name: "SCE_PS_HEXSTRING",
        tags: "literal string",
        description: "Hexadecimal string",
    },
    LexicalClass {
        value: 14,
        name: "SCE_PS_BASE85STRING",
        tags: "literal string",
        description: "Base85 string",
    },
    LexicalClass {
        value: 15,
        name: "SCE_PS_BADSTRINGCHAR",
        tags: "error literal string",
        description: "Bad string character",
    },
];

/// `IsASelfDelimitingChar`.
fn is_a_self_delimiting_char(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'/'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'%')
    )
}

/// `IsAWhitespaceChar`.
fn is_a_whitespace_char(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b' '),
        i32::from(b'\t'),
        i32::from(b'\r'),
        i32::from(b'\n'),
        i32::from(b'\x0c'),
        0
    )
}

/// `IsABaseNDigit`.
fn is_a_base_n_digit(ch: i32, base: i32) -> bool {
    let mut maxdig = i32::from(b'9');
    let mut letterext: i32 = -1;

    if base <= 10 {
        maxdig = i32::from(b'0') + base - 1;
    } else {
        letterext = base - 11;
    }

    (ch >= i32::from(b'0') && ch <= maxdig)
        || (ch >= i32::from(b'A') && ch <= i32::from(b'A') + letterext)
        || (ch >= i32::from(b'a') && ch <= i32::from(b'a') + letterext)
}

/// `IsABase85Char`.
fn is_a_base85_char(ch: i32) -> bool {
    (ch >= i32::from(b'!') && ch <= i32::from(b'u')) || ch == i32::from(b'z')
}

pub struct LexerPs {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerPs {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPs {
    pub fn new() -> Self {
        Self {
            keywords: (0..5).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        // property ps.level
        // Define level (0..3) of PostScript handled and thus set of keywords. Default is 3.
        let pslevel = self.props.get_int("ps.level", 3);
        let mut line_current = sc.styler.get_line(start_pos as isize);
        let mut nest_text_current = 0i32;
        if line_current > 0 && init_style == SCE_PS_TEXT {
            nest_text_current = sc.styler.get_line_state(line_current - 1);
        }
        let mut num_radix = 0i32;
        let mut num_has_point = false;
        let mut num_has_exponent = false;
        let mut num_has_sign = false;

        while sc.more() {
            if sc.at_line_start {
                line_current = sc.styler.get_line(sc.current_pos as isize);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_PS_COMMENT || sc.state == SCE_PS_DSC_VALUE {
                if sc.at_line_end {
                    sc.set_state(SCE_C_DEFAULT);
                }
            } else if sc.state == SCE_PS_DSC_COMMENT {
                if sc.ch == i32::from(b':') {
                    sc.forward();
                    if !sc.at_line_end {
                        sc.set_state(SCE_PS_DSC_VALUE);
                    } else {
                        sc.set_state(SCE_C_DEFAULT);
                    }
                } else if sc.at_line_end {
                    sc.set_state(SCE_C_DEFAULT);
                } else if is_a_whitespace_char(sc.ch) && sc.ch != i32::from(b'\r') {
                    sc.change_state(SCE_PS_COMMENT);
                }
            } else if sc.state == SCE_PS_NUMBER {
                if is_a_self_delimiting_char(sc.ch) || is_a_whitespace_char(sc.ch) {
                    if (sc.ch_prev == i32::from(b'+')
                        || sc.ch_prev == i32::from(b'-')
                        || sc.ch_prev == i32::from(b'E')
                        || sc.ch_prev == i32::from(b'e'))
                        && num_radix == 0
                    {
                        sc.change_state(SCE_PS_NAME);
                    }
                    sc.set_state(SCE_C_DEFAULT);
                } else if sc.ch == i32::from(b'#') {
                    if num_has_point || num_has_exponent || num_has_sign || num_radix != 0 {
                        sc.change_state(SCE_PS_NAME);
                    } else {
                        let mut szradix = [0u8; 4];
                        sc.get_current(&mut szradix);
                        num_radix = atoi4(&szradix);
                        if !(2..=36).contains(&num_radix) {
                            sc.change_state(SCE_PS_NAME);
                        }
                    }
                } else if (sc.ch == i32::from(b'E') || sc.ch == i32::from(b'e')) && num_radix == 0 {
                    if num_has_exponent {
                        sc.change_state(SCE_PS_NAME);
                    } else {
                        num_has_exponent = true;
                        if sc.ch_next == i32::from(b'+') || sc.ch_next == i32::from(b'-') {
                            sc.forward();
                        }
                    }
                } else if sc.ch == i32::from(b'.') {
                    if num_has_point || num_has_exponent || num_radix != 0 {
                        sc.change_state(SCE_PS_NAME);
                    } else {
                        num_has_point = true;
                    }
                } else if num_radix == 0 {
                    if !is_a_base_n_digit(sc.ch, 10) {
                        sc.change_state(SCE_PS_NAME);
                    }
                } else if !is_a_base_n_digit(sc.ch, num_radix) {
                    sc.change_state(SCE_PS_NAME);
                }
            } else if sc.state == SCE_PS_NAME || sc.state == SCE_PS_KEYWORD {
                if is_a_self_delimiting_char(sc.ch) || is_a_whitespace_char(sc.ch) {
                    let s = sc.current_view().to_vec();
                    if (pslevel >= 1 && self.keywords[0].in_list(&s))
                        || (pslevel >= 2 && self.keywords[1].in_list(&s))
                        || (pslevel >= 3 && self.keywords[2].in_list(&s))
                        || self.keywords[3].in_list(&s)
                        || self.keywords[4].in_list(&s)
                    {
                        sc.change_state(SCE_PS_KEYWORD);
                    }
                    sc.set_state(SCE_C_DEFAULT);
                }
            } else if sc.state == SCE_PS_LITERAL || sc.state == SCE_PS_IMMEVAL {
                if is_a_self_delimiting_char(sc.ch) || is_a_whitespace_char(sc.ch) {
                    sc.set_state(SCE_C_DEFAULT);
                }
            } else if sc.state == SCE_PS_PAREN_ARRAY
                || sc.state == SCE_PS_PAREN_DICT
                || sc.state == SCE_PS_PAREN_PROC
            {
                sc.set_state(SCE_C_DEFAULT);
            } else if sc.state == SCE_PS_TEXT {
                if sc.ch == i32::from(b'(') {
                    nest_text_current += 1;
                } else if sc.ch == i32::from(b')') {
                    nest_text_current -= 1;
                    if nest_text_current == 0 {
                        sc.forward_set_state(SCE_PS_DEFAULT);
                    }
                } else if sc.ch == i32::from(b'\\') {
                    sc.forward();
                }
            } else if sc.state == SCE_PS_HEXSTRING {
                if sc.ch == i32::from(b'>') {
                    sc.forward_set_state(SCE_PS_DEFAULT);
                } else if !is_a_base_n_digit(sc.ch, 16) && !is_a_whitespace_char(sc.ch) {
                    sc.set_state(SCE_PS_HEXSTRING);
                    sc.styler.colour_to(sc.current_pos, SCE_PS_BADSTRINGCHAR);
                }
            } else if sc.state == SCE_PS_BASE85STRING {
                if sc.matches2(b'~', b'>') {
                    sc.forward();
                    sc.forward_set_state(SCE_PS_DEFAULT);
                } else if !is_a_base85_char(sc.ch) && !is_a_whitespace_char(sc.ch) {
                    sc.set_state(SCE_PS_BASE85STRING);
                    sc.styler.colour_to(sc.current_pos, SCE_PS_BADSTRINGCHAR);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_C_DEFAULT {
                if sc.ch == i32::from(b'[') || sc.ch == i32::from(b']') {
                    sc.set_state(SCE_PS_PAREN_ARRAY);
                } else if sc.ch == i32::from(b'{') || sc.ch == i32::from(b'}') {
                    sc.set_state(SCE_PS_PAREN_PROC);
                } else if sc.ch == i32::from(b'/') {
                    if sc.ch_next == i32::from(b'/') {
                        sc.set_state(SCE_PS_IMMEVAL);
                        sc.forward();
                    } else {
                        sc.set_state(SCE_PS_LITERAL);
                    }
                } else if sc.ch == i32::from(b'<') {
                    if sc.ch_next == i32::from(b'<') {
                        sc.set_state(SCE_PS_PAREN_DICT);
                        sc.forward();
                    } else if sc.ch_next == i32::from(b'~') {
                        sc.set_state(SCE_PS_BASE85STRING);
                        sc.forward();
                    } else {
                        sc.set_state(SCE_PS_HEXSTRING);
                    }
                } else if sc.ch == i32::from(b'>') && sc.ch_next == i32::from(b'>') {
                    sc.set_state(SCE_PS_PAREN_DICT);
                    sc.forward();
                } else if sc.ch == i32::from(b'>') || sc.ch == i32::from(b')') {
                    sc.set_state(SCE_C_DEFAULT);
                    sc.styler.colour_to(sc.current_pos, SCE_PS_BADSTRINGCHAR);
                } else if sc.ch == i32::from(b'(') {
                    sc.set_state(SCE_PS_TEXT);
                    nest_text_current = 1;
                } else if sc.ch == i32::from(b'%') {
                    if sc.ch_next == i32::from(b'%') && sc.at_line_start {
                        sc.set_state(SCE_PS_DSC_COMMENT);
                        sc.forward();
                        if sc.ch_next == i32::from(b'+') {
                            sc.forward();
                            sc.forward_set_state(SCE_PS_DSC_VALUE);
                        }
                    } else {
                        sc.set_state(SCE_PS_COMMENT);
                    }
                } else if (sc.ch == i32::from(b'+')
                    || sc.ch == i32::from(b'-')
                    || sc.ch == i32::from(b'.'))
                    && is_a_base_n_digit(sc.ch_next, 10)
                {
                    sc.set_state(SCE_PS_NUMBER);
                    num_radix = 0;
                    num_has_point = sc.ch == i32::from(b'.');
                    num_has_exponent = false;
                    num_has_sign = sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-');
                } else if (sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                    && sc.ch_next == i32::from(b'.')
                    && is_a_base_n_digit(sc.get_relative(2, 0), 10)
                {
                    sc.set_state(SCE_PS_NUMBER);
                    num_radix = 0;
                    num_has_point = false;
                    num_has_exponent = false;
                    num_has_sign = true;
                } else if is_a_base_n_digit(sc.ch, 10) {
                    sc.set_state(SCE_PS_NUMBER);
                    num_radix = 0;
                    num_has_point = false;
                    num_has_exponent = false;
                    num_has_sign = false;
                } else if !is_a_whitespace_char(sc.ch) {
                    sc.set_state(SCE_PS_NAME);
                }
            }

            if sc.at_line_end {
                sc.styler.set_line_state(line_current, nest_text_current);
            }
            sc.forward();
        }

        sc.complete();
    }

    /// `FoldPSDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 0) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0isize;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, 0);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if (style & 31) == SCE_PS_PAREN_PROC {
                if ch == b'{' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }
            if at_eol {
                let mut level_use = level_current;
                if fold_at_else {
                    level_use = level_min_current;
                }
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_current = level_next;
                level_min_current = level_current;
                visible_chars = 0;
            }
            if !crate::character_set::isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

/// `atoi` over at most four digit characters of the current token.
fn atoi4(bytes: &[u8]) -> i32 {
    let mut value = 0i32;
    for &b in bytes.iter().take(4) {
        if b.is_ascii_digit() {
            value = value * 10 + i32::from(b - b'0');
        } else {
            break;
        }
    }
    value
}

impl Lexer5 for LexerPs {
    fn property_names(&mut self) -> String {
        // The reference lexer reads raw properties without an OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(PS_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < self.keywords.len() {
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold(start_pos, length_doc, doc);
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
        "ps".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PS
    }
}

/// Module descriptor for the `ps` lexer.
pub static LM_PS: LexerModule = LexerModule {
    language: SCLEX_PS,
    language_name: "ps",
    word_list_descriptions: Some(PS_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerPs::new()),
};
