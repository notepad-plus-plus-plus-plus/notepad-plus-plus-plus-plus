//! Lexer for ECL.
//!
//! Port of Lexilla's `lexers/LexECL.cxx`: a C-like lexer with `#` preprocessor
//! directives (with backslash line continuations), `//`/`/* */` and `///`
//! doxygen comments with doc-keyword/error states, `@"..."` verbatim strings,
//! `u'c'` qualified characters, JavaScript-style `/regex/` after `(=,`,
//! `uuid`-triggered UUID runs, seven keyword lists where list 3 holds value
//! types matched with trailing digits/underscores stripped, and word-list-6
//! doxygen tags checked with the leading marker stripped. The folder folds
//! braces, block comments, `//{`/`//}` boxes, `#region`/`#if`/`#endregion`
//! directives and the `record`/`transform`/`...`/`end` block keywords of
//! keyword list 2 (with `fold.at.else`-style minimum tracking always on).

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, is_a_space_or_tab, is_lower_case, isoperator,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ECL_WORD_LISTS: &[&str] = &["Keywords"];

/// LexerSimple accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads lists 0..6 even though the descriptor only lists the first.
const NUM_ECL_WORD_LISTS: usize = 9;

/// `IsSpaceEquiv`.
fn is_space_equiv(state: i32) -> bool {
    crate::AnyOf!(
        state,
        SCE_ECL_DEFAULT,
        SCE_ECL_COMMENT,
        SCE_ECL_COMMENTLINE,
        SCE_ECL_COMMENTLINEDOC,
        SCE_ECL_COMMENTDOCKEYWORD,
        SCE_ECL_COMMENTDOCKEYWORDERROR,
        SCE_ECL_COMMENTDOC
    )
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    crate::AnyOf!(
        style,
        SCE_ECL_COMMENT,
        SCE_ECL_COMMENTDOC,
        SCE_ECL_COMMENTDOCKEYWORD,
        SCE_ECL_COMMENTDOCKEYWORDERROR
    )
}

/// `MatchNoCase` — case-insensitive match at `pos`; on success the position
/// advances by `s.len() - 1` (kept because the reference relies on the
/// mutated loop index skipping the matched keyword).
fn match_no_case(styler: &mut LexAccessor<'_>, pos: &mut usize, s: &[u8]) -> bool {
    for (i, expected) in s.iter().enumerate() {
        let compare_char = make_lower_case_byte(*expected);
        let styler_char =
            make_lower_case_byte(styler.safe_get_char_at(*pos as isize + i as isize, b' '));
        if compare_char != styler_char {
            return false;
        }
    }
    *pos = pos.wrapping_add(s.len() - 1);
    true
}

pub struct LexerEcl {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerEcl {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerEcl {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_ECL_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseEclDoc`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        // WordList cplusplus; cplusplus.Set("beginc endc");
        // (declared but never read by the reference colouriser)

        let styling_within_preprocessor = false;

        let set_ok_before_re = CharacterSet::new(SetBase::None, "(=,", false);
        let set_doxygen = CharacterSet::new(SetBase::Lower, "$@\\&<>#{}[]", false);
        let set_word_start = CharacterSet::new(SetBase::Alpha, "_", true);
        let set_word = CharacterSet::new(SetBase::AlphaNum, "._", true);
        let set_qualified = CharacterSet::new(SetBase::None, "uUxX", false);

        let mut ch_prev_non_white = i32::from(b' ');
        let mut visible_chars = 0;
        let mut last_word_was_uuid = false;
        let mut style_before_dc_keyword = SCE_ECL_DEFAULT;
        let mut continuation_line = false;

        if init_style == SCE_ECL_PREPROCESSOR {
            // Set continuationLine if last character of previous line is '\'
            let line_current = styler.get_line(start_pos as isize);
            if line_current > 0 {
                let ch_back = styler.safe_get_char_at(start_pos as isize - 1, 0);
                let ch_back2 = styler.safe_get_char_at(start_pos as isize - 2, 0);
                let mut line_end_char = b'!';
                if ch_back2 == b'\r' && ch_back == b'\n' {
                    line_end_char = styler.safe_get_char_at(start_pos as isize - 3, 0);
                } else if ch_back == b'\n' || ch_back == b'\r' {
                    line_end_char = ch_back2;
                }
                continuation_line = line_end_char == b'\\';
            }
        }

        // look back to set chPrevNonWhite properly for better regex colouring
        if start_pos > 0 {
            let mut back = start_pos as isize;
            loop {
                back -= 1;
                if !(back != 0 && is_space_equiv(styler.style_index_at(back))) {
                    break;
                }
            }
            if styler.style_index_at(back) == SCE_ECL_OPERATOR {
                ch_prev_non_white = i32::from(styler.safe_get_char_at(back, b' '));
            }
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_start {
                if sc.state == SCE_ECL_STRING {
                    // Prevent SCE_ECL_STRINGEOL from leaking back to previous line which
                    // ends with a line continuation by locking in the state upto this position.
                    sc.set_state(SCE_ECL_STRING);
                }
                // Reset states to begining of colourise so no surprises
                // if different sets of lines lexed.
                visible_chars = 0;
                last_word_was_uuid = false;
            }

            // Handle line continuation generically.
            if sc.ch == i32::from(b'\\') {
                if sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r') {
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        sc.forward();
                    }
                    continuation_line = true;
                    // The reference `continue` runs the for-increment next.
                    sc.forward();
                    continue;
                }
            }

            // Determine if the current state should terminate.
            match sc.state {
                SCE_ECL_ADDED | SCE_ECL_DELETED | SCE_ECL_CHANGED | SCE_ECL_MOVED => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_OPERATOR => {
                    sc.set_state(SCE_ECL_DEFAULT);
                }
                SCE_ECL_NUMBER => {
                    // We accept almost anything because of hex. and number suffixes
                    if !set_word.contains(sc.ch) {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_IDENTIFIER => {
                    if !set_word.contains(sc.ch) || (sc.ch == i32::from(b'.')) {
                        let mut s = [0u8; 1000];
                        let len = sc.get_current_lowered_len(&mut s);
                        let word = &s[..len];
                        if self.keywords[0].in_list(word) {
                            last_word_was_uuid = word == b"uuid";
                            sc.change_state(SCE_ECL_WORD0);
                        } else if self.keywords[1].in_list(word) {
                            sc.change_state(SCE_ECL_WORD1);
                        } else if self.keywords[2].in_list(word) {
                            sc.change_state(SCE_ECL_WORD2);
                        } else if self.keywords[4].in_list(word) {
                            sc.change_state(SCE_ECL_WORD4);
                        } else if self.keywords[5].in_list(word) {
                            sc.change_state(SCE_ECL_WORD5);
                        } else {
                            // Data types are of from KEYWORD##
                            let mut i = len as isize - 1;
                            while i >= 0
                                && (is_a_digit(i32::from(s[i as usize])) || s[i as usize] == b'_')
                            {
                                i -= 1;
                            }
                            if self.keywords[3].in_list(&s[..(i + 1) as usize]) {
                                sc.change_state(SCE_ECL_WORD3);
                            }
                        }
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_PREPROCESSOR => {
                    if sc.at_line_start && !continuation_line {
                        sc.set_state(SCE_ECL_DEFAULT);
                    } else if styling_within_preprocessor {
                        if is_a_space(sc.ch) {
                            sc.set_state(SCE_ECL_DEFAULT);
                        }
                    } else if sc.matches2(b'/', b'*') || sc.matches2(b'/', b'/') {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_COMMENTDOC => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_ECL_DEFAULT);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev) || sc.ch_prev == i32::from(b'*'))
                            && (!is_a_space(sc.ch_next))
                        {
                            style_before_dc_keyword = SCE_ECL_COMMENTDOC;
                            sc.set_state(SCE_ECL_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_ECL_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_COMMENTLINEDOC => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ECL_DEFAULT);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev)
                            || sc.ch_prev == i32::from(b'/')
                            || sc.ch_prev == i32::from(b'!'))
                            && (!is_a_space(sc.ch_next))
                        {
                            style_before_dc_keyword = SCE_ECL_COMMENTLINEDOC;
                            sc.set_state(SCE_ECL_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_ECL_COMMENTDOCKEYWORD => {
                    if (style_before_dc_keyword == SCE_ECL_COMMENTDOC) && sc.matches2(b'*', b'/') {
                        sc.change_state(SCE_ECL_COMMENTDOCKEYWORDERROR);
                        sc.forward();
                        sc.forward_set_state(SCE_ECL_DEFAULT);
                    } else if !set_doxygen.contains(sc.ch) {
                        let mut s = [0u8; 1000];
                        let len = sc.get_current_lowered_len(&mut s);
                        let word = &s[..len];
                        // `s+1` skips the leading marker character.
                        if !is_a_space(sc.ch) || !self.keywords[6].in_list(&word[1..]) {
                            sc.change_state(SCE_ECL_COMMENTDOCKEYWORDERROR);
                        }
                        sc.set_state(style_before_dc_keyword);
                    }
                }
                SCE_ECL_STRING => {
                    if sc.at_line_end {
                        sc.change_state(SCE_ECL_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_CHARACTER => {
                    if sc.at_line_end {
                        sc.change_state(SCE_ECL_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_REGEX => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ECL_DEFAULT);
                    } else if sc.ch == i32::from(b'/') {
                        sc.forward();
                        while (sc.ch < 0x80) && is_lower_case(sc.ch) {
                            sc.forward(); // gobble regex flags
                        }
                        sc.set_state(SCE_ECL_DEFAULT);
                    } else if sc.ch == i32::from(b'\\') {
                        // Gobble up the quoted character
                        if sc.ch_next == i32::from(b'\\') || sc.ch_next == i32::from(b'/') {
                            sc.forward();
                        }
                    }
                }
                SCE_ECL_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                SCE_ECL_VERBATIM => {
                    if sc.ch == i32::from(b'"') {
                        if sc.ch_next == i32::from(b'"') {
                            sc.forward();
                        } else {
                            sc.forward_set_state(SCE_ECL_DEFAULT);
                        }
                    }
                }
                SCE_ECL_UUID => {
                    if sc.ch == i32::from(b'\r')
                        || sc.ch == i32::from(b'\n')
                        || sc.ch == i32::from(b')')
                    {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            let line_current = sc.styler.get_line(sc.current_pos as isize);
            let line_state = sc.styler.get_line_state(line_current);
            if sc.state == SCE_ECL_DEFAULT {
                if line_state != 0 {
                    sc.set_state(line_state);
                } else if sc.matches2(b'@', b'"') {
                    sc.set_state(SCE_ECL_VERBATIM);
                    sc.forward();
                } else if set_qualified.contains(sc.ch) && sc.ch_next == i32::from(b'\'') {
                    sc.set_state(SCE_ECL_CHARACTER);
                    sc.forward();
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    if last_word_was_uuid {
                        sc.set_state(SCE_ECL_UUID);
                        last_word_was_uuid = false;
                    } else {
                        sc.set_state(SCE_ECL_NUMBER);
                    }
                } else if set_word_start.contains(sc.ch) || (sc.ch == i32::from(b'@')) {
                    if last_word_was_uuid {
                        sc.set_state(SCE_ECL_UUID);
                        last_word_was_uuid = false;
                    } else {
                        sc.set_state(SCE_ECL_IDENTIFIER);
                    }
                } else if sc.matches2(b'/', b'*') {
                    if sc.matches(b"/**") || sc.matches(b"/*!") {
                        // Support of Qt/Doxygen doc. style
                        sc.set_state(SCE_ECL_COMMENTDOC);
                    } else {
                        sc.set_state(SCE_ECL_COMMENT);
                    }
                    // Eat the * so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.matches2(b'/', b'/') {
                    if (sc.matches(b"///") && !sc.matches(b"////")) || sc.matches(b"//!") {
                        // Support of Qt/Doxygen doc. style
                        sc.set_state(SCE_ECL_COMMENTLINEDOC);
                    } else {
                        sc.set_state(SCE_ECL_COMMENTLINE);
                    }
                } else if sc.ch == i32::from(b'/') && set_ok_before_re.contains(ch_prev_non_white) {
                    sc.set_state(SCE_ECL_REGEX); // JavaScript's RegEx
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_ECL_CHARACTER);
                } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                    // Preprocessor commands are alone on their line
                    sc.set_state(SCE_ECL_PREPROCESSOR);
                    // Skip whitespace between # and preprocessor word
                    loop {
                        sc.forward();
                        if !((sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_ECL_DEFAULT);
                    }
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_ECL_OPERATOR);
                }
            }

            if !is_a_space(sc.ch) && !is_space_equiv(sc.state) {
                ch_prev_non_white = sc.ch;
                visible_chars += 1;
            }
            continuation_line = false;
            sc.forward();
        }
        sc.complete();
    }

    /// `FoldEclDoc` — store both the current line's fold level and the next
    /// line's in the level store to make it easy to pick up with each
    /// increment and to make it possible to fiddle the current level for
    /// "} else {".
    fn fold_ecl(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let fold_comment = true;
        let fold_preprocessor = true;
        let fold_compact = true;
        let fold_at_else = true;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos.wrapping_add(length as usize);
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
        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i as isize + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i as isize + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if fold_comment && is_stream_comment_style(style) {
                if !is_stream_comment_style(style_prev) && (style_prev != SCE_ECL_COMMENTLINEDOC) {
                    level_next += 1;
                } else if !is_stream_comment_style(style_next)
                    && (style_next != SCE_ECL_COMMENTLINEDOC)
                    && !at_eol
                {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_next -= 1;
                }
            }
            if fold_comment && (style == SCE_ECL_COMMENTLINE) {
                if (ch == b'/') && (ch_next == b'/') {
                    let ch_next2 = styler.safe_get_char_at(i as isize + 2, b' ');
                    if ch_next2 == b'{' {
                        level_next += 1;
                    } else if ch_next2 == b'}' {
                        level_next -= 1;
                    }
                }
            }
            if fold_preprocessor && (style == SCE_ECL_PREPROCESSOR) {
                if ch == b'#' {
                    let mut j = i + 1;
                    while (j < end_pos)
                        && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j as isize, b' ')))
                    {
                        j += 1;
                    }
                    let mut jj = j;
                    if match_no_case(&mut styler, &mut jj, b"region")
                        || match_no_case(&mut styler, &mut jj, b"if")
                    {
                        level_next += 1;
                    } else if match_no_case(&mut styler, &mut jj, b"endregion")
                        || match_no_case(&mut styler, &mut jj, b"end")
                    {
                        level_next -= 1;
                    }
                }
            }
            if style == SCE_ECL_OPERATOR {
                if ch == b'{' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }
            if style == SCE_ECL_WORD2 {
                if match_no_case(&mut styler, &mut i, b"record")
                    || match_no_case(&mut styler, &mut i, b"transform")
                    || match_no_case(&mut styler, &mut i, b"type")
                    || match_no_case(&mut styler, &mut i, b"function")
                    || match_no_case(&mut styler, &mut i, b"module")
                    || match_no_case(&mut styler, &mut i, b"service")
                    || match_no_case(&mut styler, &mut i, b"interface")
                    || match_no_case(&mut styler, &mut i, b"ifblock")
                    || match_no_case(&mut styler, &mut i, b"macro")
                    || match_no_case(&mut styler, &mut i, b"beginc++")
                {
                    level_next += 1;
                } else if match_no_case(&mut styler, &mut i, b"endmacro")
                    || match_no_case(&mut styler, &mut i, b"endc++")
                    || match_no_case(&mut styler, &mut i, b"end")
                {
                    level_next -= 1;
                }
            }

            if at_eol || (i == end_pos.wrapping_sub(1)) {
                let mut level_use = level_current;
                if fold_at_else {
                    level_use = level_min_current;
                }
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
                if at_eol && (i as isize == styler.length() - 1) {
                    // There is an empty line at end of file so give it same level and empty
                    styler.set_level(
                        line_current,
                        (level_current | level_current << 16) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
                visible_chars = 0;
            }
            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerEcl {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc, start_pos, length_doc, init_style,
        );

        self.fold_ecl(start_pos, length_doc, init_style, doc);
    }

    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(ECL_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_ECL_WORD_LISTS {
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
        "ecl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ECL
    }
}

/// Module descriptor for the `ecl` lexer.
pub static LM_ECL: LexerModule = LexerModule {
    language: SCLEX_ECL,
    language_name: "ecl",
    word_list_descriptions: Some(ECL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerEcl::new()),
};
