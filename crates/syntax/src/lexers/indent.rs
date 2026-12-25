//! Lexer for no language — indentation-based folding of files.
//!
//! Port of Lexilla's `lexers/LexIndent.cxx`: style bytes stay 0 and the
//! fold level of each line is the indentation width (`SC_FOLDLEVELBASE`
//! plus one per leading space, tabs counted as spaces by `isspacechar`),
//! with the white and header flags derived from comparing consecutive
//! lines.

use crate::alloc_compat::*;
use crate::character_set::isspacechar;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;

pub struct LexerIndent {
    props: PropSet,
}

impl Default for LexerIndent {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerIndent {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
        }
    }

    /// `FoldIndentDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos as isize + length;
        let mut line_current = styler.get_line(start_pos as isize);

        let mut i = styler.line_start(line_current);
        let mut line_end = styler.line_start(line_current + 1) - 1;
        if line_end >= length_doc {
            line_end = length_doc - 1;
        }
        while styler.char_at(line_end) == b'\n' || styler.char_at(line_end) == b'\r' {
            line_end -= 1;
        }
        let mut visible_chars_current = 0;
        let mut level_current = SC_FOLDLEVELBASE;
        while visible_chars_current == 0 && i <= line_end {
            if isspacechar(i32::from(styler.char_at(i))) {
                level_current += 1;
            } else {
                visible_chars_current = 1;
            }
            i += 1;
        }

        while i < length_doc {
            i = styler.line_start(line_current + 1);
            line_end = styler.line_start(line_current + 2) - 1;
            if line_end >= length_doc {
                line_end = length_doc - 1;
            }
            while styler.char_at(line_end) == b'\n' || styler.char_at(line_end) == b'\r' {
                line_end -= 1;
            }
            let mut visible_chars_next = 0;
            let mut level_next = SC_FOLDLEVELBASE;
            while visible_chars_next == 0 && i <= line_end {
                if isspacechar(i32::from(styler.char_at(i))) {
                    level_next += 1;
                } else {
                    visible_chars_next = 1;
                }
                i += 1;
            }
            let mut lev = level_current;
            if visible_chars_current == 0 {
                lev |= SC_FOLDLEVELWHITEFLAG;
            } else if level_next > level_current {
                lev |= SC_FOLDLEVELHEADERFLAG;
            }
            styler.set_level(line_current, lev);
            level_current = level_next;
            visible_chars_current = visible_chars_next;
            line_current += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerIndent {
    fn property_names(&mut self) -> String {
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
        String::new()
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Indent language means all style bytes are 0 so just mark the end -
        // no need to fill in.
        if length_doc > 0 {
            let mut styler = LexAccessor::new(doc);
            let end = start_pos + length_doc as usize - 1;
            styler.start_at(end);
            styler.start_segment(end);
            styler.colour_to(end, 0);
            styler.flush();
        }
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

    fn get_name(&mut self) -> String {
        "indent".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_INDENT
    }
}

/// Module descriptor for the `indent` lexer.
pub static LM_INDENT: LexerModule = LexerModule {
    language: SCLEX_INDENT,
    language_name: "indent",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerIndent::new()),
};
