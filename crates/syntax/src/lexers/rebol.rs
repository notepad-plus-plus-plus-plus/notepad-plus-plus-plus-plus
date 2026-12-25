//! Lexer for REBOL.
//!
//! Port of Lexilla's `lexers/LexRebol.cxx`: the `REBOL [...]` preface state,
//! `;` line comments and `comment {`-driven block comments, nested `{ }`
//! braced strings (level kept in the line state), quoted strings and `#"`
//! characters, binaries `#{...}`, numbers with pair/tuple/date/time
//! specialization, `$money`, `%files`, URLs, emails, issues, tags,
//! refinements (`word/path`) preserving keyword styles, and `[`/`]` folding
//! in default style. Words are classified from eight keyword lists with
//! list 8 taking precedence over list 1.
//!
//! Structure parity note: the keyword state machine re-checks the current
//! word on every iteration while in identifier/word states, mirroring the
//! reference exactly.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric, is_upper_or_lower_case,
    isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const REBOL_WORD_LISTS: &[&str] = &["Keywords"];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads lists 0..8 while the module only describes the first.
const NUM_REBOL_WORD_LISTS: usize = 9;

/// `IsAWordChar`.
fn is_a_rebol_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch)
        || ch == i32::from(b'?')
        || ch == i32::from(b'!')
        || ch == i32::from(b'.')
        || ch == i32::from(b'\'')
        || ch == i32::from(b'+')
        || ch == i32::from(b'-')
        || ch == i32::from(b'*')
        || ch == i32::from(b'&')
        || ch == i32::from(b'|')
        || ch == i32::from(b'=')
        || ch == i32::from(b'_')
        || ch == i32::from(b'~')
}

/// `IsAWordStart`.
fn is_a_rebol_word_start(ch: i32, ch2: i32) -> bool {
    ((ch == i32::from(b'+') || ch == i32::from(b'-') || ch == i32::from(b'.')) && !is_a_digit(ch2))
        || (is_upper_or_lower_case(ch)
            || ch == i32::from(b'?')
            || ch == i32::from(b'!')
            || ch == i32::from(b'\'')
            || ch == i32::from(b'*')
            || ch == i32::from(b'&')
            || ch == i32::from(b'|')
            || ch == i32::from(b'=')
            || ch == i32::from(b'_')
            || ch == i32::from(b'~'))
}

/// `IsAnOperator`.
fn is_a_rebol_operator(ch: i32, ch2: i32, ch3: i32) -> bool {
    // One char operators
    if is_a_space_or_tab(ch2) {
        return ch == i32::from(b'+')
            || ch == i32::from(b'-')
            || ch == i32::from(b'*')
            || ch == i32::from(b'/')
            || ch == i32::from(b'<')
            || ch == i32::from(b'>')
            || ch == i32::from(b'=')
            || ch == i32::from(b'?');
    }

    // Two char operators
    if is_a_space_or_tab(ch3) {
        return (ch == i32::from(b'*') && ch2 == i32::from(b'*'))
            || (ch == i32::from(b'/') && ch2 == i32::from(b'/'))
            || (ch == i32::from(b'<') && (ch2 == i32::from(b'=') || ch2 == i32::from(b'>')))
            || (ch == i32::from(b'>') && ch2 == i32::from(b'='))
            || (ch == i32::from(b'=') && (ch2 == i32::from(b'=') || ch2 == i32::from(b'?')))
            || (ch == i32::from(b'?') && ch2 == i32::from(b'?'));
    }

    false
}

/// `IsBinaryStart`.
fn is_a_rebol_binary_start(ch: i32, ch2: i32, ch3: i32, ch4: i32) -> bool {
    (ch == i32::from(b'#') && ch2 == i32::from(b'{'))
        || (is_a_digit(ch) && ch2 == i32::from(b'#') && ch3 == i32::from(b'{'))
        || (is_a_digit(ch) && is_a_digit(ch2) && ch3 == i32::from(b'#') && ch4 == i32::from(b'{'))
}

pub struct LexerRebol {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerRebol {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerRebol {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_REBOL_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseRebolDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let current_line = styler.get_line(start_pos as isize);
        // Initialize the braced string {.. { ... } ..} nesting level, if we are
        // inside such a string.
        let mut string_level = 0;
        if init_style == SCE_REBOL_BRACEDSTRING || init_style == SCE_REBOL_COMMENTBLOCK {
            string_level = styler.get_line_state(current_line - 1);
        }

        let mut block_comment = init_style == SCE_REBOL_COMMENTBLOCK;
        let mut dot_count = 0;

        // Do not leak onto next line
        let mut init_style = init_style;
        if init_style == SCE_REBOL_COMMENTLINE {
            init_style = SCE_REBOL_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        if start_pos == 0 {
            sc.set_state(SCE_REBOL_PREFACE);
        }
        while sc.more() {
            //--- What to do at line end ?
            if sc.at_line_end {
                // Can be either inside a {} string or simply at eol
                if sc.state != SCE_REBOL_BRACEDSTRING
                    && sc.state != SCE_REBOL_COMMENTBLOCK
                    && sc.state != SCE_REBOL_BINARY
                    && sc.state != SCE_REBOL_PREFACE
                {
                    sc.set_state(SCE_REBOL_DEFAULT);
                }

                // Update the line state, so it can be seen by next line
                let current_line = sc.styler.get_line(sc.current_pos as isize);
                match sc.state {
                    SCE_REBOL_BRACEDSTRING | SCE_REBOL_COMMENTBLOCK => {
                        // Inside a braced string, we set the line state
                        sc.styler.set_line_state(current_line, string_level);
                    }
                    _ => {
                        // Reset the line state
                        sc.styler.set_line_state(current_line, 0);
                    }
                }

                // continue with next char
                sc.forward();
                continue;
            }

            //--- What to do on white-space ?
            if is_a_space_or_tab(sc.ch) {
                // Return to default if any of these states
                if sc.state == SCE_REBOL_OPERATOR
                    || sc.state == SCE_REBOL_CHARACTER
                    || sc.state == SCE_REBOL_NUMBER
                    || sc.state == SCE_REBOL_PAIR
                    || sc.state == SCE_REBOL_TUPLE
                    || sc.state == SCE_REBOL_FILE
                    || sc.state == SCE_REBOL_DATE
                    || sc.state == SCE_REBOL_TIME
                    || sc.state == SCE_REBOL_MONEY
                    || sc.state == SCE_REBOL_ISSUE
                    || sc.state == SCE_REBOL_URL
                    || sc.state == SCE_REBOL_EMAIL
                {
                    sc.set_state(SCE_REBOL_DEFAULT);
                }
            }

            //--- Specialize state ?
            // URL, Email look like identifier
            if sc.state == SCE_REBOL_IDENTIFIER {
                if sc.ch == i32::from(b':') && !is_a_space(sc.ch_next) {
                    sc.change_state(SCE_REBOL_URL);
                } else if sc.ch == i32::from(b'@') {
                    sc.change_state(SCE_REBOL_EMAIL);
                } else if sc.ch == i32::from(b'$') {
                    sc.change_state(SCE_REBOL_MONEY);
                }
            }
            // Words look like identifiers
            if sc.state == SCE_REBOL_IDENTIFIER
                || (sc.state >= SCE_REBOL_WORD && sc.state <= SCE_REBOL_WORD8)
            {
                // Keywords ?
                if !is_a_rebol_word_char(sc.ch) || sc.matches_char(b'/') {
                    let mut s = [0u8; 100];
                    sc.get_current_lowered(&mut s);
                    let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    block_comment = &s[..len] == b"comment";
                    if self.keywords[7].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD8);
                    } else if self.keywords[6].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD7);
                    } else if self.keywords[5].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD6);
                    } else if self.keywords[4].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD5);
                    } else if self.keywords[3].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD4);
                    } else if self.keywords[2].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD3);
                    } else if self.keywords[1].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD2);
                    } else if self.keywords[0].in_list(&s[..len]) {
                        sc.change_state(SCE_REBOL_WORD);
                    }
                    // Keep same style if there are refinements
                    if !sc.matches_char(b'/') {
                        sc.set_state(SCE_REBOL_DEFAULT);
                    }
                }
            // special numbers
            } else if sc.state == SCE_REBOL_NUMBER {
                if sc.ch == i32::from(b'x') {
                    sc.change_state(SCE_REBOL_PAIR);
                } else if sc.ch == i32::from(b':') {
                    sc.change_state(SCE_REBOL_TIME);
                } else if sc.ch == i32::from(b'-') || sc.ch == i32::from(b'/') {
                    sc.change_state(SCE_REBOL_DATE);
                } else if sc.ch == i32::from(b'.') {
                    dot_count += 1;
                    if dot_count >= 2 {
                        sc.change_state(SCE_REBOL_TUPLE);
                    }
                }
            }

            //--- Determine if the current state should terminate
            if sc.state == SCE_REBOL_QUOTEDSTRING || sc.state == SCE_REBOL_CHARACTER {
                if sc.ch == i32::from(b'^') && sc.ch_next == i32::from(b'"') {
                    sc.forward();
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_REBOL_DEFAULT);
                }
            } else if sc.state == SCE_REBOL_BRACEDSTRING || sc.state == SCE_REBOL_COMMENTBLOCK {
                if sc.ch == i32::from(b'}') {
                    string_level -= 1;
                    if string_level == 0 {
                        sc.forward_set_state(SCE_REBOL_DEFAULT);
                    }
                } else if sc.ch == i32::from(b'{') {
                    string_level += 1;
                }
            } else if sc.state == SCE_REBOL_BINARY {
                if sc.ch == i32::from(b'}') {
                    sc.forward_set_state(SCE_REBOL_DEFAULT);
                }
            } else if sc.state == SCE_REBOL_TAG {
                if sc.ch == i32::from(b'>') {
                    sc.forward_set_state(SCE_REBOL_DEFAULT);
                }
            } else if sc.state == SCE_REBOL_PREFACE {
                if sc.matches_ignore_case(b"rebol") {
                    let mut i = 5isize;
                    while is_a_space_or_tab(i32::from(
                        sc.styler.safe_get_char_at(sc.current_pos as isize + i, 0),
                    )) {
                        i += 1;
                    }
                    if sc.get_relative(i, 0) == i32::from(b'[') {
                        sc.set_state(SCE_REBOL_DEFAULT);
                    }
                }
            }

            //--- Parens and bracket changes to default style when the current
            // is a number
            if sc.state == SCE_REBOL_NUMBER
                || sc.state == SCE_REBOL_PAIR
                || sc.state == SCE_REBOL_TUPLE
                || sc.state == SCE_REBOL_MONEY
                || sc.state == SCE_REBOL_ISSUE
                || sc.state == SCE_REBOL_EMAIL
                || sc.state == SCE_REBOL_URL
                || sc.state == SCE_REBOL_DATE
                || sc.state == SCE_REBOL_TIME
            {
                if sc.ch == i32::from(b'(')
                    || sc.ch == i32::from(b'[')
                    || sc.ch == i32::from(b')')
                    || sc.ch == i32::from(b']')
                {
                    sc.set_state(SCE_REBOL_DEFAULT);
                }
            }

            //--- Determine if a new state should be entered.
            if sc.state == SCE_REBOL_DEFAULT {
                if is_a_rebol_operator(sc.ch, sc.ch_next, sc.get_relative(2, 0)) {
                    sc.set_state(SCE_REBOL_OPERATOR);
                } else if is_a_rebol_binary_start(
                    sc.ch,
                    sc.ch_next,
                    sc.get_relative(2, 0),
                    sc.get_relative(3, 0),
                ) {
                    sc.set_state(SCE_REBOL_BINARY);
                } else if is_a_rebol_word_start(sc.ch, sc.ch_next) {
                    sc.set_state(SCE_REBOL_IDENTIFIER);
                } else if is_a_digit(sc.ch)
                    || sc.ch == i32::from(b'+')
                    || sc.ch == i32::from(b'-')
                    || /*Decimal*/ sc.ch == i32::from(b'.')
                    || sc.ch == i32::from(b',')
                {
                    dot_count = 0;
                    sc.set_state(SCE_REBOL_NUMBER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_REBOL_QUOTEDSTRING);
                } else if sc.ch == i32::from(b'{') {
                    sc.set_state(if block_comment {
                        SCE_REBOL_COMMENTBLOCK
                    } else {
                        SCE_REBOL_BRACEDSTRING
                    });
                    string_level += 1;
                } else if sc.ch == i32::from(b';') {
                    sc.set_state(SCE_REBOL_COMMENTLINE);
                } else if sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_REBOL_MONEY);
                } else if sc.ch == i32::from(b'%') {
                    sc.set_state(SCE_REBOL_FILE);
                } else if sc.ch == i32::from(b'<') {
                    sc.set_state(SCE_REBOL_TAG);
                } else if sc.ch == i32::from(b'#') && sc.ch_next == i32::from(b'"') {
                    sc.set_state(SCE_REBOL_CHARACTER);
                    sc.forward();
                } else if sc.ch == i32::from(b'#')
                    && sc.ch_next != i32::from(b'"')
                    && sc.ch_next != i32::from(b'{')
                {
                    sc.set_state(SCE_REBOL_ISSUE);
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldRebolDoc`.
    fn fold_rebol(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let length_doc = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut i = start_pos as isize;
        while i < length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if style == SCE_REBOL_DEFAULT {
                if ch == b'[' {
                    level_current += 1;
                } else if ch == b']' {
                    level_current -= 1;
                }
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
            i += 1;
        }
        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerRebol {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold_rebol(start_pos, length_doc, doc);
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
        crate::option_set::join_word_list_descriptions(REBOL_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_REBOL_WORD_LISTS {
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
        "rebol".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_REBOL
    }
}

/// Module descriptor for the `rebol` lexer.
pub static LM_REBOL: LexerModule = LexerModule {
    language: SCLEX_REBOL,
    language_name: "rebol",
    word_list_descriptions: Some(REBOL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerRebol::new()),
};
