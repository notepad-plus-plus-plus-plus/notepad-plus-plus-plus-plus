//! Lexer for GE(r) Smallworld(tm) MagikSF.
//!
//! Port of Lexilla's `lexers/LexMagik.cxx`: `_pragma`-style keywords
//! classified against five keyword lists, `#` and `##` comments,
//! `"` strings, `:` symbolic expressions (with `|..|` escapes), `@` label
//! identifiers, `%` characters and single-character operators/blocks.
//! The `#`/`"` handling runs before every state check, so a `#` or `"`
//! always starts a comment/string even mid-keyword or mid-comment.
//! Folding uses the sixth keyword list ("Fold Containers"), driven by the
//! container/flow styled `_` keywords plus bracket blocks when
//! `fold.compact` is enabled.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{is_upper_or_lower_case, make_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const MAGIK_WORD_LISTS: &[&str] = &[
    "Accessors (local, global, self, super, thisthread)",
    "Pragmatic (pragma, private)",
    "Containers (method, block, proc)",
    "Flow (if, then, elif, else)",
    "Characters (space, tab, newline, return)",
    "Fold Containers (method, proc, block, if, loop)",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads lists 0..4 and the folder reads list 5.
const NUM_MAGIK_WORD_LISTS: usize = 9;

/// `IsAlphaCore` (IsUpperOrLowerCase, exclamation and question mark).
fn is_alpha_core(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || ch == i32::from(b'!') || ch == i32::from(b'?')
}

/// `IsAlpha` (IsAlphaCore and underscore).
fn is_alpha_magik(ch: i32) -> bool {
    is_alpha_core(ch) || ch == i32::from(b'_')
}

/// `IsAlphaSym` (IsAlpha and colon).
fn is_alpha_sym(ch: i32) -> bool {
    is_alpha_magik(ch) || ch == i32::from(b':')
}

/// `IsAlNum` (IsAlpha and 0 - 9).
fn is_alnum_magik(ch: i32) -> bool {
    (ch >= i32::from(b'0') && ch <= i32::from(b'9')) || is_alpha_magik(ch)
}

/// `IsAlNumSym` (IsAlNum and colon).
fn is_alnum_sym(ch: i32) -> bool {
    is_alnum_magik(ch) || ch == i32::from(b':')
}

/// Collect up to 50 lower-cased `IsAlpha` characters starting at `start`
/// in the document, as the reference's NUL-terminated `char keyword[50]`.
fn scan_keyword(styler: &mut LexAccessor<'_>, start: isize) -> String {
    let mut keyword = String::new();
    for scan_position in 0..50isize {
        let keyword_char = make_lower_case(i32::from(
            styler.safe_get_char_at(start + scan_position, b' '),
        ));
        if is_alpha_magik(keyword_char) {
            keyword.push(keyword_char as u8 as char);
        } else {
            break;
        }
    }
    keyword
}

/// `IsFoldingContainer`: 1 for a folding start-keyword, -1 for an
/// `end…`-prefixed folding end-keyword, 0 otherwise.
fn is_folding_container(keywordslist: &WordList, keyword: &str) -> i32 {
    let bytes = keyword.as_bytes();
    if bytes.len() > 3 && bytes.starts_with(b"end") {
        if keywordslist.in_list_str(&keyword[3..]) {
            return -1;
        }
    } else if keywordslist.in_list_str(keyword) {
        return 1;
    }
    0
}

pub struct LexerMagik {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerMagik {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMagik {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_MAGIK_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseMagikDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            'repeat: loop {
                // These two checks run before every state check, exactly as
                // the `goto repeat` structure of the reference does.
                if sc.ch == i32::from(b'#') {
                    if sc.ch_next == i32::from(b'#') {
                        sc.set_state(SCE_MAGIK_HYPER_COMMENT);
                    } else {
                        sc.set_state(SCE_MAGIK_COMMENT);
                    }
                    while sc.more() && !sc.at_line_end {
                        sc.forward();
                    }
                    sc.set_state(SCE_MAGIK_DEFAULT);
                    continue 'repeat;
                }

                if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_MAGIK_STRING);

                    if sc.more() {
                        sc.forward();
                        while sc.more() && sc.ch != i32::from(b'"') {
                            sc.forward();
                        }
                    }

                    sc.forward_set_state(SCE_MAGIK_DEFAULT);
                    continue 'repeat;
                }

                // The default state
                if sc.state == SCE_MAGIK_DEFAULT {
                    // A certain keyword has been detected
                    if sc.ch == i32::from(b'_')
                        && (sc.current_pos == 0 || !is_alnum_magik(sc.ch_prev))
                    {
                        let keyword = scan_keyword(&mut sc.styler, sc.current_pos as isize + 1);

                        // It is a pragma
                        if self.keywords[1].in_list_str(&keyword) {
                            sc.set_state(SCE_MAGIK_PRAGMA);
                        }
                        // it is a normal keyword like _local, _self, etc.
                        else if self.keywords[0].in_list_str(&keyword) {
                            sc.set_state(SCE_MAGIK_KEYWORD);
                        }
                        // It is a container keyword, such as _method, _proc, etc.
                        else if self.keywords[2].in_list_str(&keyword) {
                            sc.set_state(SCE_MAGIK_CONTAINER);
                        }
                        // It is a flow keyword, such as _for, _if, _try, etc.
                        else if self.keywords[3].in_list_str(&keyword) {
                            sc.set_state(SCE_MAGIK_FLOW);
                        }
                        // Interpret as unknown keyword
                        else {
                            sc.set_state(SCE_MAGIK_UNKNOWN_KEYWORD);
                        }
                    }
                    // Symbolic expression
                    else if sc.ch == i32::from(b':') && !is_alnum_magik(sc.ch_prev) {
                        sc.set_state(SCE_MAGIK_SYMBOL);
                        let mut first_trip = true;
                        sc.forward();
                        while sc.more() {
                            if first_trip && is_alpha_sym(sc.ch) {
                                // continue
                            } else if !first_trip && is_alnum_sym(sc.ch) {
                                // continue
                            } else if sc.ch == i32::from(b'|') {
                                sc.forward();
                                while sc.more() && sc.ch != i32::from(b'|') {
                                    sc.forward();
                                }
                            } else {
                                break;
                            }

                            first_trip = false;
                            sc.forward();
                        }
                        sc.set_state(SCE_MAGIK_DEFAULT);
                        continue 'repeat;
                    }
                    // Identifier (label) expression
                    else if sc.ch == i32::from(b'@') {
                        sc.set_state(SCE_MAGIK_IDENTIFIER);
                        let mut first_trip = true;
                        sc.forward();
                        while sc.more() {
                            if first_trip && is_alpha_core(sc.ch) {
                                first_trip = false;
                            } else if !first_trip && is_alpha_magik(sc.ch) {
                                // continue
                            } else {
                                break;
                            }
                            sc.forward();
                        }
                        sc.set_state(SCE_MAGIK_DEFAULT);
                        continue 'repeat;
                    }
                    // Start of a character
                    else if sc.ch == i32::from(b'%') {
                        sc.set_state(SCE_MAGIK_CHARACTER);
                        sc.forward();

                        let keyword = scan_keyword(&mut sc.styler, sc.current_pos as isize);

                        if self.keywords[4].in_list_str(&keyword) {
                            sc.forward_by(keyword.len() as isize);
                        } else {
                            sc.forward();
                        }

                        sc.set_state(SCE_MAGIK_DEFAULT);
                        continue 'repeat;
                    }
                    // Operators
                    else if crate::AnyOf!(
                        sc.ch,
                        i32::from(b'>'),
                        i32::from(b'<'),
                        i32::from(b'.'),
                        i32::from(b','),
                        i32::from(b'+'),
                        i32::from(b'-'),
                        i32::from(b'/'),
                        i32::from(b'*'),
                        i32::from(b'~'),
                        i32::from(b'$'),
                        i32::from(b'=')
                    ) {
                        sc.set_state(SCE_MAGIK_OPERATOR);
                    }
                    // Braces
                    else if sc.ch == i32::from(b'(') || sc.ch == i32::from(b')') {
                        sc.set_state(SCE_MAGIK_BRACE_BLOCK);
                    }
                    // Brackets
                    else if sc.ch == i32::from(b'{') || sc.ch == i32::from(b'}') {
                        sc.set_state(SCE_MAGIK_BRACKET_BLOCK);
                    }
                    // Square Brackets
                    else if sc.ch == i32::from(b'[') || sc.ch == i32::from(b']') {
                        sc.set_state(SCE_MAGIK_SQBRACKET_BLOCK);
                    }
                }
                // It is an operator
                else if sc.state == SCE_MAGIK_OPERATOR
                    || sc.state == SCE_MAGIK_BRACE_BLOCK
                    || sc.state == SCE_MAGIK_BRACKET_BLOCK
                    || sc.state == SCE_MAGIK_SQBRACKET_BLOCK
                {
                    sc.set_state(SCE_MAGIK_DEFAULT);
                    continue 'repeat;
                }
                // It is the pragma state
                else if sc.state == SCE_MAGIK_PRAGMA {
                    if !is_alpha_magik(sc.ch) {
                        sc.set_state(SCE_MAGIK_DEFAULT);
                        continue 'repeat;
                    }
                }
                // It is the keyword state
                else if sc.state == SCE_MAGIK_KEYWORD
                    || sc.state == SCE_MAGIK_CONTAINER
                    || sc.state == SCE_MAGIK_FLOW
                    || sc.state == SCE_MAGIK_UNKNOWN_KEYWORD
                {
                    if !is_alpha_magik(sc.ch) {
                        sc.set_state(SCE_MAGIK_DEFAULT);
                        continue 'repeat;
                    }
                }

                break 'repeat;
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `FoldMagikDoc`.
    fn fold_magik(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        // Upstream reads the property without a default, so `fold.compact`
        // is off unless explicitly enabled.
        let compact = self.props.get_int("fold.compact", 0) != 0;

        let folding_elements = &self.keywords[5];
        let end_pos = start_pos as isize + length;
        let mut line = styler.get_line(start_pos as isize);
        let mut level = styler.level_at(line) & SC_FOLDLEVELNUMBERMASK;
        let mut flags = styler.level_at(line) & !SC_FOLDLEVELNUMBERMASK;

        for current_pos in start_pos as isize..end_pos {
            let current_state = i32::from(styler.style_at(current_pos));
            let c = styler.safe_get_char_at(current_pos, b' ');
            let prev_line = styler.get_line(current_pos - 1);
            line = styler.get_line(current_pos);

            // Default situation
            if prev_line < line {
                styler.set_level(line, (level | flags) & !SC_FOLDLEVELHEADERFLAG);
                flags = styler.level_at(line) & !SC_FOLDLEVELNUMBERMASK;
            }

            if (current_state == SCE_MAGIK_CONTAINER || current_state == SCE_MAGIK_FLOW)
                && c == b'_'
            {
                let keyword = scan_keyword(&mut styler, current_pos + 1);

                if is_folding_container(folding_elements, &keyword) > 0 {
                    styler.set_level(line, styler.level_at(line) | SC_FOLDLEVELHEADERFLAG);
                    level += 1;
                } else if is_folding_container(folding_elements, &keyword) < 0 {
                    styler.set_level(line, styler.level_at(line));
                    level -= 1;
                }
            }

            if compact
                && (current_state == SCE_MAGIK_BRACE_BLOCK
                    || current_state == SCE_MAGIK_BRACKET_BLOCK
                    || current_state == SCE_MAGIK_SQBRACKET_BLOCK)
            {
                if c == b'{' || c == b'[' || c == b'(' {
                    styler.set_level(line, styler.level_at(line) | SC_FOLDLEVELHEADERFLAG);
                    level += 1;
                } else if c == b'}' || c == b']' || c == b')' {
                    styler.set_level(line, styler.level_at(line));
                    level -= 1;
                }
            }
        }
    }
}

impl Lexer5 for LexerMagik {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream registers the folder through LexerSimple, which only
        // forwards the call when the `fold` property is set.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold_magik(start_pos, length_doc, doc);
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
        crate::option_set::join_word_list_descriptions(MAGIK_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_MAGIK_WORD_LISTS {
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
        "magiksf".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MAGIK
    }
}

/// Module descriptor for the `magiksf` lexer.
pub static LM_MAGIK_SF: LexerModule = LexerModule {
    language: SCLEX_MAGIK,
    language_name: "magiksf",
    word_list_descriptions: Some(MAGIK_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerMagik::new()),
};
