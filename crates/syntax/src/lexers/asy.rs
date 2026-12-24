//! Lexer for the Asymptote vector graphics language.
//!
//! Port of Lexilla's `lexers/LexASY.cxx`: two keyword lists, `/* */`
//! and `//` comments, strings and characters with escapes that flag
//! end-of-line errors, `#` line handling, generic line continuation,
//! and brace folding extended with `draw`/`pair`/`label` drawing-line
//! detection.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_space, is_alpha_numeric, is_ascii_char, isoperator};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ASY_WORD_LIST_DESC: &[&str] = &[
    "Primary keywords and identifiers",
    "Secondary keywords and identifiers",
];

/// `setWordStart(CharacterSet::setAlpha, "_", 0x80, true)`.
fn is_word_start_asy(ch: i32) -> bool {
    (is_ascii_char(ch)
        && (crate::character_set::is_upper_or_lower_case(ch) || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

/// `setWord(CharacterSet::setAlphaNum, "._", 0x80, true)`.
fn is_word_asy(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

/// `isASYidentifier`.
fn is_asy_identifier(ch: u8) -> bool {
    ch.is_ascii_lowercase() || ch.is_ascii_uppercase()
}

/// `ParseASYWord` — reads at most 100 identifier chars at `pos`.
fn parse_asy_word(styler: &mut LexAccessor<'_>, pos: isize) -> Vec<u8> {
    let mut length = 0usize;
    let mut ch = styler.safe_get_char_at(pos, b'\0');
    let mut word = Vec::new();
    while is_asy_identifier(ch) && length < 100 {
        word.push(ch);
        length += 1;
        ch = styler.safe_get_char_at(pos + length as isize, b'\0');
    }
    word
}

fn starts_with(word: &[u8], prefix: &str) -> bool {
    word.len() >= prefix.len() && &word[..prefix.len()] == prefix.as_bytes()
}

/// `IsASYDrawingLine`.
fn is_asy_drawing_line(line: isize, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;

    let mut startpos = pos;
    while startpos < eol_pos {
        let ch = styler.char_at(startpos);
        let buffer = parse_asy_word(styler, startpos);
        let drawcommands = starts_with(&buffer, "draw")
            || starts_with(&buffer, "pair")
            || starts_with(&buffer, "label");
        if !drawcommands && ch != b' ' {
            return false;
        } else if drawcommands {
            return true;
        }
        startpos += 1;
    }
    false
}

pub struct LexerAsy {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAsy {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAsy {
    pub fn new() -> Self {
        Self {
            keywords: (0..2).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseAsyDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut visible_chars = 0;

        while sc.more() {
            if sc.at_line_start {
                if sc.state == SCE_ASY_STRING {
                    sc.set_state(SCE_ASY_STRING);
                }
                visible_chars = 0;
            }

            if sc.ch == i32::from(b'\\') {
                if sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r') {
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        sc.forward();
                    }
                    sc.forward();
                    continue;
                }
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_ASY_OPERATOR {
                sc.set_state(SCE_ASY_DEFAULT);
            } else if sc.state == SCE_ASY_NUMBER {
                if !is_word_asy(sc.ch) {
                    sc.set_state(SCE_ASY_DEFAULT);
                }
            } else if sc.state == SCE_ASY_IDENTIFIER {
                if !is_word_asy(sc.ch) || (sc.ch == i32::from(b'.')) {
                    let s = sc.get_current_string(crate::style_context::Transform::Lower);
                    if self.keywords[0].in_list(&s) {
                        sc.change_state(SCE_ASY_WORD);
                    } else if self.keywords[1].in_list(&s) {
                        sc.change_state(SCE_ASY_WORD2);
                    }
                    sc.set_state(SCE_ASY_DEFAULT);
                }
            } else if sc.state == SCE_ASY_COMMENT {
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    sc.forward_set_state(SCE_ASY_DEFAULT);
                }
            } else if sc.state == SCE_ASY_COMMENTLINE {
                if sc.at_line_start {
                    sc.set_state(SCE_ASY_DEFAULT);
                }
            } else if sc.state == SCE_ASY_STRING {
                if sc.at_line_end {
                    sc.change_state(SCE_ASY_STRINGEOL);
                } else if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"')
                        || sc.ch_next == i32::from(b'\'')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_ASY_DEFAULT);
                }
            } else if sc.state == SCE_ASY_CHARACTER {
                if sc.at_line_end {
                    sc.change_state(SCE_ASY_STRINGEOL);
                } else if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"')
                        || sc.ch_next == i32::from(b'\'')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_ASY_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_ASY_DEFAULT {
                if is_word_start_asy(sc.ch) || (sc.ch == i32::from(b'@')) {
                    sc.set_state(SCE_ASY_IDENTIFIER);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_ASY_COMMENT);
                    sc.forward();
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_ASY_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_ASY_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_ASY_CHARACTER);
                } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                    loop {
                        sc.forward();
                        if !((sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_ASY_DEFAULT);
                    }
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_ASY_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldAsyDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        let mut styler = LexAccessor::new(doc);
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 0) != 0;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if fold_comment && style == SCE_ASY_COMMENT {
                if style_prev != SCE_ASY_COMMENT && (style_prev != SCE_ASY_COMMENTLINEDOC) {
                    level_next += 1;
                } else if style_next != SCE_ASY_COMMENT
                    && (style_next != SCE_ASY_COMMENTLINEDOC)
                    && !at_eol
                {
                    level_next -= 1;
                }
            }
            if style == SCE_ASY_OPERATOR {
                if ch == b'{' {
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }

            if at_eol && is_asy_drawing_line(line_current, &mut styler) {
                if line_current == 0 && is_asy_drawing_line(line_current + 1, &mut styler) {
                    level_next += 1;
                } else if line_current != 0
                    && !is_asy_drawing_line(line_current - 1, &mut styler)
                    && is_asy_drawing_line(line_current + 1, &mut styler)
                {
                    level_next += 1;
                } else if line_current != 0
                    && is_asy_drawing_line(line_current - 1, &mut styler)
                    && !is_asy_drawing_line(line_current + 1, &mut styler)
                {
                    level_next -= 1;
                }
            }

            if at_eol {
                let level_use = if fold_at_else {
                    level_min_current
                } else {
                    level_current
                };
                let mut lev = level_use | level_next << 16;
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
                level_min_current = level_current;
                visible_chars = 0;
            }
            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerAsy {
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
        crate::option_set::join_word_list_descriptions(ASY_WORD_LIST_DESC)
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
        "asy".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ASYMPTOTE
    }
}

/// Module descriptor for the `asy` lexer.
pub static LM_ASY: LexerModule = LexerModule {
    language: SCLEX_ASYMPTOTE,
    language_name: "asy",
    word_list_descriptions: Some(ASY_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerAsy::new()),
};
