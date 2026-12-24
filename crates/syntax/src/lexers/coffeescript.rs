//! Lexer for CoffeeScript.
//!
//! Port of Lexilla's `lexers/LexCoffeeScript.cxx` (based on the Scintilla
//! C++ lexer by Eric Promislow, with `#{}` string interpolation borrowed
//! from the Ruby lexer): `#` and `###` comments, regex detection from the
//! previous non-white character or a preceding keyword (with the
//! postfix-operator disambiguation), `///` verbose regexes with `#`
//! comment lines, `#{}` interpolation into nested states, `@instance`
//! properties, and Python-style indentation folding with comment-block
//! folding under `fold.coffeescript.comment`.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, is_lower_case, isoperator,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const COFFEESCRIPT_WORD_LISTS: &[&str] =
    &["Keywords", "Secondary keywords", "Unused", "Global classes"];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads lists 0, 1 and 3.
const NUM_COFFEESCRIPT_WORD_LISTS: usize = 9;

/// `setOKBeforeRE`.
const SET_OK_BEFORE_RE: CharacterSet = CharacterSet::new(SetBase::None, "([{=,:;!%^&*|?~+-", false);

/// `setCouldBePostOp`.
const SET_COULD_BE_POST_OP: CharacterSet = CharacterSet::new(SetBase::None, "+-", false);

/// `setWordStart`.
const SET_WORD_START: CharacterSet = CharacterSet::new(SetBase::Alpha, "_$@", true);

/// `setWord`.
const SET_WORD: CharacterSet = CharacterSet::new(SetBase::AlphaNum, "._$", true);

/// `IsSpaceEquiv`.
fn is_space_equiv(state: i32) -> bool {
    state == SCE_COFFEESCRIPT_DEFAULT
        || state == SCE_COFFEESCRIPT_COMMENTLINE
        || state == SCE_COFFEESCRIPT_COMMENTBLOCK
        || state == SCE_COFFEESCRIPT_VERBOSE_REGEX
        || state == SCE_COFFEESCRIPT_VERBOSE_REGEX_COMMENT
        || state == SCE_COFFEESCRIPT_WORD
        || state == SCE_COFFEESCRIPT_REGEX
}

/// Maximum number of nested `#{}` interpolations tracked
/// (`INNER_STRINGS_MAX_COUNT`).
const INNER_STRINGS_MAX_COUNT: usize = 5;

/// Store the current lexer state and brace count prior to starting a new
/// `#{}` interpolation level (`enterInnerExpression`).
fn enter_inner_expression(
    inner_string_types: &mut [i32; INNER_STRINGS_MAX_COUNT],
    inner_expn_brace_counts: &mut [i32; INNER_STRINGS_MAX_COUNT],
    inner_string_count: &mut i32,
    state: i32,
    brace_counts: &mut i32,
) {
    inner_string_types[*inner_string_count as usize] = state;
    inner_expn_brace_counts[*inner_string_count as usize] = *brace_counts;
    *brace_counts = 0;
    *inner_string_count += 1;
}

/// Restore the lexer state and brace count for the previous `{}`
/// interpolation level (`exitInnerExpression`).
fn exit_inner_expression(
    inner_string_types: &[i32; INNER_STRINGS_MAX_COUNT],
    inner_expn_brace_counts: &[i32; INNER_STRINGS_MAX_COUNT],
    inner_string_count: &mut i32,
    brace_counts: &mut i32,
) -> i32 {
    *inner_string_count -= 1;
    *brace_counts = inner_expn_brace_counts[*inner_string_count as usize];
    inner_string_types[*inner_string_count as usize]
}

/// `FollowsPostfixOperator`: whether the '+'/'-' at the current position
/// was preceded by the same character (a `++`/`--` postfix operator).
fn follows_postfix_operator(sc: &mut StyleContext<'_>) -> bool {
    let mut pos = sc.current_pos as isize;
    loop {
        pos -= 1;
        if pos <= 0 {
            return false;
        }
        let ch = sc.styler.safe_get_char_at(pos, 0);
        if ch == b'+' || ch == b'-' {
            return sc.styler.safe_get_char_at(pos - 1, 0) == ch;
        }
    }
}

/// `followsKeyword`: whether the previous non-blank text on this line was
/// styled as a keyword.
fn follows_keyword(sc: &mut StyleContext<'_>) -> bool {
    let pos = sc.current_pos as isize;
    let current_line = sc.styler.get_line(pos);
    let line_start_pos = sc.styler.line_start(current_line);
    let mut pos = pos;
    loop {
        pos -= 1;
        if pos <= line_start_pos {
            break;
        }
        let ch = sc.styler.safe_get_char_at(pos, b' ');
        if ch != b' ' && ch != b'\t' {
            break;
        }
    }
    sc.styler.flush();
    i32::from(sc.styler.style_at(pos)) == SCE_COFFEESCRIPT_WORD
}

/// `isoperator(static_cast<char>(ch))` of the reference: the character is
/// truncated to a `char` before the test.
fn is_operator_cs(ch: i32) -> bool {
    isoperator(((ch & 0xff) as u8) as i8 as i32)
}

pub struct LexerCoffeescript {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerCoffeescript {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCoffeescript {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_COFFEESCRIPT_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseCoffeeScriptDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let mut ch_prev_non_white = i32::from(b' ');

        // These vars track our instances of "...#{,,,'..#{,,,}...',,,}..."
        let mut inner_string_types = [0i32; INNER_STRINGS_MAX_COUNT];
        let mut inner_expn_brace_counts = [0i32; INNER_STRINGS_MAX_COUNT];
        let mut inner_string_count = 0i32;
        let mut brace_counts = 0i32; // Number of #{ ... } things within an expression

        // Look back to set chPrevNonWhite properly for better regex colouring.
        let mut start_pos = start_pos as isize;
        let mut init_style = init_style;
        let end_pos = start_pos + length;
        if start_pos > 0 && is_space_equiv(init_style) {
            let mut back = start_pos;
            styler.flush();
            loop {
                if back > 0 {
                    back -= 1;
                    if !is_space_equiv(i32::from(styler.style_at(back))) {
                        break;
                    }
                } else {
                    break;
                }
            }
            if i32::from(styler.style_at(back)) == SCE_COFFEESCRIPT_OPERATOR {
                ch_prev_non_white = i32::from(styler.safe_get_char_at(back, b' '));
            }
            if start_pos != back {
                init_style = i32::from(styler.style_at(back));
                if is_space_equiv(init_style) {
                    init_style = SCE_COFFEESCRIPT_DEFAULT;
                }
            }
            start_pos = back;
        }

        let mut sc = StyleContext::new(start_pos as usize, end_pos - start_pos, init_style, styler);

        while sc.more() {
            // Determine if the current state should terminate.
            match sc.state {
                SCE_COFFEESCRIPT_OPERATOR => {
                    sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                }
                SCE_COFFEESCRIPT_NUMBER => {
                    // We accept almost anything because of hex. and number suffixes
                    if !SET_WORD.contains(sc.ch) || sc.matches2(b'.', b'.') {
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_IDENTIFIER => {
                    if !SET_WORD.contains(sc.ch)
                        || (sc.ch == i32::from(b'.'))
                        || (sc.ch == i32::from(b'$'))
                    {
                        let mut s = [0u8; 1000];
                        let len = sc.get_current_len(&mut s);
                        let word = &s[..len];

                        if self.keywords[0].in_list(word) {
                            sc.change_state(SCE_COFFEESCRIPT_WORD);
                        } else if self.keywords[1].in_list(word) {
                            sc.change_state(SCE_COFFEESCRIPT_WORD2);
                        } else if self.keywords[3].in_list(word) {
                            sc.change_state(SCE_COFFEESCRIPT_GLOBALCLASS);
                        } else if sc.length_current() > 0 && s[0] == b'@' {
                            sc.change_state(SCE_COFFEESCRIPT_INSTANCEPROPERTY);
                        }
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_WORD
                | SCE_COFFEESCRIPT_WORD2
                | SCE_COFFEESCRIPT_GLOBALCLASS
                | SCE_COFFEESCRIPT_INSTANCEPROPERTY => {
                    if !SET_WORD.contains(sc.ch) {
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_STRING => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_COFFEESCRIPT_DEFAULT);
                    } else if sc.ch == i32::from(b'#')
                        && sc.ch_next == i32::from(b'{')
                        && inner_string_count < INNER_STRINGS_MAX_COUNT as i32
                    {
                        // process interpolated code #{ ... }
                        enter_inner_expression(
                            &mut inner_string_types,
                            &mut inner_expn_brace_counts,
                            &mut inner_string_count,
                            sc.state,
                            &mut brace_counts,
                        );
                        sc.set_state(SCE_COFFEESCRIPT_OPERATOR);
                        sc.forward_set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_CHARACTER => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_REGEX => {
                    if sc.at_line_start {
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    } else if sc.ch == i32::from(b'/') {
                        sc.forward();
                        while (sc.ch < 0x80) && is_lower_case(sc.ch) {
                            sc.forward(); // gobble regex flags
                        }
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    } else if sc.ch == i32::from(b'\\') {
                        // Gobble up the quoted character
                        if sc.ch_next == i32::from(b'\\') || sc.ch_next == i32::from(b'/') {
                            sc.forward();
                        }
                    }
                }
                SCE_COFFEESCRIPT_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_COFFEESCRIPT_DEFAULT);
                    }
                }
                SCE_COFFEESCRIPT_COMMENTBLOCK => {
                    if sc.matches(b"###") {
                        sc.forward();
                        sc.forward();
                        sc.forward_set_state(SCE_COFFEESCRIPT_DEFAULT);
                    } else if sc.ch == i32::from(b'\\') {
                        sc.forward();
                    }
                }
                SCE_COFFEESCRIPT_VERBOSE_REGEX => {
                    if sc.matches(b"///") {
                        sc.forward();
                        sc.forward();
                        sc.forward_set_state(SCE_COFFEESCRIPT_DEFAULT);
                    } else if sc.matches_char(b'#') {
                        sc.set_state(SCE_COFFEESCRIPT_VERBOSE_REGEX_COMMENT);
                    } else if sc.ch == i32::from(b'\\') {
                        sc.forward();
                    }
                }
                SCE_COFFEESCRIPT_VERBOSE_REGEX_COMMENT => {
                    if sc.at_line_start {
                        sc.set_state(SCE_COFFEESCRIPT_VERBOSE_REGEX);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_COFFEESCRIPT_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_COFFEESCRIPT_NUMBER);
                } else if SET_WORD_START.contains(sc.ch) {
                    sc.set_state(SCE_COFFEESCRIPT_IDENTIFIER);
                } else if sc.matches(b"///") {
                    sc.set_state(SCE_COFFEESCRIPT_VERBOSE_REGEX);
                    sc.forward();
                    sc.forward();
                } else if sc.ch == i32::from(b'/')
                    && (SET_OK_BEFORE_RE.contains(ch_prev_non_white) || follows_keyword(&mut sc))
                    && (!SET_COULD_BE_POST_OP.contains(ch_prev_non_white)
                        || !follows_postfix_operator(&mut sc))
                {
                    sc.set_state(SCE_COFFEESCRIPT_REGEX); // JavaScript's RegEx
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_COFFEESCRIPT_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_COFFEESCRIPT_CHARACTER);
                } else if sc.ch == i32::from(b'#') {
                    if sc.matches(b"###") {
                        sc.set_state(SCE_COFFEESCRIPT_COMMENTBLOCK);
                        sc.forward();
                        sc.forward();
                    } else {
                        sc.set_state(SCE_COFFEESCRIPT_COMMENTLINE);
                    }
                } else if is_operator_cs(sc.ch) {
                    sc.set_state(SCE_COFFEESCRIPT_OPERATOR);
                    // Handle '..' and '...' operators correctly.
                    if sc.ch == i32::from(b'.') {
                        let mut i = 0;
                        while i < 2 && sc.ch_next == i32::from(b'.') {
                            i += 1;
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'{') {
                        brace_counts += 1;
                    } else if sc.ch == i32::from(b'}') {
                        brace_counts -= 1;
                        if brace_counts <= 0 && inner_string_count > 0 {
                            // Return to previous state before #{ ... }
                            sc.forward_set_state(exit_inner_expression(
                                &inner_string_types,
                                &inner_expn_brace_counts,
                                &mut inner_string_count,
                                &mut brace_counts,
                            ));
                            continue; // skip sc.Forward() at loop end
                        }
                    }
                }
            }

            if !is_a_space(sc.ch) && !is_space_equiv(sc.state) {
                ch_prev_non_white = sc.ch;
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `FoldCoffeeScriptDoc` — a simplified version of FoldPyDoc.
    fn fold_coffeescript(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let max_pos = start_pos as isize + length;
        let max_lines = styler.get_line(max_pos - 1); // Requested last line
        let doc_lines = styler.get_line(styler.length() - 1); // Available last line

        // property fold.coffeescript.comment
        // Set to 1 to allow folding of comment blocks in CoffeeScript.
        let fold_comment = self.props.get_int("fold.coffeescript.comment", 0) != 0;

        let fold_compact = self.props.get_int("fold.compact", 0) != 0;

        // Backtrack to previous non-blank line so we can determine indent
        // level for any white space lines and so we can fix any preceding
        // fold level (which is why we go back at least one line in all
        // cases).
        let mut space_flags = 0i32;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut indent_current = styler.indent_amount(line_current, &mut space_flags, None);
        while line_current > 0 {
            line_current -= 1;
            indent_current = styler.indent_amount(line_current, &mut space_flags, None);
            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0
                && !is_comment_line(line_current, &mut styler)
            {
                break;
            }
        }
        let mut indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;

        // Set up initial loop state
        let mut prev_comment = false;
        if line_current >= 1 {
            prev_comment = fold_comment && is_comment_line(line_current - 1, &mut styler);
        }

        // Process all characters to end of requested range
        // or comment that hangs over the end of the range. Cap processing
        // in all cases to end of document (in case of comment at end).
        while (line_current <= doc_lines) && ((line_current <= max_lines) || prev_comment) {
            // Gather info
            let mut lev = indent_current;
            let mut line_next = line_current + 1;
            let mut indent_next = indent_current;
            if line_next <= doc_lines {
                // Information about next line is only available if not at
                // end of document.
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
            }
            let comment = fold_comment && is_comment_line(line_current, &mut styler);
            let comment_start = comment
                && !prev_comment
                && (line_next <= doc_lines)
                && is_comment_line(line_next, &mut styler)
                && (lev > SC_FOLDLEVELBASE);
            let comment_continue = comment && prev_comment;
            if !comment {
                indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;
            }
            if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                indent_next = SC_FOLDLEVELWHITEFLAG | indent_current_level;
            }

            if comment_start {
                // Place fold point at start of a block of comments
                lev |= SC_FOLDLEVELHEADERFLAG;
            } else if comment_continue {
                // Add level to rest of lines in the block
                lev += 1;
            }

            // Skip past any blank lines for next indent level info; we skip
            // also comments (all comments, not just those starting in column
            // 0) which effectively folds them into surrounding code rather
            // than screwing up folding.
            while (line_next < doc_lines)
                && (((indent_next & SC_FOLDLEVELWHITEFLAG) != 0)
                    || ((line_next <= doc_lines) && is_comment_line(line_next, &mut styler)))
            {
                line_next += 1;
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
            }

            let level_after_comments = indent_next & SC_FOLDLEVELNUMBERMASK;
            let level_before_comments = indent_current_level.max(level_after_comments);

            // Now set all the indent levels on the lines we skipped.
            // Do this from end to start. Once we encounter one line which
            // is indented more than the line after the end of the
            // comment-block, use the level of the block before.
            let mut skip_line = line_next;
            let mut skip_level = level_after_comments;

            loop {
                skip_line -= 1;
                if skip_line <= line_current {
                    break;
                }
                let skip_line_indent = styler.indent_amount(skip_line, &mut space_flags, None);

                if fold_compact {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > level_after_comments {
                        skip_level = level_before_comments;
                    }

                    let white_flag = skip_line_indent & SC_FOLDLEVELWHITEFLAG;

                    styler.set_level(skip_line, skip_level | white_flag);
                } else {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > level_after_comments
                        && (skip_line_indent & SC_FOLDLEVELWHITEFLAG) == 0
                        && !is_comment_line(skip_line, &mut styler)
                    {
                        skip_level = level_before_comments;
                    }

                    styler.set_level(skip_line, skip_level);
                }
            }

            // Set fold header on non-comment line
            if !comment && (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                if (indent_current & SC_FOLDLEVELNUMBERMASK)
                    < (indent_next & SC_FOLDLEVELNUMBERMASK)
                {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
            }

            // Keep track of block comment state of previous line
            prev_comment = comment_start || comment_continue;

            // Set fold level for this line and move to next line
            styler.set_level(line_current, lev);
            indent_current = indent_next;
            line_current = line_next;
        }
    }
}

/// `IsCommentLine`: whether the line's first non-blank character is `#`.
fn is_comment_line(line: isize, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        if ch == b'#' {
            return true;
        } else if ch != b' ' && ch != b'\t' {
            return false;
        }
        i += 1;
    }
    false
}

impl Lexer5 for LexerCoffeescript {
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

        self.fold_coffeescript(start_pos, length_doc, doc);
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
        crate::option_set::join_word_list_descriptions(COFFEESCRIPT_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_COFFEESCRIPT_WORD_LISTS {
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
        "coffeescript".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_COFFEESCRIPT
    }
}

/// Module descriptor for the `coffeescript` lexer.
pub static LM_COFFEESCRIPT: LexerModule = LexerModule {
    language: SCLEX_COFFEESCRIPT,
    language_name: "coffeescript",
    word_list_descriptions: Some(COFFEESCRIPT_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerCoffeescript::new()),
};
