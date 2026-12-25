//! Lexer for KVIrc script.
//!
//! Port of Lexilla's `lexers/LexKVIrc.cxx`: `#` line comments with the
//! channel-name/array-length compromise (not after `(`, `,` or `]` unless
//! at line start), `/* */` blocks, `"` strings embedding `$functions` and
//! `%variables` (with backslash escapes), `$functions`, `%variables`,
//! words (keywords/function keywords) whose text is read back from the
//! document, numbers, and single-character operators. Words containing
//! `.` and `:` match the module/namespace keyword lists. The folder is
//! based on CMake's: braces outside comments, with the next level kept in
//! the high 16 bits.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]
use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_alpha_numeric, isoperator};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const KVIRC_WORD_LISTS: &[&str] = &["primary", "function_keywords"];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads lists 0 and 1.
const NUM_KVIRC_WORD_LISTS: usize = 9;

/// `IsAWordChar`.
///
/// Keyword list includes modules, i.e. words including `.`, and alias
/// namespaces include `:`.
fn is_a_word_char_kvirc(ch: i32) -> bool {
    (ch < 0x80)
        && (is_alpha_numeric(ch)
            || ch == i32::from(b'_')
            || ch == i32::from(b'.')
            || ch == i32::from(b':'))
}

/// `IsAWordStart`.
///
/// Functions (start with `$`) are treated separately to keywords.
fn is_a_word_start_kvirc(ch: i32) -> bool {
    (ch < 0x80) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

pub struct LexerKvirc {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerKvirc {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerKvirc {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_KVIRC_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseKVIrcDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut sc = StyleContext::new(start_pos, length, init_style, LexAccessor::new(doc));

        // Looping for all characters - only automatically moving forward
        // when asked for (transitions leaving strings and keywords do this
        // already).
        let mut next;
        while sc.more() {
            // Resetting next.
            next = true;

            match sc.state {
                SCE_KVIRC_DEFAULT => {
                    // Detecting single-line comments. KVIrc script allows
                    // raw '#<channel name>' to be used, so single line
                    // comments not starting on a newline are allowed except
                    // when preceeded with an opening bracket or comma (the
                    // array length case is included).
                    if (sc.ch == i32::from(b'#') && sc.at_line_start)
                        || (sc.ch == i32::from(b'#')
                            && (sc.ch_prev != i32::from(b'(')
                                && sc.ch_prev != i32::from(b',')
                                && sc.ch_prev != i32::from(b']')))
                    {
                        sc.set_state(SCE_KVIRC_COMMENT);
                    }
                    // Detecting multi-line comments
                    else if sc.matches2(b'/', b'*') {
                        sc.set_state(SCE_KVIRC_COMMENTBLOCK);
                    }
                    // Detecting strings
                    else if sc.ch == i32::from(b'"') {
                        sc.set_state(SCE_KVIRC_STRING);
                    }
                    // Detecting functions
                    else if sc.ch == i32::from(b'$') {
                        sc.set_state(SCE_KVIRC_FUNCTION);
                    }
                    // Detecting variables
                    else if sc.ch == i32::from(b'%') {
                        sc.set_state(SCE_KVIRC_VARIABLE);
                    }
                    // Detecting numbers
                    else if is_a_digit(sc.ch) {
                        sc.set_state(SCE_KVIRC_NUMBER);
                    }
                    // Detecting words
                    else if is_a_word_start_kvirc(sc.ch) && is_a_word_char_kvirc(sc.ch_next) {
                        sc.set_state(SCE_KVIRC_WORD);
                        sc.forward();
                    }
                    // Detecting operators
                    else if isoperator(sc.ch) {
                        sc.set_state(SCE_KVIRC_OPERATOR);
                    }
                }

                SCE_KVIRC_COMMENT => {
                    // Breaking out of single line comment when a newline
                    // is introduced.
                    if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                        sc.set_state(SCE_KVIRC_DEFAULT);
                    }
                }

                SCE_KVIRC_COMMENTBLOCK => {
                    // Detecting end of multi-line comment.
                    if sc.matches2(b'*', b'/') {
                        // Moving the current position forward two characters
                        // so that '*/' is included in the comment.
                        sc.forward_by(2);
                        sc.set_state(SCE_KVIRC_DEFAULT);

                        // The current character has yet to be defined -
                        // loop without moving forward again.
                        next = false;
                    }
                }

                SCE_KVIRC_STRING => {
                    // Detecting end of string - closing speechmarks.
                    if sc.ch == i32::from(b'"') {
                        // Allowing escaped speechmarks to pass.
                        if sc.ch_prev != i32::from(b'\\') {
                            // Moving the current position forward to capture
                            // the terminating speechmarks, and ending string.
                            sc.forward_set_state(SCE_KVIRC_DEFAULT);
                            next = false;
                        }
                    }
                    // Functions and variables are highlighted in strings.
                    // Detecting functions.
                    else if sc.ch == i32::from(b'$') {
                        if sc.ch_prev != i32::from(b'\\') {
                            sc.set_state(SCE_KVIRC_STRING_FUNCTION);
                        }
                    }
                    // Detecting variables.
                    else if sc.ch == i32::from(b'%') {
                        if sc.ch_prev != i32::from(b'\\') {
                            sc.set_state(SCE_KVIRC_STRING_VARIABLE);
                        }
                    }
                    // Breaking out of a string when a newline is introduced.
                    else if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                        // Allowing escaped newlines.
                        if sc.ch_prev != i32::from(b'\\') {
                            sc.set_state(SCE_KVIRC_DEFAULT);
                        }
                    }
                }

                SCE_KVIRC_FUNCTION | SCE_KVIRC_VARIABLE => {
                    // Detecting the end of a function/variable (word).
                    if !is_a_word_char_kvirc(sc.ch) {
                        sc.set_state(SCE_KVIRC_DEFAULT);

                        // The current character has yet to be defined -
                        // loop without moving forward again.
                        next = false;
                    }
                }

                SCE_KVIRC_STRING_FUNCTION | SCE_KVIRC_STRING_VARIABLE => {
                    // A function or variable in a string. Detecting the
                    // end of a function/variable (word).
                    if !is_a_word_char_kvirc(sc.ch) {
                        sc.set_state(SCE_KVIRC_STRING);

                        next = false;
                    }
                }

                SCE_KVIRC_NUMBER => {
                    // Detecting the end of a number.
                    if !is_a_digit(sc.ch) {
                        sc.set_state(SCE_KVIRC_DEFAULT);
                        next = false;
                    }
                }

                SCE_KVIRC_OPERATOR => {
                    // Because '%' is an operator but is also the marker for
                    // a variable, operators are always single characters and
                    // their detection is redone after every character.
                    sc.set_state(SCE_KVIRC_DEFAULT);
                    next = false;
                }

                SCE_KVIRC_WORD => {
                    // Detecting the end of a word.
                    if !is_a_word_char_kvirc(sc.ch) {
                        // Checking if the word was actually a keyword -
                        // fetching the current word, NULL-terminated like
                        // the keyword list.
                        let start = sc.styler.get_start_segment() as isize;
                        let mut word_len = sc.current_pos as isize - start;
                        if word_len > 99 {
                            word_len = 99; // Include '\0' in buffer.
                        }
                        let mut s = Vec::with_capacity(word_len as usize);
                        for i in 0..word_len {
                            s.push(sc.styler.safe_get_char_at(start + i, b' '));
                        }

                        // Actually detecting keywords and fixing the state.
                        if self.keywords[0].in_list(&s) {
                            // The SetState call actually commits the
                            // previous keyword state.
                            sc.change_state(SCE_KVIRC_KEYWORD);
                        } else if self.keywords[1].in_list(&s) {
                            // Detecting function keywords and fixing the state.
                            sc.change_state(SCE_KVIRC_FUNCTION_KEYWORD);
                        }

                        // Transitioning to default and committing the
                        // previous word state.
                        sc.set_state(SCE_KVIRC_DEFAULT);

                        next = false;
                    }
                }

                _ => {}
            }

            if next {
                sc.forward();
            }
        }

        // Indicating processing is complete.
        sc.complete();
    }

    /// `FoldKVIrcDoc` (based on CMake's folder).
    fn fold_kvirc(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);

        // Obtaining current line number.
        let mut current_line = styler.get_line(start_pos as isize);

        // Obtaining starting character - indentation is done on a line
        // basis, not character.
        let safe_start_pos = styler.line_start(current_line);

        // Initialising current level - the 'next level' is stored in the
        // most-significant bits of the previous line's value.
        let mut current_level = SC_FOLDLEVELBASE;
        if current_line > 0 {
            current_level = styler.level_at(current_line - 1) >> 16;
        }
        let mut next_level = current_level;

        // Looping for characters in range.
        let end_pos = start_pos as isize + length;
        let mut i = safe_start_pos;
        while i < end_pos {
            // Folding occurs after syntax highlighting, meaning Scintilla
            // already knows where the comments are.
            let state = i32::from(styler.style_at(i)) & 31;

            match styler.safe_get_char_at(i, b' ') {
                b'{' => {
                    // Indenting only when the braces are not contained in
                    // a comment.
                    if state != SCE_KVIRC_COMMENT && state != SCE_KVIRC_COMMENTBLOCK {
                        next_level += 1;
                    }
                }
                b'}' => {
                    // Outdenting only when the braces are not contained in
                    // a comment.
                    if state != SCE_KVIRC_COMMENT && state != SCE_KVIRC_COMMENTBLOCK {
                        next_level -= 1;
                    }
                }
                b'\n' | b'\r' => {
                    // Preparing indentation information to return -
                    // combining current and next level data.
                    let mut lev = current_level | (next_level << 16);

                    // If the next level increases the indent level, mark
                    // the current line as a fold point.
                    if next_level > current_level {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    }

                    // Updating indentation level if needed.
                    if lev != styler.level_at(current_line) {
                        styler.set_level(current_line, lev);
                    }

                    // Updating variables.
                    current_line += 1;
                    current_level = next_level;

                    // Dealing with problematic Windows newlines -
                    // incrementing to avoid the extra newline breaking the
                    // fold point.
                    if styler.safe_get_char_at(i, b' ') == b'\r'
                        && styler.safe_get_char_at(i + 1, b' ') == b'\n'
                    {
                        i += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }

        // At this point the data has ended. Preparing indentation
        // information to return - combining current and next level data.
        let mut lev = current_level | (next_level << 16);

        if next_level > current_level {
            lev |= SC_FOLDLEVELHEADERFLAG;
        }

        if lev != styler.level_at(current_line) {
            styler.set_level(current_line, lev);
        }
    }
}

impl Lexer5 for LexerKvirc {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // The reference folder returns early unless the `fold` property is
        // set (and LexerSimple gates the call the same way).
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold_kvirc(start_pos, length_doc, doc);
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
        crate::option_set::join_word_list_descriptions(KVIRC_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_KVIRC_WORD_LISTS {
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
        "kvirc".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_KVIRC
    }
}

/// Module descriptor for the `kvirc` lexer.
pub static LM_KVIRC: LexerModule = LexerModule {
    language: SCLEX_KVIRC,
    language_name: "kvirc",
    word_list_descriptions: Some(KVIRC_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerKvirc::new()),
};
