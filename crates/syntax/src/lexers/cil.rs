//! Lexer for CIL / MSIL (.NET intermediate language).
//!
//! Port of Lexilla's `lexers/LexCIL.cxx`: three keyword lists, labels
//! only at line start (not beginning with `.` or digit), string line
//! continuations, `//` and `/* */` comments, and brace folding with the
//! `fold.cil.comment.multiline` option.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_a_space, is_alpha_numeric, is_ascii_char};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const CIL_WORD_LISTS: &[&str] = &["Primary CIL keywords", "Metadata", "Opcode instructions"];

#[derive(Default)]
struct OptionsCil {
    fold: bool,
    fold_comment: bool,
    fold_comment_multiline: bool,
    fold_compact: bool,
}

fn make_option_set() -> OptionSet<OptionsCil> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsCil, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsCil, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.cil.comment.multiline",
        |o: &mut OptionsCil, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
        "Set this property to 0 to disable folding multi-line comments when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsCil, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os
}

/// `IsAWordChar`.
fn is_a_word_char_cil(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'.'))
}

/// `IsOperator`.
fn is_operator_cil(ch: i32) -> bool {
    if is_ascii_char(ch) && is_alpha_numeric(ch) {
        return false;
    }
    if is_ascii_char(ch) {
        for b in b"!%&*+-/<=>@^|~()[]{}" {
            if ch == i32::from(*b) {
                return true;
            }
        }
    }
    false
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_CIL_COMMENT
}

const CIL_LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_CIL_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_CIL_COMMENT",
        tags: "comment",
        description: "Multi-line comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_CIL_COMMENTLINE",
        tags: "comment line",
        description: "Line comment",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_CIL_WORD",
        tags: "keyword",
        description: "Keyword 1",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_CIL_WORD2",
        tags: "keyword",
        description: "Keyword 2",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_CIL_WORD3",
        tags: "keyword",
        description: "Keyword 3",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_CIL_STRING",
        tags: "literal string",
        description: "Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_CIL_LABEL",
        tags: "label",
        description: "Code label",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_CIL_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_CIL_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_CIL_STRINGEOL",
        tags: "error literal string",
        description: "String is not closed",
    },
];

pub struct LexerCil {
    keywords: Vec<WordList>,
    options: OptionsCil,
    option_set: OptionSet<OptionsCil>,
}

impl Default for LexerCil {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCil {
    pub fn new() -> Self {
        let options = OptionsCil {
            fold: true,
            fold_comment_multiline: true,
            fold_compact: true,
            ..OptionsCil::default()
        };
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            options,
            option_set: make_option_set(),
        }
    }

    /// `LexerCIL::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let mut init_style = init_style_in;
        if init_style == SCE_CIL_STRINGEOL {
            init_style = SCE_CIL_DEFAULT;
        }

        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut ident_at_line_start = false; // identifier at line start (ignoring spaces)
        let mut can_style_labels = false; // conditions met to style SCE_CIL_LABEL

        while sc.more() {
            if sc.at_line_start {
                if sc.state == SCE_CIL_STRING {
                    sc.set_state(SCE_CIL_STRING);
                }

                ident_at_line_start = true;
            }

            // Handle string line continuation
            if sc.ch == i32::from(b'\\')
                && (sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r'))
                && (sc.state == SCE_CIL_STRING)
            {
                sc.forward();

                if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                    sc.forward();
                }
                sc.forward();
                continue;
            }

            match sc.state {
                SCE_CIL_OPERATOR => {
                    sc.set_state(SCE_CIL_DEFAULT);
                }
                SCE_CIL_IDENTIFIER => {
                    if !is_a_word_char_cil(sc.ch) {
                        if can_style_labels
                            && (sc.ch == i32::from(b':') && sc.ch_next != i32::from(b':'))
                        {
                            sc.change_state(SCE_CIL_LABEL);
                            sc.forward_set_state(SCE_CIL_DEFAULT);
                        } else {
                            let kw = sc.get_current_string(crate::style_context::Transform::None);
                            let mut style = SCE_CIL_IDENTIFIER;

                            if self.keywords[0].in_list(&kw) {
                                style = SCE_CIL_WORD;
                            } else if self.keywords[1].in_list(&kw) {
                                style = SCE_CIL_WORD2;
                            } else if self.keywords[2].in_list(&kw) {
                                style = SCE_CIL_WORD3;
                            }

                            sc.change_state(style);
                            sc.set_state(SCE_CIL_DEFAULT);
                        }
                    }
                }
                SCE_CIL_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_CIL_DEFAULT);
                    }
                }
                SCE_CIL_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_CIL_DEFAULT);
                    }
                }
                SCE_CIL_STRING => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\\') {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_CIL_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_CIL_STRINGEOL);
                        sc.forward_set_state(SCE_CIL_DEFAULT);
                    }
                }
                _ => {}
            }

            if sc.state == SCE_CIL_DEFAULT {
                // String
                if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_CIL_STRING);
                }
                // Keyword
                else if is_a_word_char_cil(sc.ch) {
                    // Allow setting SCE_CIL_LABEL style only if the label is
                    // the first token in the line and does not start with a
                    // dot or a digit
                    can_style_labels =
                        ident_at_line_start && !(sc.ch == i32::from(b'.') || is_a_digit(sc.ch));
                    sc.set_state(SCE_CIL_IDENTIFIER);
                }
                // Multi-line comment
                else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_CIL_COMMENT);
                    sc.forward();
                }
                // Line comment
                else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_CIL_COMMENTLINE);
                }
                // Operators
                else if is_operator_cil(sc.ch) {
                    sc.set_state(SCE_CIL_OPERATOR);
                }
            }

            if !is_a_space(sc.ch) {
                ident_at_line_start = false;
            }

            sc.forward();
        }

        sc.complete();
    }

    /// `LexerCIL::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as isize + length;
        let mut line_current = styler.get_line(start_pos as isize);

        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }

        let mut style = init_style;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut level_next = level_current;
        let mut visible_chars = 0;

        let mut ch_next = styler.char_at(start_pos as isize);

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            let style_prev = style;

            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));

            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if self.options.fold_comment
                && self.options.fold_comment_multiline
                && is_stream_comment_style(style)
            {
                if !is_stream_comment_style(style_prev) {
                    level_next += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    level_next -= 1;
                }
            }

            if style == SCE_CIL_OPERATOR {
                if ch == b'{' {
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }

            if !crate::character_set::is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }

            if at_eol || (i == end_pos - 1) {
                let mut lev = level_current | level_next << 16;
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                line_current += 1;
                level_current = level_next;

                if self.options.fold_compact && i == styler.length() - 1 {
                    styler.set_level(line_current, lev | SC_FOLDLEVELWHITEFLAG);
                }

                visible_chars = 0;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerCil {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(CIL_WORD_LISTS)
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

    // The reference LexerCIL reports Unicode line ends.
    fn line_end_types_supported(&mut self) -> i32 {
        crate::constants::SC_LINE_END_TYPE_UNICODE
    }

    fn named_styles(&mut self) -> i32 {
        CIL_LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < CIL_LEXICAL_CLASSES.len() {
            CIL_LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < CIL_LEXICAL_CLASSES.len() {
            CIL_LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < CIL_LEXICAL_CLASSES.len() {
            CIL_LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "cil".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_CIL
    }
}

/// Module descriptor for the `cil` lexer.
pub static LM_CIL: LexerModule = LexerModule {
    language: SCLEX_CIL,
    language_name: "cil",
    word_list_descriptions: Some(CIL_WORD_LISTS),
    lex_classes: CIL_LEXICAL_CLASSES,
    factory: || Box::new(LexerCil::new()),
};
