//! Lexer for SML.
//!
//! Port of Lexilla's `lexers/LexSML.cxx`: identifiers/keywords against three
//! lists, `` ` `` tag names, `#` line directives, base-prefixed numbers with
//! `l`/`n` suffixes and exponent handling, operators with the `()`/`[]`
//! keyword pair, multi-line `(* *)` comments nested to four levels riding
//! the style bits, characters and strings with escape handling, and the
//! `lexer.caml.magic` `@c` comment highlight.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::needless_return
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{is_a_digit, is_a_space, is_alpha_numeric, is_upper_or_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const SML_WORD_LIST_DESC: &[&str] = &["Keywords", "Keywords2", "Keywords3"];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer SML SCLEX_SML SCE_SML_:
    LexicalClass {
        value: 0,
        name: "SCE_SML_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_SML_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    LexicalClass {
        value: 2,
        name: "SCE_SML_TAGNAME",
        tags: "keyword",
        description: "Tag names",
    },
    LexicalClass {
        value: 3,
        name: "SCE_SML_KEYWORD",
        tags: "keyword",
        description: "Keywords",
    },
    LexicalClass {
        value: 4,
        name: "SCE_SML_KEYWORD2",
        tags: "keyword",
        description: "Keywords2",
    },
    LexicalClass {
        value: 5,
        name: "SCE_SML_KEYWORD3",
        tags: "keyword",
        description: "Keywords3",
    },
    LexicalClass {
        value: 6,
        name: "SCE_SML_LINENUM",
        tags: "preprocessor",
        description: "Line numbers",
    },
    LexicalClass {
        value: 7,
        name: "SCE_SML_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    LexicalClass {
        value: 8,
        name: "SCE_SML_NUMBER",
        tags: "literal numeric",
        description: "Numbers",
    },
    LexicalClass {
        value: 9,
        name: "SCE_SML_CHAR",
        tags: "literal",
        description: "Characters",
    },
    LexicalClass {
        value: 11,
        name: "SCE_SML_STRING",
        tags: "literal string",
        description: "Strings",
    },
    LexicalClass {
        value: 12,
        name: "SCE_SML_COMMENT",
        tags: "comment block",
        description: "Comments",
    },
    LexicalClass {
        value: 13,
        name: "SCE_SML_COMMENT1",
        tags: "comment block",
        description: "Comments level 1",
    },
    LexicalClass {
        value: 14,
        name: "SCE_SML_COMMENT2",
        tags: "comment block",
        description: "Comments level 2",
    },
    LexicalClass {
        value: 15,
        name: "SCE_SML_COMMENT3",
        tags: "comment block",
        description: "Comments level 3",
    },
];

fn issml(c: i32) -> bool {
    is_alpha_numeric(c) || c == i32::from(b'_')
}

fn issmlf(c: i32) -> bool {
    is_upper_or_lower_case(c) || c == i32::from(b'_')
}

fn issmld(c: i32) -> bool {
    is_a_digit(c) || c == i32::from(b'_')
}

/// `IsADigit(ch, base)` — digit below `base`.
fn digit_in_base(ch: i32, base: i32) -> bool {
    if is_a_digit(ch) {
        (ch - i32::from(b'0')) < base
    } else {
        false
    }
}

/// C `strchr(set, ch)` membership: 0 matches the terminator.
fn strchr_match(set: &[u8], ch: i32) -> bool {
    ch == 0 || set.contains(&(ch as u8))
}

pub struct LexerSml {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerSml {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSml {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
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
        let mut nesting = 0i32;
        if sc.state < SCE_SML_STRING {
            sc.state = SCE_SML_DEFAULT;
        }
        if sc.state >= SCE_SML_COMMENT {
            nesting = (sc.state & 0x0f) - SCE_SML_COMMENT;
        }

        let mut ch_token: usize = 0;
        let mut ch_base = 0i32;
        let mut ch_lit = 0i32;
        let use_magic = self.props.get_int("lexer.caml.magic", 0);

        while sc.more() {
            let mut state2: i32 = -1;
            let mut ch_color: isize = sc.current_pos as isize - 1;
            let mut advance = true;

            match sc.state & 0x0f {
                SCE_SML_DEFAULT => {
                    ch_token = sc.current_pos;
                    if issmlf(sc.ch) {
                        state2 = SCE_SML_IDENTIFIER;
                    } else if sc.matches_char(b'`') && issmlf(sc.ch_next) {
                        state2 = SCE_SML_TAGNAME;
                    } else if sc.matches_char(b'#') && is_a_digit(sc.ch_next) {
                        state2 = SCE_SML_LINENUM;
                    } else if sc.matches2(b'#', b'"') {
                        state2 = SCE_SML_CHAR;
                        ch_lit = 0;
                        sc.forward();
                    } else if is_a_digit(sc.ch) {
                        state2 = SCE_SML_NUMBER;
                        ch_base = 10;
                        if sc.matches_char(b'0')
                            && (sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X'))
                        {
                            ch_base = 16;
                            sc.forward();
                        }
                    } else if sc.matches_char(b'"') && sc.ch_prev != i32::from(b'#') {
                        state2 = SCE_SML_STRING;
                    } else if sc.matches2(b'(', b'*') {
                        state2 = SCE_SML_COMMENT;
                        sc.ch = i32::from(b' ');
                        sc.forward();
                    } else if strchr_match(b"!~", sc.ch)
                        || strchr_match(b"=<>@^+-*/", sc.ch)
                        || strchr_match(b"()[];,:.#", sc.ch)
                    {
                        state2 = SCE_SML_OPERATOR;
                    }
                }

                SCE_SML_IDENTIFIER => {
                    if !(issml(sc.ch) || sc.matches_char(b'\'')) {
                        let n = (sc.current_pos - ch_token) as i32;
                        if n < 24 {
                            let mut t = vec![0u8; n as usize];
                            for i in -n..0 {
                                t[(n + i) as usize] = sc.get_relative(i as isize, 0) as u8;
                            }
                            if (n == 1 && sc.ch_prev == i32::from(b'_'))
                                || self.keywords[0].in_list(&t)
                            {
                                sc.change_state(SCE_SML_KEYWORD);
                            } else if self.keywords[1].in_list(&t) {
                                sc.change_state(SCE_SML_KEYWORD2);
                            } else if self.keywords[2].in_list(&t) {
                                sc.change_state(SCE_SML_KEYWORD3);
                            }
                        }
                        state2 = SCE_SML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_SML_TAGNAME => {
                    if !(issml(sc.ch) || sc.matches_char(b'\'')) {
                        state2 = SCE_SML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_SML_LINENUM => {
                    if !is_a_digit(sc.ch) {
                        state2 = SCE_SML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_SML_OPERATOR => {
                    let close_set: &[u8] = b")]},'\"`#";
                    let op_set: &[u8] = b"!$%&*+-./:<=>?@^|~";
                    let in_close_set = strchr_match(close_set, sc.ch);
                    let in_op_set = strchr_match(op_set, sc.ch);
                    if issml(sc.ch) || is_a_space(sc.ch) || in_close_set || !in_op_set {
                        if in_close_set && strchr_match(b")]};,", sc.ch) {
                            if (sc.matches_char(b')') && sc.ch_prev == i32::from(b'('))
                                || (sc.matches_char(b']') && sc.ch_prev == i32::from(b'['))
                            {
                                sc.change_state(SCE_SML_KEYWORD);
                            }
                            ch_color += 1;
                        } else {
                            advance = false;
                        }
                        state2 = SCE_SML_DEFAULT;
                    }
                }

                SCE_SML_NUMBER => {
                    if issmld(sc.ch) || digit_in_base(sc.ch, ch_base) {
                        // still inside the literal
                    } else if (sc.matches_char(b'l')
                        || sc.matches_char(b'L')
                        || sc.matches_char(b'n'))
                        && (issmld(sc.ch_prev) || digit_in_base(sc.ch_prev, ch_base))
                    {
                        // suffix
                    } else if ch_base == 10 {
                        if sc.matches_char(b'.') && issmld(sc.ch_prev) {
                            // decimal point
                        } else if (sc.matches_char(b'e') || sc.matches_char(b'E'))
                            && (issmld(sc.ch_prev) || sc.ch_prev == i32::from(b'.'))
                        {
                            // exponent marker
                        } else if (sc.matches_char(b'+') || sc.matches_char(b'-'))
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))
                        {
                            // exponent sign
                        } else {
                            state2 = SCE_SML_DEFAULT;
                            advance = false;
                        }
                    } else {
                        state2 = SCE_SML_DEFAULT;
                        advance = false;
                    }
                }

                SCE_SML_CHAR => {
                    if sc.matches_char(b'\\') {
                        ch_lit = 1;
                        if sc.ch_prev == i32::from(b'\\') {
                            sc.ch = i32::from(b' ');
                        }
                    } else if (sc.matches_char(b'"') && sc.ch_prev != i32::from(b'\\'))
                        || sc.at_line_end
                    {
                        state2 = SCE_SML_DEFAULT;
                        ch_lit = 1;
                        if sc.matches_char(b'"') {
                            ch_color += 1;
                        } else {
                            sc.change_state(SCE_SML_IDENTIFIER);
                        }
                    } else if ch_lit < 1 && (sc.current_pos - ch_token) as isize >= 3 {
                        sc.change_state(SCE_SML_IDENTIFIER);
                        advance = false;
                    }
                }

                SCE_SML_STRING => {
                    if sc.matches_char(b'\\') && sc.ch_prev == i32::from(b'\\') {
                        sc.ch = i32::from(b' ');
                    } else if sc.matches_char(b'"') && sc.ch_prev != i32::from(b'\\') {
                        state2 = SCE_SML_DEFAULT;
                        ch_color += 1;
                    }
                }

                SCE_SML_COMMENT | SCE_SML_COMMENT1 | SCE_SML_COMMENT2 | SCE_SML_COMMENT3 => {
                    if sc.matches2(b'(', b'*') {
                        state2 = sc.state + 1;
                        ch_token = sc.current_pos;
                        sc.ch = i32::from(b' ');
                        sc.forward();
                        nesting += 1;
                    } else if sc.matches_char(b')') && sc.ch_prev == i32::from(b'*') {
                        if nesting != 0 {
                            state2 = (sc.state & 0x0f) - 1;
                            ch_token = 0;
                            nesting -= 1;
                        } else {
                            state2 = SCE_SML_DEFAULT;
                        }
                        ch_color += 1;
                    } else if use_magic != 0
                        && sc.current_pos as isize - ch_token as isize == 4
                        && sc.matches_char(b'c')
                        && sc.ch_prev == i32::from(b'r')
                        && sc.get_relative(-2, 0) == i32::from(b'@')
                    {
                        sc.state |= 0x10;
                    }
                }

                _ => {}
            }

            if state2 >= 0 {
                sc.styler.colour_to(ch_color as usize, sc.state);
                sc.change_state(state2);
            }
            if advance {
                sc.forward();
            }
        }

        sc.complete();
        sc.styler.flush();
    }
}

impl Lexer5 for LexerSml {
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
        crate::option_set::join_word_list_descriptions(SML_WORD_LIST_DESC)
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
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder.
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
        "SML".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SML
    }
}

/// Module descriptor for the `SML` lexer.
pub static LM_SML: LexerModule = LexerModule {
    language: SCLEX_SML,
    language_name: "SML",
    word_list_descriptions: Some(SML_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerSml::new()),
};
