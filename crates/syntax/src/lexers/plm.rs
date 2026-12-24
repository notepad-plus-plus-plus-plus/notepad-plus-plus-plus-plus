//! Lexer for the PL/M programming language.
//!
//! Port of Lexilla's `lexers/LexPLM.cxx`: raw-index colouriser with `/* */`
//! comments, `'…''` doubled-quote strings, `$`-introduced control sequences
//! extending to end of line, multi-character `<=`/`=>`/`>>` operators,
//! keyword classification of lower-cased identifiers, and keyword-driven
//! (`procedure`/`do`/`end`) plus comment folding.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_ascii_char, is_upper_or_lower_case, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::word_list::WordList;

const PLM_WORD_LIST_DESC: &[&str] = &["Keywords"];

/// `GetRange`: lower-cased text of `start..=end`, capped to `len - 1`
/// characters.
fn get_range(styler: &mut LexAccessor<'_>, start: isize, end: isize, len: usize) -> String {
    let mut s = String::new();
    let mut i = 0usize;
    while ((i as isize) < end - start + 1) && (i < len - 1) {
        s.push(make_lower_case_char(styler.char_at(start + i as isize)) as char);
        i += 1;
    }
    s
}

fn make_lower_case_char(ch: u8) -> u8 {
    crate::character_set::make_lower_case_byte(ch)
}

pub struct LexerPlm {
    keywords: Vec<WordList>,
    props: crate::prop_set::PropSet,
}

impl Default for LexerPlm {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPlm {
    pub fn new() -> Self {
        Self {
            keywords: vec![WordList::new(false)],
            props: crate::prop_set::PropSet::new(),
        }
    }

    /// `ColourisePlmDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut state = init_style;

        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = styler.safe_get_char_at(i, b'\0');
            let ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if state == SCE_PLM_DEFAULT {
                if ch == b'/' && ch_next == b'*' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_COMMENT;
                } else if ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_STRING;
                } else if is_a_digit(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_NUMBER;
                } else if is_upper_or_lower_case(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_IDENTIFIER;
                } else if ch == b'+'
                    || ch == b'-'
                    || ch == b'*'
                    || ch == b'/'
                    || ch == b'='
                    || ch == b'<'
                    || ch == b'>'
                    || ch == b':'
                {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_OPERATOR;
                } else if ch == b'$' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_CONTROL;
                }
            } else if state == SCE_PLM_COMMENT {
                if ch == b'*' && ch_next == b'/' {
                    i += 1;
                    styler.colour_to(i as usize, state);
                    state = SCE_PLM_DEFAULT;
                }
            } else if state == SCE_PLM_STRING {
                if ch == b'\'' {
                    if ch_next == b'\'' {
                        i += 1;
                    } else {
                        styler.colour_to(i as usize, state);
                        state = SCE_PLM_DEFAULT;
                    }
                }
            } else if state == SCE_PLM_NUMBER {
                if !is_a_digit(i32::from(ch))
                    && !is_upper_or_lower_case(i32::from(ch))
                    && ch != b'$'
                {
                    i -= 1;
                    styler.colour_to(i as usize, state);
                    state = SCE_PLM_DEFAULT;
                }
            } else if state == SCE_PLM_IDENTIFIER {
                if !is_a_digit(i32::from(ch))
                    && !is_upper_or_lower_case(i32::from(ch))
                    && ch != b'$'
                {
                    // Get the entire identifier.
                    let segment_start = styler.get_start_segment() as isize;
                    let word = get_range(&mut styler, segment_start, i - 1, 1024);

                    i -= 1;
                    if self.keywords[0].in_list_str(&word) {
                        styler.colour_to(i as usize, SCE_PLM_KEYWORD);
                    } else {
                        styler.colour_to(i as usize, state);
                    }
                    state = SCE_PLM_DEFAULT;
                }
            } else if state == SCE_PLM_OPERATOR {
                if ch != b'=' && ch != b'>' {
                    i -= 1;
                    styler.colour_to(i as usize, state);
                    state = SCE_PLM_DEFAULT;
                }
            } else if state == SCE_PLM_CONTROL {
                if ch == b'\r' || ch == b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_PLM_DEFAULT;
                }
            }
            i += 1;
        }
        styler.colour_to((end_pos - 1) as usize, state);
        styler.flush();
    }

    /// `FoldPlmDoc`.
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
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;
        let mut start_keyword = 0isize;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if style_prev != SCE_PLM_KEYWORD && style == SCE_PLM_KEYWORD {
                start_keyword = i;
            }

            if style == SCE_PLM_KEYWORD && style_next != SCE_PLM_KEYWORD {
                let word = get_range(&mut styler, start_keyword, i, 1024);

                if word == "procedure" || word == "do" {
                    level_current += 1;
                } else if word == "end" {
                    level_current -= 1;
                }
            }

            if fold_comment {
                if style_prev != SCE_PLM_COMMENT && style == SCE_PLM_COMMENT {
                    level_current += 1;
                } else if style_prev == SCE_PLM_COMMENT && style != SCE_PLM_COMMENT {
                    level_current -= 1;
                }
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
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
    }
}

impl Lexer5 for LexerPlm {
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
        crate::option_set::join_word_list_descriptions(PLM_WORD_LIST_DESC)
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
        "PL/M".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PLM
    }
}

/// Module descriptor for the `PL/M` lexer.
pub static LM_PLM: LexerModule = LexerModule {
    language: SCLEX_PLM,
    language_name: "PL/M",
    word_list_descriptions: Some(PLM_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerPlm::new()),
};

// Keep is_ascii_char available for parity with the reference include set.
const _: fn(i32) -> bool = is_ascii_char;
