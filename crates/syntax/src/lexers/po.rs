//! Lexer for Gettext PO files (`.po` translation catalogs).
//!
//! Port of Lexilla's `lexers/LexPO.cxx`: comment/reference/flags/
//! programmer-comment comment lines with the `fuzzy` flags takeover,
//! `msgid`/`msgstr`/`msgctxt` keywords, the text states chosen by the
//! carried line state, escape-aware strings with the three end-of-line
//! error styles, and the line-state-equality folding that keeps a whole
//! entry (or comment block) on one fold level.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::isspacechar;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;

pub struct LexerPo {
    props: PropSet,
}

impl Default for LexerPo {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPo {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
        }
    }

    /// `ColourisePODoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut escaped = false;
        let mut cur_line = sc.styler.get_line(start_pos as isize);
        // the line state holds the last state on or before the line that
        // isn't the default style
        let mut cur_line_state = if cur_line > 0 {
            sc.styler.get_line_state(cur_line - 1)
        } else {
            SCE_PO_DEFAULT
        };
        while sc.more() {
            // whether we should leave a state
            match sc.state {
                SCE_PO_COMMENT
                | SCE_PO_PROGRAMMER_COMMENT
                | SCE_PO_REFERENCE
                | SCE_PO_FLAGS
                | SCE_PO_FUZZY => {
                    if sc.at_line_end {
                        sc.set_state(SCE_PO_DEFAULT);
                    } else if sc.state == SCE_PO_FLAGS && sc.matches(b"fuzzy") {
                        // here we behave like the previous parser, but this
                        // should probably be highlighted on its own like a
                        // keyword rather than changing the whole flags style
                        sc.change_state(SCE_PO_FUZZY);
                    }
                }
                SCE_PO_MSGCTXT | SCE_PO_MSGID | SCE_PO_MSGSTR => {
                    if isspacechar(sc.ch) {
                        sc.set_state(SCE_PO_DEFAULT);
                    }
                }
                SCE_PO_ERROR => {
                    if sc.at_line_end {
                        sc.set_state(SCE_PO_DEFAULT);
                    }
                }
                SCE_PO_MSGCTXT_TEXT | SCE_PO_MSGID_TEXT | SCE_PO_MSGSTR_TEXT => {
                    if sc.at_line_end {
                        // invalid inside a string
                        if sc.state == SCE_PO_MSGCTXT_TEXT {
                            sc.change_state(SCE_PO_MSGCTXT_TEXT_EOL);
                        } else if sc.state == SCE_PO_MSGID_TEXT {
                            sc.change_state(SCE_PO_MSGID_TEXT_EOL);
                        } else if sc.state == SCE_PO_MSGSTR_TEXT {
                            sc.change_state(SCE_PO_MSGSTR_TEXT_EOL);
                        }
                        sc.set_state(SCE_PO_DEFAULT);
                        escaped = false;
                    } else if escaped {
                        escaped = false;
                    } else if sc.ch == i32::from(b'\\') {
                        escaped = true;
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_PO_DEFAULT);
                    }
                }
                _ => {}
            }

            // whether we should enter a new state
            if sc.state == SCE_PO_DEFAULT {
                // forward to the first non-white character on the line
                let at_line_start = sc.at_line_start;
                if at_line_start {
                    // reset line state if it is set to comment state so
                    // empty lines don't get comment line state, and the
                    // folding code folds comments separately, and anyway
                    // the styling don't use line state for comments
                    if cur_line_state == SCE_PO_COMMENT {
                        cur_line_state = SCE_PO_DEFAULT;
                    }

                    while sc.more() && !sc.at_line_end && isspacechar(sc.ch) {
                        sc.forward();
                    }
                }

                if at_line_start && sc.ch == i32::from(b'#') {
                    if sc.ch_next == i32::from(b'.') {
                        sc.set_state(SCE_PO_PROGRAMMER_COMMENT);
                    } else if sc.ch_next == i32::from(b':') {
                        sc.set_state(SCE_PO_REFERENCE);
                    } else if sc.ch_next == i32::from(b',') {
                        sc.set_state(SCE_PO_FLAGS);
                    } else {
                        sc.set_state(SCE_PO_COMMENT);
                    }
                } else if at_line_start && sc.matches(b"msgid") {
                    // includes msgid_plural
                    sc.set_state(SCE_PO_MSGID);
                } else if at_line_start && sc.matches(b"msgstr") {
                    // includes [] suffixes
                    sc.set_state(SCE_PO_MSGSTR);
                } else if at_line_start && sc.matches(b"msgctxt") {
                    sc.set_state(SCE_PO_MSGCTXT);
                } else if sc.ch == i32::from(b'"') {
                    if cur_line_state == SCE_PO_MSGCTXT || cur_line_state == SCE_PO_MSGCTXT_TEXT {
                        sc.set_state(SCE_PO_MSGCTXT_TEXT);
                    } else if cur_line_state == SCE_PO_MSGID || cur_line_state == SCE_PO_MSGID_TEXT
                    {
                        sc.set_state(SCE_PO_MSGID_TEXT);
                    } else if cur_line_state == SCE_PO_MSGSTR
                        || cur_line_state == SCE_PO_MSGSTR_TEXT
                    {
                        sc.set_state(SCE_PO_MSGSTR_TEXT);
                    } else {
                        sc.set_state(SCE_PO_ERROR);
                    }
                } else if !isspacechar(sc.ch) {
                    sc.set_state(SCE_PO_ERROR);
                }

                if sc.state != SCE_PO_DEFAULT {
                    cur_line_state = sc.state;
                }
            }

            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                cur_line = sc.styler.get_line(sc.current_pos as isize);
                sc.styler.set_line_state(cur_line, cur_line_state);
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FindNextNonEmptyLineState`.
    fn find_next_non_empty_line_state(start_pos: isize, styler: &mut LexAccessor<'_>) -> i32 {
        let length = styler.length();
        for i in start_pos..length {
            if !isspacechar(i32::from(styler.char_at(i))) {
                return styler.get_line_state(styler.get_line(i));
            }
        }
        0
    }

    /// `FoldPODoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let fold_compact = self.props.get_int("fold.compact", 0) != 0;
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut cur_line = styler.get_line(start_pos as isize);
        let mut line_state = styler.get_line_state(cur_line);
        let mut next_line_state;
        let mut level = styler.level_at(cur_line) & SC_FOLDLEVELNUMBERMASK;
        let mut next_level;
        let mut visible = 0;
        let mut ch_next = styler.char_at(start_pos as isize);

        for i in start_pos as isize..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if !isspacechar(i32::from(ch)) {
                visible += 1;
            } else if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' || i + 1 >= end_pos {
                let mut lvl = level;
                let next_line = cur_line + 1;

                next_line_state = styler.get_line_state(next_line);
                if (line_state != SCE_PO_COMMENT || fold_comment)
                    && next_line_state == line_state
                    && Self::find_next_non_empty_line_state(i, &mut styler) == line_state
                {
                    next_level = SC_FOLDLEVELBASE + 1;
                } else {
                    next_level = SC_FOLDLEVELBASE;
                }

                if next_level > level {
                    lvl |= SC_FOLDLEVELHEADERFLAG;
                }
                if visible == 0 && fold_compact {
                    lvl |= SC_FOLDLEVELWHITEFLAG;
                }

                styler.set_level(cur_line, lvl);

                line_state = next_line_state;
                cur_line = next_line;
                level = next_level;
                visible = 0;
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerPo {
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
        String::new()
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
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

    fn get_name(&mut self) -> String {
        "po".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PO
    }
}

/// Module descriptor for the `po` lexer.
pub static LM_PO: LexerModule = LexerModule {
    language: SCLEX_PO,
    language_name: "po",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerPo::new()),
};
