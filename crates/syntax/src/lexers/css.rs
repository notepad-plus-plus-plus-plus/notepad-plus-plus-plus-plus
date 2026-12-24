//! Lexer for Cascading Style Sheets.
//!
//! Port of Lexilla's `lexers/LexCSS.cxx` (Jakub Vrána, Philippe Lhoste,
//! Ross McKay): CSS1/2/3 properties, pseudo-classes/elements, browser
//! specific extensions, attribute selectors, strings, comments, and the
//! SCSS/LESS/HSS document modes with variables and nesting.
//!
//! The reference stores the mode properties in the shared lexer property
//! set and reads them through `GetPropertyInt`; this port keeps the same
//! behaviour through a [`PropSet`].

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{is_alpha_numeric, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// C++ `char` semantics: bytes >= 0x80 sign extend to negative values, which
/// changes set membership (`Contains(int)` returns false for negatives) for
/// sets read through signed characters. Values that stay `int` (like
/// `sc.ch`) do not sign extend and hit the set's `valueAfter` instead.
fn signed_char(value: u8) -> i32 {
    value as i8 as i32
}

fn is_a_word_char(ch: i32) -> bool {
    // The CSS spec allows "ISO 10646 characters U+00A1 and higher" as word
    // chars; the reference passes characters as unsigned ints, so all bytes
    // >= 0x80 qualify.
    ch >= 0x80 || is_alpha_numeric(ch) || ch == i32::from(b'-') || ch == i32::from(b'_')
}

fn is_css_operator(ch: i32) -> bool {
    if !((ch < 0x80) && is_alpha_numeric(ch))
        && (ch == i32::from(b'{')
            || ch == i32::from(b'}')
            || ch == i32::from(b':')
            || ch == i32::from(b',')
            || ch == i32::from(b';')
            || ch == i32::from(b'.')
            || ch == i32::from(b'#')
            || ch == i32::from(b'!')
            || ch == i32::from(b'@')
            // CSS2
            || ch == i32::from(b'*')
            || ch == i32::from(b'>')
            || ch == i32::from(b'+')
            || ch == i32::from(b'=')
            || ch == i32::from(b'~')
            || ch == i32::from(b'|')
            || ch == i32::from(b'[')
            || ch == i32::from(b']')
            || ch == i32::from(b'(')
            || ch == i32::from(b')'))
    {
        return true;
    }
    false
}

/// Look behind (from start of document to our start position) to determine
/// the current nesting level (`NestingLevelLookBehind`).
fn nesting_level_look_behind(start_pos: usize, styler: &mut LexAccessor<'_>) -> i32 {
    let mut nesting_level = 0;
    for i in 0..start_pos {
        let ch = styler.safe_get_char_at(i as SciPosition, b' ');
        if ch == b'{' {
            nesting_level += 1;
        } else if ch == b'}' {
            nesting_level -= 1;
        }
    }
    nesting_level
}

const CSS_WORD_LIST_DESC: [&str; 8] = [
    "CSS1 Properties",
    "Pseudo-classes",
    "CSS2 Properties",
    "CSS3 Properties",
    "Pseudo-elements",
    "Browser-Specific CSS Properties",
    "Browser-Specific Pseudo-classes",
    "Browser-Specific Pseudo-elements",
];

/// Comment modes of the reference (`CommentMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommentMode {
    Block,
    Line,
}

/// The CSS lexer (`ColouriseCssDoc`/`FoldCSSDoc` function pair wrapped in a
/// `LexerSimple`).
pub struct LexerCSS {
    props: PropSet,
    keywords: [WordList; 8],
}

impl Default for LexerCSS {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCSS {
    /// Create a lexer with an empty property set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
        }
    }

    fn lex_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let css1_props = &self.keywords[0];
        let pseudo_classes = &self.keywords[1];
        let css2_props = &self.keywords[2];
        let css3_props = &self.keywords[3];
        let pseudo_elements = &self.keywords[4];
        let ex_props = &self.keywords[5];
        let ex_pseudo_classes = &self.keywords[6];
        let ex_pseudo_elements = &self.keywords[7];

        let mut last_state = -1; // before operator
        let mut last_state_c = -1; // before comment
        let mut last_state_s = -1; // before single/double quoted string
        let mut last_state_var = -1; // before variable (SCSS)
        let mut last_state_val = -1; // before value (SCSS)
        let mut op = i32::from(b' '); // last operator
        let mut op_prev = i32::from(b' '); // last operator
        let mut inside_parentheses = false; // true if currently in a CSS url() or similar construct

        // property lexer.css.scss.language: set to 1 for Sassy CSS (.scss)
        let is_scss_document = self.props.get_int("lexer.css.scss.language", 0) != 0;
        // property lexer.css.less.language: set to 1 for Less CSS (.less)
        let is_less_document = self.props.get_int("lexer.css.less.language", 0) != 0;
        // property lexer.css.hss.language: set to 1 for HSS (.hss)
        let is_hss_document = self.props.get_int("lexer.css.hss.language", 0) != 0;

        // SCSS/LESS/HSS have the concept of variable
        let has_variables = is_scss_document || is_less_document || is_hss_document;
        let var_prefix = if has_variables {
            if is_less_document { b'@' } else { b'$' }
        } else {
            0
        };

        // SCSS/LESS/HSS support single-line comments
        let mut comment_mode = CommentMode::Block;
        let has_single_line_comments = is_scss_document || is_less_document || is_hss_document;

        // must keep track of nesting level in document types that support it
        let mut has_nesting = false;
        let mut nesting_level = 0;
        if is_scss_document || is_less_document || is_hss_document {
            has_nesting = true;
            nesting_level = nesting_level_look_behind(start_pos, &mut styler);
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        // "the loop"
        while sc.more() {
            if sc.state == SCE_CSS_COMMENT
                && ((comment_mode == CommentMode::Block && sc.matches2(b'*', b'/'))
                    || (comment_mode == CommentMode::Line && sc.at_line_end))
            {
                if last_state_c == -1 {
                    // backtrack to get last state:
                    // comments are like whitespace, so we must return to the previous state
                    let mut i = start_pos as isize;
                    while i > 0 {
                        last_state_c = sc.styler.style_at(i - 1) as i32;
                        if last_state_c != SCE_CSS_COMMENT {
                            if last_state_c == SCE_CSS_OPERATOR {
                                op = i32::from(sc.styler.safe_get_char_at(i - 1, b' '));
                                op_prev = i32::from(sc.styler.safe_get_char_at(i - 2, b' '));
                                loop {
                                    i -= 1;
                                    if i == 0 {
                                        break;
                                    }
                                    last_state = sc.styler.style_at(i - 1) as i32;
                                    if last_state != SCE_CSS_OPERATOR
                                        && last_state != SCE_CSS_COMMENT
                                    {
                                        break;
                                    }
                                }
                                if i == 0 {
                                    last_state = SCE_CSS_DEFAULT;
                                }
                            }
                            break;
                        }
                        i -= 1;
                    }
                    if i == 0 {
                        last_state_c = SCE_CSS_DEFAULT;
                    }
                }
                if comment_mode == CommentMode::Block {
                    sc.forward();
                    sc.forward_set_state(last_state_c);
                } else {
                    // eCommentLine
                    sc.set_state(last_state_c);
                }
            }

            if sc.state == SCE_CSS_COMMENT {
                sc.forward();
                continue;
            }

            if sc.state == SCE_CSS_DOUBLESTRING || sc.state == SCE_CSS_SINGLESTRING {
                if sc.ch
                    != i32::from(if sc.state == SCE_CSS_DOUBLESTRING {
                        b'"'
                    } else {
                        b'\''
                    })
                {
                    sc.forward();
                    continue;
                }
                let mut i = sc.current_pos as isize;
                while i > 0 && sc.styler.char_at(i - 1) == b'\\' {
                    i -= 1;
                }
                if ((sc.current_pos as isize - i) % 2) == 1 {
                    sc.forward();
                    continue;
                }
                sc.forward_set_state(last_state_s);
            }

            if sc.state == SCE_CSS_OPERATOR {
                if op == i32::from(b' ') {
                    let mut i = start_pos as isize;
                    op = i32::from(sc.styler.safe_get_char_at(i - 1, b' '));
                    op_prev = i32::from(sc.styler.safe_get_char_at(i - 2, b' '));
                    loop {
                        i -= 1;
                        if i == 0 {
                            break;
                        }
                        last_state = sc.styler.style_at(i - 1) as i32;
                        if last_state != SCE_CSS_OPERATOR && last_state != SCE_CSS_COMMENT {
                            break;
                        }
                    }
                }
                match op {
                    c if c == i32::from(b'@') => {
                        if last_state == SCE_CSS_DEFAULT || has_nesting {
                            sc.set_state(SCE_CSS_DIRECTIVE);
                        }
                    }
                    c if c == i32::from(b'>') || c == i32::from(b'+') => {
                        if in_list(
                            last_state,
                            &[
                                SCE_CSS_TAG,
                                SCE_CSS_CLASS,
                                SCE_CSS_ID,
                                SCE_CSS_PSEUDOCLASS,
                                SCE_CSS_EXTENDED_PSEUDOCLASS,
                                SCE_CSS_UNKNOWN_PSEUDOCLASS,
                            ],
                        ) {
                            sc.set_state(SCE_CSS_DEFAULT);
                        }
                    }
                    c if c == i32::from(b'[') => {
                        if in_list(
                            last_state,
                            &[
                                SCE_CSS_TAG,
                                SCE_CSS_DEFAULT,
                                SCE_CSS_CLASS,
                                SCE_CSS_ID,
                                SCE_CSS_PSEUDOCLASS,
                                SCE_CSS_EXTENDED_PSEUDOCLASS,
                                SCE_CSS_UNKNOWN_PSEUDOCLASS,
                            ],
                        ) {
                            sc.set_state(SCE_CSS_ATTRIBUTE);
                        }
                    }
                    c if c == i32::from(b']') => {
                        if last_state == SCE_CSS_ATTRIBUTE {
                            sc.set_state(SCE_CSS_TAG);
                        }
                    }
                    c if c == i32::from(b'{') => {
                        nesting_level += 1;
                        match last_state {
                            SCE_CSS_GROUP_RULE => {
                                sc.set_state(SCE_CSS_DEFAULT);
                            }
                            SCE_CSS_TAG | SCE_CSS_DIRECTIVE => {
                                sc.set_state(SCE_CSS_IDENTIFIER);
                            }
                            _ => {}
                        }
                    }
                    c if c == i32::from(b'}') => {
                        nesting_level -= 1;
                        if nesting_level < 0 {
                            nesting_level = 0;
                        }
                        match last_state {
                            SCE_CSS_DEFAULT | SCE_CSS_VALUE | SCE_CSS_IMPORTANT
                            | SCE_CSS_IDENTIFIER | SCE_CSS_IDENTIFIER2 | SCE_CSS_IDENTIFIER3 => {
                                if has_nesting {
                                    sc.set_state(if nesting_level > 0 {
                                        SCE_CSS_IDENTIFIER
                                    } else {
                                        SCE_CSS_DEFAULT
                                    });
                                } else {
                                    sc.set_state(SCE_CSS_DEFAULT);
                                }
                            }
                            _ => {}
                        }
                    }
                    c if c == i32::from(b'(') => {
                        if last_state == SCE_CSS_PSEUDOCLASS {
                            sc.set_state(SCE_CSS_TAG);
                        } else if last_state == SCE_CSS_EXTENDED_PSEUDOCLASS {
                            sc.set_state(SCE_CSS_EXTENDED_PSEUDOCLASS);
                        }
                    }
                    c if c == i32::from(b')') => {
                        if in_list(
                            last_state,
                            &[
                                SCE_CSS_TAG,
                                SCE_CSS_DEFAULT,
                                SCE_CSS_CLASS,
                                SCE_CSS_ID,
                                SCE_CSS_PSEUDOCLASS,
                                SCE_CSS_EXTENDED_PSEUDOCLASS,
                                SCE_CSS_UNKNOWN_PSEUDOCLASS,
                                SCE_CSS_PSEUDOELEMENT,
                                SCE_CSS_EXTENDED_PSEUDOELEMENT,
                            ],
                        ) {
                            sc.set_state(SCE_CSS_TAG);
                        }
                    }
                    c if c == i32::from(b':') => match last_state {
                        SCE_CSS_TAG
                        | SCE_CSS_DEFAULT
                        | SCE_CSS_CLASS
                        | SCE_CSS_ID
                        | SCE_CSS_PSEUDOCLASS
                        | SCE_CSS_EXTENDED_PSEUDOCLASS
                        | SCE_CSS_UNKNOWN_PSEUDOCLASS
                        | SCE_CSS_PSEUDOELEMENT
                        | SCE_CSS_EXTENDED_PSEUDOELEMENT => {
                            sc.set_state(SCE_CSS_PSEUDOCLASS);
                        }
                        SCE_CSS_IDENTIFIER
                        | SCE_CSS_IDENTIFIER2
                        | SCE_CSS_IDENTIFIER3
                        | SCE_CSS_EXTENDED_IDENTIFIER
                        | SCE_CSS_UNKNOWN_IDENTIFIER
                        | SCE_CSS_VARIABLE => {
                            sc.set_state(SCE_CSS_VALUE);
                            last_state_val = last_state;
                        }
                        _ => {}
                    },
                    c if c == i32::from(b'.') => {
                        if in_list(
                            last_state,
                            &[
                                SCE_CSS_TAG,
                                SCE_CSS_DEFAULT,
                                SCE_CSS_CLASS,
                                SCE_CSS_ID,
                                SCE_CSS_PSEUDOCLASS,
                                SCE_CSS_EXTENDED_PSEUDOCLASS,
                                SCE_CSS_UNKNOWN_PSEUDOCLASS,
                            ],
                        ) {
                            sc.set_state(SCE_CSS_CLASS);
                        }
                    }
                    c if c == i32::from(b'#') => {
                        if in_list(
                            last_state,
                            &[
                                SCE_CSS_TAG,
                                SCE_CSS_DEFAULT,
                                SCE_CSS_CLASS,
                                SCE_CSS_ID,
                                SCE_CSS_PSEUDOCLASS,
                                SCE_CSS_EXTENDED_PSEUDOCLASS,
                                SCE_CSS_UNKNOWN_PSEUDOCLASS,
                            ],
                        ) {
                            sc.set_state(SCE_CSS_ID);
                        }
                    }
                    c if c == i32::from(b',') || c == i32::from(b'|') || c == i32::from(b'~') => {
                        if last_state == SCE_CSS_TAG {
                            sc.set_state(SCE_CSS_DEFAULT);
                        }
                    }
                    c if c == i32::from(b';') => match last_state {
                        SCE_CSS_DIRECTIVE => {
                            if has_nesting {
                                sc.set_state(if nesting_level > 0 {
                                    SCE_CSS_IDENTIFIER
                                } else {
                                    SCE_CSS_DEFAULT
                                });
                            } else {
                                sc.set_state(SCE_CSS_DEFAULT);
                            }
                        }
                        SCE_CSS_VALUE | SCE_CSS_IMPORTANT => {
                            // data URLs can have semicolons; simplistically check for
                            // wrapping parentheses and move along
                            if inside_parentheses {
                                sc.set_state(last_state);
                            } else if last_state_val == SCE_CSS_VARIABLE {
                                sc.set_state(SCE_CSS_DEFAULT);
                            } else {
                                sc.set_state(SCE_CSS_IDENTIFIER);
                            }
                        }
                        SCE_CSS_VARIABLE => {
                            if last_state_var == SCE_CSS_VALUE {
                                // data URLs can have semicolons; simplistically check
                                // for wrapping parentheses and move along
                                if inside_parentheses {
                                    sc.set_state(SCE_CSS_VALUE);
                                } else {
                                    sc.set_state(SCE_CSS_IDENTIFIER);
                                }
                            } else {
                                sc.set_state(SCE_CSS_DEFAULT);
                            }
                        }
                        _ => {}
                    },
                    c if c == i32::from(b'!') => {
                        if last_state == SCE_CSS_VALUE {
                            sc.set_state(SCE_CSS_IMPORTANT);
                        }
                    }
                    _ => {}
                }
            }

            if sc.ch == i32::from(b'*') && sc.state == SCE_CSS_DEFAULT {
                sc.set_state(SCE_CSS_TAG);
                sc.forward();
                continue;
            }

            // check for inside parentheses (whether part of an "operator" or not)
            if sc.ch == i32::from(b'(') {
                inside_parentheses = true;
            } else if sc.ch == i32::from(b')') {
                inside_parentheses = false;
            }

            // SCSS special modes
            if has_variables {
                // variable name
                if sc.ch == i32::from(var_prefix) {
                    match sc.state {
                        SCE_CSS_DEFAULT => {
                            if !is_less_document {
                                // give priority to pseudo elements in Less
                                last_state_var = sc.state;
                                sc.set_state(SCE_CSS_VARIABLE);
                                sc.forward();
                                continue;
                            }
                        }
                        SCE_CSS_VALUE => {
                            last_state_var = sc.state;
                            sc.set_state(SCE_CSS_VARIABLE);
                            sc.forward();
                            continue;
                        }
                        _ => {}
                    }
                }
                if sc.state == SCE_CSS_VARIABLE {
                    if is_a_word_char(sc.ch) {
                        // still looking at the variable name
                        sc.forward();
                        continue;
                    }
                    if last_state_var == SCE_CSS_VALUE {
                        // not looking at the variable name any more, and it was part of a value
                        sc.set_state(SCE_CSS_VALUE);
                    }
                }

                // nested rule parent selector
                if sc.ch == i32::from(b'&') {
                    match sc.state {
                        SCE_CSS_DEFAULT | SCE_CSS_IDENTIFIER => {
                            sc.set_state(SCE_CSS_TAG);
                            sc.forward();
                            continue;
                        }
                        _ => {}
                    }
                }
            }

            // nesting rules that apply to SCSS and Less
            if has_nesting {
                // check for nested rule selector
                if sc.state == SCE_CSS_IDENTIFIER
                    && (is_a_word_char(sc.ch)
                        || sc.ch == i32::from(b':')
                        || sc.ch == i32::from(b'.')
                        || sc.ch == i32::from(b'#'))
                {
                    // look ahead to see whether { comes before next ; and }
                    let end_pos = start_pos + length as usize;
                    for i in sc.current_pos..end_pos {
                        let ch = sc.styler.safe_get_char_at(i as SciPosition, b' ');
                        if ch == b';' || ch == b'}' {
                            break;
                        }
                        if ch == b'{' {
                            sc.set_state(SCE_CSS_DEFAULT);
                            break;
                        }
                    }
                }
            }

            if is_a_word_char(sc.ch) {
                if sc.state == SCE_CSS_DEFAULT {
                    sc.set_state(SCE_CSS_TAG);
                }
                sc.forward();
                continue;
            }

            if is_a_word_char(sc.ch_prev)
                && in_list(
                    sc.state,
                    &[
                        SCE_CSS_IDENTIFIER,
                        SCE_CSS_IDENTIFIER2,
                        SCE_CSS_IDENTIFIER3,
                        SCE_CSS_EXTENDED_IDENTIFIER,
                        SCE_CSS_UNKNOWN_IDENTIFIER,
                        SCE_CSS_PSEUDOCLASS,
                        SCE_CSS_PSEUDOELEMENT,
                        SCE_CSS_EXTENDED_PSEUDOCLASS,
                        SCE_CSS_EXTENDED_PSEUDOELEMENT,
                        SCE_CSS_UNKNOWN_PSEUDOCLASS,
                        SCE_CSS_IMPORTANT,
                        SCE_CSS_DIRECTIVE,
                    ],
                )
            {
                let mut s = vec![0u8; 100];
                sc.get_current_lowered(&mut s);
                let word_len = s.iter().position(|b| *b == 0).unwrap_or(s.len());
                let s = &s[..word_len];
                let mut s2 = 0usize;
                while s2 < s.len() && !is_a_word_char(i32::from(s[s2])) {
                    s2 += 1;
                }
                let s2 = &s[s2.min(s.len())..];
                match sc.state {
                    SCE_CSS_IDENTIFIER
                    | SCE_CSS_IDENTIFIER2
                    | SCE_CSS_IDENTIFIER3
                    | SCE_CSS_EXTENDED_IDENTIFIER
                    | SCE_CSS_UNKNOWN_IDENTIFIER => {
                        if css1_props.in_list(s2) {
                            sc.change_state(SCE_CSS_IDENTIFIER);
                        } else if css2_props.in_list(s2) {
                            sc.change_state(SCE_CSS_IDENTIFIER2);
                        } else if css3_props.in_list(s2) {
                            sc.change_state(SCE_CSS_IDENTIFIER3);
                        } else if ex_props.in_list(s2) {
                            sc.change_state(SCE_CSS_EXTENDED_IDENTIFIER);
                        } else {
                            sc.change_state(SCE_CSS_UNKNOWN_IDENTIFIER);
                        }
                    }
                    SCE_CSS_PSEUDOCLASS
                    | SCE_CSS_PSEUDOELEMENT
                    | SCE_CSS_EXTENDED_PSEUDOCLASS
                    | SCE_CSS_EXTENDED_PSEUDOELEMENT
                    | SCE_CSS_UNKNOWN_PSEUDOCLASS => {
                        if op == i32::from(b':')
                            && op_prev != i32::from(b':')
                            && pseudo_classes.in_list(s2)
                        {
                            sc.change_state(SCE_CSS_PSEUDOCLASS);
                        } else if op_prev == i32::from(b':') && pseudo_elements.in_list(s2) {
                            sc.change_state(SCE_CSS_PSEUDOELEMENT);
                        } else if (op == i32::from(b':')
                            || (op == i32::from(b'(')
                                && last_state == SCE_CSS_EXTENDED_PSEUDOCLASS))
                            && op_prev != i32::from(b':')
                            && ex_pseudo_classes.in_list(s2)
                        {
                            sc.change_state(SCE_CSS_EXTENDED_PSEUDOCLASS);
                        } else if op_prev == i32::from(b':') && ex_pseudo_elements.in_list(s2) {
                            sc.change_state(SCE_CSS_EXTENDED_PSEUDOELEMENT);
                        } else {
                            sc.change_state(SCE_CSS_UNKNOWN_PSEUDOCLASS);
                        }
                    }
                    SCE_CSS_IMPORTANT => {
                        if s2 != b"important" {
                            sc.change_state(SCE_CSS_VALUE);
                        }
                    }
                    SCE_CSS_DIRECTIVE => {
                        if op == i32::from(b'@')
                            && (s2 == b"media"
                                || s2 == b"supports"
                                || s2 == b"document"
                                || s2 == b"-moz-document")
                        {
                            sc.change_state(SCE_CSS_GROUP_RULE);
                        }
                    }
                    _ => {}
                }
            }

            if sc.ch != i32::from(b'.')
                && sc.ch != i32::from(b':')
                && sc.ch != i32::from(b'#')
                && (sc.state == SCE_CSS_CLASS
                    || sc.state == SCE_CSS_ID
                    || (sc.ch != i32::from(b'(')
                        && sc.ch != i32::from(b')')
                        && (sc.state == SCE_CSS_PSEUDOCLASS
                            || sc.state == SCE_CSS_PSEUDOELEMENT
                            || sc.state == SCE_CSS_EXTENDED_PSEUDOCLASS
                            || sc.state == SCE_CSS_EXTENDED_PSEUDOELEMENT
                            || sc.state == SCE_CSS_UNKNOWN_PSEUDOCLASS)))
            {
                sc.set_state(SCE_CSS_TAG);
            }

            if sc.matches2(b'/', b'*') {
                last_state_c = sc.state;
                comment_mode = CommentMode::Block;
                sc.set_state(SCE_CSS_COMMENT);
                sc.forward();
            } else if has_single_line_comments && sc.matches2(b'/', b'/') && !inside_parentheses {
                // note that we've had to treat ([...]// as the start of a URL not a
                // comment, e.g. url(http://example.com), url(//example.com)
                last_state_c = sc.state;
                comment_mode = CommentMode::Line;
                sc.set_state(SCE_CSS_COMMENT);
                sc.forward();
            } else if (sc.state == SCE_CSS_VALUE || sc.state == SCE_CSS_ATTRIBUTE)
                && (sc.ch == i32::from(b'"') || sc.ch == i32::from(b'\''))
            {
                last_state_s = sc.state;
                sc.set_state(if sc.ch == i32::from(b'"') {
                    SCE_CSS_DOUBLESTRING
                } else {
                    SCE_CSS_SINGLESTRING
                });
            } else if is_css_operator(sc.ch)
                && (sc.state != SCE_CSS_ATTRIBUTE || sc.ch == i32::from(b']'))
                && (sc.state != SCE_CSS_VALUE
                    || sc.ch == i32::from(b';')
                    || sc.ch == i32::from(b'}')
                    || sc.ch == i32::from(b'!'))
                && ((sc.state != SCE_CSS_DIRECTIVE && sc.state != SCE_CSS_GROUP_RULE)
                    || sc.ch == i32::from(b';')
                    || sc.ch == i32::from(b'{'))
            {
                if sc.state != SCE_CSS_OPERATOR {
                    last_state = sc.state;
                }
                sc.set_state(SCE_CSS_OPERATOR);
                op = sc.ch;
                op_prev = sc.ch_prev;
            }
            sc.forward();
        }

        sc.complete();
    }

    fn fold_doc(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos + length as usize;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_prev = level_prev;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut in_comment =
            styler.style_at(start_pos as SciPosition - 1) as i32 == SCE_CSS_COMMENT;
        for i in start_pos..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i as SciPosition + 1, b' ');
            let style = styler.style_at(i as SciPosition) as i32;
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if fold_comment {
                if !in_comment && style == SCE_CSS_COMMENT {
                    level_current += 1;
                } else if in_comment && style != SCE_CSS_COMMENT {
                    level_current -= 1;
                }
                in_comment = style == SCE_CSS_COMMENT;
            }
            if style == SCE_CSS_OPERATOR {
                if ch == b'{' {
                    level_current += 1;
                } else if ch == b'}' {
                    level_current -= 1;
                }
            }
            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev) && (visible_chars > 0) {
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
        }
        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

fn in_list(value: i32, list: &[i32]) -> bool {
    list.contains(&value)
}

impl Lexer5 for LexerCSS {
    // The reference wraps ColouriseCssDoc/FoldCSSDoc in LexerSimple: property
    // and word list handling follows LexerBase semantics (0 when changed).
    fn property_names(&mut self) -> String {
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
        CSS_WORD_LIST_DESC.join("\n")
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let index = n as usize;
        let mut first_modification = -1;
        if index < self.keywords.len() && self.keywords[index].set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.lex_doc(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        self.fold_doc(start_pos, length, doc);
    }

    fn get_name(&mut self) -> String {
        "css".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_CSS
    }
}

// The signed char helper documents the C++ type semantics used at the
// GetRelativeChar call sites of sibling lexers.
const _: fn(u8) -> i32 = signed_char;

/// Module descriptor for the `css` lexer.
pub static LM_CSS: LexerModule = LexerModule {
    language: SCLEX_CSS,
    language_name: "css",
    word_list_descriptions: Some(&CSS_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerCSS::new()),
};
