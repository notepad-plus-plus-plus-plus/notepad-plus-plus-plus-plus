//! Lexer for Scriptol.
//!
//! Port of Lexilla's `lexers/LexScriptol.cxx`: backtick line comments and
//! `` `` `` persistent comments, `//` C-style and `/* */` block comments,
//! single/double quoted strings with backslash escapes and `'''`/`"""`
//! triples, dotted identifiers styled with operator dots, `class`-prefix
//! class names, and indentation folding that treats comment leaders as
//! whitespace.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, isoperator, iswordchar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the module
/// declares no descriptions but the colouriser reads list 0.
const NUM_SCRIPTOL_WORD_LISTS: usize = 9;

pub struct LexerScriptol {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerScriptol {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerScriptol {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_SCRIPTOL_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ClassifyWordSol`.
    fn classify_word_sol(
        &mut self,
        styler: &mut LexAccessor<'_>,
        start: SciPosition,
        end: SciPosition,
        prev_word: &mut String,
    ) {
        let mut s = [0u8; 100];
        let word_is_number = is_a_digit(i32::from(styler.char_at(start)));
        for i in 0..=(end - start).min(29) {
            s[i as usize] = styler.char_at(start + i);
            s[(i + 1) as usize] = 0;
        }
        let len = s.iter().position(|&b| b == 0).unwrap_or(100);
        let word = &s[..len];
        let mut ch_attr = SCE_SCRIPTOL_IDENTIFIER;
        if prev_word == "class" {
            ch_attr = SCE_SCRIPTOL_CLASSNAME;
        } else if word_is_number {
            ch_attr = SCE_SCRIPTOL_NUMBER;
        } else if self.keywords[0].in_list(word) {
            ch_attr = SCE_SCRIPTOL_KEYWORD;
        } else {
            // test dotted idents
            for i in 0..=(end - start) {
                if styler.char_at(start + i) == b'.' {
                    styler.colour_to((start + i - 1) as usize, ch_attr);
                    styler.colour_to((start + i) as usize, SCE_SCRIPTOL_OPERATOR);
                }
            }
        }
        styler.colour_to(end as usize, ch_attr);
        *prev_word = String::from_utf8_lossy(word).into_owned();
    }

    /// `ColouriseSolDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos as isize + length;
        let mut string_type = b'"';

        let mut start_pos = start_pos as isize;
        let mut init_style = init_style;
        if start_pos > 0 {
            let line_current = styler.get_line(start_pos);
            if line_current > 0 {
                start_pos = styler.line_start(line_current - 1);
                if start_pos == 0 {
                    init_style = SCE_SCRIPTOL_DEFAULT;
                } else {
                    init_style = i32::from(styler.style_at(start_pos - 1));
                }
            }
        }

        styler.start_at(start_pos as usize);

        let mut prev_word = String::new();
        if length == 0 {
            return;
        }

        let mut state = init_style & 31;

        let mut ch_prev = b' ';
        let mut ch_prev2 = b' ';
        let mut ch_next = styler.char_at(start_pos);
        styler.start_segment(start_pos as usize);
        let mut i = start_pos;
        while i < length_doc {
            let mut ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            // `i == lengthDoc` in the reference is dead inside this loop.
            if (ch == b'\r' && ch_next != b'\n') || (ch == b'\n') {
                if (state == SCE_SCRIPTOL_DEFAULT)
                    || (state == SCE_SCRIPTOL_TRIPLE)
                    || (state == SCE_SCRIPTOL_COMMENTBLOCK)
                {
                    styler.colour_to(i as usize, state);
                }
            }

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b' ');
                ch_prev = b' ';
                ch_prev2 = b' ';
                i += 1;
                continue;
            }

            if state == SCE_SCRIPTOL_STRINGEOL {
                if ch != b'\r' && ch != b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_SCRIPTOL_DEFAULT;
                }
            }

            if state == SCE_SCRIPTOL_DEFAULT {
                if is_sol_word_start(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_SCRIPTOL_KEYWORD;
                } else if ch == b'`' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_SCRIPTOL_COMMENTLINE;
                } else if ch == b'/' {
                    styler.colour_to((i - 1) as usize, state);
                    if ch_next == b'/' {
                        state = SCE_SCRIPTOL_CSTYLE;
                    }
                    if ch_next == b'*' {
                        state = SCE_SCRIPTOL_COMMENTBLOCK;
                    }
                } else if is_sol_string_start(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    let (new_state, next_index) = get_sol_string_state(&mut styler, i);
                    state = new_state;
                    if state == SCE_SCRIPTOL_STRING {
                        string_type = ch;
                    }
                    if next_index != i + 1 {
                        i = next_index - 1;
                        ch = b' ';
                        ch_prev = b' ';
                        ch_next = styler.safe_get_char_at(i + 1, b' ');
                    }
                } else if isoperator(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_SCRIPTOL_OPERATOR);
                }
            } else if state == SCE_SCRIPTOL_KEYWORD {
                if !iswordchar(i32::from(ch)) {
                    let seg_start = styler.get_start_segment() as isize;
                    self.classify_word_sol(&mut styler, seg_start, i - 1, &mut prev_word);
                    state = SCE_SCRIPTOL_DEFAULT;
                    if ch == b'`' {
                        state = if ch_next == b'`' {
                            SCE_SCRIPTOL_PERSISTENT
                        } else {
                            SCE_SCRIPTOL_COMMENTLINE
                        };
                    } else if is_sol_string_start(i32::from(ch)) {
                        styler.colour_to((i - 1) as usize, state);
                        let (new_state, next_index) = get_sol_string_state(&mut styler, i);
                        state = new_state;
                        if next_index != i + 1 {
                            i = next_index - 1;
                            ch = b' ';
                            ch_prev = b' ';
                            ch_next = styler.safe_get_char_at(i + 1, b' ');
                        }
                    } else if isoperator(i32::from(ch)) {
                        styler.colour_to(i as usize, SCE_SCRIPTOL_OPERATOR);
                    }
                }
            } else {
                if state == SCE_SCRIPTOL_COMMENTLINE
                    || state == SCE_SCRIPTOL_PERSISTENT
                    || state == SCE_SCRIPTOL_CSTYLE
                {
                    if ch == b'\r' || ch == b'\n' {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_SCRIPTOL_DEFAULT;
                    }
                } else if state == SCE_SCRIPTOL_COMMENTBLOCK {
                    if ch_prev == b'*' && ch == b'/' {
                        styler.colour_to(i as usize, state);
                        state = SCE_SCRIPTOL_DEFAULT;
                    }
                } else if (state == SCE_SCRIPTOL_STRING) || (state == SCE_SCRIPTOL_CHARACTER) {
                    if (ch == b'\r' || ch == b'\n') && (ch_prev != b'\\') {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_SCRIPTOL_STRINGEOL;
                    } else if ch == b'\\' {
                        if ch_next == b'"' || ch_next == b'\'' || ch_next == b'\\' {
                            i += 1;
                            ch = ch_next;
                            ch_next = styler.safe_get_char_at(i + 1, b' ');
                        }
                    } else if (ch == b'"') || (ch == b'\'') {
                        // must match the entered quote type
                        if ch == string_type {
                            styler.colour_to(i as usize, state);
                            state = SCE_SCRIPTOL_DEFAULT;
                        }
                    }
                } else if state == SCE_SCRIPTOL_TRIPLE {
                    if (ch == b'\'' && ch_prev == b'\'' && ch_prev2 == b'\'')
                        || (ch == b'"' && ch_prev == b'"' && ch_prev2 == b'"')
                    {
                        styler.colour_to(i as usize, state);
                        state = SCE_SCRIPTOL_DEFAULT;
                    }
                }
            }
            ch_prev2 = ch_prev;
            ch_prev = ch;
            i += 1;
        }
        if state == SCE_SCRIPTOL_KEYWORD {
            let seg_start = styler.get_start_segment() as isize;
            self.classify_word_sol(&mut styler, seg_start, length_doc - 1, &mut prev_word);
        } else {
            styler.colour_to((length_doc - 1) as usize, state);
        }
        styler.flush();
    }

    /// `FoldSolDoc`.
    fn fold_sol(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos as isize + length;

        let mut line_current = styler.get_line(start_pos as isize);
        let mut start_pos = start_pos as isize;
        let mut init_style = init_style;
        if start_pos > 0 {
            if line_current > 0 {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
                if start_pos == 0 {
                    init_style = SCE_SCRIPTOL_DEFAULT;
                } else {
                    init_style = i32::from(styler.style_at(start_pos - 1));
                }
            }
        }
        let state = init_style & 31;
        let mut space_flags = 0;
        let mut indent_current =
            styler.indent_amount(line_current, &mut space_flags, Some(&is_sol_comment));
        if state == SCE_SCRIPTOL_TRIPLE {
            indent_current |= SC_FOLDLEVELWHITEFLAG;
        }
        let mut ch_next = styler.char_at(start_pos);
        let mut i = start_pos;
        while i < length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style = i32::from(styler.style_at(i)) & 31;

            // `i == lengthDoc` in the reference is dead inside this loop.
            if (ch == b'\r' && ch_next != b'\n') || (ch == b'\n') || (i == length_doc) {
                let mut lev = indent_current;
                let mut indent_next =
                    styler.indent_amount(line_current + 1, &mut space_flags, Some(&is_sol_comment));
                if style == SCE_SCRIPTOL_TRIPLE {
                    indent_next |= SC_FOLDLEVELWHITEFLAG;
                }
                if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                    // Only non whitespace lines can be headers
                    if (indent_current & SC_FOLDLEVELNUMBERMASK)
                        < (indent_next & SC_FOLDLEVELNUMBERMASK)
                    {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    } else if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                        // Line after is blank so check the next - maybe should
                        // continue further?
                        let mut space_flags2 = 0;
                        let indent_next2 = styler.indent_amount(
                            line_current + 2,
                            &mut space_flags2,
                            Some(&is_sol_comment),
                        );
                        if (indent_current & SC_FOLDLEVELNUMBERMASK)
                            < (indent_next2 & SC_FOLDLEVELNUMBERMASK)
                        {
                            lev |= SC_FOLDLEVELHEADERFLAG;
                        }
                    }
                }
                indent_current = indent_next;
                styler.set_level(line_current, lev);
                line_current += 1;
            }
            i += 1;
        }
    }
}

/// `IsSolComment`.
fn is_sol_comment(styler: &mut LexAccessor<'_>, pos: SciPosition, len: SciPosition) -> bool {
    if len > 0 {
        let c = styler.char_at(pos);
        if c == b'`' {
            return true;
        }
        if len > 1 {
            if c == b'/' {
                let c = styler.char_at(pos + 1);
                if c == b'/' {
                    return true;
                }
                if c == b'*' {
                    return true;
                }
            }
        }
    }
    false
}

/// `IsSolStringStart`.
fn is_sol_string_start(ch: i32) -> bool {
    ch == i32::from(b'\'') || ch == i32::from(b'"')
}

/// `IsSolWordStart`.
fn is_sol_word_start(ch: i32) -> bool {
    iswordchar(ch) && !is_sol_string_start(ch)
}

/// `GetSolStringState`: returns the new state and `nextIndex`.
fn get_sol_string_state(styler: &mut LexAccessor<'_>, i: SciPosition) -> (i32, SciPosition) {
    let ch = styler.safe_get_char_at(i, b' ');
    let ch_next = styler.safe_get_char_at(i + 1, b' ');

    if ch != b'"' && ch != b'\'' {
        return (SCE_SCRIPTOL_DEFAULT, i + 1);
    }
    // ch is either single or double quotes in string
    if ch == ch_next && ch == styler.safe_get_char_at(i + 2, b' ') {
        if ch == b'"' {
            return (SCE_SCRIPTOL_TRIPLE, i + 3);
        }
        if ch == b'\'' {
            return (SCE_SCRIPTOL_TRIPLE, i + 3);
        }
    }
    (SCE_SCRIPTOL_STRING, i + 1)
}

impl Lexer5 for LexerScriptol {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc, start_pos, length_doc, init_style,
        );

        self.fold_sol(start_pos, length_doc, init_style, doc);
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
        // The reference module declares no word list descriptions.
        String::new()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_SCRIPTOL_WORD_LISTS {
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
        "scriptol".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SCRIPTOL
    }
}

/// Module descriptor for the `scriptol` lexer.
pub static LM_SCRIPTOL: LexerModule = LexerModule {
    language: SCLEX_SCRIPTOL,
    language_name: "scriptol",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerScriptol::new()),
};
