//! Lexer for Nix.
//!
//! Port of Lexilla's `lexers/LexNix.cxx` (based on Zufu Liu's Notepad4 Dart
//! lexer, modified for Nix and Scintilla by Jiri Techet): `#` line comments,
//! `/* */` block comments, `"` strings with escape sequences, `''` multiline
//! strings with `''$`/`'''`/`''\` escapes, `${...}` interpolation tracked
//! through a stack of (outer state, brace count) with the nesting recorded in
//! the line state for re-lex backtracking, `IsKey` lookahead styling
//! attribute-set keys, `IsPath` lookahead styling path literals (including
//! `<nixpkgs>` search paths), decimal numbers, and four keyword lists.
//! Folding covers braces and comment/multiline-string blocks.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_graphic, is_alpha_numeric, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// `IsIdentifierChar`.
fn is_nix_identifier_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'\'') || ch == i32::from(b'-')
}

/// `IsNixIdentifierStart` (from `IsIdentifierStart`).
fn is_nix_identifier_start(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || ch == i32::from(b'_')
}

/// `IsNumberContinue`.
fn is_number_continue(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    ((ch == i32::from(b'+') || ch == i32::from(b'-'))
        && (ch_prev == i32::from(b'e') || ch_prev == i32::from(b'E')))
        || (ch == i32::from(b'.') && ch_next != i32::from(b'.'))
}

/// `IsNumberStart`.
fn is_number_start(ch: i32, ch_next: i32) -> bool {
    is_a_digit(ch) || (ch == i32::from(b'.') && is_a_digit(ch_next))
}

/// `IsDecimalNumber`.
fn is_decimal_number(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    is_nix_identifier_char(ch) || is_number_continue(ch_prev, ch, ch_next)
}

/// `IsPathTerminator`.
fn is_path_terminator(ch: i32) -> bool {
    isspacechar(ch)
        || crate::AnyOf!(
            ch,
            i32::from(b';'),
            i32::from(b','),
            i32::from(b']'),
            i32::from(b'}'),
            i32::from(b')')
        )
}

/// `IsKey` — lookahead for an attribute-set key (`identifier =`).
fn is_key(styler: &mut LexAccessor<'_>, start: SciPosition) -> bool {
    for i in 0..50 {
        let curr = styler.safe_get_char_at(start + i, 0);
        let next = styler.safe_get_char_at(start + i + 1, 0);
        let at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n') || (curr == 0);
        if curr == b'=' {
            return true;
        } else if !isspacechar(i32::from(curr)) || at_eol {
            return false;
        }
    }
    false
}

/// `IsPath` — lookahead for a path literal (a `/` before any terminator).
fn is_path(styler: &mut LexAccessor<'_>, start: SciPosition) -> bool {
    for i in 0..50 {
        let curr = styler.safe_get_char_at(start + i, 0);
        let next = styler.safe_get_char_at(start + i + 1, 0);
        let at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n') || (curr == 0);
        if curr == b'/' {
            return true;
        } else if is_path_terminator(i32::from(curr)) || curr == b'$' || at_eol {
            return false;
        }
    }
    false
}

const NIX_LINE_STATE_MASK_INTERPOLATION: i32 = 1; // string interpolation

/// String interpolating state (`InterpolatingState`).
#[derive(Clone, Copy)]
struct InterpolatingState {
    state: i32,
    brace_count: i32,
}

/// Word list descriptors (`nixWordListDesc`).
const NIX_WORD_LISTS: &[&str] = &["Keywords 1", "Keywords 2", "Keywords 3", "Keywords 4"];

/// Lexical classes (`lexicalClasses`).
const NIX_LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_NIX_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_NIX_COMMENTLINE",
        tags: "comment line",
        description: "Comment: //",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_NIX_COMMENTBLOCK",
        tags: "comment",
        description: "Comment: /* */",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_NIX_STRING",
        tags: "literal string",
        description: "Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_NIX_STRING_MULTILINE",
        tags: "literal string multiline",
        description: "Single quoted multiline string",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_NIX_ESCAPECHAR",
        tags: "literal string escapesequence",
        description: "Escape sequence",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_NIX_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_NIX_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_NIX_OPERATOR_STRING",
        tags: "operator interpolated",
        description: "Braces following $ inside string",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_NIX_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_NIX_KEY",
        tags: "key",
        description: "Keys preceding '='",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_NIX_PATH",
        tags: "identifier",
        description: "Path literal",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_NIX_KEYWORD1",
        tags: "keyword",
        description: "Primary keywords",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_NIX_KEYWORD2",
        tags: "identifier",
        description: "Keywords 2",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_NIX_KEYWORD3",
        tags: "identifier",
        description: "Keywords 3",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_NIX_KEYWORD4",
        tags: "identifier",
        description: "Keywords 4",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_NIX_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
];

/// Options used for LexerNix (`OptionsNix`).
#[derive(Default)]
struct OptionsNix {
    fold: bool,
}

fn make_option_set() -> OptionSet<OptionsNix> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsNix, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_word_list_sets(NIX_WORD_LISTS);
    os
}

/// `BacktrackToStart` — rewind to the line where an interpolation starts.
fn backtrack_to_start(
    styler: &LexAccessor<'_>,
    state_mask: i32,
    start_pos: &mut usize,
    length_doc: &mut isize,
    init_style: &mut i32,
) {
    let current_line = styler.get_line(*start_pos as isize);
    if current_line != 0 {
        let mut line = current_line - 1;
        let mut line_state = styler.get_line_state(line);
        while (line_state & state_mask) != 0 && line != 0 {
            line -= 1;
            line_state = styler.get_line_state(line);
        }
        if (line_state & state_mask) == 0 {
            line += 1;
        }
        if line != current_line {
            let end_pos = *start_pos as isize + *length_doc;
            *start_pos = if line == 0 {
                0
            } else {
                styler.line_start(line) as usize
            };
            *length_doc = end_pos - *start_pos as isize;
            *init_style = if *start_pos == 0 {
                0
            } else {
                styler.style_index_at(*start_pos as isize - 1)
            };
        }
    }
}

pub struct LexerNix {
    keywords_primary: WordList,
    keywords_secondary: WordList,
    keywords_tertiary: WordList,
    keywords_types: WordList,
    options: OptionsNix,
    option_set: OptionSet<OptionsNix>,
}

impl Default for LexerNix {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerNix {
    pub fn new() -> Self {
        Self {
            keywords_primary: WordList::new(false),
            keywords_secondary: WordList::new(false),
            keywords_tertiary: WordList::new(false),
            keywords_types: WordList::new(false),
            options: OptionsNix::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerNix::Lex`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let mut interpolating_stack: Vec<InterpolatingState> = Vec::new();

        let mut init_style = init_style;
        if init_style == SCE_NIX_STRINGEOL {
            init_style = SCE_NIX_DEFAULT;
        }

        let mut start_pos = start_pos;
        let mut length_doc = length_doc;
        if start_pos != 0 {
            // backtrack to the line where interpolation starts
            backtrack_to_start(
                &styler,
                NIX_LINE_STATE_MASK_INTERPOLATION,
                &mut start_pos,
                &mut length_doc,
                &mut init_style,
            );
        }

        let mut sc = StyleContext::new(start_pos, length_doc, init_style, styler);

        while sc.more() {
            match sc.state {
                SCE_NIX_OPERATOR | SCE_NIX_OPERATOR_STRING => {
                    sc.set_state(SCE_NIX_DEFAULT);
                }

                SCE_NIX_NUMBER => {
                    if !is_decimal_number(sc.ch_prev, sc.ch, sc.ch_next) {
                        sc.set_state(SCE_NIX_DEFAULT);
                    }
                }

                SCE_NIX_IDENTIFIER => {
                    if sc.state == SCE_NIX_IDENTIFIER && !is_nix_identifier_char(sc.ch) {
                        let mut s = [0u8; 64];
                        sc.get_current(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        let word = &s[..len];
                        if is_key(&mut sc.styler, sc.current_pos as isize) {
                            sc.change_state(SCE_NIX_KEY);
                        } else if self.keywords_primary.in_list(word) {
                            sc.change_state(SCE_NIX_KEYWORD1);
                        } else if self.keywords_secondary.in_list(word) {
                            sc.change_state(SCE_NIX_KEYWORD2);
                        } else if self.keywords_tertiary.in_list(word) {
                            sc.change_state(SCE_NIX_KEYWORD3);
                        } else if self.keywords_types.in_list(word) {
                            sc.change_state(SCE_NIX_KEYWORD4);
                        }

                        sc.set_state(SCE_NIX_DEFAULT);
                    }
                }

                SCE_NIX_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_NIX_DEFAULT);
                    }
                }

                SCE_NIX_COMMENTBLOCK => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward_by(2);
                        sc.set_state(SCE_NIX_DEFAULT);
                        continue;
                    }
                }

                SCE_NIX_STRING => {
                    if sc.at_line_start {
                        sc.set_state(SCE_NIX_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_NIX_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\')
                        && crate::AnyOf!(
                            sc.ch_next,
                            i32::from(b'"'),
                            i32::from(b'\\'),
                            i32::from(b'n'),
                            i32::from(b'r'),
                            i32::from(b't'),
                            i32::from(b'$')
                        )
                    {
                        sc.set_state(SCE_NIX_STRING);
                        sc.change_state(SCE_NIX_ESCAPECHAR);
                        sc.forward_by(2);
                        sc.set_state(SCE_NIX_STRING);
                        continue;
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward();
                        sc.set_state(SCE_NIX_DEFAULT);
                        continue;
                    } else if sc.matches2(b'$', b'$') {
                        sc.forward();
                        continue;
                    }
                }

                SCE_NIX_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_NIX_DEFAULT);
                    }
                }

                SCE_NIX_PATH => {
                    if sc.at_line_start {
                        sc.set_state(SCE_NIX_DEFAULT);
                    } else if sc.ch == i32::from(b'>') {
                        sc.forward();
                        sc.set_state(SCE_NIX_DEFAULT);
                        continue;
                    } else if is_path_terminator(sc.ch) {
                        sc.set_state(SCE_NIX_DEFAULT);
                    }
                }

                SCE_NIX_STRING_MULTILINE => {
                    if sc.ch == i32::from(b'\'') && sc.ch_next == i32::from(b'\'') {
                        if crate::AnyOf!(
                            i32::from(sc.styler.safe_get_char_at(sc.current_pos as isize + 2, 0)),
                            i32::from(b'$'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            sc.set_state(SCE_NIX_ESCAPECHAR);
                            sc.forward_by(2);
                            if sc.ch == i32::from(b'$') || sc.ch == i32::from(b'\'') {
                                sc.forward();
                            } else if sc.ch == i32::from(b'\\') {
                                sc.forward_by(2);
                            }
                            sc.set_state(SCE_NIX_STRING_MULTILINE);
                            continue;
                        } else {
                            sc.forward_by(2);
                            sc.set_state(SCE_NIX_DEFAULT);
                            continue;
                        }
                    } else if sc.matches2(b'$', b'$') {
                        sc.forward();
                        continue;
                    }
                }

                _ => {}
            }

            if sc.state == SCE_NIX_DEFAULT {
                if sc.ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                    sc.set_state(SCE_NIX_COMMENTBLOCK);
                    sc.forward();
                    continue;
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_NIX_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_NIX_STRING);
                } else if sc.ch == i32::from(b'\'') && sc.ch_next == i32::from(b'\'') {
                    sc.set_state(SCE_NIX_STRING_MULTILINE);
                    sc.forward();
                    continue;
                } else if is_number_start(sc.ch, sc.ch_next) {
                    sc.set_state(SCE_NIX_NUMBER);
                } else if sc.ch == i32::from(b'<') {
                    sc.set_state(SCE_NIX_PATH);
                } else if (is_nix_identifier_start(sc.ch)
                    || crate::AnyOf!(sc.ch, i32::from(b'~'), i32::from(b'.'), i32::from(b'/')))
                    && is_path(&mut sc.styler, sc.current_pos as isize)
                {
                    sc.set_state(SCE_NIX_PATH);
                } else if is_nix_identifier_start(sc.ch) {
                    sc.set_state(SCE_NIX_IDENTIFIER);
                } else if is_a_graphic(sc.ch) && sc.ch != i32::from(b'$') {
                    sc.set_state(SCE_NIX_OPERATOR);
                    if !interpolating_stack.is_empty()
                        && crate::AnyOf!(sc.ch, i32::from(b'{'), i32::from(b'}'))
                    {
                        let current = interpolating_stack.last_mut().expect("checked non-empty");
                        if sc.ch == i32::from(b'{') {
                            current.brace_count += 1;
                        } else {
                            current.brace_count -= 1;
                            if current.brace_count == 0 {
                                let restore_state = current.state;
                                sc.change_state(SCE_NIX_OPERATOR_STRING);
                                sc.forward_set_state(restore_state);
                                interpolating_stack.pop();
                                continue;
                            }
                        }
                    }
                }
            }

            // string interpolations
            if crate::AnyOf!(
                sc.state,
                SCE_NIX_DEFAULT,
                SCE_NIX_STRING,
                SCE_NIX_STRING_MULTILINE,
                SCE_NIX_PATH
            ) {
                if sc.matches2(b'$', b'{') {
                    interpolating_stack.push(InterpolatingState {
                        state: sc.state,
                        brace_count: 1,
                    });
                    sc.set_state(SCE_NIX_OPERATOR_STRING);
                    sc.forward();
                }
            }

            if sc.at_line_end {
                let mut line_state = 0;
                if !interpolating_stack.is_empty() {
                    line_state |= NIX_LINE_STATE_MASK_INTERPOLATION;
                }
                sc.styler.set_line_state(sc.current_line, line_state);
            }

            sc.forward();
        }

        sc.complete();
    }

    /// `LexerNix::Fold`.
    fn fold_nix(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos.wrapping_add(length_doc as usize);
        let mut line_current = styler.get_line(start_pos as isize);
        let mut start_pos = start_pos;
        let mut init_style = init_style;
        while line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current) as usize;
            init_style = if start_pos > 0 {
                styler.style_index_at(start_pos as isize)
            } else {
                0
            };
            if !crate::AnyOf!(init_style, SCE_NIX_COMMENTBLOCK, SCE_NIX_STRING_MULTILINE) {
                break;
            }
        }
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }

        let mut level_next = level_current;
        let mut line_start_next = (styler.line_start(line_current + 1) as usize).min(end_pos);

        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = styler.style_index_at(start_pos as isize);
        let mut style = init_style;

        while start_pos < end_pos {
            let ch = ch_next;
            let style_prev = style;
            style = style_next;
            start_pos += 1;
            ch_next = styler.char_at(start_pos as isize);
            style_next = styler.style_index_at(start_pos as isize);

            match style {
                SCE_NIX_COMMENTBLOCK => {
                    if style != style_prev {
                        level_next += 1;
                    }
                    if style != style_next {
                        level_next -= 1;
                    }
                }

                SCE_NIX_STRING_MULTILINE => {
                    if style != style_prev
                        && !crate::AnyOf!(style_prev, SCE_NIX_ESCAPECHAR, SCE_NIX_OPERATOR_STRING)
                    {
                        level_next += 1;
                    }
                    if style != style_next
                        && !crate::AnyOf!(style_next, SCE_NIX_ESCAPECHAR, SCE_NIX_OPERATOR_STRING)
                    {
                        level_next -= 1;
                    }
                }

                SCE_NIX_OPERATOR | SCE_NIX_OPERATOR_STRING => {
                    if ch == b'{' || ch == b'[' || ch == b'(' {
                        level_next += 1;
                    } else if ch == b'}' || ch == b']' || ch == b')' {
                        level_next -= 1;
                    }
                }

                _ => {}
            }

            if start_pos == line_start_next {
                level_next = level_next.max(SC_FOLDLEVELBASE);

                let level_use = level_current;
                let mut lev = level_use | (level_next << 16);
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                styler.set_level(line_current, lev);

                line_current += 1;
                line_start_next = (styler.line_start(line_current + 1) as usize).min(end_pos);
                level_current = level_next;
            }
        }
    }
}

impl Lexer5 for LexerNix {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold_nix(start_pos, length_doc, init_style, doc);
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
        let word_list_n = match n {
            0 => Some(&mut self.keywords_primary),
            1 => Some(&mut self.keywords_secondary),
            2 => Some(&mut self.keywords_tertiary),
            3 => Some(&mut self.keywords_types),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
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

    fn named_styles(&mut self) -> i32 {
        NIX_LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < NIX_LEXICAL_CLASSES.len() {
            NIX_LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < NIX_LEXICAL_CLASSES.len() {
            NIX_LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < NIX_LEXICAL_CLASSES.len() {
            NIX_LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "nix".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_NIX
    }
}

/// Module descriptor for the `nix` lexer.
pub static LM_NIX: LexerModule = LexerModule {
    language: SCLEX_NIX,
    language_name: "nix",
    word_list_descriptions: Some(NIX_WORD_LISTS),
    lex_classes: NIX_LEXICAL_CLASSES,
    factory: || Box::new(LexerNix::new()),
};
