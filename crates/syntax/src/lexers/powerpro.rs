//! Lexer for PowerPro.
//!
//! Port of Lexilla's `lexers/LexPowerPro.cxx` (written by Christopher Bean,
//! borrowing from LexAU3/LexCPP/LexVB): `//` and leading-`;` line comments,
//! `/* */` block comments, `?""` verbatim and `?#` alternate-quoted strings,
//! `;;+` line continuations, `function <name>` and `@label` function
//! highlighting, and a trailing-word buffer (`s_save`) so the last keyword at
//! end of file is still classified. The reference registers a plain
//! colouriser/folder pair through `LexerSimple` (always case-insensitive), so
//! folding is gated on the `fold` property. The folder reconstructs each
//! line's first word (up to 9 characters), tracks `if … do` one-liners,
//! `for`/`endif`/`endfor`, function/label blocks and `else`/`elseif`
//! reopeners, plus block comment folding with `fold.comment=2` folding
//! inside comments.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space_or_tab, isoperator, isspacechar, make_lower_case,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const POWERPRO_WORD_LISTS: &[&str] = &[
    "Keyword list 1",
    "Keyword list 2",
    "Keyword list 3",
    "Keyword list 4",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads the first four.
const NUM_POWERPRO_WORD_LISTS: usize = 9;

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_POWERPRO_COMMENTBLOCK
}

/// `IsLineEndChar` — LF, FF or CR.
fn is_line_end_char(ch: u8) -> bool {
    ch == 0x0a || ch == 0x0c || ch == 0x0d
}

/// Whether a raw byte is a positive `char` value like the reference's
/// `ch > 0` checks (plain `char` is signed; bytes >= 0x80 are negative and
/// fail those guards).
fn is_positive_char(ch: u8) -> bool {
    (ch as i8) > 0
}

/// `IsContinuationLine` — whether the line ends with `;;+` (the reference
/// keeps checking the line's first character style while walking the end
/// position backwards).
fn is_continuation_line(styler: &mut LexAccessor<'_>, sz_line: SciPosition) -> bool {
    let start_pos = styler.line_start(sz_line);
    let mut end_pos = styler.line_start(sz_line + 1) - 2;
    while start_pos < end_pos {
        let style_ch = i32::from(styler.style_at(start_pos));
        if style_ch != SCE_POWERPRO_COMMENTBLOCK {
            let ch = styler.safe_get_char_at(end_pos, b' ');
            let ch_prev = styler.safe_get_char_at(end_pos - 1, b' ');
            let ch_prev_prev = styler.safe_get_char_at(end_pos - 2, b' ');
            if is_positive_char(ch)
                && is_positive_char(ch_prev)
                && is_positive_char(ch_prev_prev)
                && !isspacechar(i32::from(ch))
                && !isspacechar(i32::from(ch_prev))
                && !isspacechar(i32::from(ch_prev_prev))
            {
                return ch_prev_prev == b';' && ch_prev == b';' && ch == b'+';
            }
        }
        end_pos -= 1; // skip to next char
    }
    false
}

/// `GetStyleFirstWord` — style of the first non-space character of a line,
/// needed for comment lines not starting on pos 1.
fn get_style_first_word(styler: &mut LexAccessor<'_>, sz_line: SciPosition) -> i32 {
    let mut start_pos = styler.line_start(sz_line);
    let end_pos = styler.line_start(sz_line + 1) - 1;
    let mut ch = styler.safe_get_char_at(start_pos, b' ');

    while is_positive_char(ch) && isspacechar(i32::from(ch)) && start_pos < end_pos {
        start_pos += 1; // skip to next char
        ch = styler.safe_get_char_at(start_pos, b' ');
    }
    i32::from(styler.style_at(start_pos))
}

/// `IsFunction` — returns true if there is a `function ` declaration to
/// highlight (used to highlight `<name>` in `function <name>`).
///
/// `current_pos` will be the position of the identifier's first character.
fn is_function(sc: &mut StyleContext<'_>) -> bool {
    const FUNCTION: &[u8] = b"function ";
    let number_of_characters = FUNCTION.len() as SciPosition;
    let position = sc.current_pos as SciPosition - number_of_characters;

    // compare each character with the letters in the function array
    // return false if ALL don't match
    for (i, expected) in FUNCTION.iter().enumerate() {
        let c = sc
            .styler
            .safe_get_char_at(position + i as SciPosition, b' ');
        if c != *expected {
            return false;
        }
    }

    // make sure that there are only spaces (or tabs) between the beginning
    // of the line and the function declaration
    // (-1 to move to char before 'function')
    let mut position = sc.current_pos as SciPosition - number_of_characters - 1;
    for _ in 0..16 {
        // if can't read char, return NUL (past beginning of document)
        let c = sc.styler.safe_get_char_at(position, 0);
        position -= 1;
        if c == 0 {
            // reached beginning of document
            return true;
        }
        if is_line_end_char(c) {
            return true;
        } else if !is_a_space_or_tab(i32::from(c)) {
            return false;
        }
    }

    // fall-through
    false
}

pub struct LexerPowerPro {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerPowerPro {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPowerPro {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_POWERPRO_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColourisePowerProDoc`.
    #[allow(clippy::too_many_lines)]
    fn colourise_powerpro_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
        case_sensitive: bool,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        // define the character sets
        let set_word_start = CharacterSet::new(SetBase::Alpha, "_@", true);
        let set_word = CharacterSet::new(SetBase::AlphaNum, "._", true);

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut s_save = [0u8; 100]; // for last line highlighting
        let mut s_save_len = 0usize;

        // are there only spaces between the first letter of the line and the
        // beginning of the line
        let mut only_spaces = true;

        while sc.more() {
            // save the total current word for eof processing
            let mut s = [0u8; 100];
            sc.get_current_lowered(&mut s);
            let s_len = s.iter().position(|&b| b == 0).unwrap_or(s.len());

            if sc.ch > 0 && set_word.contains(sc.ch) {
                // strcpy(s_save, s)
                s_save[..s_len].copy_from_slice(&s[..s_len]);
                s_save_len = s_len;
                if s_save_len < 99 {
                    s_save[s_save_len] = make_lower_case(sc.ch) as u8;
                    s_save_len += 1;
                    s_save[s_save_len] = 0;
                }
            }

            if sc.at_line_start && sc.state == SCE_POWERPRO_DOUBLEQUOTEDSTRING {
                // Prevent SCE_POWERPRO_STRINGEOL from leaking back to
                // previous line which ends with a line continuation by
                // locking in the state upto this position.
                sc.set_state(SCE_POWERPRO_DOUBLEQUOTEDSTRING);
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_POWERPRO_OPERATOR {
                sc.set_state(SCE_POWERPRO_DEFAULT);
            } else if sc.state == SCE_POWERPRO_NUMBER {
                if !is_a_digit(sc.ch) {
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_IDENTIFIER {
                // (sc.ch > 0) && !setWord.Contains(sc.ch) — use this line if
                // don't want to match keywords with . in them. ie: win.debug
                // will match both win and debug so win debug will also be
                // colorized
                if sc.ch > 0 && !set_word.contains(sc.ch) {
                    let mut identifier = [0u8; 1000];
                    if case_sensitive {
                        sc.get_current(&mut identifier);
                    } else {
                        sc.get_current_lowered(&mut identifier);
                    }
                    let id_len = identifier
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(identifier.len());

                    if self.keywords[0].in_list(&identifier[..id_len]) {
                        sc.change_state(SCE_POWERPRO_WORD);
                    } else if self.keywords[1].in_list(&identifier[..id_len]) {
                        sc.change_state(SCE_POWERPRO_WORD2);
                    } else if self.keywords[2].in_list(&identifier[..id_len]) {
                        sc.change_state(SCE_POWERPRO_WORD3);
                    } else if self.keywords[3].in_list(&identifier[..id_len]) {
                        sc.change_state(SCE_POWERPRO_WORD4);
                    }
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_LINECONTINUE {
                if sc.at_line_start {
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                } else if sc.matches2(b'/', b'*') || sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_COMMENTBLOCK {
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    sc.forward_set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_COMMENTLINE {
                if sc.at_line_start {
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_DOUBLEQUOTEDSTRING {
                if sc.at_line_end {
                    sc.change_state(SCE_POWERPRO_STRINGEOL);
                } else if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"')
                        || sc.ch_next == i32::from(b'\'')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_SINGLEQUOTEDSTRING {
                if sc.at_line_end {
                    sc.change_state(SCE_POWERPRO_STRINGEOL);
                } else if sc.ch == i32::from(b'\\') {
                    if sc.ch_next == i32::from(b'"')
                        || sc.ch_next == i32::from(b'\'')
                        || sc.ch_next == i32::from(b'\\')
                    {
                        sc.forward();
                    }
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_STRINGEOL {
                if sc.at_line_start {
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                }
            } else if sc.state == SCE_POWERPRO_VERBATIM {
                if sc.ch == i32::from(b'"') {
                    if sc.ch_next == i32::from(b'"') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_POWERPRO_DEFAULT);
                    }
                }
            } else if sc.state == SCE_POWERPRO_ALTQUOTE {
                if sc.ch == i32::from(b'#') {
                    if sc.ch_next == i32::from(b'#') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_POWERPRO_DEFAULT);
                    }
                }
            } else if sc.state == SCE_POWERPRO_FUNCTION {
                if isspacechar(sc.ch) || sc.ch == i32::from(b'(') {
                    sc.set_state(SCE_POWERPRO_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_POWERPRO_DEFAULT {
                if sc.matches2(b'?', b'"') {
                    sc.set_state(SCE_POWERPRO_VERBATIM);
                    sc.forward();
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_POWERPRO_NUMBER);
                } else if sc.matches2(b'?', b'#') {
                    if sc.ch == i32::from(b'?') && sc.ch_next == i32::from(b'#') {
                        sc.set_state(SCE_POWERPRO_ALTQUOTE);
                        sc.forward();
                    }
                } else if is_function(&mut sc) {
                    // highlight <name> in 'function <name>'
                    sc.set_state(SCE_POWERPRO_FUNCTION);
                } else if only_spaces && sc.ch == i32::from(b'@') {
                    // alternate function definition [label]
                    sc.set_state(SCE_POWERPRO_FUNCTION);
                } else if sc.ch > 0 && (set_word_start.contains(sc.ch) || sc.ch == i32::from(b'?'))
                {
                    sc.set_state(SCE_POWERPRO_IDENTIFIER);
                } else if sc.matches(b";;+") {
                    sc.set_state(SCE_POWERPRO_LINECONTINUE);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_POWERPRO_COMMENTBLOCK);
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_POWERPRO_COMMENTLINE);
                } else if only_spaces && sc.ch == i32::from(b';') {
                    // legacy comment that can only have blank space in front of it
                    sc.set_state(SCE_POWERPRO_COMMENTLINE);
                } else if sc.matches(b";;") {
                    sc.set_state(SCE_POWERPRO_COMMENTLINE);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_POWERPRO_DOUBLEQUOTEDSTRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_POWERPRO_SINGLEQUOTEDSTRING);
                } else if isoperator(sc.ch & 0xff) {
                    sc.set_state(SCE_POWERPRO_OPERATOR);
                }
            }

            // maintain a record of whether or not all the preceding
            // characters on a line are space characters
            if only_spaces && !is_a_space_or_tab(sc.ch) {
                only_spaces = false;
            }

            // reset when starting a new line
            if sc.at_line_end {
                only_spaces = true;
            }

            sc.forward();
        }

        //*************************************
        // Colourize the last word correctly
        //*************************************
        if sc.state == SCE_POWERPRO_IDENTIFIER {
            if self.keywords[0].in_list(&s_save[..s_save_len]) {
                sc.change_state(SCE_POWERPRO_WORD);
                sc.set_state(SCE_POWERPRO_DEFAULT);
            } else if self.keywords[1].in_list(&s_save[..s_save_len]) {
                sc.change_state(SCE_POWERPRO_WORD2);
                sc.set_state(SCE_POWERPRO_DEFAULT);
            } else if self.keywords[2].in_list(&s_save[..s_save_len]) {
                sc.change_state(SCE_POWERPRO_WORD3);
                sc.set_state(SCE_POWERPRO_DEFAULT);
            } else if self.keywords[3].in_list(&s_save[..s_save_len]) {
                sc.change_state(SCE_POWERPRO_WORD4);
                sc.set_state(SCE_POWERPRO_DEFAULT);
            } else {
                sc.set_state(SCE_POWERPRO_DEFAULT);
            }
        }
        sc.complete();
    }

    /// `FoldPowerProDoc`.
    #[allow(clippy::too_many_lines)]
    fn fold_powerpro(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        // define the character sets
        let set_word_start = CharacterSet::new(SetBase::Alpha, "_@", true);
        let set_word = CharacterSet::new(SetBase::AlphaNum, "._", true);

        // used to tell if we're recursively folding the whole document, or
        // just a small piece (ie: if statement or 1 function)
        let mut is_folding_all = true;

        let mut start_pos = start_pos as SciPosition;
        let end_pos = start_pos + length;
        let last_line = styler.get_line(styler.length()); // used to help fold the last line correctly

        // get settings from the config files for folding comments and
        // preprocessor lines
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_in_comment = self.props.get_int("fold.comment", 0) == 2;
        let fold_compact = true;

        // Backtrack to previous line in case need to fix its fold status
        let mut line_current = styler.get_line(start_pos);
        if start_pos > 0 {
            is_folding_all = false;
            if line_current > 0 {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
            }
        }
        // vars for style of previous/current/next lines
        let mut style = get_style_first_word(&mut styler, line_current);
        let mut style_prev;

        // find the first previous line without continuation character at the
        // end
        while (line_current > 0 && is_continuation_line(&mut styler, line_current))
            || (line_current > 1 && is_continuation_line(&mut styler, line_current - 1))
        {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
        }

        if line_current > 0 {
            style_prev = get_style_first_word(&mut styler, line_current - 1);
        } else {
            style_prev = 0;
        }

        // vars for getting first word to check for keywords
        let mut is_first_word_started = false;
        let mut is_first_word_ended = false;

        const FIRST_WORD_MAX_LEN: usize = 10;
        let mut sz_first_word = [0u8; FIRST_WORD_MAX_LEN];
        let mut first_word_len = 0usize;

        let mut sz_do = [0u8; 3];
        let mut sz_do_len = 0usize;
        let mut is_do_last_word = false;

        // var for indentlevel
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_next = level_current;

        let mut visible_chars = 0;
        let mut function_count = 0;

        let mut ch_next = styler.safe_get_char_at(start_pos, b' ');
        let mut ch_prev = 0u8;
        let mut ch_prev_prev = 0u8;
        let mut ch_prev_prev_prev = 0u8;

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            if is_positive_char(ch) && set_word.contains(i32::from(ch)) {
                visible_chars += 1;
            }

            // get the syle for the current character neede to check in comment
            let style_ch = i32::from(styler.style_at(i));

            // start the capture of the first word
            if !is_first_word_started && is_positive_char(ch) {
                if set_word.contains(i32::from(ch))
                    || set_word_start.contains(i32::from(ch))
                    || ch == b';'
                    || ch == b'/'
                {
                    is_first_word_started = true;
                    if first_word_len < FIRST_WORD_MAX_LEN - 1 {
                        sz_first_word[first_word_len] = make_lower_case(i32::from(ch)) as u8;
                        first_word_len += 1;
                        sz_first_word[first_word_len] = 0;
                    }
                }
            }
            // continue capture of the first word on the line
            else if is_first_word_started && !is_first_word_ended && is_positive_char(ch) {
                if !set_word.contains(i32::from(ch)) {
                    is_first_word_ended = true;
                } else if first_word_len < FIRST_WORD_MAX_LEN - 1 {
                    sz_first_word[first_word_len] = make_lower_case(i32::from(ch)) as u8;
                    first_word_len += 1;
                    sz_first_word[first_word_len] = 0;
                }
            }

            if style_ch != SCE_POWERPRO_COMMENTLINE {
                // reset isDoLastWord if we find a character(ignoring spaces)
                // after 'do'
                if is_do_last_word && is_positive_char(ch) && set_word.contains(i32::from(ch)) {
                    is_do_last_word = false;
                }

                // --find out if the word "do" is the last on a "if" line--
                // collect each letter and put it into a buffer 2 chars long
                // if we end up with "do" in the buffer when we reach the end
                // of the line, "do" was the last word on the line
                if is_positive_char(ch)
                    && is_first_word_ended
                    && &sz_first_word[..first_word_len] == b"if"
                {
                    if sz_do_len == 2 {
                        sz_do[0] = sz_do[1];
                        sz_do[1] = make_lower_case_byte(ch);
                        sz_do[2] = 0;

                        if &sz_do[..sz_do_len] == b"do" {
                            is_do_last_word = true;
                        }
                    } else if sz_do_len < 2 {
                        sz_do[sz_do_len] = make_lower_case_byte(ch);
                        sz_do_len += 1;
                        sz_do[sz_do_len] = 0;
                    }
                }
            }

            // End of Line found so process the information
            if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' {
                // **************************
                // Folding logic for Keywords
                // **************************

                // if a keyword is found on the current line and the line
                // doesn't end with ;;+ (continuation) and we are not inside a
                // commentblock.
                if first_word_len > 0
                    && ch_prev != b'+'
                    && ch_prev_prev != b';'
                    && ch_prev_prev_prev != b';'
                    && (!is_stream_comment_style(style) || fold_in_comment)
                {
                    // only fold "if" last keyword is "then"  (else its a one
                    // line if)
                    if &sz_first_word[..first_word_len] == b"if" && is_do_last_word {
                        level_next += 1;
                    }

                    // create new fold for these words
                    if &sz_first_word[..first_word_len] == b"for" {
                        level_next += 1;
                    }

                    // handle folding for functions/labels
                    // Note: Functions and labels don't have an explicit end
                    // like [end function]
                    //       1. functions/labels end at the start of another
                    //          function
                    //       2. functions/labels end at the end of the file
                    if &sz_first_word[..first_word_len] == b"function"
                        || (first_word_len > 0 && sz_first_word[0] == b'@')
                    {
                        if is_folding_all {
                            // if we're folding the whole document (recursivly
                            // by lua script)
                            if function_count > 0 {
                                level_current -= 1;
                            } else {
                                level_next += 1;
                            }
                            function_count += 1;
                        } else {
                            // if just folding a small piece (by clicking on
                            // the minus sign next to the word)
                            level_current -= 1;
                        }
                    }

                    // end the fold for these words before the current line
                    if &sz_first_word[..first_word_len] == b"endif"
                        || &sz_first_word[..first_word_len] == b"endfor"
                    {
                        level_next -= 1;
                        level_current -= 1;
                    }

                    // end the fold for these words before the current line
                    // and Start new fold
                    if &sz_first_word[..first_word_len] == b"else"
                        || &sz_first_word[..first_word_len] == b"elseif"
                    {
                        level_current -= 1;
                    }
                }
                // Preprocessor and Comment folding
                let style_next = get_style_first_word(&mut styler, line_current + 1);

                // *********************************
                // Folding logic for Comment blocks
                // *********************************
                if fold_comment && is_stream_comment_style(style) {
                    // Start of a comment block
                    if style_prev != style
                        && is_stream_comment_style(style_next)
                        && style_next == style
                    {
                        level_next += 1;
                    }
                    // fold till the last line for normal comment lines
                    else if is_stream_comment_style(style_prev)
                        && style_next != SCE_POWERPRO_COMMENTLINE
                        && style_prev == SCE_POWERPRO_COMMENTLINE
                        && style == SCE_POWERPRO_COMMENTLINE
                    {
                        level_next -= 1;
                    }
                    // fold till the one but last line for Blockcomment lines
                    else if is_stream_comment_style(style_prev)
                        && style_next != SCE_POWERPRO_COMMENTBLOCK
                        && style == SCE_POWERPRO_COMMENTBLOCK
                    {
                        level_next -= 1;
                        level_current -= 1;
                    }
                }

                let level_use = level_current;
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

                // reset values for the next line
                line_current += 1;
                style_prev = style;
                style = style_next;
                level_current = level_next;
                visible_chars = 0;

                // if the last characters are ;;+ then don't reset since the
                // line continues on the next line.
                if ch_prev != b'+' && ch_prev_prev != b';' && ch_prev_prev_prev != b';' {
                    first_word_len = 0;
                    sz_do_len = 0;
                    is_first_word_started = false;
                    is_first_word_ended = false;
                    is_do_last_word = false;

                    // blank out first word
                    sz_first_word = [0; FIRST_WORD_MAX_LEN];
                }
            }

            // save the last processed characters
            if is_positive_char(ch) && !isspacechar(i32::from(ch)) {
                ch_prev_prev_prev = ch_prev_prev;
                ch_prev_prev = ch_prev;
                ch_prev = ch;
            }

            i += 1;
        }

        // close folds on the last line - without this a 'phantom'
        // fold can appear when an open fold is on the last line
        // this can occur because functions and labels don't have an explicit
        // end
        if line_current >= last_line {
            let lev = SC_FOLDLEVELWHITEFLAG;
            styler.set_level(line_current, lev);
        }
        styler.flush();
    }
}

impl Lexer5 for LexerPowerPro {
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

        self.fold_powerpro(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(POWERPRO_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_POWERPRO_WORD_LISTS {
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
        // `ColourisePowerProDocWrapper` registers the case-insensitive
        // colouriser.
        self.colourise_powerpro_doc(start_pos, length_doc, init_style, doc, false);
    }

    fn get_name(&mut self) -> String {
        "powerpro".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_POWERPRO
    }
}

/// Module descriptor for the `powerpro` lexer.
pub static LM_POWERPRO: LexerModule = LexerModule {
    language: SCLEX_POWERPRO,
    language_name: "powerpro",
    word_list_descriptions: Some(POWERPRO_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerPowerPro::new()),
};
