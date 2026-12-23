//! Lexer for R, S, SPlus statistics programs.
//!
//! Port of Lexilla's `lexers/LexR.cxx`: `#` comments, numbers with hex
//! exponents and `L`/`i` qualifiers, identifiers with Unicode XID support
//! and `...`/`..N` objects, double/single quoted strings with optional
//! escape-sequence highlighting, backtick identifiers, `%..%` infix
//! operators with unterminated-infix EOL error style, `r"(...)"` /
//! `r'[...]'` raw strings whose delimiter/dash count rides the line state,
//! identifier sub-styles, and `{`/`}` operator folding with a
//! `fold.at.else` mode.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::character_category::{LexicalClass, is_xid_continue, is_xid_start};
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_alpha_numeric, is_an_octal_digit, is_upper_or_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, join_word_list_descriptions, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

const R_WORD_LISTS: &[&str] = &[
    "Language Keywords",
    "Functions from Base-Priority R Packages",
    "Functions from Recommended-Priority R Packages",
];

// The reference `styleSubable[] = {SCE_R_IDENTIFIER, 0}` is a C string;
// its consumers stop at the NUL, so the base list is just the identifier.
const STYLE_SUBABLE: [u8; 1] = [SCE_R_IDENTIFIER as u8];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer R SCLEX_R SCE_R_:
    LexicalClass {
        value: 0,
        name: "SCE_R_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_R_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_R_KWORD",
        tags: "keyword",
        description: "Keywords",
    },
    LexicalClass {
        value: 3,
        name: "SCE_R_BASEKWORD",
        tags: "identifier",
        description: "Keywords 2",
    },
    LexicalClass {
        value: 4,
        name: "SCE_R_OTHERKWORD",
        tags: "identifier",
        description: "Keywords 3",
    },
    LexicalClass {
        value: 5,
        name: "SCE_R_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 6,
        name: "SCE_R_STRING",
        tags: "literal string",
        description: "Double quoted String",
    },
    LexicalClass {
        value: 7,
        name: "SCE_R_STRING2",
        tags: "literal string",
        description: "Single quoted String",
    },
    LexicalClass {
        value: 8,
        name: "SCE_R_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 9,
        name: "SCE_R_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 10,
        name: "SCE_R_INFIX",
        tags: "operator",
        description: "Infix operator",
    },
    LexicalClass {
        value: 11,
        name: "SCE_R_INFIXEOL",
        tags: "error operator",
        description: "End of line where infix operator is not closed",
    },
    LexicalClass {
        value: 12,
        name: "SCE_R_BACKTICKS",
        tags: "backtick",
        description: "Backticks",
    },
    LexicalClass {
        value: 13,
        name: "SCE_R_RAWSTRING",
        tags: "literal string raw",
        description: "Double quoted raw string",
    },
    LexicalClass {
        value: 14,
        name: "SCE_R_RAWSTRING2",
        tags: "literal string raw",
        description: "Single quoted raw string",
    },
    LexicalClass {
        value: 15,
        name: "SCE_R_ESCAPESEQUENCE",
        tags: "literal string escapesequence",
        description: "Escape sequence",
    },
];

/// Options used for `LexerR` (`OptionsR`).
#[derive(Clone, Copy)]
struct OptionsR {
    fold: bool,
    fold_compact: bool,
    fold_at_else: bool,
    unicode_identifiers: bool,
    escape_sequence: bool,
}

impl Default for OptionsR {
    fn default() -> Self {
        Self {
            fold: false,
            fold_compact: true,
            fold_at_else: false,
            unicode_identifiers: true,
            escape_sequence: false,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsR> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsR, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsR, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.at.else",
        |o: &mut OptionsR, v| set_option_value_bool(&mut o.fold_at_else, v),
        "This option enables R folding on a \"} else {\" line of an if statement.",
    );
    os.define_property_bool(
        "lexer.r.unicode.identifiers",
        |o: &mut OptionsR, v| set_option_value_bool(&mut o.unicode_identifiers, v),
        "Set to 0 to not recognise R Unicode identifiers.",
    );
    os.define_property_bool(
        "lexer.r.escape.sequence",
        |o: &mut OptionsR, v| set_option_value_bool(&mut o.escape_sequence, v),
        "Set to 1 to enable highlighting of escape sequences in strings.",
    );
    os.define_word_list_sets(R_WORD_LISTS);
    os
}

/// `IsAWordChar`.
fn is_a_word_char(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_');
    }

    if !unicode_identifiers {
        return false;
    }

    // R uses the XID_Continue set from Unicode data
    is_xid_continue(ch)
}

/// `IsAWordStart`.
fn is_a_word_start(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_upper_or_lower_case(ch) || ch == i32::from(b'.');
    }

    if !unicode_identifiers {
        return false;
    }

    // R uses the XID_Start set from Unicode data
    is_xid_start(ch)
}

/// `IsAnOperator`: `.` left out as it is used to make up numbers and identifiers.
fn is_an_operator(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'!'),
        i32::from(b'~'),
        i32::from(b'?'),
        i32::from(b':'),
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'^'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'='),
        i32::from(b'&'),
        i32::from(b'|'),
        i32::from(b'$'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'}'),
        i32::from(b'{'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'_'),
        i32::from(b'@')
    )
}

/// `IsOctalOrHex`.
fn is_octal_or_hex(ch: i32, hex: bool) -> bool {
    is_an_octal_digit(ch) || (hex && is_a_hex_digit(ch))
}

/// Escape sequence tracker (`EscapeSequence`).
#[derive(Clone, Copy)]
struct EscapeSequence {
    outer_state: i32,
    digits_left: i32,
    hex: bool,
    brace: bool,
}

impl Default for EscapeSequence {
    fn default() -> Self {
        Self {
            outer_state: SCE_R_DEFAULT,
            digits_left: 0,
            hex: false,
            brace: false,
        }
    }
}

impl EscapeSequence {
    /// Highlight any character as escape sequence; unrecognized escape
    /// sequence is a syntax error (`resetEscapeState`).
    fn reset_escape_state(&mut self, state: i32, ch_next: i32) {
        self.outer_state = state;
        self.digits_left = 1;
        self.hex = true;
        self.brace = false;
        if ch_next == i32::from(b'x') {
            self.digits_left = 3;
        } else if ch_next == i32::from(b'u') {
            self.digits_left = 5;
        } else if ch_next == i32::from(b'U') {
            self.digits_left = 9;
        } else if is_an_octal_digit(ch_next) {
            self.digits_left = 3;
            self.hex = false;
        }
    }

    fn at_escape_end(&mut self, ch: i32) -> bool {
        self.digits_left -= 1;
        self.digits_left <= 0 || !is_octal_or_hex(ch, self.hex)
    }
}

/// `CheckRawString`: scan the open bracket of `r"(...)"`-style literals,
/// counting the dashes, and return the matching closing delimiter.
fn check_raw_string(styler: &mut LexAccessor<'_>, pos: usize, dash_count: &mut i32) -> i32 {
    *dash_count = 0;
    let mut pos = pos as isize;
    loop {
        let ch = styler.safe_get_char_at(pos, 0);
        pos += 1;
        match ch {
            b'-' => {
                *dash_count += 1;
            }
            b'(' => return i32::from(b')'),
            b'[' => return i32::from(b']'),
            b'{' => return i32::from(b'}'),
            _ => {
                *dash_count = 0;
                return 0;
            }
        }
    }
}

/// `IsADotDotDot`: `...` and the `..1` `..2` `..3` objects.
fn is_a_dot_dot_dot(idnt: &[u8]) -> bool {
    let len = idnt.len();
    if len == 3 && idnt[0] == b'.' && idnt[1] == b'.' && idnt[2] == b'.' {
        return true;
    }

    if len > 2 && idnt[0] == b'.' && idnt[1] == b'.' {
        return idnt[2..].iter().all(|&b| b.is_ascii_digit());
    }

    false
}

pub struct LexerR {
    keywords: WordList,
    keywords2: WordList,
    keywords3: WordList,
    options: OptionsR,
    option_set: OptionSet<OptionsR>,
    sub_styles: SubStyles,
}

impl Default for LexerR {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerR {
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            keywords3: WordList::new(false),
            options: OptionsR::default(),
            option_set: make_option_set(),
            sub_styles: SubStyles::new(
                &[SCE_R_IDENTIFIER],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                0,
            ),
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        // state for raw string
        let mut matching_delimiter: i32 = 0;
        let mut dash_count: i32 = 0;

        let mut escape_seq = EscapeSequence::default();

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        if sc.current_line > 0 {
            let line_state = sc.styler.get_line_state(sc.current_line - 1);
            matching_delimiter = line_state & 0xff;
            dash_count = line_state >> 8;
        }

        while sc.more() {
            // Determine if the current state should terminate.
            match sc.state {
                SCE_R_OPERATOR => {
                    sc.set_state(SCE_R_DEFAULT);
                }

                SCE_R_NUMBER => {
                    // https://cran.r-project.org/doc/manuals/r-release/R-lang.html#Literal-constants
                    if crate::AnyOf!(
                        sc.ch,
                        i32::from(b'e'),
                        i32::from(b'E'),
                        i32::from(b'p'),
                        i32::from(b'P')
                    ) && (is_a_digit(sc.ch_next)
                        || sc.ch_next == i32::from(b'+')
                        || sc.ch_next == i32::from(b'-'))
                    {
                        sc.forward(); // exponent part
                    } else if !(is_a_hex_digit(sc.ch)
                        || (sc.ch == i32::from(b'.') && is_a_hex_digit(sc.ch_next)))
                    {
                        if crate::AnyOf!(sc.ch, i32::from(b'L'), i32::from(b'i')) {
                            sc.forward(); // integer and complex qualifier
                        }
                        sc.set_state(SCE_R_DEFAULT);
                    }
                }

                SCE_R_IDENTIFIER => {
                    if !is_a_word_char(sc.ch, self.options.unicode_identifiers) {
                        let current_text = sc.current_view().to_vec();

                        // if identifier is a dot-dot-dot object (... ..1 ..2 ..3 etc.) or
                        // identifier is part of the keywords list, style as SCE_R_KWORD
                        let identifier_str = String::from_utf8_lossy(&current_text).into_owned();
                        if is_a_dot_dot_dot(&current_text)
                            || self.keywords.in_list_str(&identifier_str)
                        {
                            sc.change_state(SCE_R_KWORD);
                        } else if self.keywords2.in_list_str(&identifier_str) {
                            sc.change_state(SCE_R_BASEKWORD);
                        } else if self.keywords3.in_list_str(&identifier_str) {
                            sc.change_state(SCE_R_OTHERKWORD);
                        } else {
                            let sub_style = self
                                .sub_styles
                                .classifier(SCE_R_IDENTIFIER)
                                .value_for(identifier_str.as_bytes());
                            if sub_style >= 0 {
                                sc.change_state(sub_style);
                            }
                        }
                        sc.set_state(SCE_R_DEFAULT);
                    }
                }

                SCE_R_COMMENT => {
                    if sc.match_line_end() {
                        sc.set_state(SCE_R_DEFAULT);
                    }
                }

                SCE_R_STRING | SCE_R_STRING2 | SCE_R_BACKTICKS => {
                    if sc.ch == i32::from(b'\\') {
                        if self.options.escape_sequence {
                            escape_seq.reset_escape_state(sc.state, sc.ch_next);
                            sc.set_state(SCE_R_ESCAPESEQUENCE);
                            sc.forward();
                            if sc.ch_next == i32::from(b'{')
                                && crate::AnyOf!(sc.ch, i32::from(b'u'), i32::from(b'U'))
                            {
                                escape_seq.brace = true;
                                sc.forward();
                            } else if sc.match_line_end() {
                                // don't highlight line ending as escape sequence:
                                // escapeSeq.outerState is lost when editing on next line.
                                sc.set_state(escape_seq.outer_state);
                            }
                        } else {
                            sc.forward(); // Skip all characters after the backslash
                        }
                    } else if (sc.state == SCE_R_STRING && sc.ch == i32::from(b'"'))
                        || (sc.state == SCE_R_STRING2 && sc.ch == i32::from(b'\''))
                        || (sc.state == SCE_R_BACKTICKS && sc.ch == i32::from(b'`'))
                    {
                        sc.forward_set_state(SCE_R_DEFAULT);
                    }
                }

                SCE_R_ESCAPESEQUENCE => {
                    if escape_seq.at_escape_end(sc.ch) {
                        if escape_seq.brace && sc.ch == i32::from(b'}') {
                            sc.forward();
                        }
                        sc.set_state(escape_seq.outer_state);
                        continue;
                    }
                }

                SCE_R_RAWSTRING | SCE_R_RAWSTRING2 => {
                    while sc.ch == matching_delimiter {
                        sc.forward();
                        let mut count = dash_count;
                        while count != 0 && sc.ch == i32::from(b'-') {
                            count -= 1;
                            sc.forward();
                        }
                        if count == 0
                            && sc.ch
                                == i32::from(if sc.state == SCE_R_RAWSTRING {
                                    b'"'
                                } else {
                                    b'\''
                                })
                        {
                            matching_delimiter = 0;
                            dash_count = 0;
                            sc.forward_set_state(SCE_R_DEFAULT);
                            break;
                        }
                    }
                }

                SCE_R_INFIX => {
                    if sc.ch == i32::from(b'%') {
                        sc.forward_set_state(SCE_R_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_R_INFIXEOL);
                    }
                }

                SCE_R_INFIXEOL if sc.at_line_start => {
                    sc.set_state(SCE_R_DEFAULT);
                }

                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_R_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_R_NUMBER);
                    if sc.ch == i32::from(b'0')
                        && crate::AnyOf!(sc.ch_next, i32::from(b'x'), i32::from(b'X'))
                    {
                        sc.forward();
                    }
                } else if crate::AnyOf!(sc.ch, i32::from(b'r'), i32::from(b'R'))
                    && crate::AnyOf!(sc.ch_next, i32::from(b'"'), i32::from(b'\''))
                {
                    let ch_next = sc.ch_next;
                    matching_delimiter =
                        check_raw_string(&mut sc.styler, sc.current_pos + 2, &mut dash_count);
                    if matching_delimiter != 0 {
                        sc.set_state(if ch_next == i32::from(b'"') {
                            SCE_R_RAWSTRING
                        } else {
                            SCE_R_RAWSTRING2
                        });
                        sc.forward_by(dash_count as isize + 2);
                    } else {
                        // syntax error
                        sc.set_state(SCE_R_IDENTIFIER);
                        sc.forward_set_state(if ch_next == i32::from(b'"') {
                            SCE_R_STRING
                        } else {
                            SCE_R_STRING2
                        });
                    }
                } else if is_a_word_start(sc.ch, self.options.unicode_identifiers) {
                    sc.set_state(SCE_R_IDENTIFIER);
                } else if sc.matches_char(b'#') {
                    sc.set_state(SCE_R_COMMENT);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_R_STRING);
                } else if sc.ch == i32::from(b'%') {
                    sc.set_state(SCE_R_INFIX);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_R_STRING2);
                } else if sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_R_BACKTICKS);
                } else if is_an_operator(sc.ch) {
                    sc.set_state(SCE_R_OPERATOR);
                }
            }

            if sc.at_line_end {
                let line_state = matching_delimiter | (dash_count << 8);
                sc.styler.set_line_state(sc.current_line, line_state);
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `LexerR::Fold`.
    fn fold(&mut self, start_pos: usize, length_doc: isize, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as isize + length_doc;

        let mut visible_chars = 0isize;

        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, 0);
        let mut style_next = styler.style_at(start_pos as isize);

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            let style = i32::from(style_next);
            style_next = styler.style_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if style == SCE_R_OPERATOR {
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
            if at_eol {
                let mut level_use = level_current;
                if self.options.fold_at_else {
                    level_use = level_min_current;
                }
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
            if !crate::character_set::isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerR {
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
        join_word_list_descriptions(R_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let target = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.keywords2),
            2 => Some(&mut self.keywords3),
            _ => None,
        };
        let mut first_modification: isize = -1;
        if let Some(word_list) = target {
            if word_list.set(wl, false) {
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, doc);
    }

    fn line_end_types_supported(&mut self) -> i32 {
        SC_LINE_END_TYPE_DEFAULT
    }

    fn allocate_sub_styles(&mut self, style_base: i32, number_styles: i32) -> i32 {
        self.sub_styles.allocate(style_base, number_styles)
    }

    fn sub_styles_start(&mut self, style_base: i32) -> i32 {
        self.sub_styles.start(style_base)
    }

    fn sub_styles_length(&mut self, style_base: i32) -> i32 {
        self.sub_styles.length(style_base)
    }

    fn style_from_sub_style(&mut self, sub_style: i32) -> i32 {
        self.sub_styles.base_style(sub_style)
    }

    fn free_sub_styles(&mut self) {
        self.sub_styles.free();
    }

    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.sub_styles.set_identifiers(style, identifiers, false);
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        0
    }

    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        STYLE_SUBABLE.to_vec()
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
        "r".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_R
    }
}

/// Module descriptor for the `r` lexer.
pub static LM_R: LexerModule = LexerModule {
    language: SCLEX_R,
    language_name: "r",
    word_list_descriptions: Some(R_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerR::new()),
};
