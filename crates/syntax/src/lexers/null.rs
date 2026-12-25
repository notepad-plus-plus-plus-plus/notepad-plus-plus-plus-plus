//! Lexer for no language — plain text and unrecognized files.
//!
//! Port of Lexilla's `lexers/LexNull.cxx`: all style bytes stay 0; only
//! the final segment is marked. Upstream registers no folder.

use crate::alloc_compat::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};

pub struct LexerNull;

impl Default for LexerNull {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerNull {
    pub fn new() -> Self {
        Self
    }
}

impl Lexer5 for LexerNull {
    fn property_names(&mut self) -> String {
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        crate::constants::SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, _key: &str, _val: &[u8]) -> isize {
        -1
    }

    fn property_get(&mut self, _key: &str) -> Vec<u8> {
        Vec::new()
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
        // Null language means all style bytes are 0 so just mark the end -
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
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder.
    }

    fn get_name(&mut self) -> String {
        "null".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        crate::constants::SCLEX_NULL
    }
}

/// Module descriptor for the `null` lexer.
pub static LM_NULL: LexerModule = LexerModule {
    language: crate::constants::SCLEX_NULL,
    language_name: "null",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerNull::new()),
};
