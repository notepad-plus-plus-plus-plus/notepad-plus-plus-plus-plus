//! Lexer for MySQL.
//!
//! Port of Lexilla's `lexers/LexMySQL.cxx` (improved by Mike Lischke,
//! adopted from LexSQL.cxx): nine keyword lists classified from
//! lower-cased identifiers (with functions demoted when not followed by
//! `(`), `@variable`/`@@system.variable` variables (the `@name` form
//! carries the reference's dead-branch quirk), `` `quoted` `` identifiers
//! with doubling, `#` and `-- ` line comments, `/* */` block comments,
//! `/*! … */` hidden (versioned) commands that add `0x40` to the
//! active styles, `{<placeholder>}` markers, and string escapes, plus
//! begin/end/then/when/`(--{)`/comment/hidden-command folding with
//! `fold.sql.only.begin`.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_upper_or_lower_case, isoperator, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::{StyleContext, Transform};
use crate::word_list::WordList;

const MYSQL_WORD_LISTS: &[&str] = &[
    "Major Keywords",
    "Keywords",
    "Database Objects",
    "Functions",
    "System Variables",
    "Procedure keywords",
    "User Keywords 1",
    "User Keywords 2",
    "User Keywords 3",
];

/// `IsAWordChar`.
fn is_a_word_char(ch: i32) -> bool {
    (ch < 0x80) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

/// `IsAWordStart`.
fn is_a_word_start(ch: i32) -> bool {
    (ch < 0x80) && (is_upper_or_lower_case(ch) || ch == i32::from(b'_'))
}

/// `IsANumberChar` — not exactly following number definition (several dots
/// are seen as OK, etc.) but probably enough in most cases.
fn is_a_number_char(ch: i32) -> bool {
    (ch < 0x80)
        && (is_a_digit(ch)
            || crate::character_set::make_upper_case(ch) == i32::from(b'E')
            || ch == i32::from(b'.')
            || ch == i32::from(b'-')
            || ch == i32::from(b'+'))
}

/// Offset for states within a hidden command (`HIDDENCOMMAND_STATE`).
const HIDDENCOMMAND_STATE: i32 = 0x40;

/// `MASKACTIVE`.
fn mask_active(style: i32) -> i32 {
    style & !HIDDENCOMMAND_STATE
}

/// `SetDefaultState`.
fn set_default_state(sc: &mut StyleContext<'_>, active_state: i32) {
    if active_state == 0 {
        sc.set_state(SCE_MYSQL_DEFAULT);
    } else {
        sc.set_state(SCE_MYSQL_HIDDENCOMMAND);
    }
}

/// `ForwardDefaultState`.
fn forward_default_state(sc: &mut StyleContext<'_>, active_state: i32) {
    if active_state == 0 {
        sc.forward_set_state(SCE_MYSQL_DEFAULT);
    } else {
        sc.forward_set_state(SCE_MYSQL_HIDDENCOMMAND);
    }
}

pub struct LexerMysql {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerMysql {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMysql {
    pub fn new() -> Self {
        Self {
            keywords: (0..9).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `CheckForKeyword` — check if the current content context represents
    /// a keyword and set the context state if so.
    fn check_for_keyword(&self, sc: &mut StyleContext<'_>, active_state: i32) {
        let s = sc.get_current_string(Transform::Lower);
        if self.keywords[0].in_list(&s) {
            sc.change_state(SCE_MYSQL_MAJORKEYWORD | active_state);
        } else if self.keywords[1].in_list(&s) {
            sc.change_state(SCE_MYSQL_KEYWORD | active_state);
        } else if self.keywords[2].in_list(&s) {
            sc.change_state(SCE_MYSQL_DATABASEOBJECT | active_state);
        } else if self.keywords[3].in_list(&s) {
            sc.change_state(SCE_MYSQL_FUNCTION | active_state);
        } else if self.keywords[5].in_list(&s) {
            sc.change_state(SCE_MYSQL_PROCEDUREKEYWORD | active_state);
        } else if self.keywords[6].in_list(&s) {
            sc.change_state(SCE_MYSQL_USER1 | active_state);
        } else if self.keywords[7].in_list(&s) {
            sc.change_state(SCE_MYSQL_USER2 | active_state);
        } else if self.keywords[8].in_list(&s) {
            sc.change_state(SCE_MYSQL_USER3 | active_state);
        }
    }

    /// `ColouriseMySQLDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);

        let mut sc = StyleContext::new_masked(start_pos, length, init_style, styler, 127);
        let mut active_state = if init_style == SCE_MYSQL_HIDDENCOMMAND {
            HIDDENCOMMAND_STATE
        } else {
            init_style & HIDDENCOMMAND_STATE
        };

        while sc.more() {
            // Determine if the current state should terminate.
            match mask_active(sc.state) {
                SCE_MYSQL_OPERATOR => {
                    set_default_state(&mut sc, active_state);
                }
                SCE_MYSQL_NUMBER => {
                    // We stop the number definition on non-numerical
                    // non-dot non-eE non-sign char.
                    if !is_a_number_char(sc.ch) {
                        set_default_state(&mut sc, active_state);
                    }
                }
                SCE_MYSQL_IDENTIFIER => {
                    // Switch from identifier to keyword state and open a
                    // new state for the new char.
                    if !is_a_word_char(sc.ch) {
                        self.check_for_keyword(&mut sc, active_state);

                        // Additional check for function keywords needed.
                        // A function name must be followed by an opening
                        // parenthesis.
                        if mask_active(sc.state) == SCE_MYSQL_FUNCTION && sc.ch != i32::from(b'(') {
                            if active_state > 0 {
                                sc.change_state(SCE_MYSQL_HIDDENCOMMAND);
                            } else {
                                sc.change_state(SCE_MYSQL_DEFAULT);
                            }
                        }

                        set_default_state(&mut sc, active_state);
                    }
                }
                SCE_MYSQL_VARIABLE => {
                    if !is_a_word_char(sc.ch) {
                        set_default_state(&mut sc, active_state);
                    }
                }
                SCE_MYSQL_SYSTEMVARIABLE => {
                    if !is_a_word_char(sc.ch) {
                        let s = sc.get_current_string(Transform::Lower);

                        // Check for known system variables here.
                        // `&s[2]`: the body after the leading `@@`.
                        let body = if s.len() > 2 { &s[2..] } else { &[] };
                        if self.keywords[4].in_list(body) {
                            sc.change_state(SCE_MYSQL_KNOWNSYSTEMVARIABLE | active_state);
                        }

                        set_default_state(&mut sc, active_state);
                    }
                }
                SCE_MYSQL_QUOTEDIDENTIFIER => {
                    if sc.ch == i32::from(b'`') {
                        if sc.ch_next == i32::from(b'`') {
                            sc.forward(); // Ignore it
                        } else {
                            forward_default_state(&mut sc, active_state);
                        }
                    }
                }
                SCE_MYSQL_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        forward_default_state(&mut sc, active_state);
                    }
                }
                SCE_MYSQL_COMMENTLINE => {
                    if sc.at_line_start {
                        set_default_state(&mut sc, active_state);
                    }
                }
                SCE_MYSQL_SQSTRING => {
                    if sc.ch == i32::from(b'\\') {
                        sc.forward(); // Escape sequence
                    } else if sc.ch == i32::from(b'\'') {
                        // End of single quoted string reached?
                        if sc.ch_next == i32::from(b'\'') {
                            sc.forward();
                        } else {
                            forward_default_state(&mut sc, active_state);
                        }
                    }
                }
                SCE_MYSQL_DQSTRING => {
                    if sc.ch == i32::from(b'\\') {
                        sc.forward(); // Escape sequence
                    } else if sc.ch == i32::from(b'"') {
                        // End of single quoted string reached?
                        if sc.ch_next == i32::from(b'"') {
                            sc.forward();
                        } else {
                            forward_default_state(&mut sc, active_state);
                        }
                    }
                }
                SCE_MYSQL_PLACEHOLDER => {
                    if sc.matches2(b'}', b'>') {
                        sc.forward();
                        forward_default_state(&mut sc, active_state);
                    }
                }
                _ => {}
            }

            if sc.state == SCE_MYSQL_HIDDENCOMMAND && sc.matches2(b'*', b'/') {
                active_state = 0;
                sc.forward();
                forward_default_state(&mut sc, active_state);
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_MYSQL_DEFAULT || sc.state == SCE_MYSQL_HIDDENCOMMAND {
                if sc.ch == i32::from(b'@') {
                    if sc.ch_next == i32::from(b'@') {
                        sc.set_state(SCE_MYSQL_SYSTEMVARIABLE | active_state);
                        sc.forward_by(2); // Skip past @@.
                    } else if is_a_word_start(sc.ch) {
                        // Upstream quirk preserved: the reference tests
                        // `IsAWordStart(sc.ch)` — the `@` itself — which is
                        // never a word start, so this branch is dead code and
                        // plain `@name` falls through to the operator state.
                        sc.set_state(SCE_MYSQL_VARIABLE | active_state);
                        sc.forward(); // Skip past @.
                    } else {
                        sc.set_state(SCE_MYSQL_OPERATOR | active_state);
                    }
                } else if sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_MYSQL_QUOTEDIDENTIFIER | active_state);
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_MYSQL_COMMENTLINE | active_state);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_MYSQL_SQSTRING | active_state);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_MYSQL_DQSTRING | active_state);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_MYSQL_NUMBER | active_state);
                } else if is_a_word_start(sc.ch) {
                    sc.set_state(SCE_MYSQL_IDENTIFIER | active_state);
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_MYSQL_COMMENT | active_state);

                    // Skip first char of comment introducer and check for
                    // hidden command. The second char is skipped by the
                    // outer loop.
                    sc.forward();
                    if sc.get_relative_character(1) == i32::from(b'!') {
                        // Version comment found. Skip * now.
                        sc.forward();
                        active_state = HIDDENCOMMAND_STATE;
                        sc.change_state(SCE_MYSQL_HIDDENCOMMAND);
                    }
                } else if sc.matches2(b'<', b'{') {
                    sc.set_state(SCE_MYSQL_PLACEHOLDER | active_state);
                } else if sc.matches(b"--") {
                    // Special MySQL single line comment.
                    sc.set_state(SCE_MYSQL_COMMENTLINE | active_state);
                    sc.forward_by(2);

                    // Check the third character too. It must be a space or
                    // EOL.
                    if sc.ch != i32::from(b' ')
                        && sc.ch != i32::from(b'\n')
                        && sc.ch != i32::from(b'\r')
                    {
                        sc.change_state(SCE_MYSQL_OPERATOR | active_state);
                    }
                } else if isoperator(sc.ch & 0xff) {
                    sc.set_state(SCE_MYSQL_OPERATOR | active_state);
                }
            }

            sc.forward();
        }

        // Do a final check for keywords if we currently have an identifier,
        // to highlight them also at the end of a line.
        if sc.state == SCE_MYSQL_IDENTIFIER {
            self.check_for_keyword(&mut sc, active_state);

            // Additional check for function keywords needed.
            // A function name must be followed by an opening parenthesis.
            if sc.state == SCE_MYSQL_FUNCTION && sc.ch != i32::from(b'(') {
                set_default_state(&mut sc, active_state);
            }
        }

        sc.complete();
    }

    /// `IsStreamCommentStyle` — helper to determine if we have a foldable
    /// comment currently.
    fn is_stream_comment_style(style: i32) -> bool {
        mask_active(style) == SCE_MYSQL_COMMENT
    }

    /// `FoldMySQLDoc`.
    fn fold_mysql(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_only_begin = self.props.get_int("fold.sql.only.begin", 0) != 0;

        let mut styler = LexAccessor::new(doc);
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_next = level_current;

        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        let mut style = init_style;
        let mut active_state = if style == SCE_MYSQL_HIDDENCOMMAND {
            HIDDENCOMMAND_STATE
        } else {
            style & HIDDENCOMMAND_STATE
        };

        let mut end_pending = false;
        let mut when_pending = false;
        let mut else_if_pending = false;

        let mut next_char = styler.safe_get_char_at(start_pos as SciPosition, b' ');
        let mut i = start_pos as SciPosition;
        let mut length_left = length;
        while length_left > 0 {
            let style_prev = style;
            let last_active_state = active_state;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            active_state = if style == SCE_MYSQL_HIDDENCOMMAND {
                HIDDENCOMMAND_STATE
            } else {
                style & HIDDENCOMMAND_STATE
            };

            let current_char = next_char;
            next_char = styler.safe_get_char_at(i + 1, b' ');
            let at_eol = (current_char == b'\r' && next_char != b'\n') || (current_char == b'\n');

            match mask_active(style) {
                SCE_MYSQL_COMMENT => {
                    if fold_comment {
                        // Multiline comment style /* .. */ just started or is
                        // still in progress.
                        if Self::is_stream_comment_style(style)
                            && !Self::is_stream_comment_style(style_prev)
                        {
                            level_next += 1;
                        }
                    }
                }
                SCE_MYSQL_COMMENTLINE => {
                    if fold_comment {
                        // Not really a standard, but we add support for
                        // single line comments with special curly braces
                        // syntax as foldable comments too.
                        // MySQL needs -- comments to be followed by space
                        // or control char.
                        if styler.matches(i, b"--") {
                            let ch_next2 = styler.safe_get_char_at(i + 2, b' ');
                            let ch_next3 = styler.safe_get_char_at(i + 3, b' ');
                            if ch_next2 == b'{' || ch_next3 == b'{' {
                                level_next += 1;
                            } else if ch_next2 == b'}' || ch_next3 == b'}' {
                                level_next -= 1;
                            }
                        }
                    }
                }
                SCE_MYSQL_HIDDENCOMMAND => {
                    if active_state != last_active_state {
                        level_next += 1;
                    }
                }
                SCE_MYSQL_OPERATOR => {
                    if end_pending {
                        end_pending = false;
                        level_next -= 1;
                        if level_next < SC_FOLDLEVELBASE {
                            level_next = SC_FOLDLEVELBASE;
                        }
                    }
                    if current_char == b'(' {
                        level_next += 1;
                    } else if current_char == b')' {
                        level_next -= 1;
                        if level_next < SC_FOLDLEVELBASE {
                            level_next = SC_FOLDLEVELBASE;
                        }
                    }
                }
                SCE_MYSQL_MAJORKEYWORD
                | SCE_MYSQL_KEYWORD
                | SCE_MYSQL_FUNCTION
                | SCE_MYSQL_PROCEDUREKEYWORD => {
                    // Reserved and other keywords.
                    if style != style_prev {
                        // END decreases the folding level, regardless which
                        // keyword follows.
                        let end_found = styler.match_ignore_case(i, b"end");
                        if end_pending {
                            level_next -= 1;
                            if level_next < SC_FOLDLEVELBASE {
                                level_next = SC_FOLDLEVELBASE;
                            }
                        } else if !end_found {
                            if styler.match_ignore_case(i, b"begin") {
                                level_next += 1;
                            } else if !fold_only_begin {
                                let while_found = styler.match_ignore_case(i, b"while");
                                let loop_found = styler.match_ignore_case(i, b"loop");
                                let repeat_found = styler.match_ignore_case(i, b"repeat");
                                let case_found = styler.match_ignore_case(i, b"case");

                                if while_found || loop_found || repeat_found || case_found {
                                    level_next += 1;
                                } else {
                                    // IF alone does not increase the fold
                                    // level as it is also used in
                                    // non-block'ed code like
                                    // DROP PROCEDURE blah IF EXISTS.
                                    // Instead THEN opens the new level (if
                                    // not part of an ELSEIF or WHEN (case)
                                    // branch).
                                    if styler.match_ignore_case(i, b"then") {
                                        if !else_if_pending && !when_pending {
                                            level_next += 1;
                                        } else {
                                            else_if_pending = false;
                                            when_pending = false;
                                        }
                                    } else {
                                        // Neither of
                                        // if/then/while/loop/repeat/case, so
                                        // check for sub parts of IF and CASE.
                                        if styler.match_ignore_case(i, b"elseif") {
                                            else_if_pending = true;
                                        }
                                        if styler.match_ignore_case(i, b"when") {
                                            when_pending = true;
                                        }
                                    }
                                }
                            }
                        }

                        // Keep the current end state for the next round.
                        end_pending = end_found;
                    }
                }
                _ => {
                    if !isspacechar(i32::from(current_char)) && end_pending {
                        // END followed by a non-whitespace character (not
                        // covered by other cases like identifiers) also
                        // should end a folding block. Typical case: END
                        // followed by self defined delimiter.
                        level_next -= 1;
                        if level_next < SC_FOLDLEVELBASE {
                            level_next = SC_FOLDLEVELBASE;
                        }
                    }
                }
            }

            // Go up one level if we just ended a multi line comment.
            if Self::is_stream_comment_style(style_prev) && !Self::is_stream_comment_style(style) {
                level_next -= 1;
                if level_next < SC_FOLDLEVELBASE {
                    level_next = SC_FOLDLEVELBASE;
                }
            }

            if active_state == 0 && last_active_state != 0 {
                // Decrease fold level when we left a hidden command.
                level_next -= 1;
                if level_next < SC_FOLDLEVELBASE {
                    level_next = SC_FOLDLEVELBASE;
                }
            }

            if at_eol {
                // Apply the new folding level to this line.
                // Leave pending states as they are otherwise a line break
                // will de-sync code folding and valid syntax.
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

                line_current += 1;
                level_current = level_next;
                visible_chars = 0;
            }

            if !isspacechar(i32::from(current_char)) {
                visible_chars += 1;
            }

            i += 1;
            length_left -= 1;
        }
    }
}

impl Lexer5 for LexerMysql {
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

        self.fold_mysql(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(MYSQL_WORD_LISTS)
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
        "mysql".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MYSQL
    }
}

/// Module descriptor for the `mysql` lexer.
pub static LM_MYSQL: LexerModule = LexerModule {
    language: SCLEX_MYSQL,
    language_name: "mysql",
    word_list_descriptions: Some(MYSQL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerMysql::new()),
};
