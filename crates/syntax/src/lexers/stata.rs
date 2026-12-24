//! Lexer for the Stata statistical language.
//!
//! Port of Lexilla's `lexers/LexStata.cxx`: keyword/type classification of
//! identifiers (lower-cased), `*` line comments before any non-comment
//! character, `/* */` and `//` comments, strings with `$`, `` ` `` and
//! `\` escapes only, hex-friendly number words, and `{`/`}` operator
//! folding with `fold.at.else` support.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_alpha_numeric, is_ascii_char, isoperator, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const STATA_WORD_LIST_DESC: &[&str] = &["Language Keywords", "Types"];

/// `setWord(CharacterSet::setAlphaNum, "._", 0x80, true)` for Stata:
/// alphanumeric plus `._` and all non-ASCII characters.
fn is_a_word_char_stata(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

pub struct LexerStata {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerStata {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerStata {
    pub fn new() -> Self {
        Self {
            keywords: (0..2).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseStataDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut line_has_non_comment_char = false;
        while sc.more() {
            if sc.at_line_start {
                line_has_non_comment_char = false;
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_STATA_OPERATOR {
                sc.set_state(SCE_STATA_DEFAULT);
            } else if sc.state == SCE_STATA_NUMBER {
                // We accept almost anything because of hex. and number suffixes
                if !is_a_word_char_stata(sc.ch) {
                    sc.set_state(SCE_STATA_DEFAULT);
                }
            } else if sc.state == SCE_STATA_IDENTIFIER {
                if !is_a_word_char_stata(sc.ch) || (sc.ch == i32::from(b'.')) {
                    let s = sc.get_current_string(crate::style_context::Transform::None);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_STATA_WORD);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_STATA_TYPE);
                    }
                    sc.set_state(SCE_STATA_DEFAULT);
                }
            } else if sc.state == SCE_STATA_COMMENTBLOCK {
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    sc.forward_set_state(SCE_STATA_DEFAULT);
                }
            } else if sc.state == SCE_STATA_COMMENT || sc.state == SCE_STATA_COMMENTLINE {
                if sc.at_line_start {
                    sc.set_state(SCE_STATA_DEFAULT);
                }
            } else if sc.state == SCE_STATA_STRING {
                if sc.ch == i32::from(b'\\') {
                    // Per Stata documentation, the following characters are
                    // the only ones that can be escaped.
                    if sc.ch_next == i32::from(b'$')
                        || sc.ch_next == i32::from(b'`')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_STATA_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_STATA_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_STATA_NUMBER);
                } else if is_stata_word_start(sc.ch) {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_STATA_IDENTIFIER);
                } else if sc.matches_char(b'*') && !line_has_non_comment_char {
                    sc.set_state(SCE_STATA_COMMENT);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_STATA_COMMENTBLOCK);
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_STATA_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_STATA_STRING);
                } else if isoperator(sc.ch) {
                    line_has_non_comment_char = true;
                    sc.set_state(SCE_STATA_OPERATOR);
                }
            }

            sc.forward();
        }

        sc.complete();
    }

    /// `FoldStataDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 0) != 0;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if style == SCE_R_OPERATOR {
                if ch == b'{' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }
            if at_eol {
                let level_use = if fold_at_else {
                    level_min_current
                } else {
                    level_current
                };
                let mut lev = level_use | level_next << 16;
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
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

/// `setWordStart(CharacterSet::setAlpha, "_", 0x80, true)` for Stata.
fn is_stata_word_start(ch: i32) -> bool {
    (is_ascii_char(ch)
        && (crate::character_set::is_upper_or_lower_case(ch) || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

impl Lexer5 for LexerStata {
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
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(STATA_WORD_LIST_DESC)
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

    fn get_name(&mut self) -> String {
        "stata".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_STATA
    }
}

/// Module descriptor for the `stata` lexer.
pub static LM_STATA: LexerModule = LexerModule {
    language: SCLEX_STATA,
    language_name: "stata",
    word_list_descriptions: Some(STATA_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerStata::new()),
};
