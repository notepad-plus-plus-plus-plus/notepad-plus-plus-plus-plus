//! Lexer for the D language.
//!
//! Port of Lexilla's `lexers/LexD.cxx`: seven keyword lists, nested
//! `/+ +/` comments tracked through per-line state, `/** */` and `///`
//! documentation comments with Doxygen keyword classification (and the
//! error style for unterminated keywords), hex and exponent-aware number
//! scanning, `r"…"`/`` `…` `` string forms with `c`/`w`/`d` suffixes, the
//! `..` range operator, and folding by braces, nested comments, explicit
//! `//{`/`//}` markers and the `lexer.d.fold.at.else` option.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::while_let_loop
)]

use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_ascii_char, is_lower_case, is_upper_or_lower_case,
    isoperator,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool, set_option_value_int};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const NUM_D_KEYWORD_LISTS: usize = 7;

const D_WORD_LIST_DESC: [&str; NUM_D_KEYWORD_LISTS] = [
    "Primary keywords and identifiers",
    "Secondary keywords and identifiers",
    "Documentation comment keywords",
    "Type definitions and aliases",
    "Keywords 5",
    "Keywords 6",
    "Keywords 7",
];

/// `OptionsD`.
struct OptionsD {
    fold: bool,
    fold_syntax_based: bool,
    fold_comment: bool,
    fold_comment_multiline: bool,
    fold_comment_explicit: bool,
    fold_explicit_start: Vec<u8>,
    fold_explicit_end: Vec<u8>,
    fold_explicit_anywhere: bool,
    fold_compact: bool,
    fold_at_else_int: i32,
    fold_at_else: bool,
}

impl Default for OptionsD {
    fn default() -> Self {
        Self {
            fold: false,
            fold_syntax_based: true,
            fold_comment: false,
            fold_comment_multiline: true,
            fold_comment_explicit: true,
            fold_explicit_start: Vec::new(),
            fold_explicit_end: Vec::new(),
            fold_explicit_anywhere: false,
            fold_compact: true,
            fold_at_else_int: -1,
            fold_at_else: false,
        }
    }
}

/// Set a byte-string option value (`std::string` member in the reference).
fn set_option_value_vec(current: &mut Vec<u8>, val: &[u8]) -> bool {
    *current = val.to_vec();
    true
}

fn make_option_set() -> OptionSet<OptionsD> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.d.syntax.based",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding.",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.d.comment.multiline",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
        "Set this property to 0 to disable folding multi-line comments when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.d.comment.explicit",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_comment_explicit, v),
        "Set this property to 0 to disable folding explicit fold points when fold.comment=1.",
    );
    os.define_property_string(
        "fold.d.explicit.start",
        |o: &mut OptionsD, v| set_option_value_vec(&mut o.fold_explicit_start, v),
        "The string to use for explicit fold start points, replacing the standard //{.",
    );
    os.define_property_string(
        "fold.d.explicit.end",
        |o: &mut OptionsD, v| set_option_value_vec(&mut o.fold_explicit_end, v),
        "The string to use for explicit fold end points, replacing the standard //}.",
    );
    os.define_property_bool(
        "fold.d.explicit.anywhere",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_explicit_anywhere, v),
        "Set this property to 1 to enable explicit fold points anywhere, not just in line comments.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_int(
        "lexer.d.fold.at.else",
        |o: &mut OptionsD, v| set_option_value_int(&mut o.fold_at_else_int, v),
        "This option enables D folding on a \"} else {\" line of an if statement.",
    );
    os.define_property_bool(
        "fold.at.else",
        |o: &mut OptionsD, v| set_option_value_bool(&mut o.fold_at_else, v),
        "",
    );
    os.define_word_list_sets(&D_WORD_LIST_DESC);
    os
}

const LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: 0,
        name: "SCE_D_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_D_COMMENT",
        tags: "comment",
        description: "/* */ comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_D_COMMENTLINE",
        tags: "comment line",
        description: "// comment",
    },
    LexicalClass {
        value: 3,
        name: "SCE_D_COMMENTDOC",
        tags: "comment documentation",
        description: "/// comment",
    },
    LexicalClass {
        value: 4,
        name: "SCE_D_COMMENTNESTED",
        tags: "comment nested",
        description: "/+ +/ comment",
    },
    LexicalClass {
        value: 5,
        name: "SCE_D_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 6,
        name: "SCE_D_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 7,
        name: "SCE_D_WORD2",
        tags: "keyword",
        description: "Secondary keyword",
    },
    LexicalClass {
        value: 8,
        name: "SCE_D_WORD3",
        tags: "keyword",
        description: "Documentation comment keyword",
    },
    LexicalClass {
        value: 9,
        name: "SCE_D_TYPEDEF",
        tags: "keyword",
        description: "Type definition",
    },
    LexicalClass {
        value: 10,
        name: "SCE_D_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 11,
        name: "SCE_D_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    LexicalClass {
        value: 12,
        name: "SCE_D_CHARACTER",
        tags: "literal string character",
        description: "Character",
    },
    LexicalClass {
        value: 13,
        name: "SCE_D_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 14,
        name: "SCE_D_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 15,
        name: "SCE_D_COMMENTLINEDOC",
        tags: "comment documentation line",
        description: "// documentation comment",
    },
    LexicalClass {
        value: 16,
        name: "SCE_D_COMMENTDOCKEYWORD",
        tags: "comment documentation keyword",
        description: "Comment keyword",
    },
    LexicalClass {
        value: 17,
        name: "SCE_D_COMMENTDOCKEYWORDERROR",
        tags: "comment documentation keyword error",
        description: "Comment keyword error",
    },
    LexicalClass {
        value: 18,
        name: "SCE_D_STRINGB",
        tags: "literal string",
        description: "Back quoted string",
    },
    LexicalClass {
        value: 19,
        name: "SCE_D_STRINGR",
        tags: "literal string",
        description: "Raw string",
    },
    LexicalClass {
        value: 20,
        name: "SCE_D_WORD5",
        tags: "keyword",
        description: "Keyword 5",
    },
    LexicalClass {
        value: 21,
        name: "SCE_D_WORD6",
        tags: "keyword",
        description: "Keyword 6",
    },
    LexicalClass {
        value: 22,
        name: "SCE_D_WORD7",
        tags: "keyword",
        description: "Keyword 7",
    },
];

/// `IsWordStart` (underscore, letter, digit and universal alphas).
fn is_word_start_d(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_upper_or_lower_case(ch) || ch == i32::from(b'_')))
        || !is_ascii_char(ch)
}

/// `IsWord`.
fn is_word_d(ch: i32) -> bool {
    (is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'_'))) || !is_ascii_char(ch)
}

/// `IsDoxygen`.
fn is_doxygen(ch: i32) -> bool {
    if is_ascii_char(ch) && is_lower_case(ch) {
        return true;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'$'),
        i32::from(b'@'),
        i32::from(b'\\'),
        i32::from(b'&'),
        i32::from(b'#'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'['),
        i32::from(b']')
    )
}

/// `IsStringSuffix`.
fn is_string_suffix(ch: i32) -> bool {
    ch == i32::from(b'c') || ch == i32::from(b'w') || ch == i32::from(b'd')
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_D_COMMENT
        || style == SCE_D_COMMENTDOC
        || style == SCE_D_COMMENTDOCKEYWORD
        || style == SCE_D_COMMENTDOCKEYWORDERROR
}

pub struct LexerD {
    keywords: [WordList; NUM_D_KEYWORD_LISTS],
    options: OptionsD,
    option_set: OptionSet<OptionsD>,
}

impl Default for LexerD {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerD {
    pub fn new() -> Self {
        Self {
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
            options: OptionsD::default(),
            option_set: make_option_set(),
        }
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let styler = LexAccessor::new(doc);

        let mut style_before_dc_keyword = SCE_D_DEFAULT;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut cur_line = sc.styler.get_line(start_pos as isize);
        let mut cur_nc_level = if cur_line > 0 {
            sc.styler.get_line_state(cur_line - 1)
        } else {
            0
        };
        let mut num_float = false; // Float literals have '+' and '-' signs
        let mut num_hex = false;

        while sc.more() {
            if sc.at_line_start {
                cur_line = sc.styler.get_line(sc.current_pos as isize);
                sc.styler.set_line_state(cur_line, cur_nc_level);
            }

            // Determine if the current state should terminate.
            // `reloop` mirrors the C++ `continue` (skip the new-state block
            // and forward).
            let mut reloop = false;
            match sc.state {
                SCE_D_OPERATOR => {
                    sc.set_state(SCE_D_DEFAULT);
                }
                SCE_D_NUMBER => {
                    // We accept almost anything because of hex. and number suffixes
                    if is_ascii_char(sc.ch) && (is_alpha_numeric(sc.ch) || sc.ch == i32::from(b'_'))
                    {
                        reloop = true;
                    } else if sc.ch == i32::from(b'.')
                        && sc.ch_next != i32::from(b'.')
                        && !num_float
                    {
                        // Don't parse 0..2 as number.
                        num_float = true;
                        reloop = true;
                    } else if (sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+'))
                        && ((!num_hex
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E')))
                            || (sc.ch_prev == i32::from(b'p') || sc.ch_prev == i32::from(b'P')))
                    {
                        // Parse exponent sign in float literals: 2e+10 0x2e+10
                        reloop = true;
                    } else {
                        sc.set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_IDENTIFIER => {
                    if !is_word_d(sc.ch) {
                        let mut s = [0u8; 1000];
                        sc.get_current(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        if self.keywords[0].in_list(&s[..len]) {
                            sc.change_state(SCE_D_WORD);
                        } else if self.keywords[1].in_list(&s[..len]) {
                            sc.change_state(SCE_D_WORD2);
                        } else if self.keywords[3].in_list(&s[..len]) {
                            sc.change_state(SCE_D_TYPEDEF);
                        } else if self.keywords[4].in_list(&s[..len]) {
                            sc.change_state(SCE_D_WORD5);
                        } else if self.keywords[5].in_list(&s[..len]) {
                            sc.change_state(SCE_D_WORD6);
                        } else if self.keywords[6].in_list(&s[..len]) {
                            sc.change_state(SCE_D_WORD7);
                        }
                        sc.set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_COMMENTDOC => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_D_DEFAULT);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev) || sc.ch_prev == i32::from(b'*'))
                            && !is_a_space(sc.ch_next)
                        {
                            style_before_dc_keyword = SCE_D_COMMENTDOC;
                            sc.set_state(SCE_D_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_D_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_COMMENTLINEDOC => {
                    if sc.at_line_start {
                        sc.set_state(SCE_D_DEFAULT);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev)
                            || sc.ch_prev == i32::from(b'/')
                            || sc.ch_prev == i32::from(b'!'))
                            && !is_a_space(sc.ch_next)
                        {
                            style_before_dc_keyword = SCE_D_COMMENTLINEDOC;
                            sc.set_state(SCE_D_COMMENTDOCKEYWORD);
                        }
                    }
                }
                SCE_D_COMMENTDOCKEYWORD => {
                    if style_before_dc_keyword == SCE_D_COMMENTDOC && sc.matches2(b'*', b'/') {
                        sc.change_state(SCE_D_COMMENTDOCKEYWORDERROR);
                        sc.forward();
                        sc.forward_set_state(SCE_D_DEFAULT);
                    } else if !is_doxygen(sc.ch) {
                        let mut s = [0u8; 100];
                        sc.get_current(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        let rest = if len > 1 { &s[1..len] } else { &[][..] };
                        if !is_a_space(sc.ch) || !self.keywords[2].in_list(rest) {
                            sc.change_state(SCE_D_COMMENTDOCKEYWORDERROR);
                        }
                        sc.set_state(style_before_dc_keyword);
                    }
                }
                SCE_D_COMMENTNESTED => {
                    if sc.matches2(b'+', b'/') {
                        if cur_nc_level > 0 {
                            cur_nc_level -= 1;
                        }
                        cur_line = sc.styler.get_line(sc.current_pos as isize);
                        sc.styler.set_line_state(cur_line, cur_nc_level);
                        sc.forward();
                        if cur_nc_level == 0 {
                            sc.forward_set_state(SCE_D_DEFAULT);
                        }
                    } else if sc.matches2(b'/', b'+') {
                        cur_nc_level += 1;
                        cur_line = sc.styler.get_line(sc.current_pos as isize);
                        sc.styler.set_line_state(cur_line, cur_nc_level);
                        sc.forward();
                    }
                }
                SCE_D_STRING => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\\') {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        if is_string_suffix(sc.ch_next) {
                            sc.forward();
                        }
                        sc.forward_set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_CHARACTER => {
                    if sc.at_line_end {
                        sc.change_state(SCE_D_STRINGEOL);
                    } else if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'\'') || sc.ch_next == i32::from(b'\\') {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        // Char has no suffixes
                        sc.forward_set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_STRINGB => {
                    if sc.ch == i32::from(b'`') {
                        if is_string_suffix(sc.ch_next) {
                            sc.forward();
                        }
                        sc.forward_set_state(SCE_D_DEFAULT);
                    }
                }
                SCE_D_STRINGR => {
                    if sc.ch == i32::from(b'"') {
                        if is_string_suffix(sc.ch_next) {
                            sc.forward();
                        }
                        sc.forward_set_state(SCE_D_DEFAULT);
                    }
                }
                _ => {}
            }
            if reloop {
                sc.forward();
                continue;
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_D_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_D_NUMBER);
                    num_float = sc.ch == i32::from(b'.');
                    // Remember hex literal
                    num_hex = sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X'));
                } else if (sc.ch == i32::from(b'r')
                    || sc.ch == i32::from(b'x')
                    || sc.ch == i32::from(b'q'))
                    && sc.ch_next == i32::from(b'"')
                {
                    // Limited support for hex and delimited strings: parse as r""
                    sc.set_state(SCE_D_STRINGR);
                    sc.forward();
                } else if is_word_start_d(sc.ch) || sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_D_IDENTIFIER);
                } else if sc.matches2(b'/', b'+') {
                    cur_nc_level += 1;
                    cur_line = sc.styler.get_line(sc.current_pos as isize);
                    sc.styler.set_line_state(cur_line, cur_nc_level);
                    sc.set_state(SCE_D_COMMENTNESTED);
                    sc.forward();
                } else if sc.matches2(b'/', b'*') {
                    if sc.matches(b"/**") || sc.matches(b"/*!") {
                        // Support of Qt/Doxygen doc. style
                        sc.set_state(SCE_D_COMMENTDOC);
                    } else {
                        sc.set_state(SCE_D_COMMENT);
                    }
                    // Eat the * so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.matches2(b'/', b'/') {
                    if (sc.matches(b"///") && !sc.matches(b"////")) || sc.matches(b"//!") {
                        // Support of Qt/Doxygen doc. style
                        sc.set_state(SCE_D_COMMENTLINEDOC);
                    } else {
                        sc.set_state(SCE_D_COMMENTLINE);
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_D_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_D_CHARACTER);
                } else if sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_D_STRINGB);
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_D_OPERATOR);
                    if sc.ch == i32::from(b'.') && sc.ch_next == i32::from(b'.') {
                        // Range operator
                        sc.forward();
                    }
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as isize + length;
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
        let fold_at_else = if self.options.fold_at_else_int >= 0 {
            self.options.fold_at_else_int != 0
        } else {
            self.options.fold_at_else
        };
        let user_defined_fold_markers = !self.options.fold_explicit_start.is_empty()
            && !self.options.fold_explicit_end.is_empty();
        for i in start_pos as isize..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if self.options.fold_comment
                && self.options.fold_comment_multiline
                && is_stream_comment_style(style)
            {
                if !is_stream_comment_style(style_prev) {
                    level_next += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_next -= 1;
                }
            }
            if self.options.fold_comment
                && self.options.fold_comment_explicit
                && ((style == SCE_D_COMMENTLINE) || self.options.fold_explicit_anywhere)
            {
                if user_defined_fold_markers {
                    if styler.matches(i, &self.options.fold_explicit_start) {
                        level_next += 1;
                    } else if styler.matches(i, &self.options.fold_explicit_end) {
                        level_next -= 1;
                    }
                } else if ch == b'/' && ch_next == b'/' {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b'\0');
                    if ch_next2 == b'{' {
                        level_next += 1;
                    } else if ch_next2 == b'}' {
                        level_next -= 1;
                    }
                }
            }
            if self.options.fold_syntax_based && style == SCE_D_OPERATOR {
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
            if at_eol || i == end_pos - 1 {
                if self.options.fold_comment && self.options.fold_comment_multiline {
                    // Handle nested comments
                    let mut nc = styler.get_line_state(line_current);
                    nc -= if line_current > 0 {
                        styler.get_line_state(line_current - 1)
                    } else {
                        0
                    };
                    level_next += nc;
                }
                let level_use = if self.options.fold_syntax_based && fold_at_else {
                    level_min_current
                } else {
                    level_current
                };
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && self.options.fold_compact {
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
                visible_chars = 0;
            }
            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerD {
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
        if n >= 0 && (n as usize) < NUM_D_KEYWORD_LISTS {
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
        self.lex(start_pos, length_doc, init_style, doc);
    }

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.name.to_string())
            .unwrap_or_default()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.tags.to_string())
            .unwrap_or_default()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.description.to_string())
            .unwrap_or_default()
    }

    fn get_name(&mut self) -> String {
        "d".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_D
    }
}

/// Module descriptor for the `d` lexer.
pub static LM_D: LexerModule = LexerModule {
    language: SCLEX_D,
    language_name: "d",
    word_list_descriptions: Some(&D_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerD::new()),
};
