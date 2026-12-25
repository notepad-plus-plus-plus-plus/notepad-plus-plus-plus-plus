//! Lexer for Txt2tags.
//!
//! Port of Lexilla's `lexers/LexTxt2tags.cxx` (adapted by Eric Forgeot from
//! the Markdown lexer by Jon Strait): `=`/`+` headers with list-title
//! exceptions, `%`, `%!`, `%!preproc` and `%!postproc` whole-line states,
//! ``` code blocks, `"""` block quotes, 20+-hyphen horizontal rules,
//! pre-char whitespace states for list prefixes, inline `**bold**`,
//! `//italic//`, `__underline__`, `--strikeout--`, ``` ``code``` `` and
//! `|table|` markup, and the reference's quirky link scanning.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]
use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_a_space_or_tab};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// The reference colouriser ignores the word lists, but LexerBase still
/// accepts `KEYWORDSET_MAX + 1` slots.
const NUM_TXT2TAGS_WORD_LISTS: usize = 9;

/// `IsNewline`.
fn is_newline(ch: i32) -> bool {
    ch == i32::from(b'\n') || ch == i32::from(b'\r')
}

/// `FollowToLineEnd`: true if `ch` can be followed down to the end with
/// possibly trailing whitespace; consumes the line and switches to the
/// given state.
fn follow_to_line_end(ch: i32, state: i32, end_pos: isize, sc: &mut StyleContext<'_>) -> bool {
    let mut i: isize = 0;
    loop {
        i += 1;
        if sc.get_relative(i, 0) != ch {
            break;
        }
    }
    // Skip over whitespace
    while is_a_space_or_tab(sc.get_relative(i, 0)) && sc.current_pos as isize + i < end_pos {
        i += 1;
    }
    if is_newline(sc.get_relative(i, 0)) || sc.current_pos as isize + i == end_pos {
        sc.forward_by(i);
        sc.change_state(state);
        sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
        true
    } else {
        false
    }
}

/// `HasPrevLineContent`: does the previous line have more than spaces and
/// tabs?
fn has_prev_line_content(sc: &mut StyleContext<'_>) -> bool {
    let cur = sc.current_pos as isize;
    let mut i: isize = 0;
    // Go back to the previous newline
    loop {
        i -= 1;
        if i + cur == 0 {
            break;
        }
        if is_newline(sc.get_relative(i, 0)) {
            break;
        }
    }
    loop {
        i -= 1;
        if i + cur == 0 {
            break;
        }
        if is_newline(sc.get_relative(i, 0)) {
            break;
        }
        if !is_a_space_or_tab(sc.get_relative(i, 0)) {
            return true;
        }
    }
    false
}

/// `IsValidHrule`: separator line of 20 or more hyphens.
fn is_valid_hrule(end_pos: isize, sc: &mut StyleContext<'_>) -> bool {
    let mut count = 1;
    let mut i: isize = 0;
    loop {
        i += 1;
        let c = sc.get_relative(i, 0);
        if c == sc.ch {
            count += 1;
        }
        // hit a terminating character
        else if !is_a_space_or_tab(c) || sc.current_pos as isize + i == end_pos {
            // Are we a valid HRULE
            if (is_newline(c) || sc.current_pos as isize + i == end_pos)
                && count >= 20
                && !has_prev_line_content(sc)
            {
                sc.set_state(SCE_TXT2TAGS_HRULE);
                sc.forward_by(i);
                sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                return true;
            } else {
                sc.set_state(SCE_TXT2TAGS_DEFAULT);
                return false;
            }
        }
    }
}

pub struct LexerTxt2tags {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerTxt2tags {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTxt2tags {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_TXT2TAGS_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColorizeTxt2tagsDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let end_pos = start_pos as isize + length;
        let mut prechar_count = 0;

        let mut sc = StyleContext::new(start_pos, length, init_style, LexAccessor::new(doc));

        while sc.more() {
            // Skip past escaped characters
            if sc.ch == i32::from(b'\\') {
                sc.forward();
                continue;
            }

            // A blockquotes resets the line semantics
            if sc.state == SCE_TXT2TAGS_BLOCKQUOTE {
                sc.forward_by(2);
                sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
            }
            // An option colors the whole line
            if sc.state == SCE_TXT2TAGS_OPTION {
                follow_to_line_end(i32::from(b'%'), SCE_TXT2TAGS_OPTION, end_pos, &mut sc);
            }
            if sc.state == SCE_TXT2TAGS_POSTPROC {
                follow_to_line_end(i32::from(b'%'), SCE_TXT2TAGS_POSTPROC, end_pos, &mut sc);
            }
            if sc.state == SCE_TXT2TAGS_PREPROC {
                follow_to_line_end(i32::from(b'%'), SCE_TXT2TAGS_PREPROC, end_pos, &mut sc);
            }
            // A comment colors the whole line
            if sc.state == SCE_TXT2TAGS_COMMENT {
                follow_to_line_end(i32::from(b'%'), SCE_TXT2TAGS_COMMENT, end_pos, &mut sc);
            }
            // Conditional state-based actions
            if sc.state == SCE_TXT2TAGS_CODE2 {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.matches(b"``") && sc.get_relative(-2, 0) != i32::from(b' ') {
                    sc.forward_by(2);
                    sc.set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // Table
            else if sc.state == SCE_TXT2TAGS_CODE {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.ch == i32::from(b'|') && sc.ch_prev != i32::from(b' ') {
                    sc.forward_set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // Strong
            else if sc.state == SCE_TXT2TAGS_STRONG1 {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.matches(b"**") && sc.ch_prev != i32::from(b' ') {
                    sc.forward_by(2);
                    sc.set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // Emphasis
            else if sc.state == SCE_TXT2TAGS_EM1 {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.matches(b"//") && sc.ch_prev != i32::from(b' ') {
                    sc.forward_by(2);
                    sc.forward_set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // Underline
            else if sc.state == SCE_TXT2TAGS_EM2 {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.matches(b"__") && sc.ch_prev != i32::from(b' ') {
                    sc.forward_by(2);
                    sc.forward_set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // codeblock
            else if sc.state == SCE_TXT2TAGS_CODEBK {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.at_line_start && sc.matches(b"```") {
                    let mut i: isize = 1;
                    while !is_newline(sc.get_relative(i, 0))
                        && sc.current_pos as isize + i < end_pos
                    {
                        i += 1;
                    }
                    sc.forward_by(i);
                    sc.set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // strikeout
            else if sc.state == SCE_TXT2TAGS_STRIKEOUT {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
                if sc.matches(b"--") && sc.ch_prev != i32::from(b' ') {
                    sc.forward_by(2);
                    sc.set_state(SCE_TXT2TAGS_DEFAULT);
                }
            }
            // Headers
            else if sc.state == SCE_TXT2TAGS_LINE_BEGIN {
                if sc.matches(b"======") {
                    sc.set_state(SCE_TXT2TAGS_HEADER6);
                    sc.forward();
                } else if sc.matches(b"=====") {
                    sc.set_state(SCE_TXT2TAGS_HEADER5);
                    sc.forward();
                } else if sc.matches(b"====") {
                    sc.set_state(SCE_TXT2TAGS_HEADER4);
                    sc.forward();
                } else if sc.matches(b"===") {
                    sc.set_state(SCE_TXT2TAGS_HEADER3);
                    sc.forward();
                } else if sc.matches(b"==") {
                    sc.set_state(SCE_TXT2TAGS_HEADER2);
                    sc.forward();
                } else if sc.matches(b"=") {
                    // Catch the special case of an unordered list
                    if sc.ch_next == i32::from(b'.') && is_a_space_or_tab(sc.get_relative(2, 0)) {
                        prechar_count = 0;
                        sc.set_state(SCE_TXT2TAGS_PRECHAR);
                    } else {
                        sc.set_state(SCE_TXT2TAGS_HEADER1);
                        sc.forward();
                    }
                }
                // Numbered title
                else if sc.matches(b"++++++") {
                    sc.set_state(SCE_TXT2TAGS_HEADER6);
                    sc.forward();
                } else if sc.matches(b"+++++") {
                    sc.set_state(SCE_TXT2TAGS_HEADER5);
                    sc.forward();
                } else if sc.matches(b"++++") {
                    sc.set_state(SCE_TXT2TAGS_HEADER4);
                    sc.forward();
                } else if sc.matches(b"+++") {
                    sc.set_state(SCE_TXT2TAGS_HEADER3);
                    sc.forward();
                } else if sc.matches(b"++") {
                    sc.set_state(SCE_TXT2TAGS_HEADER2);
                    sc.forward();
                } else if sc.matches(b"+") {
                    // Catch the special case of an unordered list
                    if sc.ch_next == i32::from(b' ') && is_a_space_or_tab(sc.get_relative(1, 0)) {
                        sc.set_state(SCE_TXT2TAGS_OLIST_ITEM);
                        sc.forward_by(2);
                        sc.set_state(SCE_TXT2TAGS_DEFAULT);
                    } else {
                        sc.set_state(SCE_TXT2TAGS_HEADER1);
                        sc.forward();
                    }
                }
                // Codeblock
                else if sc.matches(b"```") {
                    if !has_prev_line_content(&mut sc) {
                        sc.set_state(SCE_TXT2TAGS_CODEBK);
                    } else {
                        sc.set_state(SCE_TXT2TAGS_DEFAULT);
                    }
                }
                // Preproc
                else if sc.matches(b"%!preproc") {
                    sc.set_state(SCE_TXT2TAGS_PREPROC);
                }
                // Postproc
                else if sc.matches(b"%!postproc") {
                    sc.set_state(SCE_TXT2TAGS_POSTPROC);
                }
                // Option
                else if sc.matches(b"%!") {
                    sc.set_state(SCE_TXT2TAGS_OPTION);
                }
                // Comment
                else if sc.ch == i32::from(b'%') {
                    sc.set_state(SCE_TXT2TAGS_COMMENT);
                }
                // list
                else if sc.ch == i32::from(b'-') {
                    prechar_count = 0;
                    sc.set_state(SCE_TXT2TAGS_PRECHAR);
                }
                // def list
                else if sc.ch == i32::from(b':') {
                    prechar_count = 0;
                    sc.set_state(SCE_TXT2TAGS_OLIST_ITEM);
                    sc.forward_by(1);
                    sc.set_state(SCE_TXT2TAGS_PRECHAR);
                } else if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                } else {
                    prechar_count = 0;
                    sc.set_state(SCE_TXT2TAGS_PRECHAR);
                }
            }
            // The header lasts until the newline
            else if sc.state == SCE_TXT2TAGS_HEADER1
                || sc.state == SCE_TXT2TAGS_HEADER2
                || sc.state == SCE_TXT2TAGS_HEADER3
                || sc.state == SCE_TXT2TAGS_HEADER4
                || sc.state == SCE_TXT2TAGS_HEADER5
                || sc.state == SCE_TXT2TAGS_HEADER6
            {
                if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
            }

            // New state only within the initial whitespace
            if sc.state == SCE_TXT2TAGS_PRECHAR {
                // Blockquote
                if sc.matches(b"\"\"\"") && prechar_count < 5 {
                    sc.set_state(SCE_TXT2TAGS_BLOCKQUOTE);
                    sc.forward_by(1);
                }
                // HRule - Total of 20 or more hyphens, asterisks, or
                // underscores on a line by themselves
                else if (sc.ch == i32::from(b'-')) && is_valid_hrule(end_pos, &mut sc) {
                    // State already set by IsValidHrule
                }
                // Unordered list
                else if (sc.ch == i32::from(b'-')) && is_a_space_or_tab(sc.ch_next) {
                    sc.set_state(SCE_TXT2TAGS_ULIST_ITEM);
                    sc.forward_set_state(SCE_TXT2TAGS_DEFAULT);
                }
                // Ordered list
                else if is_a_digit(sc.ch) {
                    let mut digit_count: isize = 0;
                    loop {
                        digit_count += 1;
                        if !is_a_digit(sc.get_relative(digit_count, 0)) {
                            break;
                        }
                    }
                    if sc.get_relative(digit_count, 0) == i32::from(b'.')
                        && is_a_space_or_tab(sc.get_relative(digit_count + 1, 0))
                    {
                        sc.set_state(SCE_TXT2TAGS_OLIST_ITEM);
                        sc.forward_by(digit_count + 1);
                        sc.set_state(SCE_TXT2TAGS_DEFAULT);
                    }
                }
                // Alternate Ordered list
                else if sc.ch == i32::from(b'+')
                    && sc.ch_next == i32::from(b' ')
                    && is_a_space_or_tab(sc.get_relative(2, 0))
                {
                    // Detected but not styled by the reference
                } else if sc.ch != i32::from(b' ') || prechar_count > 2 {
                    sc.set_state(SCE_TXT2TAGS_DEFAULT);
                } else {
                    prechar_count += 1;
                }
            }

            // New state anywhere in doc
            if sc.state == SCE_TXT2TAGS_DEFAULT {
                // Links and Images
                if sc.matches(b"![") || sc.ch == i32::from(b'[') {
                    let mut i: isize = 0;
                    let mut j: isize = 0;
                    let mut k: isize = 0;
                    let len = end_pos - sc.current_pos as isize;
                    while i < len {
                        i += 1;
                        if sc.get_relative(i, 0) == i32::from(b']')
                            && sc.get_relative(i - 1, 0) != i32::from(b'\\')
                        {
                            break;
                        }
                    }
                    if sc.get_relative(i, 0) == i32::from(b']') {
                        j = i;
                        i += 1;
                        if sc.get_relative(i, 0) == i32::from(b'(') {
                            while i < len {
                                i += 1;
                                if sc.get_relative(i, 0) == i32::from(b'(')
                                    && sc.get_relative(i - 1, 0) != i32::from(b'\\')
                                {
                                    break;
                                }
                            }
                            if sc.get_relative(i, 0) == i32::from(b'(') {
                                k = i;
                            }
                        } else {
                            let bracket = if sc.get_relative(i, 0) == i32::from(b'[') {
                                true
                            } else {
                                i += 1;
                                sc.get_relative(i, 0) == i32::from(b'[')
                            };
                            if bracket {
                                while i < len {
                                    i += 1;
                                    if sc.get_relative(i, 0) == i32::from(b']')
                                        && sc.get_relative(i - 1, 0) != i32::from(b'\\')
                                    {
                                        break;
                                    }
                                }
                                if sc.get_relative(i, 0) == i32::from(b']') {
                                    k = i;
                                }
                            }
                        }
                    }
                    // At least a link text
                    if j != 0 {
                        sc.set_state(SCE_TXT2TAGS_LINK);
                        sc.forward_by(j);
                        // Also has a URL or reference portion
                        if k != 0 {
                            sc.forward_by(k - j);
                        }
                        sc.forward_set_state(SCE_TXT2TAGS_DEFAULT);
                    }
                }
                // Code - also a special case for alternate inside spacing
                if sc.matches(b"``") && sc.get_relative(3, 0) != i32::from(b' ') {
                    sc.set_state(SCE_TXT2TAGS_CODE2);
                    sc.forward();
                } else if sc.ch == i32::from(b'|') && sc.get_relative(3, 0) != i32::from(b' ') {
                    sc.set_state(SCE_TXT2TAGS_CODE);
                }
                // Strong
                else if sc.matches(b"**") && sc.get_relative(2, 0) != i32::from(b' ') {
                    sc.set_state(SCE_TXT2TAGS_STRONG1);
                    sc.forward();
                }
                // Emphasis
                else if sc.matches(b"//") && sc.get_relative(2, 0) != i32::from(b' ') {
                    sc.set_state(SCE_TXT2TAGS_EM1);
                    sc.forward();
                } else if sc.matches(b"__") && sc.get_relative(2, 0) != i32::from(b' ') {
                    sc.set_state(SCE_TXT2TAGS_EM2);
                    sc.forward();
                }
                // Strikeout
                else if sc.matches(b"--") && sc.get_relative(2, 0) != i32::from(b' ') {
                    sc.set_state(SCE_TXT2TAGS_STRIKEOUT);
                    sc.forward();
                }
                // Beginning of line
                else if is_newline(sc.ch) {
                    sc.set_state(SCE_TXT2TAGS_LINE_BEGIN);
                }
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerTxt2tags {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for this lexer.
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
        if n >= 0 && (n as usize) < NUM_TXT2TAGS_WORD_LISTS {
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
        "txt2tags".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TXT2TAGS
    }
}

/// Module descriptor for the `txt2tags` lexer.
pub static LM_TXT2TAGS: LexerModule = LexerModule {
    language: SCLEX_TXT2TAGS,
    language_name: "txt2tags",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerTxt2tags::new()),
};
