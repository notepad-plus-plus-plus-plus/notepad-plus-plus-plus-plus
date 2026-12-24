//! Lexer for Progress 4GL (catalogue name `abl`).
//!
//! Port of Lexilla's `lexers/LexProgress.cxx` (by Yuval Papish, based on
//! LexCPP.cxx): `//` line comments and nestable `/* */` block comments with a
//! nesting level carried in the line state, `~` line continuations (also
//! escaped inside strings), `&` preprocessor statements at sentence starts,
//! compound `a.b.c` identifiers, `@annotations` and `[typed annotations]`,
//! task markers inside comments, and the hidden sentence-start state that is
//! reconstructed by the backwards scan. Four word lists; keywords 2 and 3
//! open blocks (2 only at a sentence start, 3 anywhere but not after `end`),
//! with `end…`/`forward…` closing styles. Folding follows the
//! `fold`, `fold.abl.syntax.based`, `fold.comment`,
//! `fold.abl.comment.multiline` and `fold.compact` options.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, is_alpha_numeric, isoperator,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ABL_WORD_LISTS: &[&str] = &[
    "Primary keywords and identifiers",
    "Keywords that opens a block, only when used to begin a syntactic line",
    "Keywords that opens a block anywhere in a syntactic line",
    "Task Marker",
];

/// Intermediate style for compound identifiers; this style won't be seen in
/// lexed documents.
const SCE_ABL_IDENTIFIERCOMPOUND: i32 = 30;

/// `IsStreamCommentStyle` — only block comments are used for folding.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_ABL_COMMENT
}

/// Options used for `LexerABL`.
#[derive(Default)]
struct OptionsAbl {
    fold: bool,
    fold_syntax_based: bool,
    fold_comment: bool,
    fold_comment_multiline: bool,
    fold_compact: bool,
}

impl OptionsAbl {
    fn new() -> Self {
        Self {
            fold: false,
            fold_syntax_based: true,
            fold_comment: true,
            fold_comment_multiline: true,
            fold_compact: false,
        }
    }
}

/// Byte at `i` of an identifier buffer, NUL past the end (C string reads).
fn s_at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

pub struct LexerAbl {
    set_word: CharacterSet,
    set_class_name: CharacterSet,
    set_word_start: CharacterSet,
    /// `keywords1` (regular keywords), `keywords2` (block opening keywords,
    /// only when `isSentenceStart`), `keywords3` (block opening keywords) and
    /// `keywords4` (task markers).
    keywords: Vec<WordList>,
    options: OptionsAbl,
    option_set: OptionSet<OptionsAbl>,
}

impl Default for LexerAbl {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAbl {
    pub fn new() -> Self {
        let mut option_set = OptionSet::new();
        option_set.define_property_bool(
            "fold",
            |o: &mut OptionsAbl, v| set_option_value_bool(&mut o.fold, v),
            "",
        );
        option_set.define_property_bool(
            "fold.abl.syntax.based",
            |o: &mut OptionsAbl, v| set_option_value_bool(&mut o.fold_syntax_based, v),
            "Set this property to 0 to disable syntax based folding.",
        );
        option_set.define_property_bool(
            "fold.comment",
            |o: &mut OptionsAbl, v| set_option_value_bool(&mut o.fold_comment, v),
            "This option enables folding multi-line comments and explicit fold points when using the ABL lexer. ",
        );
        option_set.define_property_bool(
            "fold.abl.comment.multiline",
            |o: &mut OptionsAbl, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
            "Set this property to 0 to disable folding multi-line comments when fold.comment=1.",
        );
        option_set.define_property_bool(
            "fold.compact",
            |o: &mut OptionsAbl, v| set_option_value_bool(&mut o.fold_compact, v),
            "",
        );
        option_set.define_word_list_sets(ABL_WORD_LISTS);

        Self {
            // The reference initialises `setWordStart` as an empty set here
            // and assigns the real set at the start of `Lex`.
            set_word: CharacterSet::new(SetBase::AlphaNum, "_", true),
            set_class_name: CharacterSet::new(SetBase::AlphaNum, "#$%_-", true),
            set_word_start: CharacterSet::default(),
            keywords: (0..4).map(|_| WordList::new(false)).collect(),
            options: OptionsAbl::new(),
            option_set,
        }
    }

    /// `highlightTaskMarker` — recognise task marker words inside comments.
    fn highlight_task_marker(sc: &mut StyleContext<'_>, marker_list: &WordList) {
        if (isoperator(sc.ch_prev) || is_a_space(sc.ch_prev)) && !marker_list.is_empty() {
            const LENGTH_MARKER: SciPosition = 50;
            let mut marker = [0u8; (LENGTH_MARKER + 1) as usize];
            let curr_pos = sc.current_pos as SciPosition;
            let mut i: SciPosition = 0;
            while i < LENGTH_MARKER {
                let ch = sc.styler.safe_get_char_at(curr_pos + i, b' ');
                if is_a_space(i32::from(ch)) || isoperator(i32::from(ch)) {
                    break;
                }
                marker[i as usize] = ch;
                i += 1;
            }
            if marker_list.in_list_abbreviated(&marker[..i as usize], b'(') {
                sc.set_state(SCE_ABL_TASKMARKER);
            }
        }
    }

    /// `LexerABL::Lex`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        self.set_word_start = CharacterSet::new(SetBase::Alpha, "_", true);

        let mut visible_chars1 = 0;
        let mut style_before_task_marker = SCE_ABL_DEFAULT;
        let mut continuation_line = false;
        let mut comment_nesting_level = 0;
        let mut is_sentence_start = true;
        let mut possible_ool_change = false;

        let mut line_current = styler.get_line(start_pos as SciPosition);
        if init_style == SCE_ABL_PREPROCESSOR {
            // Set continuationLine if last character of previous line is '~'
            if line_current > 0 {
                let end_line_previous = styler.line_end(line_current - 1);
                if end_line_previous > 0 {
                    continuation_line =
                        styler.safe_get_char_at(end_line_previous - 1, b' ') == b'~';
                }
            }
        }

        // Initialize the block comment /* */ nesting level if lexing is
        // starting inside a block comment.
        if init_style == SCE_ABL_COMMENT && line_current > 0 {
            comment_nesting_level = styler.get_line_state(line_current - 1);
        }

        // Look back to set variables that are actually invisible secondary
        // states. The reason to avoid formal states is to cut down on
        // state's bits.
        if start_pos > 0 {
            let mut back = start_pos as SciPosition;
            let mut check_is_sentence_start =
                init_style == SCE_ABL_DEFAULT || init_style == SCE_ABL_IDENTIFIER;

            while back >= 0 && check_is_sentence_start {
                let ch = styler.safe_get_char_at(back, b' ');
                styler.flush(); // looking at styles so need to flush
                let st = i32::from(styler.style_at(back));

                let ch_prev = styler.safe_get_char_at(back - 1, b' ');
                // isSentenceStart is a non-visible state, used to identify
                // where statements and preprocessor declerations can start
                if st != SCE_ABL_COMMENT
                    && st != SCE_ABL_LINECOMMENT
                    && st != SCE_ABL_CHARACTER
                    && st != SCE_ABL_STRING
                {
                    let ch_prev_1 = styler.safe_get_char_at(back - 2, b' ');
                    let ch_prev_2 = styler.safe_get_char_at(back - 3, b' ');
                    let ch_prev_3 = styler.safe_get_char_at(back - 4, b' ');
                    if (ch_prev == b'.'
                        || ch_prev == b':'
                        || ch_prev == b'}'
                        || (ch_prev_3 == b'e'
                            && ch_prev_2 == b'l'
                            && ch_prev_1 == b's'
                            && ch_prev == b'e')
                        || (ch_prev_3 == b't'
                            && ch_prev_2 == b'h'
                            && ch_prev_1 == b'e'
                            && ch_prev == b'n'))
                        && (is_a_space(i32::from(ch))
                            || (ch == b'/' && styler.safe_get_char_at(back + 1, b' ') == b'*'))
                    {
                        check_is_sentence_start = false;
                        is_sentence_start = true;
                    } else if is_a_space(i32::from(ch_prev)) && ch == b'{' {
                        check_is_sentence_start = false;
                        is_sentence_start = false;
                    }
                }
                back -= 1;
            }
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut line_end_next = sc.styler.line_end(line_current);

        while sc.more() {
            if sc.at_line_start {
                visible_chars1 = 0;
            }

            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                if sc.state == SCE_ABL_COMMENT {
                    // Inside a block comment; store the nesting level
                    sc.styler
                        .set_line_state(line_current, comment_nesting_level);
                } else {
                    // Not inside a block comment; nesting level is 0
                    sc.styler.set_line_state(line_current, 0);
                }

                line_current += 1;
                line_end_next = sc.styler.line_end(line_current);
            }

            // Handle line continuation generically.
            if sc.ch == i32::from(b'~') {
                if (sc.current_pos as SciPosition + 1) >= line_end_next {
                    line_current += 1;
                    line_end_next = sc.styler.line_end(line_current);
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        sc.forward();
                    }
                    continuation_line = true;
                    sc.forward();
                    continue;
                }
            }

            let at_line_end_before_switch = sc.at_line_end;
            // Determine if the current state should terminate.
            if sc.state == SCE_ABL_OPERATOR {
                sc.set_state(SCE_ABL_DEFAULT);
            } else if sc.state == SCE_ABL_NUMBER {
                // We accept almost anything because of hex. and maybe number
                // suffixes and scientific notations in the future
                if !(self.set_word.contains(sc.ch)
                    || ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                        && (sc.ch_prev == i32::from(b'e')
                            || sc.ch_prev == i32::from(b'E')
                            || sc.ch_prev == i32::from(b'p')
                            || sc.ch_prev == i32::from(b'P'))))
                {
                    sc.set_state(SCE_ABL_DEFAULT);
                }
            } else if sc.state == SCE_ABL_IDENTIFIER {
                if sc.at_line_start
                    || sc.at_line_end
                    || (!self.set_word.contains(sc.ch) && sc.ch != i32::from(b'-'))
                {
                    let mut s = [0u8; 1000];
                    sc.get_current_lowered(&mut s);
                    // helps to identify "end trigger" phrase
                    let is_last_word_end = s_at(&s, 0) == b'e'
                        && s_at(&s, 1) == b'n'
                        && s_at(&s, 2) == b'd'
                        && !is_alpha_numeric(i32::from(s_at(&s, 3)))
                        && s_at(&s, 3) != b'-';
                    if sc.ch == i32::from(b'.') && self.set_word.contains(sc.ch_next) {
                        // identifier.identifer[.identifier ...] - stay in the
                        // identifier state until not id char and not .
                        // - is not included in the test above because it's
                        // not valid as the start of an identifier
                        sc.forward();
                        sc.change_state(SCE_ABL_IDENTIFIERCOMPOUND);
                    } else {
                        if (is_sentence_start && self.keywords[1].in_list_abbreviated(&s, b'('))
                            || (!is_last_word_end && self.keywords[2].in_list_abbreviated(&s, b'('))
                        {
                            sc.change_state(SCE_ABL_BLOCK);
                            is_sentence_start = false;
                        } else if self.keywords[0].in_list_abbreviated(&s, b'(') {
                            if is_last_word_end
                                || (s_at(&s, 0) == b'f'
                                    && s_at(&s, 1) == b'o'
                                    && s_at(&s, 2) == b'r'
                                    && s_at(&s, 3) == b'w'
                                    && s_at(&s, 4) == b'a'
                                    && s_at(&s, 5) == b'r'
                                    && s_at(&s, 6) == b'd'
                                    && !is_alpha_numeric(i32::from(s_at(&s, 7))))
                            {
                                sc.change_state(SCE_ABL_END);
                                is_sentence_start = false;
                            } else if (s_at(&s, 0) == b'e'
                                && s_at(&s, 1) == b'l'
                                && s_at(&s, 2) == b's'
                                && s_at(&s, 3) == b'e')
                                || (s_at(&s, 0) == b't'
                                    && s_at(&s, 1) == b'h'
                                    && s_at(&s, 2) == b'e'
                                    && s_at(&s, 3) == b'n')
                            {
                                sc.change_state(SCE_ABL_WORD);
                                is_sentence_start = true;
                            } else {
                                sc.change_state(SCE_ABL_WORD);
                                is_sentence_start = false;
                            }
                        }
                        sc.set_state(SCE_ABL_DEFAULT);
                    }
                }
            } else if sc.state == SCE_ABL_IDENTIFIERCOMPOUND {
                // identifier.identifer[.identifier ...] - exit this state
                // when we find something that's not a valid character in an
                // identifier.
                // .* is included for cases like: USING System.Collections.*
                if sc.ch != i32::from(b'.')
                    && sc.ch != i32::from(b'-')
                    && !(sc.ch == i32::from(b'*') && sc.ch_prev == i32::from(b'.'))
                    && !self.set_word.contains(sc.ch)
                {
                    // change the entire compound identifier back to
                    // SCE_ABL_IDENTIFIER
                    sc.change_state(SCE_ABL_IDENTIFIER);
                    sc.set_state(SCE_ABL_DEFAULT);
                    is_sentence_start = false;
                }
            } else if sc.state == SCE_ABL_PREPROCESSOR {
                if sc.at_line_start && !continuation_line {
                    sc.set_state(SCE_ABL_DEFAULT);
                    // Force Scintilla to acknowledge changed stated even
                    // though this change might happen outside of the current
                    // line
                    possible_ool_change = true;
                    is_sentence_start = true;
                }
            } else if sc.state == SCE_ABL_LINECOMMENT {
                if sc.at_line_start && !continuation_line {
                    sc.set_state(SCE_ABL_DEFAULT);
                    is_sentence_start = true;
                } else {
                    style_before_task_marker = SCE_ABL_LINECOMMENT;
                    Self::highlight_task_marker(&mut sc, &self.keywords[3]);
                }
            } else if sc.state == SCE_ABL_TASKMARKER || sc.state == SCE_ABL_COMMENT {
                if sc.state == SCE_ABL_TASKMARKER && (isoperator(sc.ch) || is_a_space(sc.ch)) {
                    sc.set_state(style_before_task_marker);
                    style_before_task_marker = SCE_ABL_DEFAULT;
                }
                // SCE_ABL_TASKMARKER falls through to SCE_ABL_COMMENT.
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    comment_nesting_level -= 1;
                    if comment_nesting_level == 0 {
                        sc.forward_set_state(SCE_ABL_DEFAULT);
                        possible_ool_change = true;
                    }
                } else if sc.matches2(b'/', b'*') {
                    comment_nesting_level += 1;
                    sc.forward();
                }
                if comment_nesting_level > 0 {
                    style_before_task_marker = SCE_ABL_COMMENT;
                    possible_ool_change = true;
                    Self::highlight_task_marker(&mut sc, &self.keywords[3]);
                }
            } else if sc.state == SCE_ABL_STRING {
                if sc.ch == i32::from(b'~') {
                    sc.forward(); // Skip a character after a tilde
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_ABL_DEFAULT);
                }
            } else if sc.state == SCE_ABL_CHARACTER {
                if sc.ch == i32::from(b'~') {
                    sc.forward(); // Skip a character after a tilde
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_ABL_DEFAULT);
                }
            } else if sc.state == SCE_ABL_ANNOTATION || sc.state == SCE_ABL_TYPEDANNOTATION {
                // annotation state persists until we see a character that
                // can't be part of a class name
                if !self.set_class_name.contains(sc.ch) {
                    sc.set_state(SCE_ABL_DEFAULT);
                }
            }

            if sc.at_line_end && !at_line_end_before_switch {
                // State exit processing consumed characters up to end of
                // line.
                line_current += 1;
                line_end_next = sc.styler.line_end(line_current);
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_ABL_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_ABL_NUMBER);
                    is_sentence_start = false;
                } else if !sc.at_line_end
                    && self.set_word_start.contains(sc.ch)
                    && sc.ch_prev != i32::from(b'&')
                {
                    sc.set_state(SCE_ABL_IDENTIFIER);
                } else if sc.matches2(b'/', b'*') {
                    if sc.ch_prev == i32::from(b'.')
                        || sc.ch_prev == i32::from(b':')
                        || sc.ch_prev == i32::from(b'}')
                    {
                        is_sentence_start = true;
                    }
                    sc.set_state(SCE_ABL_COMMENT);
                    possible_ool_change = true;
                    comment_nesting_level += 1;
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_ABL_STRING);
                    is_sentence_start = false;
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_ABL_CHARACTER);
                    is_sentence_start = false;
                } else if sc.ch == i32::from(b'&') && visible_chars1 == 0 && is_sentence_start {
                    // Preprocessor commands are alone on their line
                    sc.set_state(SCE_ABL_PREPROCESSOR);
                    // Force Scintilla to acknowledge changed stated even
                    // though this change might happen outside of the current
                    // line
                    possible_ool_change = true;
                    // Skip whitespace between & and preprocessor word
                    loop {
                        sc.forward();
                        if !((sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_ABL_DEFAULT);
                    }
                } else if sc.matches2(b'/', b'/') && (is_a_space(sc.ch_prev) || is_sentence_start) {
                    // Line comments are valid after a white space or EOL
                    sc.set_state(SCE_ABL_LINECOMMENT);
                    // Skip whitespace between // and preprocessor word
                    loop {
                        sc.forward();
                        if !((sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more()) {
                            break;
                        }
                    }
                    if sc.at_line_end {
                        sc.set_state(SCE_ABL_DEFAULT);
                    }
                } else if sc.ch == i32::from(b'@') {
                    if self.set_class_name.contains(sc.ch_next) && visible_chars1 == 0 {
                        // @sourceannotation
                        sc.set_state(SCE_ABL_ANNOTATION);
                    } else {
                        // not a source annotation - it might be something
                        // like: display "test" @ a
                        sc.set_state(SCE_ABL_OPERATOR);
                    }
                } else if sc.ch == i32::from(b'[') {
                    if self.set_class_name.contains(sc.ch_next) && visible_chars1 == 0 {
                        // [typedannotation]
                        // The bracket is an operator and what follows is a
                        // typed annotation. Only the annotation's class name
                        // is styled as SCE_ABL_TYPEDANNOTATION; any
                        // properties that follow it are styled normally.
                        sc.set_state(SCE_ABL_OPERATOR);
                        sc.forward();
                        sc.set_state(SCE_ABL_TYPEDANNOTATION);
                    } else {
                        // not a typed annotation - it might be something
                        // like: a[b] = 12
                        sc.set_state(SCE_ABL_OPERATOR);
                    }
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_ABL_OPERATOR);
                    //    This code allows highlight of handles. Alas, it
                    //    would cause the phrase "last-event:function" to be
                    //    recognized as a BlockBegin
                    is_sentence_start = false;
                } else if (sc.ch_prev == i32::from(b'.')
                    || sc.ch_prev == i32::from(b':')
                    || sc.ch_prev == i32::from(b'}'))
                    && is_a_space(sc.ch)
                {
                    is_sentence_start = true;
                }
            }
            if !is_a_space(sc.ch) {
                visible_chars1 += 1;
            }
            continuation_line = false;
            sc.forward();
        }

        if possible_ool_change {
            sc.styler
                .change_lexer_state(start_pos as SciPosition, start_pos as SciPosition + length);
        }
        sc.complete();
    }

    /// `LexerABL::Fold`.
    fn fold_abl(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as SciPosition + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut line_start_next = styler.line_start(line_current + 1);
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        let mut style = init_style;

        let mut i = start_pos as SciPosition;
        while i < end_pos {
            // check MakeLowerCase
            ch_next = crate::character_set::make_lower_case(i32::from(ch_next)) as u8;
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = i == line_start_next - 1;
            if self.options.fold_comment
                && self.options.fold_comment_multiline
                && is_stream_comment_style(style)
            {
                if !is_stream_comment_style(style_prev) {
                    level_next += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next
                    // character may be unstyled.
                    level_next -= 1;
                }
            }
            if self.options.fold_syntax_based {
                if style == SCE_ABL_BLOCK && !is_alpha_numeric(i32::from(ch_next)) {
                    level_next += 1;
                } else if style == SCE_ABL_END && (ch == b'e' || ch == b'f') {
                    level_next -= 1;
                }
            }
            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            if at_eol || (i == end_pos - 1) {
                let mut lev = level_current | level_next << 16;
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                line_start_next = styler.line_start(line_current + 1);
                level_current = level_next;
                if at_eol && i == styler.length() - 1 {
                    // There is an empty line at end of file so give it same
                    // level and empty
                    styler.set_level(
                        line_current,
                        (level_current | level_current << 16) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
                visible_chars = 0;
            }
            i += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerAbl {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerABL::Fold is gated on the `fold` option.
        if !self.options.fold {
            return;
        }
        self.fold_abl(start_pos, length_doc, init_style, doc);
    }

    fn property_names(&mut self) -> String {
        self.option_set.property_names().to_string()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.option_set.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.option_set.describe_property(name).to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.option_set.property_set(&mut self.options, key, val) {
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.option_set.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.option_set.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < self.keywords.len() {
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
        "abl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PROGRESS
    }
}

/// Module descriptor for the `abl` lexer (registered by `LexProgress.cxx`).
pub static LM_PROGRESS: LexerModule = LexerModule {
    language: SCLEX_PROGRESS,
    language_name: "abl",
    word_list_descriptions: Some(ABL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerAbl::new()),
};
