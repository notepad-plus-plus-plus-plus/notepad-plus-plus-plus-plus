//! Lexers for Eiffel, with its two folding schemes.
//!
//! Port of Lexilla's `lexers/LexEiffel.cxx`: `eiffel` folds by indentation
//! (using the blank-line lookahead), `eiffelkw` folds on the class/feature
//! keywords (`check debug deferred do from if inspect once class end`,
//! with the `deferred` class suppression rule). The colouriser is shared:
//! `--` comments, strings with `%` escapes, character literals with the
//! end-of-line error transition, loose numbers (`.5` and digits), and a
//! broad operator set including `! @ ?`.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_alpha_numeric, is_ascii_char, isspacechar, iswordchar};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPosition;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const EIFFEL_WORD_LIST_DESC: &[&str] = &["Keywords"];

/// `isEiffelOperator` ('.' is listed even though it also makes up numbers,
/// matching upstream).
fn is_eiffel_operator(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'\\'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'='),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'~'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b';'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'.'),
        i32::from(b'^'),
        i32::from(b'%'),
        i32::from(b':'),
        i32::from(b'!'),
        i32::from(b'@'),
        i32::from(b'?')
    )
}

/// `IsAWordChar`.
fn is_a_word_char_eiffel(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsAWordStart`.
fn is_a_word_start_eiffel(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsEiffelComment`.
fn is_eiffel_comment(styler: &mut LexAccessor<'_>, pos: SciPosition, len: SciPosition) -> bool {
    len > 1 && styler.char_at(pos) == b'-' && styler.char_at(pos + 1) == b'-'
}

pub struct LexerEiffel {
    keywords: WordList,
    fold_by_keywords: bool,
    name: &'static str,
    identifier: i32,
    props: PropSet,
}

impl LexerEiffel {
    fn new(fold_by_keywords: bool, name: &'static str, identifier: i32) -> Self {
        Self {
            props: PropSet::new(),
            keywords: WordList::new(false),
            fold_by_keywords,
            name,
            identifier,
        }
    }

    /// `ColouriseEiffelDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.state == SCE_EIFFEL_STRINGEOL {
                if sc.ch != i32::from(b'\r') && sc.ch != i32::from(b'\n') {
                    sc.set_state(SCE_EIFFEL_DEFAULT);
                }
            } else if sc.state == SCE_EIFFEL_OPERATOR {
                sc.set_state(SCE_EIFFEL_DEFAULT);
            } else if sc.state == SCE_EIFFEL_WORD {
                if !is_a_word_char_eiffel(sc.ch) {
                    let mut s = [0u8; 100];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    if !self.keywords.in_list(&s[..len]) {
                        sc.change_state(SCE_EIFFEL_IDENTIFIER);
                    }
                    sc.set_state(SCE_EIFFEL_DEFAULT);
                }
            } else if sc.state == SCE_EIFFEL_NUMBER {
                if !is_a_word_char_eiffel(sc.ch) {
                    sc.set_state(SCE_EIFFEL_DEFAULT);
                }
            } else if sc.state == SCE_EIFFEL_COMMENTLINE {
                if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_EIFFEL_DEFAULT);
                }
            } else if sc.state == SCE_EIFFEL_STRING {
                if sc.ch == i32::from(b'%') {
                    sc.forward();
                } else if sc.ch == i32::from(b'"') {
                    sc.forward();
                    sc.set_state(SCE_EIFFEL_DEFAULT);
                }
            } else if sc.state == SCE_EIFFEL_CHARACTER {
                if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_EIFFEL_STRINGEOL);
                } else if sc.ch == i32::from(b'%') {
                    sc.forward();
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward();
                    sc.set_state(SCE_EIFFEL_DEFAULT);
                }
            }

            if sc.state == SCE_EIFFEL_DEFAULT {
                if sc.ch == i32::from(b'-') && sc.ch_next == i32::from(b'-') {
                    sc.set_state(SCE_EIFFEL_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_EIFFEL_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_EIFFEL_CHARACTER);
                } else if is_a_digit(sc.ch) || sc.ch == i32::from(b'.') {
                    sc.set_state(SCE_EIFFEL_NUMBER);
                } else if is_a_word_start_eiffel(sc.ch) {
                    sc.set_state(SCE_EIFFEL_WORD);
                } else if is_eiffel_operator(sc.ch) {
                    sc.set_state(SCE_EIFFEL_OPERATOR);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldEiffelDocIndent`.
    fn fold_indent(&mut self, start_pos_in: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos_in as isize + length;

        // Backtrack to previous line in case need to fix its fold status
        let mut line_current = styler.get_line(start_pos_in as isize);
        let mut start_pos = start_pos_in as isize;
        if start_pos > 0 && line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
        }
        let mut space_flags = 0;
        let mut indent_current =
            styler.indent_amount(line_current, &mut space_flags, Some(&is_eiffel_comment));
        let mut ch_next = styler.char_at(start_pos);
        for i in start_pos..length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' || i == length_doc {
                let mut lev = indent_current;
                let indent_next = styler.indent_amount(
                    line_current + 1,
                    &mut space_flags,
                    Some(&is_eiffel_comment),
                );
                if indent_current & SC_FOLDLEVELWHITEFLAG == 0 {
                    // Only non whitespace lines can be headers
                    if (indent_current & SC_FOLDLEVELNUMBERMASK)
                        < (indent_next & SC_FOLDLEVELNUMBERMASK)
                    {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    } else if indent_next & SC_FOLDLEVELWHITEFLAG != 0 {
                        // Line after is blank so check the next - maybe should continue further?
                        let mut space_flags2 = 0;
                        let indent_next2 = styler.indent_amount(
                            line_current + 2,
                            &mut space_flags2,
                            Some(&is_eiffel_comment),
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
        }
        styler.flush();
    }

    /// `FoldEiffelDocKeyWords`.
    fn fold_keywords(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_prev = 0;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        // lastDeferred should be determined by looking back to last keyword
        // in case the "deferred" is on a line before "class"
        let mut last_deferred = false;
        for i in start_pos as isize..length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if style_prev != SCE_EIFFEL_WORD && style == SCE_EIFFEL_WORD {
                let mut s = [0u8; 20];
                let mut j = 0usize;
                while j < s.len() - 1 && iswordchar(i32::from(styler.char_at(i + j as isize))) {
                    s[j] = styler.char_at(i + j as isize);
                    j += 1;
                }
                s[j] = 0;
                let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                let word = String::from_utf8_lossy(&s[..len]).into_owned();

                if word == "check"
                    || word == "debug"
                    || word == "deferred"
                    || word == "do"
                    || word == "from"
                    || word == "if"
                    || word == "inspect"
                    || word == "once"
                {
                    level_current += 1;
                }
                if !last_deferred && word == "class" {
                    level_current += 1;
                }
                if word == "end" {
                    level_current -= 1;
                }
                last_deferred = word == "deferred";
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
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
            style_prev = style;
        }
        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerEiffel {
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
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(EIFFEL_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        if n == 0 {
            if self.keywords.set(wl, false) { 0 } else { -1 }
        } else {
            -1
        }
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
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc, start_pos, length_doc, init_style,
        );

        if self.fold_by_keywords {
            self.fold_keywords(start_pos, length_doc, init_style, doc);
        } else {
            self.fold_indent(start_pos, length_doc, doc);
        }
    }

    fn get_name(&mut self) -> String {
        self.name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }
}

/// Module descriptor for the `eiffel` lexer (indentation folding).
pub static LM_EIFFEL: LexerModule = LexerModule {
    language: SCLEX_EIFFEL,
    language_name: "eiffel",
    word_list_descriptions: Some(EIFFEL_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerEiffel::new(false, "eiffel", SCLEX_EIFFEL)),
};

/// Module descriptor for the `eiffelkw` lexer (keyword folding).
pub static LM_EIFFELKW: LexerModule = LexerModule {
    language: SCLEX_EIFFELKW,
    language_name: "eiffelkw",
    word_list_descriptions: Some(EIFFEL_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerEiffel::new(true, "eiffelkw", SCLEX_EIFFELKW)),
};
