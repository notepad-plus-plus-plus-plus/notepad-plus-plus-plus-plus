//! Lexers for Fortran (free format) and Fortran 77 (fixed format).
//!
//! Port of Lexilla's `lexers/LexFortran.cxx`: fixed-format column handling
//! (label field, column-6 continuation marker, columns past 72), free-format
//! `&` continuation with the `!` trailing-comment interaction, `cdec$`-style
//! directive lines, BOZ literals, `.`operator`.` forms, doubled-quote string
//! escapes, label styling, plus the keyword folding engine with the
//! `forall`/`where` single-line form handling, `select` constructs, comment
//! block folding by column alignment and do-label suppression.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::needless_range_loop,
    clippy::while_let_loop
)]

use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric, is_ascii_char,
    is_upper_or_lower_case, isoperator, isspacechar, iswordchar, make_lower_case,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const FORTRAN_WORD_LIST_DESC: &[&str] = &[
    "Primary keywords and identifiers",
    "Intrinsic functions",
    "Extended and user defined functions",
];

/// `IsAWordChar`.
fn is_a_word_char_fortran(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'%'))
}

/// `IsAWordStart`.
fn is_a_word_start_fortran(ch: i32) -> bool {
    is_ascii_char(ch) && is_alpha_numeric(ch)
}

/// `IsABlank` (space, horizontal tab, vertical tab).
fn is_a_blank(ch: i32) -> bool {
    ch == i32::from(b' ') || ch == 0x09 || ch == 0x0b
}

/// `IsALineEnd`.
fn is_a_line_end(ch: u8) -> bool {
    ch == b'\n' || ch == b'\r'
}

/// Compare a NUL-terminated buffer against a literal (`strcmp == 0`).
fn cstr_eq(s: &[u8], lit: &[u8]) -> bool {
    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
    &s[..len] == lit
}

/// `GetContinuedPos`: walk from `pos` over a line end and following blanks to
/// the text of the continued line (returning the position after `&` and any
/// blanks when the next line starts with `&`).
fn get_continued_pos(mut pos: isize, styler: &mut LexAccessor<'_>) -> isize {
    loop {
        let ch = styler.safe_get_char_at(pos, b'\0');
        pos += 1;
        if is_a_line_end(ch) {
            break;
        }
    }
    if styler.safe_get_char_at(pos, b'\0') == b'\n' {
        pos += 1;
    }
    loop {
        let ch = styler.safe_get_char_at(pos, b'\0');
        pos += 1;
        if !is_a_blank(i32::from(ch)) {
            break;
        }
    }
    let ch_cur = styler.safe_get_char_at(pos, b'\0');
    if ch_cur == b'&' {
        loop {
            pos += 1;
            let ch = styler.safe_get_char_at(pos, b'\0');
            if !is_a_blank(i32::from(ch)) {
                break;
            }
        }
        pos
    } else {
        pos
    }
}

pub struct LexerFortran {
    keywords: Vec<WordList>,
    props: PropSet,
    /// True for the fixed-format `f77` variant, false for free-format
    /// `fortran`.
    is_fix_format: bool,
    name: &'static str,
    identifier: i32,
}

impl LexerFortran {
    fn new(is_fix_format: bool, name: &'static str, identifier: i32) -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
            is_fix_format,
            name,
            identifier,
        }
    }

    /// `ColouriseFortranDoc`.
    fn colourise(
        &mut self,
        start_pos_in: usize,
        length: isize,
        _init_style_in: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let mut pos_line_start: isize = 0;
        let mut num_non_blank: isize = 0;
        let mut prev_state: i32 = 0;
        let end_pos = start_pos_in as isize + length;

        // Backtrack to the nearest keyword.
        let mut start_pos = start_pos_in as isize;
        while start_pos > 1 && i32::from(styler.style_at(start_pos)) != SCE_F_WORD {
            start_pos -= 1;
        }
        let start_pos = styler.line_start(styler.get_line(start_pos)) as usize;
        let init_style = i32::from(styler.style_at(start_pos as isize - 1));

        let mut sc = StyleContext::new(start_pos, end_pos - start_pos as isize, init_style, styler);

        while sc.more() {
            // Remember the start position of the line.
            if sc.at_line_start {
                pos_line_start = sc.current_pos as isize;
                num_non_blank = 0;
                sc.set_state(SCE_F_DEFAULT);
            }
            if !is_a_space_or_tab(sc.ch) {
                num_non_blank += 1;
            }

            // Handle the fix format generically.
            let to_line_start = sc.current_pos as isize - pos_line_start;
            if self.is_fix_format && (to_line_start < 6 || to_line_start >= 72) {
                if (to_line_start == 0
                    && (make_lower_case(sc.ch) == i32::from(b'c') || sc.ch == i32::from(b'*')))
                    || sc.ch == i32::from(b'!')
                {
                    if sc.matches_ignore_case(b"cdec$")
                        || sc.matches_ignore_case(b"*dec$")
                        || sc.matches_ignore_case(b"!dec$")
                        || sc.matches_ignore_case(b"cdir$")
                        || sc.matches_ignore_case(b"*dir$")
                        || sc.matches_ignore_case(b"!dir$")
                        || sc.matches_ignore_case(b"cms$")
                        || sc.matches_ignore_case(b"*ms$")
                        || sc.matches_ignore_case(b"!ms$")
                        || sc.matches_ignore_case(b"!gcc$")
                        || sc.ch_next == i32::from(b'$')
                    {
                        sc.set_state(SCE_F_PREPROCESSOR);
                    } else {
                        sc.set_state(SCE_F_COMMENT);
                    }

                    while !sc.at_line_end && sc.more() {
                        sc.forward();
                    } // Until line end
                } else if to_line_start >= 72 {
                    sc.set_state(SCE_F_COMMENT);
                    while !sc.at_line_end && sc.more() {
                        sc.forward();
                    } // Until line end
                } else if to_line_start < 5 {
                    if is_a_digit(sc.ch) {
                        sc.set_state(SCE_F_LABEL);
                    } else {
                        sc.set_state(SCE_F_DEFAULT);
                    }
                } else if to_line_start == 5 {
                    if sc.ch != i32::from(b'\r') && sc.ch != i32::from(b'\n') {
                        sc.set_state(SCE_F_CONTINUATION);
                        if !is_a_space(sc.ch) && sc.ch != i32::from(b'0') {
                            sc.forward_set_state(prev_state);
                        }
                    } else {
                        sc.set_state(SCE_F_DEFAULT);
                    }
                }
                sc.forward();
                continue;
            }

            // Handle line continuation generically.
            if !self.is_fix_format && sc.ch == i32::from(b'&') && sc.state != SCE_F_COMMENT {
                let mut ch_temp = b' ';
                let mut j = 1;
                while is_a_blank(i32::from(ch_temp)) && j < 132 {
                    ch_temp = sc.get_relative(j, b' ') as u8;
                    j += 1;
                }
                if ch_temp == b'!' {
                    sc.set_state(SCE_F_CONTINUATION);
                    if sc.ch_next == i32::from(b'!') {
                        sc.forward_set_state(SCE_F_COMMENT);
                    }
                } else if ch_temp == b'\r' || ch_temp == b'\n' {
                    let current_state = sc.state;
                    sc.set_state(SCE_F_CONTINUATION);
                    sc.forward_set_state(SCE_F_DEFAULT);
                    while is_a_space(sc.ch) && sc.more() {
                        sc.forward();
                        if sc.at_line_start {
                            num_non_blank = 0;
                        }
                        if !is_a_space_or_tab(sc.ch) {
                            num_non_blank += 1;
                        }
                    }
                    if sc.ch == i32::from(b'&') {
                        sc.set_state(SCE_F_CONTINUATION);
                        sc.forward();
                    }
                    sc.set_state(current_state);
                }
            }

            // Handle preprocessor directives.
            if sc.ch == i32::from(b'#') && num_non_blank == 1 {
                sc.set_state(SCE_F_PREPROCESSOR);
                while !sc.at_line_end && sc.more() {
                    sc.forward();
                } // Until line end
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_F_OPERATOR {
                sc.set_state(SCE_F_DEFAULT);
            } else if sc.state == SCE_F_NUMBER {
                if !(is_a_word_char_fortran(sc.ch)
                    || sc.ch == i32::from(b'\'')
                    || sc.ch == i32::from(b'"')
                    || sc.ch == i32::from(b'.'))
                {
                    sc.set_state(SCE_F_DEFAULT);
                }
            } else if sc.state == SCE_F_IDENTIFIER {
                if !is_a_word_char_fortran(sc.ch) || sc.ch == i32::from(b'%') {
                    let mut s = [0u8; 100];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    if self.keywords[0].in_list(&s[..len]) {
                        sc.change_state(SCE_F_WORD);
                    } else if self.keywords[1].in_list(&s[..len]) {
                        sc.change_state(SCE_F_WORD2);
                    } else if self.keywords[2].in_list(&s[..len]) {
                        sc.change_state(SCE_F_WORD3);
                    }
                    sc.set_state(SCE_F_DEFAULT);
                }
            } else if sc.state == SCE_F_COMMENT || sc.state == SCE_F_PREPROCESSOR {
                if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_F_DEFAULT);
                }
            } else if sc.state == SCE_F_STRING1 {
                prev_state = sc.state;
                if sc.ch == i32::from(b'\'') {
                    if sc.ch_next == i32::from(b'\'') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_F_DEFAULT);
                        prev_state = SCE_F_DEFAULT;
                    }
                } else if sc.at_line_end {
                    sc.change_state(SCE_F_STRINGEOL);
                    sc.forward_set_state(SCE_F_DEFAULT);
                }
            } else if sc.state == SCE_F_STRING2 {
                prev_state = sc.state;
                if sc.at_line_end {
                    sc.change_state(SCE_F_STRINGEOL);
                    sc.forward_set_state(SCE_F_DEFAULT);
                } else if sc.ch == i32::from(b'"') {
                    if sc.ch_next == i32::from(b'"') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_F_DEFAULT);
                        prev_state = SCE_F_DEFAULT;
                    }
                }
            } else if sc.state == SCE_F_OPERATOR2 {
                if sc.ch == i32::from(b'.') {
                    sc.forward_set_state(SCE_F_DEFAULT);
                }
            } else if sc.state == SCE_F_CONTINUATION {
                sc.set_state(SCE_F_DEFAULT);
            } else if sc.state == SCE_F_LABEL {
                if !is_a_digit(sc.ch) {
                    sc.set_state(SCE_F_DEFAULT);
                } else if self.is_fix_format && sc.current_pos as isize - pos_line_start > 4 {
                    sc.set_state(SCE_F_DEFAULT);
                } else if num_non_blank > 5 {
                    sc.set_state(SCE_F_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_F_DEFAULT {
                if sc.ch == i32::from(b'!') {
                    if sc.matches_ignore_case(b"!dec$")
                        || sc.matches_ignore_case(b"!dir$")
                        || sc.matches_ignore_case(b"!gcc$")
                        || sc.matches_ignore_case(b"!ms$")
                        || sc.ch_next == i32::from(b'$')
                    {
                        sc.set_state(SCE_F_PREPROCESSOR);
                    } else {
                        sc.set_state(SCE_F_COMMENT);
                    }
                } else if !self.is_fix_format && is_a_digit(sc.ch) && num_non_blank == 1 {
                    sc.set_state(SCE_F_LABEL);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_F_NUMBER);
                } else if (make_lower_case(sc.ch) == i32::from(b'b')
                    || make_lower_case(sc.ch) == i32::from(b'o')
                    || make_lower_case(sc.ch) == i32::from(b'z'))
                    && (sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\''))
                {
                    sc.set_state(SCE_F_NUMBER);
                    sc.forward();
                } else if sc.ch == i32::from(b'.') && is_upper_or_lower_case(sc.ch_next) {
                    sc.set_state(SCE_F_OPERATOR2);
                } else if is_a_word_start_fortran(sc.ch) {
                    sc.set_state(SCE_F_IDENTIFIER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_F_STRING2);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_F_STRING1);
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_F_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `GetIfLineComment`: whether `line` is a standalone comment line and
    /// at which column the comment marker sits.
    fn get_if_line_comment(
        styler: &mut LexAccessor<'_>,
        is_fix_format: bool,
        line: isize,
        is_com_line: &mut bool,
        com_col: &mut isize,
    ) {
        let mut col: isize = 0;
        *is_com_line = false;
        let mut pos = styler.line_start(line);
        let len = styler.length();
        while pos < len {
            let ch = styler.safe_get_char_at(pos, b'\0');
            if ch == b'!'
                || (is_fix_format
                    && col == 0
                    && (make_lower_case(i32::from(ch)) == i32::from(b'c') || ch == b'*'))
            {
                *is_com_line = true;
                *com_col = col;
                break;
            } else if !is_a_blank(i32::from(ch)) || is_a_line_end(ch) {
                break;
            }
            pos += 1;
            col += 1;
        }
    }

    /// `CheckLevelCommentLine`.
    #[allow(clippy::too_many_arguments)]
    fn check_level_comment_line(
        n_com_l: usize,
        n_com_col_b: &[isize; 3],
        n_com_col_f: &[isize; 3],
        n_com_cur: isize,
        com_line_b: &[bool; 3],
        com_line_f: &[bool; 3],
        com_line_cur: bool,
        level_delta_next: &mut i32,
    ) {
        *level_delta_next = 0;
        if !com_line_cur {
            return;
        }

        if !com_line_f[0] || n_com_col_f[0] != n_com_cur {
            let mut i = 0;
            while i < n_com_l {
                if !com_line_b[i] || n_com_col_b[i] != n_com_cur {
                    break;
                }
                i += 1;
            }
            if i == n_com_l {
                *level_delta_next = -1;
            }
        } else if !com_line_b[0] || n_com_col_b[0] != n_com_cur {
            let mut i = 0;
            while i < n_com_l {
                if !com_line_f[i] || n_com_col_f[i] != n_com_cur {
                    break;
                }
                i += 1;
            }
            if i == n_com_l {
                *level_delta_next = 1;
            }
        }
    }

    /// `StepCommentLine`.
    #[allow(clippy::too_many_arguments)]
    fn step_comment_line(
        styler: &mut LexAccessor<'_>,
        is_fix_format: bool,
        line_current: isize,
        n_com_l: usize,
        n_com_col_b: &mut [isize; 3],
        n_com_col_f: &mut [isize; 3],
        n_com_cur: &mut isize,
        com_line_b: &mut [bool; 3],
        com_line_f: &mut [bool; 3],
        com_line_cur: &mut bool,
    ) {
        let n_line_total = styler.get_line(styler.length() - 1) + 1;
        if line_current >= n_line_total {
            return;
        }

        let mut i = n_com_l as isize - 2;
        while i >= 0 {
            n_com_col_b[(i + 1) as usize] = n_com_col_b[i as usize];
            com_line_b[(i + 1) as usize] = com_line_b[i as usize];
            i -= 1;
        }
        n_com_col_b[0] = *n_com_cur;
        com_line_b[0] = *com_line_cur;
        *n_com_cur = n_com_col_f[0];
        *com_line_cur = com_line_f[0];
        for i in 0..(n_com_l - 1) {
            n_com_col_f[i] = n_com_col_f[i + 1];
            com_line_f[i] = com_line_f[i + 1];
        }
        let ch_l = line_current + n_com_l as isize;
        if ch_l < n_line_total {
            let mut is_com = false;
            let mut col = 0;
            Self::get_if_line_comment(styler, is_fix_format, ch_l, &mut is_com, &mut col);
            com_line_f[n_com_l - 1] = is_com;
            n_com_col_f[n_com_l - 1] = col;
        } else {
            com_line_f[n_com_l - 1] = false;
        }
    }

    /// `CheckBackComLines`.
    #[allow(clippy::too_many_arguments)]
    fn check_back_com_lines(
        styler: &mut LexAccessor<'_>,
        is_fix_format: bool,
        line_current: isize,
        n_com_l: usize,
        n_com_col_b: &[isize; 3],
        n_com_col_f: &[isize; 3],
        n_com_cur: isize,
        com_line_b: &[bool; 3],
        com_line_f: &[bool; 3],
        com_line_cur: bool,
    ) {
        let n_lines = n_com_l + n_com_l + 1;
        let mut com_l = vec![false; n_lines];
        let mut n_com_col = vec![0isize; n_lines];
        let mut com_l0 = false;
        let mut n_com_col0 = 0;
        Self::get_if_line_comment(
            styler,
            is_fix_format,
            line_current - n_com_l as isize - 1,
            &mut com_l0,
            &mut n_com_col0,
        );
        for i in 0..n_com_l {
            let copy_to = n_com_l - i - 1;
            com_l[copy_to] = com_line_b[i];
            n_com_col[copy_to] = n_com_col_b[i];
        }
        com_l[n_com_l] = com_line_cur;
        n_com_col[n_com_l] = n_com_cur;
        for i in 0..n_com_l {
            let copy_to = i + n_com_l + 1;
            com_l[copy_to] = com_line_f[i];
            n_com_col[copy_to] = n_com_col_f[i];
        }

        let mut line_c = line_current - n_com_l as isize + 1;
        let i_start: usize;
        if line_c <= 0 {
            line_c = 0;
            i_start = (n_com_l as isize - line_current) as usize;
        } else {
            i_start = 1;
        }
        let mut lev_changed = false;
        let mut lev = styler.level_at(line_c) & SC_FOLDLEVELNUMBERMASK;

        for i in i_start..=n_com_l {
            if com_l[i] && (!com_l[i - 1] || n_com_col[i] != n_com_col[i - 1]) {
                let mut increase = true;
                let until = i + n_com_l;
                for j in (i + 1)..=until {
                    if !com_l[j] || n_com_col[j] != n_com_col[i] {
                        increase = false;
                        break;
                    }
                }
                lev = styler.level_at(line_c) & SC_FOLDLEVELNUMBERMASK;
                if increase {
                    let lev_h = lev | SC_FOLDLEVELHEADERFLAG;
                    lev += 1;
                    if lev_h != styler.level_at(line_c) {
                        styler.set_level(line_c, lev_h);
                    }
                    for j in (line_c + 1)..=line_current {
                        if lev != styler.level_at(j) {
                            styler.set_level(j, lev);
                        }
                    }
                    break;
                } else if lev != styler.level_at(line_c) {
                    styler.set_level(line_c, lev);
                }
                lev_changed = true;
            } else if lev_changed && com_l[i] {
                if lev != styler.level_at(line_c) {
                    styler.set_level(line_c, lev);
                }
            }
            line_c += 1;
        }
    }

    /// `classifyFoldPointFortran`.
    fn classify_fold_point_fortran(s: &[u8], prev_word: &[u8], ch_next_non_blank: u8) -> i32 {
        let mut lev = 0;

        if (cstr_eq(prev_word, b"module") && cstr_eq(s, b"subroutine"))
            || (cstr_eq(prev_word, b"module") && cstr_eq(s, b"function"))
        {
            lev = 0;
        } else if cstr_eq(s, b"associate")
            || cstr_eq(s, b"block")
            || cstr_eq(s, b"blockdata")
            || cstr_eq(s, b"select")
            || cstr_eq(s, b"selecttype")
            || cstr_eq(s, b"selectcase")
            || cstr_eq(s, b"do")
            || cstr_eq(s, b"enum")
            || cstr_eq(s, b"function")
            || cstr_eq(s, b"interface")
            || cstr_eq(s, b"module")
            || cstr_eq(s, b"program")
            || cstr_eq(s, b"subroutine")
            || cstr_eq(s, b"then")
            || (cstr_eq(s, b"type")
                && ch_next_non_blank != b'('
                && !cstr_eq(prev_word, b"enumeration"))
            || cstr_eq(s, b"enumeration")
            || cstr_eq(s, b"critical")
            || cstr_eq(s, b"submodule")
        {
            if cstr_eq(prev_word, b"end") {
                lev = 0;
            } else {
                lev = 1;
            }
        } else if (cstr_eq(s, b"end") && ch_next_non_blank != b'=' && ch_next_non_blank != b'(')
            || cstr_eq(s, b"endassociate")
            || cstr_eq(s, b"endblock")
            || cstr_eq(s, b"endblockdata")
            || cstr_eq(s, b"endselect")
            || cstr_eq(s, b"enddo")
            || cstr_eq(s, b"endenum")
            || cstr_eq(s, b"endif")
            || cstr_eq(s, b"endforall")
            || cstr_eq(s, b"endfunction")
            || cstr_eq(s, b"endinterface")
            || cstr_eq(s, b"endmodule")
            || cstr_eq(s, b"endprogram")
            || cstr_eq(s, b"endsubroutine")
            || cstr_eq(s, b"endtype")
            || cstr_eq(s, b"endwhere")
            || cstr_eq(s, b"endcritical")
            || (cstr_eq(prev_word, b"module") && cstr_eq(s, b"procedure"))
            || cstr_eq(s, b"endsubmodule")
            || cstr_eq(s, b"endteam")
        {
            lev = -1;
        } else if cstr_eq(prev_word, b"end") && cstr_eq(s, b"if") {
            // end if
            lev = 0;
        } else if cstr_eq(prev_word, b"type") && cstr_eq(s, b"is") {
            // type is
            lev = -1;
        } else if (cstr_eq(prev_word, b"end") && cstr_eq(s, b"procedure"))
            || cstr_eq(s, b"endprocedure")
        {
            lev = 1; // Level back to 0: no folding support for "module procedure" in submodule.
        } else if cstr_eq(prev_word, b"change") && cstr_eq(s, b"team") {
            // change team
            lev = 1;
        }
        lev
    }

    /// `FoldFortranDoc`.
    fn fold(
        &mut self,
        start_pos_in: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos_in, length, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc,
            start_pos_in,
            length,
            init_style,
        );

        let fold_comment = self.props.get_int("fold.comment", 1) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos_in as isize + length;
        let mut visible_chars = 0isize;
        let mut line_current = styler.get_line(start_pos_in as isize);
        let (start_pos, mut is_prev_line) = if line_current > 0 {
            line_current -= 1;
            (styler.line_start(line_current), true)
        } else {
            (start_pos_in as isize, false)
        };
        let mut ch_next = styler.char_at(start_pos);
        let mut style_next = i32::from(styler.style_at(start_pos));
        let mut style = init_style;
        let mut level_delta_next = 0i32;

        // Defines how many comment lines should be before they are folded.
        let n_com_l: usize = 3;
        let mut n_com_col_b = [0isize; 3];
        let mut n_com_col_f = [0isize; 3];
        let mut n_com_cur: isize = 0;
        let mut com_line_b = [false; 3];
        let mut com_line_f = [false; 3];
        let mut com_line_cur = false;
        let n_line_total = styler.get_line(styler.length() - 1) + 1;
        if fold_comment {
            for i in 0..n_com_l {
                let ch_l = line_current - (i as isize + 1);
                if ch_l < 0 {
                    com_line_b[i] = false;
                    break;
                }
                let mut is_com = false;
                let mut col = 0;
                Self::get_if_line_comment(
                    &mut styler,
                    self.is_fix_format,
                    ch_l,
                    &mut is_com,
                    &mut col,
                );
                com_line_b[i] = is_com;
                n_com_col_b[i] = col;
                if !com_line_b[i] {
                    for j in (i + 1)..n_com_l {
                        com_line_b[j] = false;
                    }
                    break;
                }
            }
            for i in 0..n_com_l {
                let ch_l = line_current + i as isize + 1;
                if ch_l >= n_line_total {
                    com_line_f[i] = false;
                    break;
                }
                let mut is_com = false;
                let mut col = 0;
                Self::get_if_line_comment(
                    &mut styler,
                    self.is_fix_format,
                    ch_l,
                    &mut is_com,
                    &mut col,
                );
                com_line_f[i] = is_com;
                n_com_col_f[i] = col;
            }
            {
                let mut is_com = false;
                let mut col = 0;
                Self::get_if_line_comment(
                    &mut styler,
                    self.is_fix_format,
                    line_current,
                    &mut is_com,
                    &mut col,
                );
                com_line_cur = is_com;
                n_com_cur = col;
            }
            Self::check_back_com_lines(
                &mut styler,
                self.is_fix_format,
                line_current,
                n_com_l,
                &n_com_col_b,
                &n_com_col_f,
                n_com_cur,
                &com_line_b,
                &com_line_f,
                com_line_cur,
            );
        }
        let mut level_current = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;

        let mut last_start: isize = 0;
        let mut prev_word = [0u8; 32];

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let mut ch_next_non_blank = ch_next;
            let mut next_eol = false;
            if is_a_line_end(ch_next_non_blank) {
                next_eol = true;
            }
            let mut j = i + 1;
            while is_a_blank(i32::from(ch_next_non_blank)) && j < end_pos {
                j += 1;
                ch_next_non_blank = styler.safe_get_char_at(j, b' ');
                if is_a_line_end(ch_next_non_blank) {
                    next_eol = true;
                }
            }
            if !next_eol && j == end_pos {
                next_eol = true;
            }
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if ((self.is_fix_format && style_prev == SCE_F_CONTINUATION)
                || style_prev == SCE_F_DEFAULT
                || style_prev == SCE_F_OPERATOR)
                && (style == SCE_F_WORD || style == SCE_F_LABEL)
            {
                // Store last word and label start point.
                last_start = i;
            }

            if style == SCE_F_WORD {
                if iswordchar(i32::from(ch)) && !iswordchar(i32::from(ch_next)) {
                    let mut s = [0u8; 32];
                    let mut k = 0usize;
                    while k < 31 && (k as isize) < i - last_start + 1 {
                        s[k] = make_lower_case_byte(styler.char_at(last_start + k as isize));
                        k += 1;
                    }
                    s[k] = 0;

                    // Handle the forall and where statement and structure.
                    if cstr_eq(&s, b"forall")
                        || (cstr_eq(&s, b"where") && !cstr_eq(&prev_word, b"else"))
                    {
                        if !cstr_eq(&prev_word, b"end") {
                            j = i + 1;
                            let ch_brace = b'(';
                            let ch_seek = b')';
                            let mut ch1 = styler.safe_get_char_at(j, b' ');
                            // Find the position of the first (
                            while ch1 != ch_brace && j < end_pos {
                                j += 1;
                                ch1 = styler.safe_get_char_at(j, b' ');
                            }
                            let sty_brace = i32::from(styler.style_at(j));
                            let mut depth = 1;
                            while j < end_pos {
                                j += 1;
                                let ch_at_pos = styler.safe_get_char_at(j, b' ');
                                let sty_at_pos = i32::from(styler.style_at(j));
                                if sty_at_pos == sty_brace {
                                    if ch_at_pos == ch_brace {
                                        depth += 1;
                                    }
                                    if ch_at_pos == ch_seek {
                                        depth -= 1;
                                    }
                                    if depth == 0 {
                                        break;
                                    }
                                }
                            }
                            let mut tmp_line_current = line_current;
                            while j < end_pos {
                                j += 1;
                                let ch_at_pos = styler.safe_get_char_at(j, b' ');
                                let sty_at_pos = i32::from(styler.style_at(j));
                                if !is_a_line_end(ch_at_pos)
                                    && (sty_at_pos == SCE_F_COMMENT
                                        || is_a_blank(i32::from(ch_at_pos)))
                                {
                                    continue;
                                }
                                if self.is_fix_format {
                                    if !is_a_line_end(ch_at_pos) {
                                        break;
                                    } else if tmp_line_current
                                        < styler.get_line(styler.length() - 1)
                                    {
                                        tmp_line_current += 1;
                                        j = styler.line_start(tmp_line_current);
                                        if i32::from(styler.style_at(j + 5)) == SCE_F_CONTINUATION
                                            && !is_a_blank(i32::from(
                                                styler.safe_get_char_at(j + 5, b' '),
                                            ))
                                            && styler.safe_get_char_at(j + 5, b' ') != b'0'
                                        {
                                            j += 5;
                                            continue;
                                        } else {
                                            level_delta_next += 1;
                                            break;
                                        }
                                    }
                                } else if ch_at_pos == b'&'
                                    && i32::from(styler.style_at(j)) == SCE_F_CONTINUATION
                                {
                                    j = get_continued_pos(j + 1, &mut styler);
                                    continue;
                                } else if is_a_line_end(ch_at_pos) {
                                    level_delta_next += 1;
                                    break;
                                } else {
                                    break;
                                }
                            }
                        }
                    } else {
                        let word_level_delta =
                            Self::classify_fold_point_fortran(&s, &prev_word, ch_next_non_blank);
                        level_delta_next += word_level_delta;
                        if (cstr_eq(&s, b"else") && (next_eol || ch_next_non_blank == b'!'))
                            || (cstr_eq(&prev_word, b"else") && cstr_eq(&s, b"where"))
                            || cstr_eq(&s, b"elsewhere")
                        {
                            if !is_prev_line {
                                level_current -= 1;
                            }
                            level_delta_next += 1;
                        } else if (cstr_eq(&prev_word, b"else") && cstr_eq(&s, b"if"))
                            || cstr_eq(&s, b"elseif")
                        {
                            if !is_prev_line {
                                level_current -= 1;
                            }
                        } else if (cstr_eq(&prev_word, b"select") && cstr_eq(&s, b"case"))
                            || cstr_eq(&s, b"selectcase")
                            || (cstr_eq(&prev_word, b"select") && cstr_eq(&s, b"type"))
                            || cstr_eq(&s, b"selecttype")
                            || (cstr_eq(&prev_word, b"select") && cstr_eq(&s, b"rank"))
                        {
                            level_delta_next += 2;
                        } else if (cstr_eq(&s, b"case") && ch_next_non_blank == b'(')
                            || (cstr_eq(&prev_word, b"case") && cstr_eq(&s, b"default"))
                            || (cstr_eq(&prev_word, b"type") && cstr_eq(&s, b"is"))
                            || (cstr_eq(&prev_word, b"class") && cstr_eq(&s, b"is"))
                            || (cstr_eq(&prev_word, b"class") && cstr_eq(&s, b"default"))
                        {
                            if !is_prev_line {
                                level_current -= 1;
                            }
                            level_delta_next += 1;
                        } else if (cstr_eq(&prev_word, b"end") && cstr_eq(&s, b"select"))
                            || cstr_eq(&s, b"endselect")
                        {
                            level_delta_next -= 2;
                        }

                        // There are multiple forms of "do" loop. The older
                        // form with a label "do 100 i=1,10" would require
                        // matching labels to ensure the folding level does
                        // not decrease too far when labels are used for other
                        // purposes. Since this is difficult, do-label
                        // constructs are not folded.
                        if cstr_eq(&s, b"do") && is_a_digit(i32::from(ch_next_non_blank)) {
                            // Remove delta for do-label
                            level_delta_next -= word_level_delta;
                        }
                    }
                    // strcpy(prevWord, s)
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len()).min(31);
                    prev_word[..len].copy_from_slice(&s[..len]);
                    prev_word[len] = 0;
                }
            }
            if at_eol {
                if fold_comment {
                    let mut ld_next = 0;
                    Self::check_level_comment_line(
                        n_com_l,
                        &n_com_col_b,
                        &n_com_col_f,
                        n_com_cur,
                        &com_line_b,
                        &com_line_f,
                        com_line_cur,
                        &mut ld_next,
                    );
                    level_delta_next += ld_next;
                }
                let mut lev = level_current;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_delta_next > 0 && visible_chars > 0 {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                line_current += 1;
                level_current += level_delta_next;
                level_delta_next = 0;
                visible_chars = 0;
                prev_word = [0u8; 32];
                // The reference clears isPrevLine at every line end: after
                // the rewind line's EOL, the else/elseif/case level
                // adjustments must fire exactly as in a whole-file fold.
                // Without this, a per-line restart fold keeps isPrevLine set
                // for the whole scan and skips the levelCurrent-- the
                // whole-file run applies (fortran docs #29/#31/#32: the
                // truncated else-if line one level deep per-line).
                is_prev_line = false;

                if fold_comment {
                    Self::step_comment_line(
                        &mut styler,
                        self.is_fix_format,
                        line_current,
                        n_com_l,
                        &mut n_com_col_b,
                        &mut n_com_col_f,
                        &mut n_com_cur,
                        &mut com_line_b,
                        &mut com_line_f,
                        &mut com_line_cur,
                    );
                }
            }

            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerFortran {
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
        // The reference lexer reads raw properties without an OptionSet.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(FORTRAN_WORD_LIST_DESC)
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        self.name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }
}

/// Module descriptor for the `fortran` (free format) lexer.
pub static LM_FORTRAN: LexerModule = LexerModule {
    language: SCLEX_FORTRAN,
    language_name: "fortran",
    word_list_descriptions: Some(FORTRAN_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerFortran::new(false, "fortran", SCLEX_FORTRAN)),
};

/// Module descriptor for the `f77` (fixed format) lexer.
pub static LM_F77: LexerModule = LexerModule {
    language: SCLEX_F77,
    language_name: "f77",
    word_list_descriptions: Some(FORTRAN_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerFortran::new(true, "f77", SCLEX_F77)),
};
