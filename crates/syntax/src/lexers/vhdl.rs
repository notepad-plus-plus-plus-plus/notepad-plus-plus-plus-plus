//! Lexer for VHDL.
//!
//! Port of Lexilla's `lexers/LexVHDL.cxx`: keywords/operators/attributes/
//! functions/packages/types/user words across seven keyword slots, `--`
//! and `--!` comments, `/* */` block comments, strings with doubled-quote
//! escapes, character-literal vs tick disambiguation, extended
//! identifiers (`\name\`), and structure-based folding (architecture/
//! entity/process/function blocks, parentheses, comment blocks) with the
//! next-level encoded in the high 16 bits of each fold level.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, isoperator, isspacechar, make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPosition;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::join_word_list_descriptions;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const VHDL_WORD_LISTS: &[&str] = &[
    "Keywords",
    "Operators",
    "Attributes",
    "Standard Functions",
    "Standard Packages",
    "Standard Types",
    "User Words",
];

fn is_a_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_')
}

fn is_a_word_start(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

fn is_a_blank(ch: i32) -> bool {
    (ch == i32::from(b' ')) || (ch == 0x09) || (ch == 0x0b)
}

pub struct LexerVHDL {
    keywordlists: Vec<WordList>,
    props: crate::prop_set::PropSet,
}

impl Default for LexerVHDL {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerVHDL {
    pub fn new() -> Self {
        Self {
            keywordlists: (0..7).map(|_| WordList::new(false)).collect(),
            props: crate::prop_set::PropSet::new(),
        }
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if (n as usize) < self.keywordlists.len() && self.keywordlists[n as usize].set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        self.props.set(key, val);
        0
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut is_extended_id = false; // true when parsing an extended identifier

        while sc.more() {
            let mut advance = true;

            // Determine if the current state should terminate.
            if sc.state == SCE_VHDL_OPERATOR {
                sc.set_state(SCE_VHDL_DEFAULT);
            } else if sc.state == SCE_VHDL_NUMBER {
                if !is_a_word_char(sc.ch) && sc.ch != i32::from(b'#') {
                    sc.set_state(SCE_VHDL_DEFAULT);
                }
            } else if sc.state == SCE_VHDL_IDENTIFIER {
                if !is_extended_id && (!is_a_word_char(sc.ch) || sc.ch == i32::from(b'.')) {
                    let mut buf = [0u8; 100];
                    sc.get_current_lowered(&mut buf);
                    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    if self.keywordlists[0].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_KEYWORD);
                    } else if self.keywordlists[1].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_STDOPERATOR);
                    } else if self.keywordlists[2].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_ATTRIBUTE);
                    } else if self.keywordlists[3].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_STDFUNCTION);
                    } else if self.keywordlists[4].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_STDPACKAGE);
                    } else if self.keywordlists[5].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_STDTYPE);
                    } else if self.keywordlists[6].in_list(&buf[..len]) {
                        sc.change_state(SCE_VHDL_USERWORD);
                    }
                    sc.set_state(SCE_VHDL_DEFAULT);
                } else if is_extended_id && (sc.ch == i32::from(b'\\') || sc.at_line_end) {
                    // extended identifiers are terminated by backslash, check for end of line in case we have invalid syntax
                    is_extended_id = false;
                    sc.forward_set_state(SCE_VHDL_DEFAULT);
                    advance = false;
                }
            } else if sc.state == SCE_VHDL_COMMENT || sc.state == SCE_VHDL_COMMENTLINEBANG {
                if sc.at_line_end {
                    sc.set_state(SCE_VHDL_DEFAULT);
                }
            } else if sc.state == SCE_VHDL_STRING {
                if sc.ch == i32::from(b'"') {
                    advance = false;
                    sc.forward();
                    if sc.ch == i32::from(b'"') {
                        sc.forward();
                    } else {
                        sc.set_state(SCE_VHDL_DEFAULT);
                    }
                } else if sc.at_line_end {
                    advance = false;
                    sc.change_state(SCE_VHDL_STRINGEOL);
                    sc.forward_set_state(SCE_VHDL_DEFAULT);
                }
            } else if sc.state == SCE_VHDL_BLOCK_COMMENT {
                if sc.ch == i32::from(b'*') && sc.ch_next == i32::from(b'/') {
                    advance = false;
                    sc.forward();
                    sc.forward_set_state(SCE_VHDL_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_VHDL_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_VHDL_NUMBER);
                } else if is_a_word_start(sc.ch) {
                    sc.set_state(SCE_VHDL_IDENTIFIER);
                } else if sc.matches2(b'-', b'-') {
                    if sc.matches(b"--!") {
                        // Nice to have a different comment style
                        sc.set_state(SCE_VHDL_COMMENTLINEBANG);
                    } else {
                        sc.set_state(SCE_VHDL_COMMENT);
                    }
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_VHDL_BLOCK_COMMENT);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_VHDL_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    if sc.get_relative(2, 0) == i32::from(b'\'') {
                        if sc.ch_next != i32::from(b'(')
                            || sc.get_relative(4, 0) != i32::from(b'\'')
                        {
                            // Can only be a character literal
                            sc.set_state(SCE_VHDL_STRING);
                            sc.forward();
                            sc.forward();
                            sc.forward_set_state(SCE_VHDL_DEFAULT);
                            advance = false;
                        } // else can be a tick or a character literal, need more context, eg.: identifier'('x')
                    } // else can only be a tick
                } else if sc.ch == i32::from(b'\\') {
                    is_extended_id = true;
                    sc.set_state(SCE_VHDL_IDENTIFIER);
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_VHDL_OPERATOR);
                }
            }

            if advance {
                sc.forward();
            }
        }
        sc.complete();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        self.fold_no_box(start_pos, length, &mut styler);
    }

    // Folding the code
    fn fold_no_box(&mut self, start_pos: usize, length: isize, styler: &mut LexAccessor<'_>) {
        // Decided it would be smarter to have the lexer have all keywords included. Therefore I
        // don't check if the style for the keywords that I use to adjust the levels.
        let words = b"architecture begin block case component else elsif end entity for generate loop package process record then \
procedure protected function when units";
        let mut keywords = WordList::new(false);
        keywords.set(words, false);

        let fold_comment = self.props.get_int("fold.comment", 1) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 1) != 0;
        let fold_at_begin = self.props.get_int("fold.at.Begin", 1) != 0;
        let fold_at_parenthese = self.props.get_int("fold.at.Parenthese", 1) != 0;

        let mut visible_chars = 0;
        let end_pos: SciPosition = start_pos as SciPosition + length;

        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current_else = level_current; // Used for folding at 'else'
        let mut level_min_current_begin = level_current; // Used for folding at 'begin'
        let mut level_next = level_current;

        let mut last_start: SciPosition = 0;
        let mut prev_word: Vec<u8> = Vec::new();

        // Find prev word
        // The logic for going up or down a level depends on a the previous keyword
        // This code could be cleaned up.
        let mut end: SciPosition = 0;
        let start_pos_i = start_pos as SciPosition;
        let mut j = start_pos_i;
        while j > 0 {
            let ch = styler.safe_get_char_at(j, 0);
            let ch_prev = styler.safe_get_char_at(j - 1, 0);
            let style = styler.style_at(j);
            let style_prev = styler.style_at(j - 1);
            if (!is_comment_style(i32::from(style))) && (style_prev != SCE_VHDL_STRING as u8) {
                if is_a_word_char(i32::from(ch_prev)) && !is_a_word_char(i32::from(ch)) {
                    end = j - 1;
                }
            }
            if (!is_comment_style(i32::from(style))) && (style != SCE_VHDL_STRING as u8) {
                if !is_a_word_char(i32::from(ch_prev))
                    && is_a_word_start(i32::from(ch))
                    && (end != 0)
                {
                    let mut s = Vec::new();
                    let mut k = 0usize;
                    while (k < 31) && (k < (end - j + 1) as usize) {
                        s.push(make_lower_case_byte(styler.char_at(j + k as SciPosition)));
                        k += 1;
                    }
                    if keywords.in_list(&s) {
                        prev_word = s;
                        break;
                    }
                }
            }
            j -= 1;
        }
        j += prev_word.len() as SciPosition;
        while j < end_pos {
            let ch = styler.safe_get_char_at(j, 0);
            let style = styler.style_at(j);
            if (!is_comment_style(i32::from(style))) && (style != SCE_VHDL_STRING as u8) {
                if (ch == b';') && (prev_word == b"end") {
                    prev_word = b";".to_vec();
                }
            }
            j += 1;
        }

        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut ch_prev = 0u8;
        let mut style_next = styler.style_at(start_pos as SciPosition);

        let mut i = start_pos_i;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            ch_prev = styler.safe_get_char_at(i - 1, 0);
            let mut ch_next_non_blank = ch_next;
            let mut l = i + 1;
            while is_a_blank(i32::from(ch_next_non_blank)) && l < end_pos {
                l += 1;
                ch_next_non_blank = styler.safe_get_char_at(l, 0);
            }
            let style = style_next;
            style_next = styler.style_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if fold_comment && at_eol {
                if is_comment_line(line_current, styler) {
                    if !is_comment_line(line_current - 1, styler)
                        && is_comment_line(line_current + 1, styler)
                    {
                        level_next += 1;
                    } else if is_comment_line(line_current - 1, styler)
                        && !is_comment_line(line_current + 1, styler)
                    {
                        level_next -= 1;
                    }
                } else if is_comment_block_start(line_current, styler)
                    && !is_comment_block_end(line_current, styler)
                {
                    level_next += 1;
                } else if is_comment_block_end(line_current, styler)
                    && !is_comment_block_start(line_current, styler)
                {
                    level_next -= 1;
                }
            }

            if (style == SCE_VHDL_OPERATOR as u8) && fold_at_parenthese {
                if ch == b'(' {
                    level_next += 1;
                } else if ch == b')' {
                    level_next -= 1;
                }
            }

            if (!is_comment_style(i32::from(style))) && (style != SCE_VHDL_STRING as u8) {
                if (ch == b';') && (prev_word == b"end") {
                    prev_word = b";".to_vec();
                }

                if !is_a_word_char(i32::from(ch_prev)) && is_a_word_start(i32::from(ch)) {
                    last_start = i;
                }

                if is_a_word_char(i32::from(ch)) && !is_a_word_char(i32::from(ch_next)) {
                    let mut s = Vec::new();
                    let mut k = 0usize;
                    while (k < 31) && (k < (i - last_start + 1) as usize) {
                        s.push(make_lower_case_byte(
                            styler.char_at(last_start + k as SciPosition),
                        ));
                        k += 1;
                    }
                    if keywords.in_list(&s) {
                        if s == b"architecture"
                            || s == b"case"
                            || s == b"block"
                            || s == b"loop"
                            || s == b"package"
                            || s == b"process"
                            || s == b"protected"
                            || s == b"record"
                            || s == b"then"
                            || s == b"units"
                        {
                            if prev_word != b"end" {
                                if level_min_current_else > level_next {
                                    level_min_current_else = level_next;
                                }
                                level_next += 1;
                            }
                        } else if s == b"generate" {
                            if prev_word != b"end"
                                && prev_word != b"else" // vhdl08 else generate
                                && prev_word != b"case"
                            // vhdl08 case generate
                            {
                                if level_min_current_else > level_next {
                                    level_min_current_else = level_next;
                                }
                                level_next += 1;
                            }
                        } else if s == b"component" || s == b"entity" || s == b"configuration" {
                            if prev_word != b"end" {
                                // check for instantiated unit by backward searching for the colon.
                                let mut pos = last_start;
                                let mut ch_at_pos = 0u8;
                                let mut style_at_pos;
                                loop {
                                    // skip white spaces
                                    if pos == 0 {
                                        break;
                                    }
                                    pos -= 1;
                                    style_at_pos = styler.style_at(pos);
                                    ch_at_pos = styler.safe_get_char_at(pos, 0);
                                    if !(pos != 0
                                        && (ch_at_pos == b' '
                                            || ch_at_pos == b'\t'
                                            || ch_at_pos == b'\n'
                                            || ch_at_pos == b'\r'
                                            || is_comment_style(i32::from(style_at_pos))))
                                    {
                                        break;
                                    }
                                }

                                // check for a colon (':') before the instantiated units "entity", "component" or "configuration". Don't fold thereafter.
                                if ch_at_pos != b':' {
                                    if level_min_current_else > level_next {
                                        level_min_current_else = level_next;
                                    }
                                    level_next += 1;
                                }
                            }
                        } else if s == b"procedure" || s == b"function" {
                            if prev_word != b"end" {
                                // check for "end procedure" etc.
                                // This code checks to see if the procedure / function is a definition within a "package"
                                // rather than the actual code in the body.
                                let mut bracket_level = 0;
                                let mut pos = i + 1;
                                while pos < styler.length() {
                                    let style_at_pos = styler.style_at(pos);
                                    let ch_at_pos = styler.safe_get_char_at(pos, 0);
                                    if ch_at_pos == b'(' {
                                        bracket_level += 1;
                                    }
                                    if ch_at_pos == b')' {
                                        bracket_level -= 1;
                                    }
                                    if (bracket_level == 0)
                                        && (!is_comment_style(i32::from(style_at_pos)))
                                        && (style_at_pos != SCE_VHDL_STRING as u8)
                                        && !is_a_word_char(i32::from(
                                            styler.safe_get_char_at(pos - 1, 0),
                                        ))
                                        && ((ch_at_pos | b' ') == b'i')
                                        && ((styler.safe_get_char_at(pos + 1, 0) | b' ') == b's')
                                        && !is_a_word_char(i32::from(
                                            styler.safe_get_char_at(pos + 2, 0),
                                        ))
                                    {
                                        if level_min_current_else > level_next {
                                            level_min_current_else = level_next;
                                        }
                                        level_next += 1;
                                        break;
                                    }
                                    if (bracket_level == 0) && (ch_at_pos == b';') {
                                        break;
                                    }
                                    pos += 1;
                                }
                            }
                        } else if s == b"end" {
                            level_next -= 1;
                        } else if s == b"elsif" {
                            // elsif is followed by then or generate so folding occurs correctly
                            level_next -= 1;
                        } else if s == b"else" {
                            if prev_word != b"when" {
                                // ignore a <= x when y else z;
                                level_min_current_else = level_next - 1; // VHDL else is all on its own so just dec. the min level
                            }
                        } else if (s == b"begin" && prev_word == b"architecture")
                            || (s == b"begin" && prev_word == b"function")
                            || (s == b"begin" && prev_word == b"procedure")
                            || (s == b"begin" && prev_word == b"generate")
                        {
                            level_min_current_begin = level_next - 1;
                        }
                        prev_word = s;
                    }
                }
            }
            if at_eol {
                let mut level_use = level_current;

                if fold_at_else && (level_min_current_else < level_use) {
                    level_use = level_min_current_else;
                }
                if fold_at_begin && (level_min_current_begin < level_use) {
                    level_use = level_min_current_begin;
                }
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }

                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_current = level_next;
                level_min_current_else = level_current;
                level_min_current_begin = level_current;
                visible_chars = 0;
            }

            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        let _ = ch_prev;
    }
}

fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        let ch_next = styler.char_at(i + 1);
        if (ch == b'-') && (ch_next == b'-') {
            return true;
        } else if ch != b' ' && ch != b'\t' {
            return false;
        }
    }
    false
}

fn is_comment_block_start(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        let ch_next = styler.char_at(i + 1);
        let style = styler.style_at(i);
        if (style == SCE_VHDL_BLOCK_COMMENT as u8) && (ch == b'/') && (ch_next == b'*') {
            return true;
        }
    }
    false
}

fn is_comment_block_end(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        let ch_next = styler.char_at(i + 1);
        let style = styler.style_at(i);
        if (style == SCE_VHDL_BLOCK_COMMENT as u8) && (ch == b'*') && (ch_next == b'/') {
            return true;
        }
    }
    false
}

fn is_comment_style(style: i32) -> bool {
    style == SCE_VHDL_BLOCK_COMMENT
        || style == SCE_VHDL_COMMENT
        || style == SCE_VHDL_COMMENTLINEBANG
}

impl Lexer5 for LexerVHDL {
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
        self.property_set(key, val)
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        join_word_list_descriptions(VHDL_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        self.word_list_set(n, wl)
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.colourise(start_pos, length_doc, init_style, doc)
    }

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, _init_style, doc)
    }

    fn get_name(&mut self) -> String {
        "vhdl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_VHDL
    }
}

/// Module descriptor for the `vhdl` lexer.
pub static LM_VHDL: LexerModule = LexerModule {
    language: SCLEX_VHDL,
    language_name: "vhdl",
    word_list_descriptions: Some(VHDL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerVHDL::new()),
};
