//! Lexer for LaTeX2e.
//!
//! Port of Lexilla's `lexers/LexLaTeX.cxx` (rewritten by G. HU in 2013 with
//! folding, syntax highlighting inside math environments, and changed
//! behaviours): hand-rolled scanner with `\command`, `[optional]` command
//! arguments, `\begin{…}`/`\end{…}` tag validation, `$$ … $$` / `$ … $`
//! math and `\[…\]` / `\(…\)` display math modes tracked per line, the
//! `\verb` and `{verbatim}`/`{lstlisting}` verbatim forms, `{comment}`
//! environments, and per-line begin/section fold levels carried through
//! the `latexFoldSave` state (with the `modes`/`saves` vectors persisting
//! across calls like the reference `LexerLaTeX`).

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_ascii_char, is_upper_or_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// never consults them.
const NUM_LATEX_WORD_LISTS: usize = 9;

/// `latexIsSpecial`.
fn latex_is_special(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'#'),
        i32::from(b'$'),
        i32::from(b'%'),
        i32::from(b'&'),
        i32::from(b'_'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b' ')
    )
}

/// `latexIsBlank`.
fn latex_is_blank(ch: i32) -> bool {
    (ch == i32::from(b' ')) || (ch == i32::from(b'\t'))
}

/// `latexIsBlankAndNL`.
fn latex_is_blank_and_nl(ch: i32) -> bool {
    (ch == i32::from(b' '))
        || (ch == i32::from(b'\t'))
        || (ch == i32::from(b'\r'))
        || (ch == i32::from(b'\n'))
}

/// `latexIsLetter`.
fn latex_is_letter(ch: i32) -> bool {
    is_ascii_char(ch) && is_upper_or_lower_case(ch)
}

/// `latexIsTagValid` — advances `i` past the tag like the reference
/// (the position is passed by reference upstream).
fn latex_is_tag_valid(i: &mut SciPosition, l: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    while *i < l {
        if i32::from(styler.safe_get_char_at(*i, b' ')) == i32::from(b'{') {
            while *i < l {
                *i += 1;
                let ch = i32::from(styler.safe_get_char_at(*i, b' '));
                if ch == i32::from(b'}') {
                    return true;
                } else if !latex_is_letter(ch) && ch != i32::from(b'*') {
                    return false;
                }
            }
        } else if !latex_is_blank(i32::from(styler.safe_get_char_at(*i, b' '))) {
            return false;
        }
        *i += 1;
    }
    false
}

/// `latexIsCmdOpt` — determine if there is a valid `[optional argument]`
/// after a command. Heuristic searches for `[` followed by non-special
/// characters then `]` but is not exhaustive and may fail.
fn latex_is_cmd_opt(mut i: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let mut before_optional = true;
    while i < styler.length() {
        let ch = i32::from(styler.safe_get_char_at(i, b' '));
        if before_optional {
            if ch == i32::from(b'[') {
                before_optional = false;
            } else if !latex_is_blank_and_nl(ch) && ch != i32::from(b'*') {
                return false;
            }
        } else {
            if ch == i32::from(b']') {
                // Whole [optional] -> success
                return true;
            }
            if ch > i32::from(b' ') && latex_is_special(ch) {
                // Prefer inner highlighting inside optional command argument
                return false;
            }
        }
        i += 1;
    }
    false
}

/// `latexLastWordIs`.
fn latex_last_word_is(start: SciPosition, styler: &mut LexAccessor<'_>, needle: &[u8]) -> bool {
    let l = needle.len() as SciPosition;
    let ini = start - l + 1;
    let mut s = [0u8; 32];

    let mut i: SciPosition = 0;
    while i < l && i < 31 {
        s[i as usize] = styler.safe_get_char_at(ini + i, b' ');
        i += 1;
    }

    &s[..i as usize] == needle
}

/// `latexLastWordIsMathEnv`.
fn latex_last_word_is_math_env(pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    const MATH_ENVS: [&[u8]; 8] = [
        b"align",
        b"alignat",
        b"flalign",
        b"gather",
        b"multiline",
        b"displaymath",
        b"eqnarray",
        b"equation",
    ];
    if styler.safe_get_char_at(pos, b' ') != b'}' {
        return false;
    }
    let mut i = pos - 1;
    while i >= 0 {
        if styler.safe_get_char_at(i, b' ') == b'{' {
            break;
        }
        if pos - i >= 20 {
            return false;
        }
        i -= 1;
    }
    if i < 0 || i == pos - 1 {
        return false;
    }
    i += 1;
    let mut s = [0u8; 32];
    let mut j = 0usize;
    while i + (j as SciPosition) < pos {
        s[j] = styler.safe_get_char_at(i + j as SciPosition, b' ');
        j += 1;
    }
    if j == 0 {
        return false;
    }
    if s[j - 1] == b'*' {
        j -= 1;
    }
    MATH_ENVS.iter().any(|env| &s[..j] == *env)
}

/// `latexStateReset`.
fn latex_state_reset(mode: i32, state: &mut i32) {
    match mode {
        1 => *state = SCE_L_MATH,
        2 => *state = SCE_L_MATH2,
        _ => *state = SCE_L_DEFAULT,
    }
}

/// Per-line fold state (`latexFoldSave`).
#[derive(Clone, Copy, Default)]
struct LatexFoldSave {
    open_begins: [i32; 8],
    struct_lev: SciPosition,
}

/// `latexFoldSaveToInt`.
fn latex_fold_save_to_int(save: &LatexFoldSave) -> i32 {
    let mut sum = 0;
    for i in 0..=save.struct_lev {
        sum += save.open_begins[i as usize];
    }
    (sum + save.struct_lev as i32 + SC_FOLDLEVELBASE) & SC_FOLDLEVELNUMBERMASK
}

/// The LaTeX lexer (`LexerLaTeX`, a `LexerBase` subclass).
pub struct LexerLatex {
    keywords: Vec<WordList>,
    props: PropSet,
    modes: Vec<i32>,
    saves: Vec<LatexFoldSave>,
}

impl Default for LexerLatex {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerLatex {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_LATEX_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
            modes: Vec::new(),
            saves: Vec::new(),
        }
    }

    fn set_mode(&mut self, line: SciPosition, mode: i32) {
        if line >= self.modes.len() as SciPosition {
            self.modes.resize((line + 1) as usize, 0);
        }
        self.modes[line as usize] = mode;
    }

    fn get_mode(&self, line: SciPosition) -> i32 {
        if line >= 0 && (line as usize) < self.modes.len() {
            self.modes[line as usize]
        } else {
            0
        }
    }

    fn trunc_modes(&mut self, num_lines: SciPosition) {
        if self.modes.len() as SciPosition > num_lines * 2 + 256 {
            self.modes.resize((num_lines + 128) as usize, 0);
        }
    }

    fn set_save(&mut self, line: SciPosition, save: LatexFoldSave) {
        if line >= self.saves.len() as SciPosition {
            self.saves
                .resize((line + 1) as usize, LatexFoldSave::default());
        }
        self.saves[line as usize] = save;
    }

    fn get_save(&self, line: SciPosition) -> LatexFoldSave {
        if line >= 0 && (line as usize) < self.saves.len() {
            self.saves[line as usize]
        } else {
            LatexFoldSave::default()
        }
    }

    fn trunc_saves(&mut self, num_lines: SciPosition) {
        if self.saves.len() as SciPosition > num_lines * 2 + 256 {
            self.saves
                .resize((num_lines + 128) as usize, LatexFoldSave::default());
        }
    }

    /// `LexerLaTeX::Lex`.
    fn colourise_latex(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // startPos is assumed to be the first character of a line
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        let mut mode = self.get_mode(styler.get_line(start_pos as SciPosition) - 1);
        let mut state = init_style;
        if state == SCE_L_ERROR || state == SCE_L_SHORTCMD || state == SCE_L_SPECIAL {
            // should not happen
            latex_state_reset(mode, &mut state);
        }

        let mut ch_next = styler.safe_get_char_at(start_pos as SciPosition, b' ');
        let mut ch_verbatim_delim = 0u8;
        styler.start_segment(start_pos);
        let length_doc = start_pos as SciPosition + length;

        let mut i = start_pos as SciPosition;
        while i < length_doc {
            let mut ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            if styler.is_lead_byte(ch) {
                i += 1;
                ch_next = styler.safe_get_char_at(i + 1, b' ');
                i += 1;
                continue;
            }

            if ch == b'\r' || ch == b'\n' {
                let line = styler.get_line(i);
                self.set_mode(line, mode);
            }

            // There are cases not handled correctly, like
            // $abcd\textrm{what is $x+y$}z+w$. But I think it's already
            // good enough.
            if state == SCE_L_DEFAULT {
                if ch == b'\\' {
                    styler.colour_to((i - 1) as usize, state);
                    if (i + 1) >= styler.length() {
                        // break out of the switch: nothing else to do
                    } else if latex_is_letter(i32::from(ch_next)) {
                        state = SCE_L_COMMAND;
                    } else if latex_is_special(i32::from(ch_next)) {
                        styler.colour_to((i + 1) as usize, SCE_L_SPECIAL);
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    } else if ch_next == b'\r' || ch_next == b'\n' {
                        styler.colour_to(i as usize, SCE_L_ERROR);
                    } else if is_ascii_char(i32::from(ch_next)) {
                        styler.colour_to((i + 1) as usize, SCE_L_SHORTCMD);
                        if ch_next == b'(' {
                            mode = 1;
                            state = SCE_L_MATH;
                        } else if ch_next == b'[' {
                            mode = 2;
                            state = SCE_L_MATH2;
                        }
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    }
                } else if ch == b'$' {
                    styler.colour_to((i - 1) as usize, state);
                    if ch_next == b'$' {
                        styler.colour_to((i + 1) as usize, SCE_L_SHORTCMD);
                        mode = 2;
                        state = SCE_L_MATH2;
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    } else {
                        styler.colour_to(i as usize, SCE_L_SHORTCMD);
                        mode = 1;
                        state = SCE_L_MATH;
                    }
                } else if ch == b'%' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_L_COMMENT;
                }
            } else if state == SCE_L_ERROR || state == SCE_L_SPECIAL || state == SCE_L_SHORTCMD {
                // These 3 will never be reached.
            } else if state == SCE_L_COMMAND {
                if !latex_is_letter(i32::from(ch_next)) {
                    styler.colour_to(i as usize, state);
                    if latex_is_cmd_opt(i + 1, &mut styler) {
                        state = SCE_L_CMDOPT;
                    } else if latex_last_word_is(i, &mut styler, b"\\begin") {
                        state = SCE_L_TAG;
                    } else if latex_last_word_is(i, &mut styler, b"\\end") {
                        state = SCE_L_TAG2;
                    } else if latex_last_word_is(i, &mut styler, b"\\verb")
                        && ch_next != b'*'
                        && ch_next != b' '
                    {
                        ch_verbatim_delim = ch_next;
                        state = SCE_L_VERBATIM;
                    } else {
                        latex_state_reset(mode, &mut state);
                    }
                }
            } else if state == SCE_L_CMDOPT {
                if ch == b']' {
                    styler.colour_to(i as usize, state);
                    latex_state_reset(mode, &mut state);
                }
            } else if state == SCE_L_TAG {
                if latex_is_tag_valid(&mut i, length_doc, &mut styler) {
                    styler.colour_to(i as usize, state);
                    latex_state_reset(mode, &mut state);
                    if latex_last_word_is(i, &mut styler, b"{verbatim}") {
                        state = SCE_L_VERBATIM;
                    } else if latex_last_word_is(i, &mut styler, b"{lstlisting}") {
                        state = SCE_L_VERBATIM;
                    } else if latex_last_word_is(i, &mut styler, b"{comment}") {
                        state = SCE_L_COMMENT2;
                    } else if latex_last_word_is(i, &mut styler, b"{math}") && mode == 0 {
                        mode = 1;
                        state = SCE_L_MATH;
                    } else if latex_last_word_is_math_env(i, &mut styler) && mode == 0 {
                        mode = 2;
                        state = SCE_L_MATH2;
                    }
                } else {
                    styler.colour_to(i.min(styler.length() - 1) as usize, SCE_L_ERROR);
                    latex_state_reset(mode, &mut state);
                    ch = styler.safe_get_char_at(i, b' ');
                    if ch == b'\r' || ch == b'\n' {
                        let line = styler.get_line(i);
                        self.set_mode(line, mode);
                    }
                }
                ch_next = styler.safe_get_char_at(i + 1, b' ');
            } else if state == SCE_L_TAG2 {
                if latex_is_tag_valid(&mut i, length_doc, &mut styler) {
                    styler.colour_to(i as usize, state);
                    latex_state_reset(mode, &mut state);
                } else {
                    styler.colour_to(i.min(styler.length() - 1) as usize, SCE_L_ERROR);
                    latex_state_reset(mode, &mut state);
                    ch = styler.safe_get_char_at(i, b' ');
                    if ch == b'\r' || ch == b'\n' {
                        let line = styler.get_line(i);
                        self.set_mode(line, mode);
                    }
                }
                ch_next = styler.safe_get_char_at(i + 1, b' ');
            } else if state == SCE_L_MATH {
                if ch == b'\\' {
                    styler.colour_to((i - 1) as usize, state);
                    if latex_is_letter(i32::from(ch_next)) {
                        let mut m = i + 3;
                        if latex_last_word_is(m, &mut styler, b"\\end") {
                            m += 1;
                            if latex_is_tag_valid(&mut m, length_doc, &mut styler)
                                && latex_last_word_is(m, &mut styler, b"{math}")
                            {
                                mode = 0;
                            }
                        }
                        state = SCE_L_COMMAND;
                    } else if latex_is_special(i32::from(ch_next)) {
                        if (i + 1) < styler.length() {
                            styler.colour_to((i + 1) as usize, SCE_L_SPECIAL);
                            i += 1;
                            ch_next = styler.safe_get_char_at(i + 1, b' ');
                        }
                    } else if ch_next == b'\r' || ch_next == b'\n' {
                        styler.colour_to(i as usize, SCE_L_ERROR);
                    } else if is_ascii_char(i32::from(ch_next)) {
                        if ch_next == b')' {
                            mode = 0;
                            state = SCE_L_DEFAULT;
                        }
                        styler.colour_to((i + 1) as usize, SCE_L_SHORTCMD);
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    }
                } else if ch == b'$' {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_L_SHORTCMD);
                    mode = 0;
                    state = SCE_L_DEFAULT;
                } else if ch == b'%' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_L_COMMENT;
                }
            } else if state == SCE_L_MATH2 {
                if ch == b'\\' {
                    styler.colour_to((i - 1) as usize, state);
                    if latex_is_letter(i32::from(ch_next)) {
                        let mut m = i + 3;
                        if latex_last_word_is(m, &mut styler, b"\\end") {
                            m += 1;
                            if latex_is_tag_valid(&mut m, length_doc, &mut styler)
                                && latex_last_word_is_math_env(m, &mut styler)
                            {
                                mode = 0;
                            }
                        }
                        state = SCE_L_COMMAND;
                    } else if latex_is_special(i32::from(ch_next)) {
                        if (i + 1) < styler.length() {
                            styler.colour_to((i + 1) as usize, SCE_L_SPECIAL);
                            i += 1;
                            ch_next = styler.safe_get_char_at(i + 1, b' ');
                        }
                    } else if ch_next == b'\r' || ch_next == b'\n' {
                        styler.colour_to(i as usize, SCE_L_ERROR);
                    } else if is_ascii_char(i32::from(ch_next)) {
                        if ch_next == b']' {
                            mode = 0;
                            state = SCE_L_DEFAULT;
                        }
                        styler.colour_to((i + 1) as usize, SCE_L_SHORTCMD);
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    }
                } else if ch == b'$' {
                    styler.colour_to((i - 1) as usize, state);
                    if ch_next == b'$' {
                        styler.colour_to((i + 1) as usize, SCE_L_SHORTCMD);
                        i += 1;
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                        mode = 0;
                        state = SCE_L_DEFAULT;
                    } else {
                        // This may not be an error, e.g.
                        // \begin{equation}\text{$a$}\end{equation}
                        styler.colour_to(i as usize, SCE_L_SHORTCMD);
                    }
                } else if ch == b'%' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_L_COMMENT;
                }
            } else if state == SCE_L_COMMENT {
                if ch == b'\r' || ch == b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    latex_state_reset(mode, &mut state);
                }
            } else if state == SCE_L_COMMENT2 {
                if ch == b'\\' {
                    let mut m = i + 3;
                    if latex_last_word_is(m, &mut styler, b"\\end") {
                        m += 1;
                        if latex_is_tag_valid(&mut m, length_doc, &mut styler) {
                            if latex_last_word_is(m, &mut styler, b"{comment}") {
                                styler.colour_to((i - 1) as usize, state);
                                state = SCE_L_COMMAND;
                            }
                        }
                    }
                }
            } else if state == SCE_L_VERBATIM {
                if ch == b'\\' {
                    let mut m = i + 3;
                    if latex_last_word_is(m, &mut styler, b"\\end") {
                        m += 1;
                        if latex_is_tag_valid(&mut m, length_doc, &mut styler) {
                            if latex_last_word_is(m, &mut styler, b"{verbatim}") {
                                styler.colour_to((i - 1) as usize, state);
                                state = SCE_L_COMMAND;
                            } else if latex_last_word_is(m, &mut styler, b"{lstlisting}") {
                                styler.colour_to((i - 1) as usize, state);
                                state = SCE_L_COMMAND;
                            }
                        }
                    }
                } else if ch_next == ch_verbatim_delim {
                    styler.colour_to((i + 1) as usize, state);
                    latex_state_reset(mode, &mut state);
                    ch_verbatim_delim = 0;
                    i += 1;
                    ch_next = styler.safe_get_char_at(i + 1, b' ');
                } else if ch_verbatim_delim != 0 && (ch == b'\n' || ch == b'\r') {
                    styler.colour_to((i - 1) as usize, SCE_L_ERROR);
                    latex_state_reset(mode, &mut state);
                    ch_verbatim_delim = 0;
                }
            }

            i += 1;
        }
        if length_doc == styler.length() {
            self.trunc_modes(styler.get_line(length_doc - 1));
        }
        styler.colour_to((length_doc - 1) as usize, state);
        styler.flush();
    }

    /// `LexerLaTeX::Fold` — change folding state while processing a line.
    fn fold_latex(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        const STRUCT_WORDS: [&[u8]; 7] = [
            b"part",
            b"chapter",
            b"section",
            b"subsection",
            b"subsubsection",
            b"paragraph",
            b"subparagraph",
        ];
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as SciPosition + length;
        let mut cur_line = styler.get_line(start_pos as SciPosition);
        let mut save = self.get_save(cur_line - 1);
        let mut start_pos_i = start_pos as SciPosition;
        loop {
            let mut lev: i32 = -1;
            let mut need_fold = false;
            let mut i = start_pos_i;
            while i < end_pos {
                let ch = styler.safe_get_char_at(i, b' ');
                if ch == b'\r' || ch == b'\n' {
                    break;
                }
                if ch == b'\\' && i32::from(styler.style_at(i)) == SCE_L_COMMAND {
                    let mut buf = [0u8; 16];
                    let mut j = 0usize;
                    while j < 15 && i + 1 < end_pos {
                        buf[j] = styler.safe_get_char_at(i + 1, b' ');
                        if !latex_is_letter(i32::from(buf[j])) {
                            break;
                        }
                        j += 1;
                        i += 1;
                    }
                    let word = &buf[..j];
                    if word == b"begin" {
                        if lev < 0 {
                            lev = latex_fold_save_to_int(&save);
                        }
                        save.open_begins[save.struct_lev as usize] += 1;
                        need_fold = true;
                    } else if word == b"end" {
                        while save.struct_lev > 0 && save.open_begins[save.struct_lev as usize] == 0
                        {
                            save.struct_lev -= 1;
                        }
                        if lev < 0 {
                            lev = latex_fold_save_to_int(&save);
                        }
                        if save.open_begins[save.struct_lev as usize] > 0 {
                            save.open_begins[save.struct_lev as usize] -= 1;
                        }
                    } else {
                        let mut k = 0usize;
                        while k < 7 && word != STRUCT_WORDS[k] {
                            k += 1;
                        }
                        if k < 7 {
                            save.struct_lev = k as SciPosition; // level before the command
                            let mut m = save.struct_lev + 1;
                            while m < 8 {
                                save.open_begins[save.struct_lev as usize] +=
                                    save.open_begins[m as usize];
                                save.open_begins[m as usize] = 0;
                                m += 1;
                            }
                            if lev < 0 {
                                lev = latex_fold_save_to_int(&save);
                            }
                            save.struct_lev += 1; // level after the command
                            need_fold = true;
                        }
                        // `if (j >= 7) continue;` upstream: nothing to do.
                    }
                }
                i += 1;
            }
            if lev < 0 {
                lev = latex_fold_save_to_int(&save);
            }
            if need_fold {
                lev |= SC_FOLDLEVELHEADERFLAG;
            }
            styler.set_level(cur_line, lev);
            self.set_save(cur_line, save);
            cur_line += 1;
            start_pos_i = styler.line_start(cur_line);
            if start_pos_i == styler.length() {
                lev = latex_fold_save_to_int(&save);
                styler.set_level(cur_line, lev);
                self.set_save(cur_line, save);
                self.trunc_saves(cur_line);
            }
            if start_pos_i >= end_pos {
                break;
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerLatex {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // The reference overrides LexerBase::Fold directly, so — unlike
        // LexerSimple modules — it is not gated on the `fold` property.
        self.fold_latex(start_pos, length_doc, doc);
    }

    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet (LexerBase).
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
        // The reference module declares an empty word list description set.
        String::new()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_LATEX_WORD_LISTS {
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
        self.colourise_latex(start_pos, length_doc, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        "latex".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_LATEX
    }
}

/// Module descriptor for the `latex` lexer.
pub static LM_LATEX: LexerModule = LexerModule {
    language: SCLEX_LATEX,
    language_name: "latex",
    word_list_descriptions: Some(&[]),
    lex_classes: &[],
    factory: || Box::new(LexerLatex::new()),
};
