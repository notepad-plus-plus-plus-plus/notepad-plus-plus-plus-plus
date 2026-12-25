//! Lexer for the Bullant language.
//!
//! Port of Lexilla's `lexers/LexBullant.cxx`: raw-index colouriser using
//! the C-family style constants, `@off`/`@on` block comments, `#` line
//! comments, doubled-quote escapes in strings and characters, keywords
//! classified from lower-cased words, and fold levels computed inside
//! the colouriser from `method`/`case`/`class`/… openers vs `end`.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, isoperator, iswordchar, iswordstart,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const BULLANT_WORD_LIST_DESC: &[&str] = &["Keywords"];

/// `classifyWordBullant` — returns the fold level delta of the word.
fn classify_word_bullant(
    styler: &mut LexAccessor<'_>,
    start: isize,
    end: isize,
    keywords: &WordList,
) -> i32 {
    let mut s = String::new();
    let mut i = 0isize;
    while i < end - start + 1 && i < 30 {
        s.push(make_lower_case_byte(styler.char_at(start + i)) as char);
        i += 1;
    }

    let mut lev = 0;
    let mut ch_attr = SCE_C_IDENTIFIER;
    if is_a_digit(s.as_bytes().first().copied().map_or(0, i32::from)) || s.starts_with('.') {
        ch_attr = SCE_C_NUMBER;
    } else if keywords.in_list_str(&s) {
        ch_attr = SCE_C_WORD;
        if s == "end" {
            lev = -1;
        } else if s == "method"
            || s == "case"
            || s == "class"
            || s == "debug"
            || s == "test"
            || s == "if"
            || s == "lock"
            || s == "transaction"
            || s == "trap"
            || s == "until"
            || s == "while"
        {
            lev = 1;
        }
    }
    styler.colour_to(end as usize, ch_attr);
    lev
}

pub struct LexerBullant {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerBullant {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerBullant {
    pub fn new() -> Self {
        Self {
            keywords: vec![WordList::new(false)],
            props: PropSet::new(),
        }
    }

    /// `ColouriseBullantDoc` (folding performed inside the colouriser).
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        styler.start_at(start_pos);

        let fold = self.props.get_int("fold", 0) != 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;

        let mut state = init_style_in;
        if state == SCE_C_STRINGEOL {
            // Does not leak onto next line
            state = SCE_C_DEFAULT;
        }
        let mut ch_prev = b' ';
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;
        let mut visible_chars = 0;
        styler.start_segment(start_pos);
        let mut end_found_this_line = 0;

        let mut i = start_pos as isize;
        while i < length_doc {
            let mut ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if (ch == b'\r' && ch_next != b'\n') || (ch == b'\n') {
                // End of line
                end_found_this_line = 0;
                if state == SCE_C_STRINGEOL {
                    styler.colour_to(i as usize, state);
                    state = SCE_C_DEFAULT;
                }
                if fold {
                    let mut lev = level_prev;
                    if visible_chars == 0 {
                        lev |= SC_FOLDLEVELWHITEFLAG;
                    }
                    if level_current > level_prev && visible_chars > 0 {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    }
                    styler.set_level(line_current, lev);
                    line_current += 1;
                    level_prev = level_current;
                }
                visible_chars = 0;
            }
            if !(is_ascii_char(i32::from(ch)) && crate::character_set::is_a_space(i32::from(ch))) {
                visible_chars += 1;
            }

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b'\0');
                ch_prev = b' ';
                i += 2;
                continue;
            }

            if state == SCE_C_DEFAULT {
                if iswordstart(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_C_IDENTIFIER;
                } else if ch == b'@' && ch_next == b'o' {
                    if (styler.safe_get_char_at(i + 2, b'\0') == b'f')
                        && (styler.safe_get_char_at(i + 3, b'\0') == b'f')
                    {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_C_COMMENT;
                    }
                } else if ch == b'#' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_C_COMMENTLINE;
                } else if ch == b'"' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_C_STRING;
                } else if ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_C_CHARACTER;
                } else if isoperator(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_C_OPERATOR);
                }
            } else if state == SCE_C_IDENTIFIER {
                if !iswordchar(i32::from(ch)) {
                    let seg_start = styler.get_start_segment() as isize;
                    let level_change =
                        classify_word_bullant(&mut styler, seg_start, i - 1, &self.keywords[0]);
                    state = SCE_C_DEFAULT;
                    ch_next = styler.safe_get_char_at(i + 1, b'\0');
                    if ch == b'#' {
                        state = SCE_C_COMMENTLINE;
                    } else if ch == b'"' {
                        state = SCE_C_STRING;
                    } else if ch == b'\'' {
                        state = SCE_C_CHARACTER;
                    } else if isoperator(i32::from(ch)) {
                        styler.colour_to(i as usize, SCE_C_OPERATOR);
                    }
                    if end_found_this_line == 0 {
                        level_current += level_change;
                    }
                    if level_change == -1 {
                        end_found_this_line = 1;
                    }
                }
            } else if state == SCE_C_COMMENT {
                if ch == b'@' && ch_next == b'o' {
                    if styler.safe_get_char_at(i + 2, b'\0') == b'n' {
                        styler.colour_to((i + 2) as usize, state);
                        state = SCE_C_DEFAULT;
                        i += 2;
                    }
                }
            } else if state == SCE_C_COMMENTLINE {
                if ch == b'\r' || ch == b'\n' {
                    end_found_this_line = 0;
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_C_DEFAULT;
                }
            } else if state == SCE_C_STRING {
                if ch == b'\\' {
                    if ch_next == b'"' || ch_next == b'\'' || ch_next == b'\\' {
                        i += 1;
                        ch = ch_next;
                        ch_next = styler.safe_get_char_at(i + 1, b'\0');
                    }
                } else if ch == b'"' {
                    styler.colour_to(i as usize, state);
                    state = SCE_C_DEFAULT;
                } else if ch_next == b'\r' || ch_next == b'\n' {
                    end_found_this_line = 0;
                    styler.colour_to((i - 1) as usize, SCE_C_STRINGEOL);
                    state = SCE_C_STRINGEOL;
                }
            } else if state == SCE_C_CHARACTER {
                if (ch == b'\r' || ch == b'\n') && (ch_prev != b'\\') {
                    end_found_this_line = 0;
                    styler.colour_to((i - 1) as usize, SCE_C_STRINGEOL);
                    state = SCE_C_STRINGEOL;
                } else if ch == b'\\' {
                    if ch_next == b'"' || ch_next == b'\'' || ch_next == b'\\' {
                        i += 1;
                        ch = ch_next;
                        ch_next = styler.safe_get_char_at(i + 1, b'\0');
                    }
                } else if ch == b'\'' {
                    styler.colour_to(i as usize, state);
                    state = SCE_C_DEFAULT;
                }
            }
            ch_prev = ch;
            i += 1;
        }
        styler.colour_to((length_doc - 1) as usize, state);
        styler.flush();

        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later.
        if fold {
            let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
            styler.set_level(line_current, level_prev | flags_next);
        }
    }
}

impl Lexer5 for LexerBullant {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream folds inside the colouriser, driven by the `fold`
        // property; no separate folder is registered.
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
        crate::option_set::join_word_list_descriptions(BULLANT_WORD_LIST_DESC)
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
        "bullant".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_BULLANT
    }
}

/// Module descriptor for the `bullant` lexer.
pub static LM_BULLANT: LexerModule = LexerModule {
    language: SCLEX_BULLANT,
    language_name: "bullant",
    word_list_descriptions: Some(BULLANT_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerBullant::new()),
};

// Keep the character-set helpers referenced for parity with the C++ set.
const _: fn(i32) -> bool = is_alpha_numeric;
