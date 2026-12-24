//! Lexer for the GAP language.
//!
//! Port of Lexilla's `lexers/LexGAP.cxx`: identifiers with escaped and `$`
//! forms classified against four keyword lists, numbers flowing into
//! identifiers, `#` comments, strings and chars with EOL error styles,
//! operators, line continuations, and `function`/`do`/`if`/`repeat`
//! keyword folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_upper_or_lower_case, isspacechar, iswordchar, iswordstart,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const GAP_WORD_LIST_DESC: &[&str] = &[
    "Keywords 1",
    "Keywords 2",
    "Keywords 3 (unused)",
    "Keywords 4 (unused)",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer GAP SCLEX_GAP SCE_GAP_:
    LexicalClass {
        value: 0,
        name: "SCE_GAP_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_GAP_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 2,
        name: "SCE_GAP_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 3,
        name: "SCE_GAP_KEYWORD2",
        tags: "keyword",
        description: "Keyword 2",
    },
    LexicalClass {
        value: 4,
        name: "SCE_GAP_KEYWORD3",
        tags: "keyword",
        description: "Keyword 3 (unused)",
    },
    LexicalClass {
        value: 5,
        name: "SCE_GAP_KEYWORD4",
        tags: "keyword",
        description: "Keyword 4 (unused)",
    },
    LexicalClass {
        value: 6,
        name: "SCE_GAP_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 7,
        name: "SCE_GAP_CHAR",
        tags: "literal",
        description: "Char",
    },
    LexicalClass {
        value: 8,
        name: "SCE_GAP_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 9,
        name: "SCE_GAP_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 10,
        name: "SCE_GAP_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 11,
        name: "SCE_GAP_STRINGEOL",
        tags: "error literal string",
        description: "String (end of line)",
    },
];

pub const SCE_GAP_STRINGEOL: i32 = 11;

/// `IsGAPOperator`.
fn is_gap_operator(ch: i32) -> bool {
    if crate::character_set::is_ascii_char(ch) && crate::character_set::is_alpha_numeric(ch) {
        return false;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'+'),
        i32::from(b'-'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'^'),
        i32::from(b','),
        i32::from(b'!'),
        i32::from(b'.'),
        i32::from(b'='),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b';'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b':')
    )
}

pub struct LexerGap {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerGap {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerGap {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            keywords: (0..4).map(|_| WordList::new(false)).collect(),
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

        // Do not leak onto next line
        let mut init_style = init_style;
        if init_style == SCE_GAP_STRINGEOL {
            init_style = SCE_GAP_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // Prevent SCE_GAP_STRINGEOL from leaking back to previous line
            if sc.at_line_start {
                if sc.state == SCE_GAP_STRING {
                    sc.set_state(SCE_GAP_STRING);
                }
                if sc.state == SCE_GAP_CHAR {
                    sc.set_state(SCE_GAP_CHAR);
                }
            }

            // Handle line continuation generically
            if sc.ch == i32::from(b'\\')
                && (sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r'))
            {
                sc.forward();
                if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                    sc.forward();
                }
                sc.forward();
                continue;
            }

            // Determine if the current state should terminate
            match sc.state {
                SCE_GAP_OPERATOR => {
                    sc.set_state(SCE_GAP_DEFAULT);
                }
                SCE_GAP_NUMBER => {
                    if !is_a_digit(sc.ch) {
                        if sc.ch == i32::from(b'\\') {
                            if !sc.at_line_end && !is_a_digit(sc.ch_next) {
                                sc.forward();
                                sc.change_state(SCE_GAP_IDENTIFIER);
                            }
                        } else if is_upper_or_lower_case(sc.ch) || sc.ch == i32::from(b'_') {
                            sc.change_state(SCE_GAP_IDENTIFIER);
                        } else {
                            sc.set_state(SCE_GAP_DEFAULT);
                        }
                    }
                }
                SCE_GAP_IDENTIFIER => {
                    if !(iswordstart(sc.ch) || sc.ch == i32::from(b'$')) {
                        if sc.ch == i32::from(b'\\') {
                            sc.forward();
                        } else {
                            let s = sc.current_view().to_vec();
                            if self.keywords[0].in_list(&s) {
                                sc.change_state(SCE_GAP_KEYWORD);
                            } else if self.keywords[1].in_list(&s) {
                                sc.change_state(SCE_GAP_KEYWORD2);
                            } else if self.keywords[2].in_list(&s) {
                                sc.change_state(SCE_GAP_KEYWORD3);
                            } else if self.keywords[3].in_list(&s) {
                                sc.change_state(SCE_GAP_KEYWORD4);
                            }
                            sc.set_state(SCE_GAP_DEFAULT);
                        }
                    }
                }
                SCE_GAP_COMMENT => {
                    if sc.at_line_end {
                        sc.set_state(SCE_GAP_DEFAULT);
                    }
                }
                SCE_GAP_STRING => {
                    if sc.at_line_end {
                        sc.change_state(SCE_GAP_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_GAP_DEFAULT);
                    }
                }
                SCE_GAP_CHAR => {
                    if sc.at_line_end {
                        sc.change_state(SCE_GAP_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(SCE_GAP_DEFAULT);
                    }
                }
                SCE_GAP_STRINGEOL if sc.at_line_start => {
                    sc.set_state(SCE_GAP_DEFAULT);
                }
                _ => {}
            }

            // Determine if a new state should be entered
            if sc.state == SCE_GAP_DEFAULT {
                if is_gap_operator(sc.ch) {
                    sc.set_state(SCE_GAP_OPERATOR);
                } else if is_a_digit(sc.ch) {
                    sc.set_state(SCE_GAP_NUMBER);
                } else if is_upper_or_lower_case(sc.ch)
                    || sc.ch == i32::from(b'_')
                    || sc.ch == i32::from(b'\\')
                    || sc.ch == i32::from(b'$')
                    || sc.ch == i32::from(b'~')
                {
                    sc.set_state(SCE_GAP_IDENTIFIER);
                    if sc.ch == i32::from(b'\\') {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_GAP_COMMENT);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_GAP_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_GAP_CHAR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `ClassifyFoldPointGAP`.
    fn classify_fold_point_gap(s: &[u8]) -> i32 {
        if s == b"function" || s == b"do" || s == b"if" || s == b"repeat" {
            1
        } else if s == b"end" || s == b"od" || s == b"fi" || s == b"until" {
            -1
        } else {
            0
        }
    }

    /// `FoldGAPDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0isize;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, b' ');
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;

        let mut last_start: isize = 0;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if style_prev != SCE_GAP_KEYWORD && style == SCE_GAP_KEYWORD {
                // Store last word start point.
                last_start = i;
            }

            if style_prev == SCE_GAP_KEYWORD
                && iswordchar(i32::from(ch))
                && !iswordchar(i32::from(ch_next))
            {
                // word bytes like the reference `GetRange` (100-byte cap)
                let mut s: Vec<u8> = Vec::new();
                let mut j = 0usize;
                while (j < (i - last_start) as usize + 1) && (j < 99) {
                    s.push(styler.char_at(last_start + j as isize));
                    j += 1;
                }
                level_current += Self::classify_fold_point_gap(&s);
            }

            if at_eol {
                let mut lev = level_prev;
                if (level_current > level_prev) && (visible_chars > 0) {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }

            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerGap {
    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(GAP_WORD_LIST_DESC)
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
        "gap".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_GAP
    }
}

/// Module descriptor for the `gap` lexer.
pub static LM_GAP: LexerModule = LexerModule {
    language: SCLEX_GAP,
    language_name: "gap",
    word_list_descriptions: Some(GAP_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerGap::new()),
};
