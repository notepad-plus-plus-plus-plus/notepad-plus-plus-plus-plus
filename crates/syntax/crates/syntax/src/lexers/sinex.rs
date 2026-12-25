//! Lexer for SINEX (Solution INdependent EXchange format) files.
//!
//! Port of Lexilla's `lexers/LexSINEX.cxx`: line-oriented colouriser —
//! `*` comment lines, `+BLOCK_NAME` block starts, `-BLOCK_NAME` block
//! ends, and word-by-word parsing of other lines with a finite-state
//! machine for real numbers (`+1.5e-7`, `-.12`, `3d4`) and the
//! `YY:DDD:SSSSS` date form. Folding from block starts/ends plus
//! multi-line `*` comment runs via `fold.comment`.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_a_space, is_alpha_numeric, is_ascii_char};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;

const SINEX_WORD_LIST_DESC: &[&str] = &["SNX"];

/// `AtEOL`.
fn at_eol(styler: &mut LexAccessor<'_>, i: isize) -> bool {
    let ch = styler.char_at(i);
    let next = styler.safe_get_char_at(i + 1, b'\0');
    (ch == b'\n') || ((ch == b'\r') && (next != b'\n'))
}

/// `IsCommentLine`.
fn is_comment_line(styler: &LexAccessor<'_>, line: isize) -> bool {
    let pos = styler.line_start(line);
    i32::from(styler.style_at(pos)) == SCE_SINEX_COMMENTLINE
}

/// Real-number parsing states (`E_REAL_PARSING_STATE`).
const NOTHING: i32 = 0;
const SIGN_1: i32 = 1;
const MANTISSA_1: i32 = 2;
const DOT: i32 = 3;
const MANTISSA_2: i32 = 4;
const D_OR_E: i32 = 5;
const SIGN_2: i32 = 6;
const EXPONENT: i32 = 7;

/// `IsSINEXNumber` — finite-state machine equivalent to
/// `^[+-]?\d*\.?\d+([eEdD][+-]?\d+)?$`.
fn is_sinex_number(text: &[u8]) -> bool {
    let mut parsing_state = NOTHING;
    let mut first_digits_found = false;

    if text.is_empty() {
        return false;
    }

    for &ch in text {
        if ch == b'-' || ch == b'+' {
            // valid only at the beginning and after an exponent letter
            if parsing_state == NOTHING {
                parsing_state = SIGN_1;
            } else if parsing_state == D_OR_E {
                parsing_state = SIGN_2;
            } else {
                return false;
            }
        } else if ch == b'.' {
            // valid only after the first digits, which can be absent
            if parsing_state == NOTHING || parsing_state == SIGN_1 || parsing_state == MANTISSA_1 {
                parsing_state = DOT;
            } else {
                return false;
            }
        } else if ch == b'e' || ch == b'E' || ch == b'd' || ch == b'D' {
            // valid only after the first digits ('.e+7' is NOK)
            if !first_digits_found {
                return false;
            }
            if parsing_state == MANTISSA_1 || parsing_state == MANTISSA_2 || parsing_state == DOT {
                parsing_state = D_OR_E;
            } else {
                return false;
            }
        } else if is_a_digit(i32::from(ch)) {
            if parsing_state == NOTHING || parsing_state == SIGN_1 || parsing_state == MANTISSA_1 {
                parsing_state = MANTISSA_1;
                first_digits_found = true;
            } else if parsing_state == DOT || parsing_state == MANTISSA_2 {
                parsing_state = MANTISSA_2;
                first_digits_found = true;
            } else if parsing_state == D_OR_E
                || parsing_state == SIGN_2
                || parsing_state == EXPONENT
            {
                parsing_state = EXPONENT;
            } else {
                return false;
            }
        } else {
            // other characters are not valid
            return false;
        }
    }
    first_digits_found && parsing_state != D_OR_E && parsing_state != SIGN_2
}

/// `IsSINEXDate` — `YY:DDD:SSSSS`.
fn is_sinex_date(text: &[u8]) -> bool {
    if text.len() < 12 {
        return false;
    }
    is_a_digit(i32::from(text[0]))
        && is_a_digit(i32::from(text[1]))
        && text[2] == b':'
        && is_a_digit(i32::from(text[3]))
        && is_a_digit(i32::from(text[4]))
        && is_a_digit(i32::from(text[5]))
        && text[6] == b':'
        && is_a_digit(i32::from(text[7]))
        && is_a_digit(i32::from(text[8]))
        && is_a_digit(i32::from(text[9]))
        && is_a_digit(i32::from(text[10]))
        && is_a_digit(i32::from(text[11]))
}

/// `FindNextSpace`.
fn find_next_space(text: &[u8], start: usize) -> usize {
    let mut pos = start;
    while pos < text.len() {
        if is_a_space(i32::from(text[pos])) {
            return pos;
        }
        pos += 1;
    }
    pos
}

/// `ColouriseSinexLine` — colourization logic for one line.
fn colourise_sinex_line(
    line_buffer: &[u8],
    start_line: isize,
    end_pos: isize,
    styler: &mut LexAccessor<'_>,
) {
    if line_buffer.is_empty() {
        return;
    }

    if line_buffer[0] == b'*' {
        // comment line
        styler.colour_to(end_pos as usize, SCE_SINEX_COMMENTLINE);
    } else if line_buffer[0] == b'+' {
        // block start (+BLOCK_NAME)
        styler.colour_to(end_pos as usize, SCE_SINEX_BLOCK_START);
    } else if line_buffer[0] == b'-' {
        // block end (-BLOCK_NAME)
        styler.colour_to(end_pos as usize, SCE_SINEX_BLOCK_END);
    } else {
        let length_line = line_buffer.len();
        let mut i = 0usize;

        // process word by word
        loop {
            let next_space = find_next_space(line_buffer, i);
            if next_space >= length_line {
                break;
            }
            // Detect dates YY:DDD:SSSSS
            if is_a_digit(i32::from(line_buffer[i])) && is_sinex_date(&line_buffer[i..next_space]) {
                styler.colour_to(
                    (start_line + next_space as isize - 1) as usize,
                    SCE_SINEX_DATE,
                );
            } else if is_sinex_number(&line_buffer[i..next_space]) {
                // Numbers (integers or floats, including scientific notation)
                styler.colour_to(
                    (start_line + next_space as isize - 1) as usize,
                    SCE_SINEX_NUMBER,
                );
            }
            // consume all spaces
            i = next_space;
            while i < length_line && is_a_space(i32::from(line_buffer[i])) {
                i += 1;
            }
            styler.colour_to((start_line + i as isize - 1) as usize, SCE_SINEX_DEFAULT);
        }
        styler.colour_to(end_pos as usize, SCE_SINEX_DEFAULT);
    }
}

pub struct LexerSinex {
    props: PropSet,
}

impl Default for LexerSinex {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSinex {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
        }
    }

    /// `ColouriseSinexDoc` — split into lines and colourise each.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        // initStyle not needed as each line is independent
        let mut line_buffer: Vec<u8> = Vec::new();
        styler.start_at(start_pos);
        styler.start_segment(start_pos);
        let mut start_line = start_pos as isize;

        let end = start_pos as isize + length;
        let mut i = start_pos as isize;
        while i < end {
            let ch = styler.char_at(i);
            line_buffer.push(ch);
            // Inline `AtEOL` on the already-read byte (single read
            // per byte; the \r case alone needs the lookahead).
            let eol = ch == b'\n' || (ch == b'\r' && styler.safe_get_char_at(i + 1, b' ') != b'\n');
            if eol {
                // End of line met, colourise it
                colourise_sinex_line(&line_buffer, start_line, i, &mut styler);
                line_buffer.clear();
                start_line = i + 1;
            }
            i += 1;
        }
        if !line_buffer.is_empty() {
            // Last line does not have ending characters
            colourise_sinex_line(&line_buffer, start_line, end - 1, &mut styler);
        }
        styler.flush();
    }

    /// `FoldSinexDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        if at_eol(&mut styler, start_pos as isize) {
            return;
        }

        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let end_pos = start_pos as isize + length;

        // One-line comments are not folded, multi-line comments may be
        // folded: check the lines before the first line.
        let mut line_current = styler.get_line(start_pos as isize);
        let mut nb_comment_lines = 0;
        while line_current > 0 {
            if !is_comment_line(&styler, line_current - 1) {
                break;
            }
            nb_comment_lines += 1;
            line_current -= 1;
        }

        // Go back to the start of the comment block, if any.
        let new_start_pos = if nb_comment_lines == 0 {
            start_pos as isize
        } else {
            styler.line_start(line_current)
        };

        let mut level_current = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_prev = level_current;
        let mut level_next = level_current;
        let mut ind_comment = 0;

        let mut i = new_start_pos;
        while i < end_pos {
            if at_eol(&mut styler, i) {
                level_current = level_next;
                let style_current = i32::from(styler.style_at(i));
                if fold_comment {
                    if style_current == SCE_SINEX_COMMENTLINE {
                        ind_comment += 1;
                        if ind_comment == 2 {
                            // second comment line -> increase level
                            level_current += 1;
                        }
                    } else {
                        // not a comment line: decrease level if it follows a
                        // multi-line comment
                        if ind_comment >= 2 {
                            level_current -= 1;
                        }
                        ind_comment = 0;
                    }
                    level_next = level_current;
                }
                match style_current {
                    SCE_SINEX_BLOCK_START => level_next += 1,
                    SCE_SINEX_BLOCK_END => level_next -= 1,
                    _ => {}
                }
                styler.set_level(line_current, level_current);

                // now update previous line state (if header)
                if level_current > level_prev {
                    let lev = level_prev | SC_FOLDLEVELHEADERFLAG;
                    if lev != styler.level_at(line_current - 1) {
                        styler.set_level(line_current - 1, lev);
                    }
                }
                line_current += 1;
                level_prev = level_current;
            }
            i += 1;
        }

        // Fill in the real level of the next line
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_next | flags_next);
    }
}

impl Lexer5 for LexerSinex {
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
        crate::option_set::join_word_list_descriptions(SINEX_WORD_LIST_DESC)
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

    fn get_name(&mut self) -> String {
        "sinex".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SINEX
    }
}

/// Module descriptor for the `sinex` lexer.
pub static LM_SINEX: LexerModule = LexerModule {
    language: SCLEX_SINEX,
    language_name: "sinex",
    word_list_descriptions: Some(SINEX_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerSinex::new()),
};

// Keep helpers referenced for parity with the C++ include set.
const _: fn(i32) -> bool = is_ascii_char;
const _: fn(i32) -> bool = is_alpha_numeric;
