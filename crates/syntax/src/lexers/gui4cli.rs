//! Lexer for Gui4Cli.
//!
//! Port of Lexilla's `lexers/LexGui4Cli.cxx`: first-word colouring
//! per command line (keyword lists for globals/attributes/controls/
//! commands/events against capitalised words), `//` and `/* */`
//! comments, strings with quote-kind tracking, `;` as the end of
//! command line, `\\` escapes that also apply inside strings, and
//! folding at event/global lines.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{is_alpha_numeric, is_ascii_char, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const GUI4CLI_WORD_LISTS: &[&str] = &["Globals", "Events", "Attributes", "Control", "Commands"];

/// `IsAWordChar`.
fn is_a_word_char_gc(ch: i32) -> bool {
    is_ascii_char(ch)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'_')
            || ch == i32::from(b'\\'))
}

/// `isGCOperator`.
fn is_gc_operator(ch: i32) -> bool {
    if is_alpha_numeric(ch) {
        return false;
    }
    // '.' left out as it is used to make up numbers
    crate::AnyOf!(
        ch,
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'='),
        i32::from(b'%'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b';'),
        i32::from(b':')
    )
}

fn is_space_gc(x: i32) -> bool {
    (x == i32::from(b' ')) || (x == i32::from(b'\t'))
}

fn is_nl(x: i32) -> bool {
    (x == i32::from(b'\n')) || (x == i32::from(b'\r'))
}

fn is_space_or_nl(x: i32) -> bool {
    is_space_gc(x) || is_nl(x)
}

const BUFFSIZE: usize = 500;

/// `colorFirstWord` — classify the first word of a command line.
fn color_first_word(sc: &mut StyleContext<'_>, keywords: &[WordList]) {
    let mut c = 0usize;
    while sc.more() && is_space_or_nl(sc.ch) {
        sc.forward();
    }
    sc.styler
        .colour_to((sc.current_pos as isize - 1) as usize, sc.state);

    if !is_a_word_char_gc(sc.ch) {
        // comment, marker, etc..
        return;
    }

    let mut buff = [0u8; BUFFSIZE + 1];
    while sc.more() && !is_space_or_nl(sc.ch) && (c < BUFFSIZE - 1) && !is_gc_operator(sc.ch) {
        buff[c] = sc.ch as u8;
        c += 1;
        sc.forward();
    }
    let word: Vec<u8> = buff[..c].iter().map(|b| b.to_ascii_uppercase()).collect();

    let k_global = &keywords[0];
    let k_event = &keywords[1];
    let k_attribute = &keywords[2];
    let k_control = &keywords[3];
    let k_command = &keywords[4];
    let mut state = 0;
    if k_global.in_list(&word) {
        state = SCE_GC_GLOBAL;
    } else if k_attribute.in_list(&word) {
        state = SCE_GC_ATTRIBUTE;
    } else if k_control.in_list(&word) {
        state = SCE_GC_CONTROL;
    } else if k_command.in_list(&word) {
        state = SCE_GC_COMMAND;
    } else if k_event.in_list(&word) {
        state = SCE_GC_EVENT;
    }

    if state != 0 {
        sc.change_state(state);
        sc.styler
            .colour_to((sc.current_pos as isize - 1) as usize, sc.state);
        sc.change_state(SCE_GC_DEFAULT);
    } else {
        sc.change_state(SCE_GC_DEFAULT);
        sc.styler
            .colour_to((sc.current_pos as isize - 1) as usize, sc.state);
    }
}

pub struct LexerGui4Cli {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerGui4Cli {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerGui4Cli {
    pub fn new() -> Self {
        Self {
            keywords: (0..5).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseGui4CliDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let mut quotestart = 0i32;
        let mut oldstate;
        styler.start_segment(start_pos);
        let mut noforward;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        if sc.state != SCE_GC_COMMENTBLOCK {
            // colorize 1st word..
            color_first_word(&mut sc, &self.keywords);
        }

        while sc.more() {
            noforward = false;

            match sc.ch {
                ch if ch == i32::from(b'/') => {
                    if sc.state == SCE_GC_COMMENTBLOCK || sc.state == SCE_GC_STRING {
                        // nothing
                    } else if sc.ch_next == i32::from(b'/') {
                        // line comment
                        sc.set_state(SCE_GC_COMMENTLINE);
                        sc.forward();
                        sc.styler.colour_to(sc.current_pos, sc.state);
                    } else if sc.ch_next == i32::from(b'*') {
                        // block comment
                        sc.set_state(SCE_GC_COMMENTBLOCK);
                        sc.forward();
                        sc.styler.colour_to(sc.current_pos, sc.state);
                    } else {
                        sc.styler.colour_to(sc.current_pos, sc.state);
                    }
                }
                ch if ch == i32::from(b'*') => {
                    // end of comment block, or operator..
                    if sc.state == SCE_GC_STRING {
                        // nothing
                    } else if sc.state == SCE_GC_COMMENTBLOCK && sc.ch_next == i32::from(b'/') {
                        sc.forward();
                        sc.styler.colour_to(sc.current_pos, sc.state);
                        sc.change_state(SCE_GC_DEFAULT);
                    } else {
                        sc.styler.colour_to(sc.current_pos, sc.state);
                    }
                }
                ch if ch == i32::from(b'\'') || ch == i32::from(b'"') => {
                    // strings..
                    if sc.state == SCE_GC_COMMENTBLOCK || sc.state == SCE_GC_COMMENTLINE {
                        // nothing
                    } else if sc.state == SCE_GC_STRING {
                        if sc.ch == quotestart {
                            // match same quote char..
                            sc.styler.colour_to(sc.current_pos, sc.state);
                            sc.change_state(SCE_GC_DEFAULT);
                            quotestart = 0;
                        }
                    } else {
                        sc.styler
                            .colour_to((sc.current_pos as isize - 1) as usize, sc.state);
                        sc.change_state(SCE_GC_STRING);
                        quotestart = sc.ch;
                    }
                }
                ch if ch == i32::from(b';') => {
                    // end of commandline character
                    if sc.state != SCE_GC_COMMENTBLOCK
                        && sc.state != SCE_GC_COMMENTLINE
                        && sc.state != SCE_GC_STRING
                    {
                        sc.styler
                            .colour_to((sc.current_pos as isize - 1) as usize, sc.state);
                        sc.styler.colour_to(sc.current_pos, SCE_GC_OPERATOR);
                        sc.change_state(SCE_GC_DEFAULT);
                        sc.forward();
                        color_first_word(&mut sc, &self.keywords);
                        noforward = true; // already positioned at next char
                    }
                }
                ch if ch == i32::from(b'+')
                    || ch == i32::from(b'-')
                    || ch == i32::from(b'=')
                    || ch == i32::from(b'!')
                    || ch == i32::from(b'<')
                    || ch == i32::from(b'>')
                    || ch == i32::from(b'&')
                    || ch == i32::from(b'|')
                    || ch == i32::from(b'$') =>
                {
                    // operators..
                    if sc.state != SCE_GC_COMMENTBLOCK
                        && sc.state != SCE_GC_COMMENTLINE
                        && sc.state != SCE_GC_STRING
                    {
                        sc.styler
                            .colour_to((sc.current_pos as isize - 1) as usize, sc.state);
                        sc.styler.colour_to(sc.current_pos, SCE_GC_OPERATOR);
                        sc.change_state(SCE_GC_DEFAULT);
                    }
                }
                ch if ch == i32::from(b'\\') => {
                    // escape - same as operator, but also mark in strings..
                    if sc.state != SCE_GC_COMMENTBLOCK && sc.state != SCE_GC_COMMENTLINE {
                        oldstate = sc.state;
                        sc.styler
                            .colour_to((sc.current_pos as isize - 1) as usize, sc.state);
                        sc.forward(); // mark also the next char..
                        sc.styler.colour_to(sc.current_pos, SCE_GC_OPERATOR);
                        sc.change_state(oldstate);
                    }
                }
                ch if ch == i32::from(b'\n') || ch == i32::from(b'\r') => {
                    if sc.state == SCE_GC_COMMENTLINE {
                        sc.styler.colour_to(sc.current_pos, sc.state);
                        sc.change_state(SCE_GC_DEFAULT);
                    } else if sc.state != SCE_GC_COMMENTBLOCK {
                        color_first_word(&mut sc, &self.keywords);
                        noforward = true; // already positioned at next char
                    }
                }
                _ => {}
            }

            if !noforward {
                sc.forward();
            }
        }
        sc.complete();
    }

    /// `FoldGui4Cli`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;

        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);

        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut header_point = false;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.char_at(i + 1);

            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if style == SCE_GC_EVENT || style == SCE_GC_GLOBAL {
                header_point = true; // fold at events and globals
            }

            if at_eol {
                let mut lev = SC_FOLDLEVELBASE + 1;

                if header_point {
                    lev = SC_FOLDLEVELBASE;
                }

                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }

                if header_point {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }

                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                line_current += 1;
                visible_chars = 0;
                header_point = false;
            }

            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        let lev = if header_point {
            SC_FOLDLEVELBASE
        } else {
            SC_FOLDLEVELBASE + 1
        };
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, lev | flags_next);
    }
}

impl Lexer5 for LexerGui4Cli {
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
        crate::option_set::join_word_list_descriptions(GUI4CLI_WORD_LISTS)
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
        "gui4cli".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_GUI4CLI
    }
}

/// Module descriptor for the `gui4cli` lexer.
pub static LM_GUI4CLI: LexerModule = LexerModule {
    language: SCLEX_GUI4CLI,
    language_name: "gui4cli",
    word_list_descriptions: Some(GUI4CLI_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerGui4Cli::new()),
};
