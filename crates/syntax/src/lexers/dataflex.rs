//! Lexer for DataFlex.
//!
//! Port of Lexilla's `lexers/LexDataflex.cxx` (written by Wil van Antwerpen,
//! based on LexPascal.cxx): `//` and `#REM` line comments, `#` preprocessor
//! commands, `$` / `|CI$` hex numbers, `{meta tags}`, image lines (a `/` in
//! column 1), strings with the single/double quote open state carried in the
//! line state, `!` iCode, and four word lists (keywords, scope open, scope
//! close, operators) where `file.field` usage suppresses keyword and scope
//! classification. Folding covers image stream comments, consecutive comment
//! lines, `#command`/`#header` preprocessor nesting and the scope keyword
//! pairs, with the `fold.dataflex.compilerlist` escape hatch for `.prn`
//! listings. The reference registers a plain colouriser/folder pair through
//! `LexerSimple`, so folding is gated on the `fold` property.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::nonminimal_bool
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, isoperator, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const DATAFLEX_WORD_LISTS: &[&str] = &["Keywords", "Scope open", "Scope close", "Operators"];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads the first four.
const NUM_DATAFLEX_WORD_LISTS: usize = 9;

/// `stateInICode` and friends of the reference (line state bits).
/// `stateInICode` itself is only referenced from commented-out upstream
/// code (the smart highlighting option), so it is kept for completeness.
#[allow(dead_code)]
const STATE_IN_ICODE: i32 = 0x1000;
const STATE_SINGLE_QUOTE_OPEN: i32 = 0x2000;
const STATE_DOUBLE_QUOTE_OPEN: i32 = 0x4000;
const STATE_FOLD_IN_PREPROCESSOR: i32 = 0x0100;
const STATE_FOLD_IN_CASE_STATEMENT: i32 = 0x0200;
const STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK: i32 = 0x00FF;
const STATE_FOLD_MASK_ALL: i32 = 0x0FFF;

/// `GetRangeLowered` — lowered range, truncated like the reference buffer.
fn get_range_lowered(styler: &mut LexAccessor<'_>, start: SciPosition, end: SciPosition) -> String {
    let mut s = String::new();
    let mut i = 0;
    while i < end - start + 1 && i < 99 {
        s.push(make_lower_case_byte(styler.char_at(start + i)) as char);
        i += 1;
    }
    s
}

/// `GetForwardRangeLowered` — lowered run while the characters stay in
/// `char_set`, truncated like the reference buffer.
fn get_forward_range_lowered(
    styler: &mut LexAccessor<'_>,
    start: SciPosition,
    char_set: &crate::character_set::CharacterSet,
) -> String {
    let mut s = String::new();
    let mut i = 0;
    while i < 99 && char_set.contains(i32::from(styler.safe_get_char_at(start + i, b' '))) {
        s.push(make_lower_case_byte(styler.safe_get_char_at(start + i, b' ')) as char);
        i += 1;
    }
    s
}

/// `IsFirstDataFlexWord` — only blanks before `pos` on its line.
fn is_first_dataflex_word(styler: &mut LexAccessor<'_>, pos: SciPosition) -> bool {
    let line = styler.get_line(pos);
    let start_pos = styler.line_start(line);
    for i in start_pos..pos {
        let ch = styler.safe_get_char_at(i, b' ');
        if !(ch == b' ' || ch == b'\t') {
            return false;
        }
    }
    true
}

/// `IsADataFlexField` — the `.` of a `file.field` reference.
fn is_a_dataflex_field(ch: i32) -> bool {
    ch == i32::from(b'.')
}

/// `IsStreamCommentStyle` — only images fold as stream comments.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_DF_IMAGE
}

/// `IsCommentLine` — a line whose first non-blank starts a `//` comment.
fn is_comment_line(styler: &mut LexAccessor<'_>, line: SciPosition) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        let ch_next = styler.safe_get_char_at(i + 1, b' ');
        let style = i32::from(styler.style_at(i));
        if ch == b'/' && ch_next == b'/' && style == SCE_DF_COMMENTLINE {
            return true;
        } else if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
    }
    false
}

/// `GetFoldInPreprocessorLevelFlag`.
fn get_fold_in_preprocessor_level_flag(line_fold_state_current: i32) -> i32 {
    line_fold_state_current & STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK
}

/// `SetFoldInPreprocessorLevelFlag`.
fn set_fold_in_preprocessor_level_flag(line_fold_state_current: &mut i32, nest_level: i32) {
    *line_fold_state_current &= !STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK;
    *line_fold_state_current |= nest_level & STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK;
}

pub struct LexerDataflex {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerDataflex {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerDataflex {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_DATAFLEX_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ClassifyDataFlexWord`.
    fn classify_dataflex_word(&self, sc: &mut StyleContext<'_>) {
        let mut s = [0u8; 100];
        sc.get_current_lowered(&mut s);
        let tokenlen = s.iter().position(|&b| b == 0).unwrap_or(s.len());

        let old_state = sc.state;
        let mut new_state = old_state;

        if self.keywords[0].in_list(&s[..tokenlen]) {
            // keywords in DataFlex can be used as table column names
            // (file.field) and as such they should not be characterized as a
            // keyword. So test for that.
            if !is_a_dataflex_field(sc.get_relative(-(tokenlen as isize + 1), 0)) {
                new_state = SCE_DF_WORD;
            }
        }
        if old_state == new_state {
            if (self.keywords[1].in_list(&s[..tokenlen])
                || self.keywords[2].in_list(&s[..tokenlen]))
                && &s[..tokenlen] != b"for"
                && &s[..tokenlen] != b"repeat"
            {
                // scope words in DataFlex can be used as table column names
                // (file.field) and as such they should not be characterized as
                // a scope word. So test for that.
                if !is_a_dataflex_field(sc.get_relative(-(tokenlen as isize + 1), 0)) {
                    new_state = SCE_DF_SCOPEWORD;
                }
            }
            // no code folding on the next words, but just want to paint them
            // like keywords (as they are) (??? doesn't the code to the opposite?)
            if &s[..tokenlen] == b"if"
                || &s[..tokenlen] == b"ifnot"
                || &s[..tokenlen] == b"case"
                || &s[..tokenlen] == b"else"
            {
                new_state = SCE_DF_SCOPEWORD;
            }
        }
        if old_state != new_state && new_state == SCE_DF_WORD {
            // a for loop must have for at the start of the line, for is also
            // used in "define abc for 123"
            if &s[..tokenlen] == b"for"
                && is_first_dataflex_word(&mut sc.styler, sc.current_pos as SciPosition - 3)
            {
                new_state = SCE_DF_SCOPEWORD;
            }
        }
        if old_state != new_state && new_state == SCE_DF_WORD {
            // a repeat loop must have repeat at the start of the line, repeat
            // is also used in 'move (repeat("d",5)) to sFoo'
            if &s[..tokenlen] == b"repeat"
                && is_first_dataflex_word(&mut sc.styler, sc.current_pos as SciPosition - 6)
            {
                new_state = SCE_DF_SCOPEWORD;
            }
        }
        if old_state == new_state && self.keywords[3].in_list(&s[..tokenlen]) {
            new_state = SCE_DF_OPERATOR;
        }

        if old_state != new_state {
            sc.change_state(new_state);
        }
        sc.set_state(SCE_DF_DEFAULT);
    }

    /// `ColouriseDataFlexDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let set_word_start = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::Alpha,
            "_$#@",
            true,
        );
        let set_word = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::AlphaNum,
            "_$#@",
            true,
        );
        let set_number = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::Digits,
            ".-+eE",
            false,
        );
        let set_hex_number = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::Digits,
            "abcdefABCDEF",
            false,
        );
        let set_operator = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::None,
            "*+-/<=>^",
            false,
        );

        let mut cur_line = styler.get_line(start_pos as SciPosition);
        let mut cur_line_state = if cur_line > 0 {
            styler.get_line_state(cur_line - 1)
        } else {
            0
        };

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                cur_line = sc.styler.get_line(sc.current_pos as SciPosition);
                sc.styler.set_line_state(cur_line, cur_line_state);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_DF_NUMBER {
                if !set_number.contains(sc.ch)
                    || (sc.ch == i32::from(b'.') && sc.ch_next == i32::from(b'.'))
                {
                    sc.set_state(SCE_DF_DEFAULT);
                } else if sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+') {
                    if sc.ch_prev != i32::from(b'E') && sc.ch_prev != i32::from(b'e') {
                        sc.set_state(SCE_DF_DEFAULT);
                    }
                }
            } else if sc.state == SCE_DF_IDENTIFIER {
                if !set_word.contains(sc.ch) {
                    self.classify_dataflex_word(&mut sc);
                }
            } else if sc.state == SCE_DF_HEXNUMBER {
                if !(set_hex_number.contains(sc.ch) || sc.ch == i32::from(b'I')) {
                    // in |CI$22a we also want to color the "I"
                    sc.set_state(SCE_DF_DEFAULT);
                }
            } else if sc.state == SCE_DF_METATAG {
                if sc.at_line_start || sc.ch_prev == i32::from(b'}') {
                    sc.set_state(SCE_DF_DEFAULT);
                }
            } else if sc.state == SCE_DF_PREPROCESSOR {
                if sc.at_line_start || is_a_space_or_tab(sc.ch) {
                    sc.set_state(SCE_DF_DEFAULT);
                }
            } else if sc.state == SCE_DF_IMAGE {
                if sc.at_line_start && sc.matches(b"/*") {
                    sc.forward(); // these characters are still part of the DF Image
                    sc.forward_set_state(SCE_DF_DEFAULT);
                }
            } else if sc.state == SCE_DF_PREPROCESSOR2 {
                // we don't have inline comments or preprocessor2 commands
            } else if sc.state == SCE_DF_COMMENTLINE {
                if sc.at_line_start {
                    sc.set_state(SCE_DF_DEFAULT);
                }
            } else if sc.state == SCE_DF_STRING {
                if sc.at_line_end {
                    sc.change_state(SCE_DF_STRINGEOL);
                } else if sc.ch == i32::from(b'\'') && sc.ch_next == i32::from(b'\'') {
                    sc.forward();
                } else if sc.ch == i32::from(b'"') && sc.ch_next == i32::from(b'"') {
                    sc.forward();
                } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                    if sc.ch == i32::from(b'\'') && (cur_line_state & STATE_SINGLE_QUOTE_OPEN) != 0
                    {
                        cur_line_state &= !STATE_SINGLE_QUOTE_OPEN;
                        sc.forward_set_state(SCE_DF_DEFAULT);
                    } else if sc.ch == i32::from(b'"')
                        && (cur_line_state & STATE_DOUBLE_QUOTE_OPEN) != 0
                    {
                        cur_line_state &= !STATE_DOUBLE_QUOTE_OPEN;
                        sc.forward_set_state(SCE_DF_DEFAULT);
                    }
                }
            } else if sc.state == SCE_DF_STRINGEOL {
                if sc.at_line_start {
                    sc.set_state(SCE_DF_DEFAULT);
                }
            } else if sc.state == SCE_DF_SCOPEWORD {
                // nothing to do (commented out in the reference)
            } else if sc.state == SCE_DF_OPERATOR {
                sc.set_state(SCE_DF_DEFAULT);
            } else if sc.state == SCE_DF_ICODE {
                if sc.at_line_start || is_a_space(sc.ch) || isoperator(sc.ch) {
                    sc.set_state(SCE_DF_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_DF_DEFAULT {
                if is_a_digit(sc.ch) {
                    sc.set_state(SCE_DF_NUMBER);
                } else if sc.matches2(b'/', b'/') || sc.matches(b"#REM") {
                    sc.set_state(SCE_DF_COMMENTLINE);
                } else if sc.ch == i32::from(b'#')
                    && !sc.matches(b"#REM")
                    && is_first_dataflex_word(&mut sc.styler, sc.current_pos as SciPosition)
                {
                    sc.set_state(SCE_DF_PREPROCESSOR);
                } else if (sc.ch == i32::from(b'$')
                    && (!set_word.contains(sc.ch_prev) || sc.ch_prev == i32::from(b'I')))
                    || sc.matches(b"|CI$")
                {
                    // start with $ and previous character not in
                    // a..zA..Z0..9 excluding "I" OR start with |CI$
                    sc.set_state(SCE_DF_HEXNUMBER);
                } else if set_word_start.contains(sc.ch) {
                    sc.set_state(SCE_DF_IDENTIFIER);
                } else if sc.ch == i32::from(b'{') {
                    sc.set_state(SCE_DF_METATAG);
                } else if sc.ch == i32::from(b'/')
                    && set_word.contains(sc.ch_next)
                    && sc.at_line_start
                {
                    sc.set_state(SCE_DF_IMAGE);
                } else if sc.ch == i32::from(b'\'') || sc.ch == i32::from(b'"') {
                    if sc.ch == i32::from(b'\'') && (cur_line_state & STATE_DOUBLE_QUOTE_OPEN) == 0
                    {
                        cur_line_state |= STATE_SINGLE_QUOTE_OPEN;
                    } else if sc.ch == i32::from(b'"')
                        && (cur_line_state & STATE_SINGLE_QUOTE_OPEN) == 0
                    {
                        cur_line_state |= STATE_DOUBLE_QUOTE_OPEN;
                    }
                    sc.set_state(SCE_DF_STRING);
                } else if set_operator.contains(sc.ch) {
                    sc.set_state(SCE_DF_OPERATOR);
                } else if (sc.ch == i32::from(b'!'))
                    && !(sc.ch == i32::from(b'!')
                        && (sc.ch_next == i32::from(b'"') || sc.ch == i32::from(b'\'')))
                {
                    // ICode start ! in a string followed by close string mark
                    // is not icode (upstream quirk: the second test compares
                    // `sc.ch` against `'` instead of `sc.chNext`).
                    sc.set_state(SCE_DF_ICODE);
                }
            }

            sc.forward();
        }

        if sc.state == SCE_DF_IDENTIFIER && set_word.contains(sc.ch_prev) {
            self.classify_dataflex_word(&mut sc);
        }

        sc.complete();
    }

    /// `ClassifyDataFlexPreprocessorFoldPoint` — returns the word size and
    /// updates the level and line fold state.
    fn classify_dataflex_preprocessor_fold_point(
        &self,
        level_current: &mut i32,
        line_fold_state_current: &mut i32,
        start_pos: SciPosition,
        styler: &mut LexAccessor<'_>,
    ) -> i32 {
        let set_word = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::Alpha,
            "",
            false,
        );

        let s = get_forward_range_lowered(styler, start_pos, &set_word);
        let i_len = s.len();

        let mut nest_level = get_fold_in_preprocessor_level_flag(*line_fold_state_current);

        let mut i_word_size = 0;
        if s == "command" || s == "header" {
            // The #if/#ifdef etcetera commands are not currently foldable as
            // it is easy to write code that breaks the collaps logic, so we
            // keep things simple and not include that for now.
            nest_level += 1;
            set_fold_in_preprocessor_level_flag(line_fold_state_current, nest_level);
            *line_fold_state_current |= STATE_FOLD_IN_PREPROCESSOR;
            *level_current += 1;
            i_word_size = i_len as i32;
        } else if s == "endcommand" || s == "endheader" {
            nest_level -= 1;
            set_fold_in_preprocessor_level_flag(line_fold_state_current, nest_level);
            if nest_level == 0 {
                *line_fold_state_current &= !STATE_FOLD_IN_PREPROCESSOR;
            }
            *level_current -= 1;
            i_word_size = i_len as i32;
            if *level_current < SC_FOLDLEVELBASE {
                *level_current = SC_FOLDLEVELBASE;
            }
        }
        i_word_size
    }

    /// `ClassifyDataFlexWordFoldPoint`.
    fn classify_dataflex_word_fold_point(
        &self,
        level_current: &mut i32,
        line_fold_state_current: &mut i32,
        last_start: SciPosition,
        current_pos: SciPosition,
        styler: &mut LexAccessor<'_>,
    ) {
        let s = get_range_lowered(styler, last_start, current_pos);

        // property fold.dataflex.compilerlist
        //      Set to 1 for enabling the code folding feature in *.prn files
        let fold_prn = self.props.get_int("fold.dataflex.compilerlist", 0) != 0;

        if s == "case" {
            *line_fold_state_current |= STATE_FOLD_IN_CASE_STATEMENT;
        } else if s == "begin" {
            *level_current += 1;
        } else if s == "for"
            || s == "while"
            || s == "repeat"
            || s == "for_all"
            || s == "struct"
            || s == "type"
            || s == "begin_row"
            || s == "item_list"
            || s == "begin_constraints"
            || s == "begin_transaction"
            || s == "enum_list"
            || s == "class"
            || s == "object"
            || s == "cd_popup_object"
            || s == "procedure"
            || s == "procedure_section"
            || s == "function"
        {
            if is_first_dataflex_word(styler, last_start) || fold_prn {
                *level_current += 1;
            }
        } else if s == "end" {
            // end is not always the first keyword, for example "case end"
            *level_current -= 1;
            if *level_current < SC_FOLDLEVELBASE {
                *level_current = SC_FOLDLEVELBASE;
            }
        } else if s == "loop"
            || s == "until"
            || s == "end_class"
            || s == "end_object"
            || s == "cd_end_object"
            || s == "end_procedure"
            || s == "end_function"
            || s == "end_for_all"
            || s == "end_struct"
            || s == "end_type"
            || s == "end_row"
            || s == "end_item_list"
            || s == "end_constraints"
            || s == "end_transaction"
            || s == "end_enum_list"
        {
            if is_first_dataflex_word(styler, last_start) || fold_prn {
                *level_current -= 1;
                if *level_current < SC_FOLDLEVELBASE {
                    *level_current = SC_FOLDLEVELBASE;
                }
            }
        }
    }

    /// `ClassifyDataFlexMetaDataFoldPoint`.
    fn classify_dataflex_meta_data_fold_point(
        level_current: &mut i32,
        last_start: SciPosition,
        current_pos: SciPosition,
        styler: &mut LexAccessor<'_>,
    ) {
        let s = get_range_lowered(styler, last_start, current_pos);

        if s == "#beginsection" {
            *level_current += 1;
        } else if s == "#endsection" {
            *level_current -= 1;
            if *level_current < SC_FOLDLEVELBASE {
                *level_current = SC_FOLDLEVELBASE;
            }
        }
    }

    /// `FoldDataFlexDoc`.
    fn fold_dataflex(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_preprocessor = self.props.get_int("fold.preprocessor", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let end_pos = start_pos as SciPosition + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut line_fold_state_current = if line_current > 0 {
            styler.get_line_state(line_current - 1) & STATE_FOLD_MASK_ALL
        } else {
            0
        };
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        let mut style = init_style;

        let mut last_start: SciPosition = 0;
        let set_word = crate::character_set::CharacterSet::new(
            crate::character_set::SetBase::AlphaNum,
            "_$#@",
            true,
        );

        let mut i = start_pos as SciPosition;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if fold_comment && is_stream_comment_style(style) {
                if !is_stream_comment_style(style_prev) {
                    level_current += 1;
                } else if !is_stream_comment_style(style_next) {
                    level_current -= 1;
                }
            }
            if fold_comment && at_eol && is_comment_line(&mut styler, line_current) {
                if !is_comment_line(&mut styler, line_current - 1)
                    && is_comment_line(&mut styler, line_current + 1)
                {
                    level_current += 1;
                } else if is_comment_line(&mut styler, line_current - 1)
                    && !is_comment_line(&mut styler, line_current + 1)
                {
                    level_current -= 1;
                }
            }
            if fold_preprocessor && style == SCE_DF_PREPROCESSOR {
                let i_word_size = self.classify_dataflex_preprocessor_fold_point(
                    &mut level_current,
                    &mut line_fold_state_current,
                    i + 1,
                    &mut styler,
                );
                i += i_word_size as SciPosition;
            }

            if style_prev != SCE_DF_SCOPEWORD && style == SCE_DF_SCOPEWORD {
                // Store last word start point.
                last_start = i;
            }
            if style_prev == SCE_DF_SCOPEWORD
                && set_word.contains_byte(ch)
                && !set_word.contains_byte(ch_next)
            {
                self.classify_dataflex_word_fold_point(
                    &mut level_current,
                    &mut line_fold_state_current,
                    last_start,
                    i,
                    &mut styler,
                );
            }

            if style_prev == SCE_DF_METATAG && ch == b'#' {
                // Store last word start point.
                last_start = i;
            }
            if style_prev == SCE_DF_METATAG
                && set_word.contains_byte(ch)
                && !set_word.contains_byte(ch_next)
            {
                Self::classify_dataflex_meta_data_fold_point(
                    &mut level_current,
                    last_start,
                    i,
                    &mut styler,
                );
            }

            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev) && (visible_chars > 0) {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                let new_line_state = (styler.get_line_state(line_current) & !STATE_FOLD_MASK_ALL)
                    | line_fold_state_current;
                styler.set_line_state(line_current, new_line_state);
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }

            i += 1;
        }

        // If we didn't reach the EOL in previous loop, store line level and
        // whitespace information. The rest will be filled in later...
        let mut lev = level_prev;
        if visible_chars == 0 && fold_compact {
            lev |= SC_FOLDLEVELWHITEFLAG;
        }
        styler.set_level(line_current, lev);
        styler.flush();
    }
}

impl Lexer5 for LexerDataflex {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc, start_pos, length_doc, init_style,
        );

        self.fold_dataflex(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(DATAFLEX_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_DATAFLEX_WORD_LISTS {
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
        "dataflex".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_DATAFLEX
    }
}

/// Module descriptor for the `dataflex` lexer.
pub static LM_DATAFLEX: LexerModule = LexerModule {
    language: SCLEX_DATAFLEX,
    language_name: "dataflex",
    word_list_descriptions: Some(DATAFLEX_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerDataflex::new()),
};
