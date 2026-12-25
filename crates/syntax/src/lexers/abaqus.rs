//! Lexer for ABAQUS.
//!
//! Port of Lexilla's `lexers/LexAbaqus.cxx` (based on the APDL lexer,
//! rewritten by Gertjan Kloosterman): `**` comment lines, `*keyword`
//! lines with `,`-separated `param=value` arguments, data lines with
//! numbers/sets/strings, everything else flagged as a processor (error)
//! state, and whole-line fold levels derived from the `*step`/`*part`/
//! `*instance`/`*assembly` block openers and their `*end…` closers with
//! comment and data line grouping.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_alpha_numeric, make_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ABAQUS_WORD_LISTS: &[&str] = &[
    "processors",
    "commands",
    "slashommands",
    "starcommands",
    "arguments",
    "functions",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the
/// colouriser ignores the keyword lists entirely.
const NUM_ABAQUS_WORD_LISTS: usize = 9;

/// `IsAKeywordChar`.
fn is_a_keyword_char(ch: i32) -> bool {
    (ch < 0x80) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b' '))
}

/// `IsASetChar`.
fn is_a_set_char(ch: i32) -> bool {
    (ch < 0x80)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'_')
            || ch == i32::from(b'.')
            || ch == i32::from(b'-'))
}

/// States of the `ColouriseABAQUSDoc` machine (`localState`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum LocalState {
    KwLineKw,
    KwLineComma,
    KwLinePar,
    KwLineEq,
    KwLineVal,
    DatLineVal,
    DatLineComma,
    CommentLine,
    StError,
    LineEnd,
}

pub struct LexerAbaqus {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAbaqus {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAbaqus {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_ABAQUS_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseABAQUSDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        // Things are actually quite simple
        // we have commentlines
        // keywordlines and datalines
        // On a data line there will only be colouring of numbers
        // a keyword line is constructed as
        // *word,[ paramname[=paramvalue]]*
        // if the line ends with a , the keyword line continues onto the new line

        // Do not leak onto next line
        let mut state = LocalState::LineEnd;
        let mut sc = StyleContext::new(start_pos, length, SCE_ABAQUS_DEFAULT, styler);

        while sc.more() {
            match state {
                LocalState::KwLineKw => {
                    if sc.at_line_end {
                        // finished the line in keyword state, switch to LINE_END
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    } else if is_a_keyword_char(sc.ch) {
                        // nothing changes
                        state = LocalState::KwLineKw;
                    } else if sc.ch == i32::from(b',') {
                        // Well well we say a comma, arguments *MUST* follow
                        sc.set_state(SCE_ABAQUS_OPERATOR);
                        state = LocalState::KwLineComma;
                    } else {
                        // Flag an error
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::KwLineComma => {
                    // acomma on a keywordline was seen
                    if is_a_keyword_char(sc.ch) {
                        sc.set_state(SCE_ABAQUS_ARGUMENT);
                        state = LocalState::KwLinePar;
                    } else if sc.at_line_end || sc.ch == i32::from(b',') {
                        // we remain in keyword mode
                        state = LocalState::KwLineComma;
                    } else if sc.ch == i32::from(b' ') {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::KwLineComma;
                    } else {
                        // Anything else constitutes an error
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::KwLinePar => {
                    if sc.at_line_end {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    } else if is_a_keyword_char(sc.ch) || sc.ch == i32::from(b'-') {
                        // remain in this state
                        state = LocalState::KwLinePar;
                    } else if sc.ch == i32::from(b',') {
                        sc.set_state(SCE_ABAQUS_OPERATOR);
                        state = LocalState::KwLineComma;
                    } else if sc.ch == i32::from(b'=') {
                        sc.set_state(SCE_ABAQUS_OPERATOR);
                        state = LocalState::KwLineEq;
                    } else {
                        // Anything else constitutes an error
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::KwLineEq => {
                    if sc.ch == i32::from(b' ') {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        // remain in this state
                        state = LocalState::KwLineEq;
                    } else if is_a_digit(sc.ch)
                        || (sc.ch == i32::from(b'-'))
                        || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    {
                        sc.set_state(SCE_ABAQUS_NUMBER);
                        state = LocalState::KwLineVal;
                    } else if is_a_keyword_char(sc.ch) {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::KwLineVal;
                    } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                        sc.set_state(SCE_ABAQUS_STRING);
                        state = LocalState::KwLineVal;
                    } else {
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::KwLineVal => {
                    if sc.at_line_end {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    } else if is_a_set_char(sc.ch) && (sc.state == SCE_ABAQUS_DEFAULT) {
                        // nothing changes
                        state = LocalState::KwLineVal;
                    } else if (is_a_digit(sc.ch)
                        || sc.ch == i32::from(b'.')
                        || (sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                        || ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))))
                        && (sc.state == SCE_ABAQUS_NUMBER)
                    {
                        // remain in number mode
                        state = LocalState::KwLineVal;
                    } else if sc.state == SCE_ABAQUS_STRING {
                        // accept everything until a closing quote
                        if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                            sc.set_state(SCE_ABAQUS_DEFAULT);
                            state = LocalState::KwLineVal;
                        }
                    } else if sc.ch == i32::from(b',') {
                        sc.set_state(SCE_ABAQUS_OPERATOR);
                        state = LocalState::KwLineComma;
                    } else {
                        // anything else is an error
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::DatLineVal => {
                    if sc.at_line_end {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    } else if is_a_set_char(sc.ch) && (sc.state == SCE_ABAQUS_DEFAULT) {
                        // nothing changes
                        state = LocalState::DatLineVal;
                    } else if (is_a_digit(sc.ch)
                        || sc.ch == i32::from(b'.')
                        || (sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                        || ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))))
                        && (sc.state == SCE_ABAQUS_NUMBER)
                    {
                        // remain in number mode
                        state = LocalState::DatLineVal;
                    } else if sc.state == SCE_ABAQUS_STRING {
                        // accept everything until a closing quote
                        if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                            sc.set_state(SCE_ABAQUS_DEFAULT);
                            state = LocalState::DatLineVal;
                        }
                    } else if sc.ch == i32::from(b',') {
                        sc.set_state(SCE_ABAQUS_OPERATOR);
                        state = LocalState::DatLineComma;
                    } else {
                        // anything else is an error
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::DatLineComma => {
                    // a comma on a data line was seen
                    if sc.at_line_end {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    } else if sc.ch == i32::from(b' ') {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::DatLineComma;
                    } else if sc.ch == i32::from(b',') {
                        sc.set_state(SCE_ABAQUS_OPERATOR);
                        state = LocalState::DatLineComma;
                    } else if is_a_digit(sc.ch)
                        || (sc.ch == i32::from(b'-'))
                        || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    {
                        sc.set_state(SCE_ABAQUS_NUMBER);
                        state = LocalState::DatLineVal;
                    } else if is_a_keyword_char(sc.ch) {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::DatLineVal;
                    } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                        sc.set_state(SCE_ABAQUS_STRING);
                        state = LocalState::DatLineVal;
                    } else {
                        sc.set_state(SCE_ABAQUS_PROCESSOR);
                        state = LocalState::StError;
                    }
                }
                LocalState::CommentLine => {
                    if sc.at_line_end {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    }
                }
                LocalState::StError => {
                    if sc.at_line_end {
                        sc.set_state(SCE_ABAQUS_DEFAULT);
                        state = LocalState::LineEnd;
                    }
                }
                LocalState::LineEnd => {
                    if sc.at_line_end || sc.ch == i32::from(b' ') {
                        // nothing changes
                        state = LocalState::LineEnd;
                    } else if sc.ch == i32::from(b'*') {
                        if sc.ch_next == i32::from(b'*') {
                            state = LocalState::CommentLine;
                            sc.set_state(SCE_ABAQUS_COMMENT);
                        } else {
                            state = LocalState::KwLineKw;
                            sc.set_state(SCE_ABAQUS_STARCOMMAND);
                        }
                    } else {
                        // it must be a data line, things are as if we are in DAT_LINE_COMMA
                        if sc.ch == i32::from(b',') {
                            sc.set_state(SCE_ABAQUS_OPERATOR);
                            state = LocalState::DatLineComma;
                        } else if is_a_digit(sc.ch)
                            || (sc.ch == i32::from(b'-'))
                            || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                        {
                            sc.set_state(SCE_ABAQUS_NUMBER);
                            state = LocalState::DatLineVal;
                        } else if is_a_keyword_char(sc.ch) {
                            sc.set_state(SCE_ABAQUS_DEFAULT);
                            state = LocalState::DatLineVal;
                        } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                            sc.set_state(SCE_ABAQUS_STRING);
                            state = LocalState::DatLineVal;
                        } else {
                            sc.set_state(SCE_ABAQUS_PROCESSOR);
                            state = LocalState::StError;
                        }
                    }
                }
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `FoldABAQUSDoc`.
    fn fold_abaqus(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let start_line = styler.get_line(start_pos as isize);
        let end_line = styler.get_line(start_pos as isize + length - 1);

        // We want to deal with all the cases
        // To know the correct indentlevel, we need to look back to the
        // previous command line indentation level
        // order of formatting keyline datalines commentlines
        let mut begin_data: isize = -1;
        let mut begin_comment: isize = -1;
        let mut prv_key_line: isize = start_line;
        let mut prv_key_line_tp = 0i32;

        // Scan until we find the previous keyword line
        // this will give us the level reference that we need
        while prv_key_line > 0 {
            prv_key_line -= 1;
            prv_key_line_tp = line_type(prv_key_line, &mut styler);
            if (prv_key_line_tp & 4) != 0 {
                break;
            }
        }

        // Determine the base line level of all lines following
        // the previous keyword
        // new keyword lines are placed on this level
        let mut level = styler.level_at(prv_key_line) & !SC_FOLDLEVELHEADERFLAG;

        // uncomment line below if weird behaviour continues
        prv_key_line = -1;

        // Now start scanning over the lines.
        let mut line = start_line;
        while line <= end_line {
            let line_type_cur = line_type(line, &mut styler);

            // Check for comment line
            if line_type_cur == 8 {
                if begin_comment < 0 {
                    begin_comment = line;
                }
            }

            // Check for data line
            if (line_type_cur == 1) || (line_type_cur == 3) {
                if begin_data < 0 {
                    if begin_comment >= 0 {
                        begin_data = begin_comment;
                    } else {
                        begin_data = line;
                    }
                }
                begin_comment = -1;
            }

            // Check for keywordline.
            // As soon as a keyword line is encountered, we can set the
            // levels of everything from the previous keyword line to this one
            if (line_type_cur & 4) != 0 {
                // this is a keyword, we can now place the previous keyword
                // all its data lines and the remainder

                // Write comments and data line
                if begin_comment < 0 {
                    begin_comment = line;
                }

                if begin_data < 0 {
                    begin_data = begin_comment;
                    if prv_key_line_tp != 5 {
                        safe_set_level(prv_key_line, level, &mut styler);
                    } else {
                        safe_set_level(prv_key_line, level | SC_FOLDLEVELHEADERFLAG, &mut styler);
                    }
                } else {
                    safe_set_level(prv_key_line, level | SC_FOLDLEVELHEADERFLAG, &mut styler);
                }

                let mut dat_level = level + 1;
                if (prv_key_line_tp & 4) == 0 {
                    dat_level = level;
                }

                let mut ll = begin_data;
                while ll < begin_comment {
                    safe_set_level(ll, dat_level, &mut styler);
                    ll += 1;
                }

                // The keyword we just found is going to be written at another level
                // if we have a type 5 and type 6
                if prv_key_line_tp == 5 {
                    level += 1;
                }

                if prv_key_line_tp == 6 {
                    level -= 1;
                    if level < 0 {
                        level = 0;
                    }
                }

                let mut lll = begin_comment;
                while lll < line {
                    safe_set_level(lll, level, &mut styler);
                    lll += 1;
                }

                // wrap and reset
                begin_comment = -1;
                begin_data = -1;
                prv_key_line = line;
                prv_key_line_tp = line_type_cur;
            }

            line += 1;
        }

        if begin_comment < 0 {
            begin_comment = end_line + 1;
        } else {
            // We need to find out whether this comment block is followed by
            // a data line or a keyword line
            let doc_lines = styler.get_line(styler.length() - 1);

            let mut l = end_line + 1;
            while l <= doc_lines {
                let line_type_ahead = line_type(l, &mut styler);

                if line_type_ahead != 8 {
                    if (line_type_ahead & 4) == 0 {
                        begin_comment = end_line + 1;
                    }
                    break;
                }
                l += 1;
            }
        }

        if begin_data < 0 {
            begin_data = begin_comment;
            if prv_key_line_tp != 5 {
                safe_set_level(prv_key_line, level, &mut styler);
            } else {
                safe_set_level(prv_key_line, level | SC_FOLDLEVELHEADERFLAG, &mut styler);
            }
        } else {
            safe_set_level(prv_key_line, level | SC_FOLDLEVELHEADERFLAG, &mut styler);
        }

        let mut dat_level = level + 1;
        if (prv_key_line_tp & 4) == 0 {
            dat_level = level;
        }

        let mut ll = begin_data;
        while ll < begin_comment {
            safe_set_level(ll, dat_level, &mut styler);
            ll += 1;
        }

        if prv_key_line_tp == 5 {
            level += 1;
        }

        if prv_key_line_tp == 6 {
            level -= 1;
        }
        let mut m = begin_comment;
        while m <= end_line {
            safe_set_level(m, level, &mut styler);
            m += 1;
        }
    }
}

// -----------------------------------------------------------------------------
// Folding support, copied and modified from LexBasic.cxx upstream.
// -----------------------------------------------------------------------------

/* Bits:
 * 1  - whitespace
 * 2  - operator
 * 4  - identifier
 * 8  - decimal digit
 * 16 - hex digit
 * 32 - bin digit
 */
const CHARACTER_CLASSIFICATION: [i32; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    1, 2, 0, 2, 2, 2, 2, 2, 2, 2, 6, 2, 2, 2, 10, 6, //
    60, 60, 28, 28, 28, 28, 28, 28, 28, 28, 2, 2, 2, 2, 2, 2, //
    2, 20, 20, 20, 20, 20, 20, 4, 4, 4, 4, 4, 4, 4, 4, 4, //
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 2, 2, 2, 4, //
    2, 20, 20, 20, 20, 20, 20, 4, 4, 4, 4, 4, 4, 4, 4, 4, //
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 2, 2, 2, 0, //
];

/// `IsSpace`.
fn is_abaqus_space(c: i32) -> bool {
    (0..128).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & 1) != 0
}

/// `IsIdentifier`.
fn is_abaqus_identifier(c: i32) -> bool {
    (0..128).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & 4) != 0
}

/// `LowerCase`.
fn lower_case(c: i32) -> i32 {
    make_lower_case(c)
}

/// `LineEnd`.
fn line_end(line: isize, styler: &mut LexAccessor<'_>) -> isize {
    let doc_lines = styler.get_line(styler.length() - 1); // Available last line
    // if the line is the last line, the eol_pos is styler.Length()
    // eol will contain a new line, or a virtual new line
    if doc_lines == line {
        styler.length()
    } else {
        styler.line_start(line + 1) - 1
    }
}

/// `LineStart`.
fn line_start_pos(line: isize, styler: &mut LexAccessor<'_>) -> isize {
    styler.line_start(line)
}

// LineType
//
// bits determines the line type
// 1  : data line
// 2  : only whitespace
// 3  : data line with only whitespace
// 4  : keyword line
// 5  : block open keyword line
// 6  : block close keyword line
// 7  : keyword line in error
// 8  : comment line
/// `LineType`.
fn line_type(line: isize, styler: &mut LexAccessor<'_>) -> i32 {
    let pos = line_start_pos(line, styler);
    let eol_pos = line_end(line, styler);

    let mut c;
    let mut ch = i32::from(b' ');

    let mut i = pos;
    while i < eol_pos {
        c = i32::from(styler.safe_get_char_at(i, b' '));
        ch = lower_case(c);
        // We can say something as soon as no whitespace
        // was encountered
        if !is_abaqus_space(c) {
            break;
        }
        i += 1;
    }

    if i >= eol_pos {
        // This is a whitespace line, currently
        // classifies as data line
        return 3;
    }

    if ch != i32::from(b'*') {
        // This is a data line
        return 1;
    }

    if i == eol_pos - 1 {
        // Only a single *, error but make keyword line
        return 4 + 3;
    }

    // This means we can have a second character
    // if that is also a * this means a comment
    // otherwise it is a keyword.
    c = i32::from(styler.safe_get_char_at(i + 1, b' '));
    ch = lower_case(c);
    if ch == i32::from(b'*') {
        return 8;
    }

    // At this point we know this is a keyword line
    // the character at position i is a *
    // it is not a comment line
    let mut word = [0u8; 256];
    let mut wlen = 0usize;

    word[wlen] = b'*';
    wlen += 1;

    i += 1;
    while i < eol_pos && wlen < 255 {
        c = i32::from(styler.safe_get_char_at(i, b' '));
        ch = lower_case(c);

        if (!is_abaqus_space(c)) && (!is_abaqus_identifier(c)) {
            break;
        }

        if is_abaqus_identifier(c) {
            word[wlen] = ch as u8;
            wlen += 1;
        }

        i += 1;
    }

    word[wlen] = 0;
    let word = &word[..wlen];

    // Make a comparison
    if word == b"*step" || word == b"*part" || word == b"*instance" || word == b"*assembly" {
        return 4 + 1;
    }

    if word == b"*endstep"
        || word == b"*endpart"
        || word == b"*endinstance"
        || word == b"*endassembly"
    {
        return 4 + 2;
    }

    4
}

/// `SafeSetLevel`.
fn safe_set_level(line: isize, level: i32, styler: &mut LexAccessor<'_>) {
    if line < 0 {
        return;
    }

    // The reference builds the mask from `~SC_FOLDLEVELHEADERFLAG |
    // ~SC_FOLDLEVELWHITEFLAG` which covers every bit, so the guard
    // reduces to rejecting negative levels.
    if level < 0 {
        return;
    }

    if styler.level_at(line) != level {
        styler.set_level(line, level);
    }
}

impl Lexer5 for LexerAbaqus {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold_abaqus(start_pos, length_doc, doc);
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
        crate::option_set::join_word_list_descriptions(ABAQUS_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_ABAQUS_WORD_LISTS {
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
        "abaqus".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ABAQUS
    }
}

/// Module descriptor for the `abaqus` lexer.
pub static LM_ABAQUS: LexerModule = LexerModule {
    language: SCLEX_ABAQUS,
    language_name: "abaqus",
    word_list_descriptions: Some(ABAQUS_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerAbaqus::new()),
};
