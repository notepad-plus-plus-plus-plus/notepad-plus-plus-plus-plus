//! Lexer for Baan 3GL/4GL.
//!
//! Port of Lexilla's `lexers/LexBaan.cxx`: `|` comments and
//! `dllusage`/`functionusage` … `enddllusage`/`endfunctionusage` documentation
//! blocks, `"` strings that end-of-line unless the next line starts with `^`
//! (STRINGEOL takeover), numbers including `0x`/`-0x` hex and signed `e`
//! forms where an invalid continuation restyles the whole run as an
//! identifier, `#` preprocessor lines only as the first thing on a line with
//! the known-tag table (unknown directives styled as identifiers) and the
//! `#pragma`/`#include` and `#define`-family line flags driving
//! object/define definitions, nine keyword lists where a list containing `~`
//! switches to abridged matching and one containing `:` matches with the
//! trailing colon appended (Baan section keywords), `domain`/`function`
//! definitions styling the following word, and the table/SQL/DLL identifier
//! shape table (`tccom001`, `rcd.txxx001`, `xxx001.fghi`, `._index#`,
//! `._compnr`, `xxx.dll1234.y`, `iabcde1234.y` …). The folder honours
//! `fold.baan.syntax.based` (`{`/`(`), `fold.baan.keywords.based` (start/end
//! word tags with the `for update`, `on case` and nested-select suppressions
//! plus declaration-line grouping), `fold.baan.sections` (main/sub section
//! runs with the `functions:`/`declaration:` edge rules),
//! `fold.baan.inner.level`, comment/doc-comment, preprocessor `#if`-family
//! and `fold.compact` options.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_digit_in_base, is_a_space, is_a_space_or_tab, is_alpha_numeric,
    is_upper_or_lower_case, isspacechar, iswordstart, make_lower_case, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const BAAN_WORD_LISTS: &[&str] = &[
    "Baan & BaanSQL Reserved Keywords ",
    "Baan Standard functions",
    "Baan Functions Abridged",
    "Baan Main Sections ",
    "Baan Sub Sections",
    "PreDefined Variables",
    "PreDefined Attributes",
    "Enumerates",
];

/// `word[1000]` and `s[1000]` buffers of the reference.
const BAAN_WORD_BUFFER: usize = 1000;

/// The NUL-terminated prefix of a fixed-size C buffer.
fn c_str(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

/// `IsAWordChar`.
fn is_a_word_char_baan(ch: i32) -> bool {
    (ch < 0x80)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'_')
            || ch == i32::from(b'$'))
}

/// `IsAnOperator`.
fn is_an_operator_baan(ch: i32) -> bool {
    if is_alpha_numeric(ch) {
        return false;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'#'),
        i32::from(b'^'),
        i32::from(b'&'),
        i32::from(b'*'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'='),
        i32::from(b'|'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b':'),
        i32::from(b';'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'/'),
        i32::from(b'?'),
        i32::from(b'!'),
        i32::from(b'"'),
        i32::from(b'~'),
        i32::from(b'\\')
    )
}

/// `wordInArray`.
fn word_in_array(value: &[u8], array: &[&[u8]]) -> bool {
    array.contains(&value)
}

/// The preprocessor tags recognised by Baan (`preProcessorTags`).
const PRE_PROCESSOR_TAGS: [&[u8]; 13] = [
    b"#context_off",
    b"#context_on",
    b"#define",
    b"#elif",
    b"#else",
    b"#endif",
    b"#ident",
    b"#if",
    b"#ifdef",
    b"#ifndef",
    b"#include",
    b"#pragma",
    b"#undef",
];

/// `IsAnyOtherIdentifier`: standard Baan identifier templates. `^` matches
/// any letter, `#` any digit in the comments of the reference.
fn is_any_other_identifier(s: &[u8], s_length: SciPosition) -> i32 {
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    let uol = |i: usize| is_upper_or_lower_case(i32::from(at(i)));
    let dig = |i: usize| is_a_digit(i32::from(at(i)));

    match s_length {
        //^^^^^###
        8 => {
            if uol(0) && uol(1) && uol(2) && uol(3) && uol(4) && dig(5) && dig(6) && dig(7) {
                return SCE_BAAN_TABLEDEF;
            }
        }
        9 => {
            //t^^^^^###
            if at(0) == b't'
                && uol(1)
                && uol(2)
                && uol(3)
                && uol(4)
                && uol(5)
                && dig(6)
                && dig(7)
                && dig(8)
            {
                return SCE_BAAN_TABLEDEF;
            }
            //^^^^^###.
            if at(8) == b'.'
                && uol(0)
                && uol(1)
                && uol(2)
                && uol(3)
                && uol(4)
                && dig(5)
                && dig(6)
                && dig(7)
            {
                return SCE_BAAN_TABLESQL;
            }
        }
        13 => {
            //^^^^^###.****
            if at(8) == b'.'
                && uol(0)
                && uol(1)
                && uol(2)
                && uol(3)
                && uol(4)
                && dig(5)
                && dig(6)
                && dig(7)
            {
                return SCE_BAAN_TABLESQL;
            }
            //rcd.t^^^^^###
            if at(0) == b'r'
                && at(1) == b'c'
                && at(2) == b'd'
                && at(3) == b'.'
                && at(4) == b't'
                && uol(5)
                && uol(6)
                && uol(7)
                && uol(8)
                && uol(9)
                && dig(10)
                && dig(11)
                && dig(12)
            {
                return SCE_BAAN_TABLEDEF;
            }
        }
        //^^^^^###.******
        14 | 15 => {
            if at(8) == b'.'
                && uol(0)
                && uol(1)
                && uol(2)
                && uol(3)
                && uol(4)
                && dig(5)
                && dig(6)
                && dig(7)
                && at(13) != b':'
            {
                return SCE_BAAN_TABLESQL;
            }
        }
        16 | 17 => {
            //^^^^^###._index##
            if at(8) == b'.'
                && at(9) == b'_'
                && at(10) == b'i'
                && at(11) == b'n'
                && at(12) == b'd'
                && at(13) == b'e'
                && at(14) == b'x'
                && dig(15)
                && uol(0)
                && uol(1)
                && uol(2)
                && uol(3)
                && uol(4)
                && dig(5)
                && dig(6)
                && dig(7)
            {
                return SCE_BAAN_TABLEDEF;
            }
            //^^^^^###._compnr
            if at(8) == b'.'
                && at(9) == b'_'
                && at(10) == b'c'
                && at(11) == b'o'
                && at(12) == b'm'
                && at(13) == b'p'
                && at(14) == b'n'
                && at(15) == b'r'
                && uol(0)
                && uol(1)
                && uol(2)
                && uol(3)
                && uol(4)
                && dig(5)
                && dig(6)
                && dig(7)
            {
                return SCE_BAAN_TABLEDEF;
            }
        }
        _ => {}
    }
    //^^^^^.dll####.
    if s_length > 14
        && at(5) == b'.'
        && at(6) == b'd'
        && at(7) == b'l'
        && at(8) == b'l'
        && at(13) == b'.'
        && uol(0)
        && uol(1)
        && uol(2)
        && uol(3)
        && uol(4)
        && dig(9)
        && dig(10)
        && dig(11)
        && dig(12)
    {
        return SCE_BAAN_FUNCTION;
    }
    //^^int.dll^^^^^.
    if s_length > 15
        && at(2) == b'i'
        && at(3) == b'n'
        && at(4) == b't'
        && at(5) == b'.'
        && at(6) == b'd'
        && at(7) == b'l'
        && at(8) == b'l'
        && uol(0)
        && uol(1)
        && uol(9)
        && uol(10)
        && uol(11)
        && uol(12)
        && uol(13)
    {
        return SCE_BAAN_FUNCTION;
    }
    //i^^^^^####.
    if s_length > 11
        && at(0) == b'i'
        && at(10) == b'.'
        && uol(1)
        && uol(2)
        && uol(3)
        && uol(4)
        && uol(5)
        && dig(6)
        && dig(7)
        && dig(8)
        && dig(9)
    {
        return SCE_BAAN_FUNCTION;
    }

    SCE_BAAN_DEFAULT
}

/// `IsCommentLine`: whether the line's first non-blank starts a `|` comment.
fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = i32::from(styler.style_at(i));
        if ch == b'|' && style == SCE_BAAN_COMMENT {
            return true;
        } else if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
        i += 1;
    }
    false
}

/// `IsPreProcLine`: whether the line starts a preprocessor directive that
/// has no separate fold mechanism (`#elif`/`#else`/`#endif`/`#if`/`#ifdef`/
/// `#ifndef` are excluded).
fn is_pre_proc_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = i32::from(styler.style_at(i));
        if ch == b'#' && style == SCE_BAAN_PREPROCESSOR {
            if styler.matches(i, b"#elif")
                || styler.matches(i, b"#else")
                || styler.matches(i, b"#endif")
                || styler.matches(i, b"#if")
                || styler.matches(i, b"#ifdef")
                || styler.matches(i, b"#ifndef")
            {
                // Above PreProcessors has a seperate fold mechanism.
                return false;
            }
            return true;
        } else if ch == b'^' {
            return true;
        } else if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
        i += 1;
    }
    false
}

/// `mainOrSubSectionLine`: `SCE_BAAN_WORD5`/`SCE_BAAN_WORD4` when the line's
/// first non-blank starts a section, else 0.
fn main_or_sub_section_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> i32 {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = i32::from(styler.style_at(i));
        if style == SCE_BAAN_WORD5 || style == SCE_BAAN_WORD4 {
            return style;
        } else if is_a_space_or_tab(i32::from(ch)) {
            i += 1;
            continue;
        } else {
            break;
        }
    }
    0
}

/// `priorSectionIsSubSection`: whether the closest previous section line is
/// a sub section.
fn prior_section_is_sub_section(mut line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    while line > 0 {
        let pos = styler.line_start(line);
        let eol_pos = styler.line_start(line + 1) - 1;
        let mut i = pos;
        while i < eol_pos {
            let ch = styler.char_at(i);
            let style = i32::from(styler.style_at(i));
            if style == SCE_BAAN_WORD4 {
                return true;
            } else if style == SCE_BAAN_WORD5 {
                return false;
            } else if is_a_space_or_tab(i32::from(ch)) {
                i += 1;
                continue;
            } else {
                break;
            }
        }
        line -= 1;
    }
    false
}

/// `nextSectionIsSubSection`: whether the closest following section line is
/// a sub section.
fn next_section_is_sub_section(mut line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    while line > 0 {
        let pos = styler.line_start(line);
        let eol_pos = styler.line_start(line + 1) - 1;
        let mut i = pos;
        while i < eol_pos {
            let ch = styler.char_at(i);
            let style = i32::from(styler.style_at(i));
            if style == SCE_BAAN_WORD4 {
                return true;
            } else if style == SCE_BAAN_WORD5 {
                return false;
            } else if is_a_space_or_tab(i32::from(ch)) {
                i += 1;
                continue;
            } else {
                break;
            }
        }
        line += 1;
    }
    false
}

/// `IsDeclarationLine`: whether the line declares variables (first word from
/// the declaration keywords and no trailing `,`).
fn is_declaration_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = i32::from(styler.style_at(i));
        if style == SCE_BAAN_WORD {
            if styler.matches(i, b"table")
                || styler.matches(i, b"extern")
                || styler.matches(i, b"long")
                || styler.matches(i, b"double")
                || styler.matches(i, b"boolean")
                || styler.matches(i, b"string")
                || styler.matches(i, b"domain")
            {
                let mut j = eol_pos;
                while j > pos {
                    let style_from_end = i32::from(styler.style_at(j));
                    if style_from_end == SCE_BAAN_COMMENT {
                        j -= 1;
                        continue;
                    } else if is_a_space(i32::from(styler.char_at(j))) {
                        j -= 1;
                        continue;
                    }
                    // Above conditions ensures, Declaration is not part of any
                    // function parameters.
                    return styler.char_at(j) != b',';
                }
            } else {
                return false;
            }
        } else if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
        i += 1;
    }
    false
}

/// `IsInnerLevelFold`.
fn is_inner_level_fold(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let style = i32::from(styler.style_at(i));
        if style == SCE_BAAN_WORD
            && (styler.matches(i, b"else")
                || styler.matches(i, b"case")
                || styler.matches(i, b"default")
                || styler.matches(i, b"selectdo")
                || styler.matches(i, b"selecteos")
                || styler.matches(i, b"selectempty")
                || styler.matches(i, b"selecterror"))
        {
            return true;
        } else if is_a_space_or_tab(i32::from(ch)) {
            i += 1;
            continue;
        } else {
            return false;
        }
    }
    false
}

/// `WordListAbridged`: a word list that switches to abridged matching when
/// the raw definition contains `~`, and to colon-suffixed matching when it
/// contains `:`.
struct WordListAbridged {
    words: WordList,
    kw_abridged: bool,
    kw_has_section: bool,
}

impl WordListAbridged {
    fn new() -> Self {
        Self {
            words: WordList::new(false),
            kw_abridged: false,
            kw_has_section: false,
        }
    }

    /// `LexerBaan::WordListSet` for one slot: replace the list, and update
    /// the matching modes from the raw definition when it changed.
    fn set(&mut self, wl: &[u8]) -> bool {
        if self.words.set(wl, false) {
            self.kw_abridged = wl.contains(&b'~');
            self.kw_has_section = wl.contains(&b':');
            true
        } else {
            false
        }
    }

    /// `WordListAbridged::Contains`.
    fn contains(&self, s: &[u8]) -> bool {
        if self.kw_abridged {
            self.words.in_list_abridged(s, b'~')
        } else {
            self.words.in_list(s)
        }
    }

    /// The `kwHasSection && ch == ':'` ternary of the identifier
    /// classification.
    fn contains_kw(&self, ch_is_colon: bool, s: &[u8], s1: &[u8]) -> bool {
        if self.kw_has_section && ch_is_colon {
            self.contains(s1)
        } else {
            self.contains(s)
        }
    }
}

impl Default for WordListAbridged {
    fn default() -> Self {
        Self::new()
    }
}

/// Options used for `LexerBaan` (`OptionsBaan`).
#[derive(Clone, Copy, Default)]
struct OptionsBaan {
    fold: bool,
    fold_comment: bool,
    fold_preprocessor: bool,
    fold_compact: bool,
    baan_fold_syntax_based: bool,
    baan_fold_keywords_based: bool,
    baan_fold_sections: bool,
    baan_fold_inner_level: bool,
    baan_styling_within_preprocessor: bool,
}

fn make_option_set() -> OptionSet<OptionsBaan> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsBaan, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.preprocessor",
        |o, v| set_option_value_bool(&mut o.fold_preprocessor, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.baan.syntax.based",
        |o, v| set_option_value_bool(&mut o.baan_fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding, which is folding based on '{' & '('.",
    );
    os.define_property_bool(
        "fold.baan.keywords.based",
        |o, v| set_option_value_bool(&mut o.baan_fold_keywords_based, v),
        "Set this property to 0 to disable keywords based folding, which is folding based on  for, if, on (case), repeat, select, while and fold ends based on endfor, endif, endcase, until, endselect, endwhile respectively.Also folds declarations which are grouped together.",
    );
    os.define_property_bool(
        "fold.baan.sections",
        |o, v| set_option_value_bool(&mut o.baan_fold_sections, v),
        "Set this property to 0 to disable folding of Main Sections as well as Sub Sections.",
    );
    os.define_property_bool(
        "fold.baan.inner.level",
        |o, v| set_option_value_bool(&mut o.baan_fold_inner_level, v),
        "Set this property to 1 to enable folding of inner levels of select statements.Disabled by default. case and if statements are also eligible",
    );
    os.define_property_bool(
        "lexer.baan.styling.within.preprocessor",
        |o, v| set_option_value_bool(&mut o.baan_styling_within_preprocessor, v),
        "For Baan code, determines whether all preprocessor code is styled in the preprocessor style (0, the default) or only from the initial # to the end of the command word(1).",
    );
    os.define_word_list_sets(BAAN_WORD_LISTS);
    os
}

/// Keyword folding tags (`startTags`/`endTags`/`selectCloseTags`).
const BAAN_START_TAGS: [&[u8]; 6] = [b"for", b"if", b"on", b"repeat", b"select", b"while"];
const BAAN_END_TAGS: [&[u8]; 6] = [
    b"endcase",
    b"endfor",
    b"endif",
    b"endselect",
    b"endwhile",
    b"until",
];
const BAAN_SELECT_CLOSE_TAGS: [&[u8]; 5] = [
    b"selectdo",
    b"selecteos",
    b"selectempty",
    b"selecterror",
    b"endselect",
];

pub struct LexerBaan {
    keywords: [WordListAbridged; 9],
    options: OptionsBaan,
    option_set: OptionSet<OptionsBaan>,
}

impl Default for LexerBaan {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerBaan {
    pub fn new() -> Self {
        Self {
            keywords: [
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
                WordListAbridged::new(),
            ],
            options: OptionsBaan::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerBaan::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut init_style = init_style;
        if init_style == SCE_BAAN_STRINGEOL {
            // Does not leak onto next line
            init_style = SCE_BAAN_DEFAULT;
        }

        let mut visible_chars = 0;
        let mut line_has_domain = false;
        let mut line_has_function = false;
        let mut line_has_pre_proc = false;
        let mut line_ignore_string = false;
        let mut line_has_defines = false;
        let mut number_is_hex = false;
        let mut word = [0u8; BAAN_WORD_BUFFER];

        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // Determine if the current state should terminate.
            match sc.state {
                SCE_BAAN_OPERATOR => {
                    sc.set_state(SCE_BAAN_DEFAULT);
                }

                SCE_BAAN_NUMBER => {
                    if is_a_space_or_tab(sc.ch)
                        || sc.ch == i32::from(b'\r')
                        || sc.ch == i32::from(b'\n')
                        || is_an_operator_baan(sc.ch)
                    {
                        sc.set_state(SCE_BAAN_DEFAULT);
                    } else if (number_is_hex
                        && !(make_lower_case(sc.ch) == i32::from(b'x')
                            || make_lower_case(sc.ch) == i32::from(b'e')
                            || is_a_digit_in_base(sc.ch, 16)
                            || sc.ch == i32::from(b'.')
                            || sc.ch == i32::from(b'-')
                            || sc.ch == i32::from(b'+')))
                        || (!number_is_hex
                            && !(make_lower_case(sc.ch) == i32::from(b'e')
                                || is_a_digit(sc.ch)
                                || sc.ch == i32::from(b'.')
                                || sc.ch == i32::from(b'-')
                                || sc.ch == i32::from(b'+')))
                    {
                        // check '-' for possible -10e-5. Add '+' as well.
                        number_is_hex = false;
                        sc.change_state(SCE_BAAN_IDENTIFIER);
                        sc.set_state(SCE_BAAN_DEFAULT);
                    }
                }

                SCE_BAAN_IDENTIFIER => {
                    if !is_a_word_char_baan(sc.ch) {
                        let mut s = [0u8; BAAN_WORD_BUFFER];
                        let mut s1 = [0u8; BAAN_WORD_BUFFER];
                        sc.get_current_lowered(&mut s);
                        let ch_is_colon = sc.ch == i32::from(b':');
                        if ch_is_colon {
                            s1.copy_from_slice(&s);
                            let len = sc.length_current() as usize;
                            if len < s1.len() - 1 {
                                s1[len] = sc.ch as u8;
                                s1[len + 1] = 0;
                            }
                        }
                        let s_view = c_str(&s);
                        let s1_view = if ch_is_colon { c_str(&s1) } else { &[][..] };

                        if self.keywords[0].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD);
                            if s_view == b"domain" {
                                line_has_domain = true;
                            } else if s_view == b"function" {
                                line_has_function = true;
                            }
                        } else if line_has_domain {
                            sc.change_state(SCE_BAAN_DOMDEF);
                            line_has_domain = false;
                        } else if line_has_function {
                            sc.change_state(SCE_BAAN_FUNCDEF);
                            line_has_function = false;
                        } else if self.keywords[1].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD2);
                        } else if self.keywords[2].contains_kw(ch_is_colon, s_view, s1_view) {
                            if sc.ch == i32::from(b'(') {
                                sc.change_state(SCE_BAAN_WORD3);
                            } else {
                                sc.change_state(SCE_BAAN_IDENTIFIER);
                            }
                        } else if self.keywords[3].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD4);
                        } else if self.keywords[4].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD5);
                        } else if self.keywords[5].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD6);
                        } else if self.keywords[6].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD7);
                        } else if self.keywords[7].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD8);
                        } else if self.keywords[8].contains_kw(ch_is_colon, s_view, s1_view) {
                            sc.change_state(SCE_BAAN_WORD9);
                        } else if line_has_pre_proc {
                            sc.change_state(SCE_BAAN_OBJECTDEF);
                            line_has_pre_proc = false;
                        } else if line_has_defines {
                            sc.change_state(SCE_BAAN_DEFINEDEF);
                            line_has_defines = false;
                        } else {
                            let state = is_any_other_identifier(s_view, sc.length_current());
                            if state > 0 {
                                sc.change_state(state);
                            }
                        }
                        sc.set_state(SCE_BAAN_DEFAULT);
                    }
                }

                SCE_BAAN_PREPROCESSOR => {
                    if self.options.baan_styling_within_preprocessor {
                        if is_a_space(sc.ch) || is_an_operator_baan(sc.ch) {
                            sc.set_state(SCE_BAAN_DEFAULT);
                        }
                    } else if sc.at_line_end && sc.ch_next != i32::from(b'^') {
                        sc.set_state(SCE_BAAN_DEFAULT);
                    }
                }

                SCE_BAAN_COMMENT => {
                    if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                        sc.set_state(SCE_BAAN_DEFAULT);
                    }
                }

                SCE_BAAN_COMMENTDOC => {
                    if sc.matches_ignore_case(b"enddllusage") {
                        sc.forward_by(10);
                        sc.forward_set_state(SCE_BAAN_DEFAULT);
                    } else if sc.matches_ignore_case(b"endfunctionusage") {
                        sc.forward_by(15);
                        sc.forward_set_state(SCE_BAAN_DEFAULT);
                    }
                }

                SCE_BAAN_STRING => {
                    if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_BAAN_DEFAULT);
                    } else if sc.at_line_end && sc.ch_next != i32::from(b'^') {
                        sc.change_state(SCE_BAAN_STRINGEOL);
                        sc.forward_set_state(SCE_BAAN_DEFAULT);
                        visible_chars = 0;
                    }
                }

                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_BAAN_DEFAULT {
                if is_a_digit(sc.ch)
                    || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    || ((sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+'))
                        && (is_a_digit(sc.ch_next) || sc.ch_next == i32::from(b'.')))
                    || (make_lower_case(sc.ch) == i32::from(b'e')
                        && (is_a_digit(sc.ch_next)
                            || sc.ch_next == i32::from(b'+')
                            || sc.ch_next == i32::from(b'-')))
                {
                    if (sc.ch == i32::from(b'0') && make_lower_case(sc.ch_next) == i32::from(b'x'))
                        || ((sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+'))
                            && sc.ch_next == i32::from(b'0')
                            && make_lower_case(sc.get_relative_character(2)) == i32::from(b'x'))
                    {
                        number_is_hex = true;
                    }
                    sc.set_state(SCE_BAAN_NUMBER);
                } else if sc.matches_ignore_case(b"dllusage")
                    || sc.matches_ignore_case(b"functionusage")
                {
                    sc.set_state(SCE_BAAN_COMMENTDOC);
                    loop {
                        sc.forward();
                        if !(!sc.at_line_end && sc.more()) {
                            break;
                        }
                    }
                } else if iswordstart(sc.ch) {
                    sc.set_state(SCE_BAAN_IDENTIFIER);
                } else if sc.matches_char(b'|') {
                    sc.set_state(SCE_BAAN_COMMENT);
                } else if sc.ch == i32::from(b'"') && !line_ignore_string {
                    sc.set_state(SCE_BAAN_STRING);
                } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                    // Preprocessor commands are alone on their line
                    sc.set_state(SCE_BAAN_PREPROCESSOR);
                    word[0] = 0;
                    while sc.more() && !(is_a_space(sc.ch_next) || is_an_operator_baan(sc.ch_next))
                    {
                        sc.forward();
                    }
                    sc.get_current_lowered(&mut word);
                    if !sc.at_line_end {
                        let len = c_str(&word).len();
                        if len + 2 < word.len() {
                            word[len] = sc.ch as u8;
                            word[len + 1] = 0;
                        }
                    }
                    let word_view = c_str(&word);
                    if !word_in_array(word_view, &PRE_PROCESSOR_TAGS) {
                        // Colorise only preprocessor built in Baan.
                        sc.change_state(SCE_BAAN_IDENTIFIER);
                    }
                    if word_view == b"#pragma" || word_view == b"#include" {
                        line_has_pre_proc = true;
                        line_ignore_string = true;
                    } else if word_view == b"#define"
                        || word_view == b"#undef"
                        || word_view == b"#ifdef"
                        || word_view == b"#if"
                        || word_view == b"#ifndef"
                    {
                        line_has_defines = true;
                        line_ignore_string = false;
                    }
                } else if is_an_operator_baan(sc.ch) {
                    sc.set_state(SCE_BAAN_OPERATOR);
                }
            }

            if sc.at_line_end {
                // Reset states to begining of colourise so no surprises
                // if different sets of lines lexed.
                visible_chars = 0;
                line_has_domain = false;
                line_has_function = false;
                line_has_pre_proc = false;
                line_ignore_string = false;
                line_has_defines = false;
                number_is_hex = false;
            }
            if !is_a_space(sc.ch) {
                visible_chars += 1;
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `LexerBaan::Fold`.
    #[allow(unused_assignments)] // mirrors the C++ initializations
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut word = [0u8; 100];
        let mut wordlen = 0usize;
        let mut fold_start = true;
        let mut fold_next_select = true;
        let mut after_function_section = false;
        let mut before_declaration_section = false;
        let mut curr_line_style = 0;
        let mut next_line_style = 0;

        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start_pos as SciPosition;
        let end_pos = start_pos + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos);

        // Backtrack to previous line in case need to fix its fold status
        if start_pos > 0 {
            if line_current > 0 {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
            }
        }

        let mut level_prev = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_prev = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos);
        let mut style = init_style;
        let mut style_next = i32::from(styler.style_at(start_pos));

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let style_prev = if i != 0 {
                i32::from(styler.style_at(i - 1))
            } else {
                SCE_BAAN_DEFAULT
            };
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            // Comment folding
            if self.options.fold_comment && style == SCE_BAAN_COMMENTDOC {
                if style != style_prev {
                    level_current += 1;
                } else if style != style_next {
                    level_current -= 1;
                }
            }
            if self.options.fold_comment && at_eol && is_comment_line(line_current, &mut styler) {
                if !is_comment_line(line_current - 1, &mut styler)
                    && is_comment_line(line_current + 1, &mut styler)
                {
                    level_current += 1;
                } else if is_comment_line(line_current - 1, &mut styler)
                    && !is_comment_line(line_current + 1, &mut styler)
                {
                    level_current -= 1;
                }
            }
            // PreProcessor Folding
            if self.options.fold_preprocessor {
                if at_eol && is_pre_proc_line(line_current, &mut styler) {
                    if !is_pre_proc_line(line_current - 1, &mut styler)
                        && is_pre_proc_line(line_current + 1, &mut styler)
                    {
                        level_current += 1;
                    } else if is_pre_proc_line(line_current - 1, &mut styler)
                        && !is_pre_proc_line(line_current + 1, &mut styler)
                    {
                        level_current -= 1;
                    }
                } else if style == SCE_BAAN_PREPROCESSOR {
                    // folds #ifdef/#if/#ifndef - they are not part of the
                    // IsPreProcLine folding.
                    if ch == b'#' {
                        if styler.matches(i, b"#ifdef")
                            || styler.matches(i, b"#if")
                            || styler.matches(i, b"#ifndef")
                            || styler.matches(i, b"#context_on")
                        {
                            level_current += 1;
                        } else if styler.matches(i, b"#endif") || styler.matches(i, b"#context_off")
                        {
                            level_current -= 1;
                        }
                    }
                }
            }
            // Syntax Folding
            if self.options.baan_fold_syntax_based && style == SCE_BAAN_OPERATOR {
                if ch == b'{' || ch == b'(' {
                    level_current += 1;
                } else if ch == b'}' || ch == b')' {
                    level_current -= 1;
                }
            }
            // Keywords Folding
            if self.options.baan_fold_keywords_based {
                if at_eol && is_declaration_line(line_current, &mut styler) {
                    if !is_declaration_line(line_current - 1, &mut styler)
                        && is_declaration_line(line_current + 1, &mut styler)
                    {
                        level_current += 1;
                    } else if is_declaration_line(line_current - 1, &mut styler)
                        && !is_declaration_line(line_current + 1, &mut styler)
                    {
                        level_current -= 1;
                    }
                } else if style == SCE_BAAN_WORD {
                    word[wordlen] = make_lower_case_byte(ch);
                    wordlen += 1;
                    if wordlen == 100 {
                        // prevent overflow
                        word[0] = 0;
                        wordlen = 1;
                    }
                    if style_next != SCE_BAAN_WORD {
                        word[wordlen] = 0;
                        wordlen = 0;
                        let keyword = c_str(&word);
                        if keyword == b"for" {
                            let mut j = i + 1;
                            while j < end_pos
                                && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b' ')))
                            {
                                j += 1;
                            }
                            if styler.matches(j, b"update") {
                                // Means this is a "for update" used by Select
                                // which is already folded.
                                fold_start = false;
                            }
                        } else if keyword == b"on" {
                            let mut j = i + 1;
                            while j < end_pos
                                && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b' ')))
                            {
                                j += 1;
                            }
                            if !styler.matches(j, b"case") {
                                // Means this is not a "on Case" statement...
                                // could be "on" used by index.
                                fold_start = false;
                            }
                        } else if keyword == b"select" {
                            if fold_next_select {
                                // Next Selects are sub-clause till reach of
                                // selectCloseTags[] array.
                                fold_next_select = false;
                                fold_start = true;
                            } else {
                                fold_next_select = false;
                                fold_start = false;
                            }
                        } else if word_in_array(keyword, &BAAN_SELECT_CLOSE_TAGS) {
                            // select clause ends, next select clause can be
                            // folded.
                            fold_next_select = true;
                            fold_start = true;
                        } else {
                            fold_start = true;
                        }
                        if fold_start {
                            if word_in_array(keyword, &BAAN_START_TAGS) {
                                level_current += 1;
                            } else if word_in_array(keyword, &BAAN_END_TAGS) {
                                level_current -= 1;
                            }
                        }
                    }
                }
            }
            // Fold inner level of if/select/case statements
            if self.options.baan_fold_inner_level && at_eol {
                let curr_line_inner_level = is_inner_level_fold(line_current, &mut styler);
                let next_line_inner_level = is_inner_level_fold(line_current + 1, &mut styler);
                if curr_line_inner_level && curr_line_inner_level != next_line_inner_level {
                    level_current += 1;
                } else if next_line_inner_level && next_line_inner_level != curr_line_inner_level {
                    level_current -= 1;
                }
            }
            // Section Foldings.
            // One way of implementing Section Foldings, as there is no END
            // markings of sections. First section ends on the previous line
            // of next section.
            if self.options.baan_fold_sections && at_eol {
                curr_line_style = main_or_sub_section_line(line_current, &mut styler);
                next_line_style = main_or_sub_section_line(line_current + 1, &mut styler);
                if curr_line_style != 0 && curr_line_style != next_line_style {
                    if level_current < level_prev {
                        level_prev -= 1;
                    }
                    let mut j = styler.line_start(line_current);
                    while j < styler.line_start(line_current + 1) - 1 {
                        if is_a_space_or_tab(i32::from(styler.char_at(j))) {
                            j += 1;
                            continue;
                        } else if i32::from(styler.style_at(j)) == SCE_BAAN_WORD5 {
                            if styler.matches(j, b"functions:") {
                                // Means functions: is the end of MainSections.
                                // Nothing to fold after this.
                                after_function_section = true;
                                break;
                            } else {
                                after_function_section = false;
                                break;
                            }
                        } else {
                            after_function_section = false;
                            break;
                        }
                    }
                    if !after_function_section {
                        level_current += 1;
                    }
                } else if next_line_style != 0
                    && curr_line_style != next_line_style
                    && (prior_section_is_sub_section(line_current - 1, &mut styler)
                        || !next_section_is_sub_section(line_current + 1, &mut styler))
                {
                    let mut j = styler.line_start(line_current + 1);
                    while j < styler.line_start(line_current + 2) - 1 {
                        if is_a_space_or_tab(i32::from(styler.char_at(j))) {
                            j += 1;
                            continue;
                        } else if i32::from(styler.style_at(j)) == SCE_BAAN_WORD5 {
                            if styler.matches(j, b"declaration:") {
                                // Means declaration: is the start of
                                // MainSections. Nothing to fold before this.
                                before_declaration_section = true;
                                break;
                            } else {
                                before_declaration_section = false;
                                break;
                            }
                        } else {
                            before_declaration_section = false;
                            break;
                        }
                    }
                    if !before_declaration_section {
                        level_current -= 1;
                        if next_line_style == SCE_BAAN_WORD5
                            && prior_section_is_sub_section(line_current - 1, &mut styler)
                        {
                            // next levelCurrent--; is to unfold previous
                            // subsection fold. On reaching the next main
                            // section, the previous main as well sub section
                            // ends.
                            level_current -= 1;
                        }
                    }
                }
            }
            if at_eol {
                let mut lev = level_prev;
                lev |= level_current << 16;
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev) && visible_chars > 0 {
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

impl Lexer5 for LexerBaan {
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
        self.option_set.property_names().to_string()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.option_set.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.option_set.describe_property(name).to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.option_set.property_set(&mut self.options, key, val) {
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.option_set.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.option_set.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (0..=8).contains(&n) && self.keywords[n as usize].set(wl) {
            first_modification = 0;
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
        "baan".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_BAAN
    }
}

/// Module descriptor for the `baan` lexer.
pub static LM_BAAN: LexerModule = LexerModule {
    language: SCLEX_BAAN,
    language_name: "baan",
    word_list_descriptions: Some(BAAN_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerBaan::new()),
};
