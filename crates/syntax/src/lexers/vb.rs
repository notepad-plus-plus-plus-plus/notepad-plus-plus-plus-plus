//! Lexer for Visual Basic and VBScript.
//!
//! Port of Lexilla's `lexers/LexVB.cxx`: `'` comments, `"..."` strings with
//! doubled-quote escapes, `#date#` / `#filenumber` handling, `&h/&o/&b`
//! radix-prefixed numbers, bracketed identifiers `[name]` and (except in
//! VBScript) type suffix characters (`%&@!#$`), plus an indentation-based
//! folder.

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
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_a_space, is_alpha_numeric, is_ascii_char,
    is_upper_or_lower_case, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::{StyleContext, Transform};
use crate::word_list::WordList;

fn is_vb_comment(styler: &mut LexAccessor<'_>, pos: SciPosition, len: SciPosition) -> bool {
    len > 0 && styler.char_at(pos) == b'\''
}

fn is_type_character(ch: i32) -> bool {
    ch == i32::from(b'%')
        || ch == i32::from(b'&')
        || ch == i32::from(b'@')
        || ch == i32::from(b'!')
        || ch == i32::from(b'#')
        || ch == i32::from(b'$')
}

// Extended to accept accented characters
fn is_a_word_char(ch: i32) -> bool {
    !is_ascii_char(ch) || (is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_'))
}

fn is_a_word_start(ch: i32) -> bool {
    !is_ascii_char(ch) || (is_upper_or_lower_case(ch) || ch == i32::from(b'_'))
}

fn is_a_number_char(ch: i32) -> bool {
    // Not exactly following number definition (several dots are seen as OK, etc.)
    // but probably enough in most cases.
    is_a_hex_digit(ch)
        || crate::AnyOf!(
            ch,
            i32::from(b'.'),
            i32::from(b'-'),
            i32::from(b'+'),
            i32::from(b'_')
        )
}

#[derive(Default)]
struct OptionsVb {
    fold: bool,
    allow_multiline_str: bool,
}

const VB_WORD_LIST_DESCRIPTION: [&str; 4] = ["Keywords", "user1", "user2", "user3"];

fn make_option_set() -> OptionSet<OptionsVb> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsVb, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "lexer.vb.strings.multiline",
        |o: &mut OptionsVb, v| set_option_value_bool(&mut o.allow_multiline_str, v),
        "Set to 1 to allow strings to continue over line ends.",
    );
    os.define_word_list_sets(&VB_WORD_LIST_DESCRIPTION);
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer vb SCLEX_VB SCE_B_:
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_B_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_B_COMMENT",
        tags: "comment",
        description: "Comment: '",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_B_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_B_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_B_STRING",
        tags: "literal string",
        description: "Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_B_PREPROCESSOR",
        tags: "preprocessor",
        description: "Preprocessor",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_B_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_B_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_B_DATE",
        tags: "literal date",
        description: "Date",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_B_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_B_KEYWORD2",
        tags: "identifier",
        description: "Keywords2",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_B_KEYWORD3",
        tags: "identifier",
        description: "Keywords3",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_B_KEYWORD4",
        tags: "identifier",
        description: "Keywords4",
    },
];

/// The VB / VBScript lexer (`LexerVB`).
pub struct LexerVb {
    language_name: &'static str,
    language: i32,
    vb_script_syntax: bool,
    keywords: WordList,
    keywords2: WordList,
    keywords3: WordList,
    keywords4: WordList,
    options: OptionsVb,
    option_set: OptionSet<OptionsVb>,
}

impl Default for LexerVb {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerVb {
    /// Create the `vb` lexer.
    #[must_use]
    pub fn new() -> Self {
        Self::with_syntax("vb", SCLEX_VB, false)
    }

    /// Create a lexer with an explicit language and VBScript syntax flag.
    #[must_use]
    pub fn with_syntax(language_name: &'static str, language: i32, vb_script_syntax: bool) -> Self {
        Self {
            language_name,
            language,
            vb_script_syntax,
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            keywords3: WordList::new(false),
            keywords4: WordList::new(false),
            options: OptionsVb::default(),
            option_set: make_option_set(),
        }
    }

    fn check_identifier(&mut self, sc: &mut StyleContext<'_>) {
        // In Basic (except VBScript), a variable name or a function name
        // can end with a special character indicating the type of the value
        // held or returned.
        let mut skip_type = false;
        if !self.vb_script_syntax && is_type_character(sc.ch) {
            sc.forward(); // Skip it
            skip_type = true;
        }
        if sc.ch == i32::from(b']') {
            sc.forward();
        }
        let mut s = sc.get_current_string(Transform::Lower);
        s.truncate(99);
        if skip_type {
            s.truncate(s.len().saturating_sub(1));
        }
        if s == b"rem" {
            sc.change_state(SCE_B_COMMENT);
        } else {
            if self.keywords.in_list(&s) {
                sc.change_state(SCE_B_KEYWORD);
            } else if self.keywords2.in_list(&s) {
                sc.change_state(SCE_B_KEYWORD2);
            } else if self.keywords3.in_list(&s) {
                sc.change_state(SCE_B_KEYWORD3);
            } else if self.keywords4.in_list(&s) {
                sc.change_state(SCE_B_KEYWORD4);
            } // Else, it is really an identifier...
            sc.set_state(SCE_B_DEFAULT);
        }
    }

    fn colourise_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        styler.start_at(start_pos);

        let mut visible_chars = 0;
        let mut file_nb_digits = 0;

        // Do not leak onto next line
        let mut init_style = init_style;
        if init_style == SCE_B_STRINGEOL
            || init_style == SCE_B_COMMENT
            || init_style == SCE_B_PREPROCESSOR
        {
            init_style = SCE_B_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.state == SCE_B_OPERATOR {
                sc.set_state(SCE_B_DEFAULT);
            } else if sc.state == SCE_B_IDENTIFIER {
                if !is_a_word_char(sc.ch) {
                    self.check_identifier(&mut sc);
                }
            } else if sc.state == SCE_B_NUMBER {
                // We stop the number definition on non-numerical non-dot non-eE non-sign char
                // Also accepts A-F for hex. numbers
                if !is_a_number_char(sc.ch) {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_STRING {
                // VB doubles quotes to preserve them, so just end this string
                // state now as a following quote will start again
                if sc.ch == i32::from(b'"') {
                    if sc.ch_next == i32::from(b'"') {
                        sc.forward();
                    } else {
                        if make_lower_case(sc.ch_next) == i32::from(b'c') {
                            sc.forward();
                        }
                        sc.forward_set_state(SCE_B_DEFAULT);
                    }
                } else if sc.at_line_end && !self.options.allow_multiline_str {
                    visible_chars = 0;
                    sc.change_state(SCE_B_STRINGEOL);
                    sc.forward_set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_COMMENT {
                if sc.at_line_end {
                    visible_chars = 0;
                    sc.forward_set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_PREPROCESSOR {
                if sc.at_line_end {
                    visible_chars = 0;
                    sc.forward_set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_FILENUMBER {
                if is_a_digit(sc.ch) {
                    file_nb_digits += 1;
                    if file_nb_digits > 3 {
                        sc.change_state(SCE_B_DATE);
                    }
                } else if sc.ch == i32::from(b'\r')
                    || sc.ch == i32::from(b'\n')
                    || sc.ch == i32::from(b',')
                {
                    // Regular uses: Close #1; Put #1, ...; Get #1, ... etc.
                    // Too bad if date is format #27, Oct, 2003# or something like that...
                    // Use regular number state
                    sc.change_state(SCE_B_NUMBER);
                    sc.set_state(SCE_B_DEFAULT);
                } else if sc.ch == i32::from(b'#') {
                    sc.change_state(SCE_B_DATE);
                    sc.forward_set_state(SCE_B_DEFAULT);
                } else {
                    sc.change_state(SCE_B_DATE);
                }
                if sc.state != SCE_B_FILENUMBER {
                    file_nb_digits = 0;
                }
            } else if sc.state == SCE_B_DATE {
                if sc.at_line_end {
                    visible_chars = 0;
                    sc.change_state(SCE_B_STRINGEOL);
                    sc.forward_set_state(SCE_B_DEFAULT);
                } else if sc.ch == i32::from(b'#') {
                    sc.forward_set_state(SCE_B_DEFAULT);
                }
            }

            if sc.state == SCE_B_DEFAULT {
                if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_B_COMMENT);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_B_STRING);
                } else if sc.ch == i32::from(b'#') && visible_chars == 0 {
                    // Preprocessor commands are alone on their line
                    sc.set_state(SCE_B_PREPROCESSOR);
                } else if sc.ch == i32::from(b'#') {
                    // It can be a date literal, ending with #, or a file number, from 1 to 511
                    // The date literal depends on the locale, so anything can go between #'s.
                    // Can be #January 1, 1993# or #1 Jan 93# or #05/11/2003#, etc.
                    // So we set the FILENUMBER state, and switch to DATE if it isn't a file
                    // number
                    sc.set_state(SCE_B_FILENUMBER);
                } else if sc.ch == i32::from(b'&') && make_lower_case(sc.ch_next) == i32::from(b'h')
                {
                    // Hexadecimal number
                    sc.set_state(SCE_B_NUMBER);
                    sc.forward();
                } else if sc.ch == i32::from(b'&') && make_lower_case(sc.ch_next) == i32::from(b'o')
                {
                    // Octal number
                    sc.set_state(SCE_B_NUMBER);
                    sc.forward();
                } else if sc.ch == i32::from(b'&') && make_lower_case(sc.ch_next) == i32::from(b'b')
                {
                    // Binary number
                    sc.set_state(SCE_B_NUMBER);
                    sc.forward();
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_B_NUMBER);
                } else if is_a_word_start(sc.ch) || sc.ch == i32::from(b'[') {
                    sc.set_state(SCE_B_IDENTIFIER);
                } else if crate::character_set::isoperator(sc.ch) || sc.ch == i32::from(b'\\') {
                    // Integer division
                    sc.set_state(SCE_B_OPERATOR);
                }
            }

            if sc.at_line_end {
                visible_chars = 0;
            }
            if !is_a_space(sc.ch) {
                visible_chars += 1;
            }
            sc.forward();
        }

        if sc.state == SCE_B_IDENTIFIER && !is_a_word_char(sc.ch) {
            self.check_identifier(&mut sc);
        }

        sc.complete();
    }

    fn fold_doc(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start_pos as SciPosition;
        let end_pos = start_pos + length;

        // Backtrack to previous line in case need to fix its fold status
        let mut line_current = styler.get_line(start_pos);
        if start_pos > 0 {
            if line_current > 0 {
                line_current -= 1;
                start_pos = styler.line_start(line_current);
            }
        }
        let mut space_flags = 0;
        let mut indent_current =
            styler.indent_amount(line_current, &mut space_flags, Some(&is_vb_comment));
        let mut ch_next = styler.char_at(start_pos);
        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' || i == end_pos {
                let mut lev = indent_current;
                let indent_next =
                    styler.indent_amount(line_current + 1, &mut space_flags, Some(&is_vb_comment));
                if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                    // Only non whitespace lines can be headers
                    if (indent_current & SC_FOLDLEVELNUMBERMASK)
                        < (indent_next & SC_FOLDLEVELNUMBERMASK)
                    {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    } else if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                        // Line after is blank so check the next - maybe should continue further?
                        let mut space_flags2 = 0;
                        let indent_next2 = styler.indent_amount(
                            line_current + 2,
                            &mut space_flags2,
                            Some(&is_vb_comment),
                        );
                        if (indent_current & SC_FOLDLEVELNUMBERMASK)
                            < (indent_next2 & SC_FOLDLEVELNUMBERMASK)
                        {
                            lev |= SC_FOLDLEVELHEADERFLAG;
                        }
                    }
                }
                indent_current = indent_next;
                styler.set_level(line_current, lev);
                line_current += 1;
            }
            i += 1;
        }
    }
}

impl Default for LexerVbScript {
    fn default() -> Self {
        Self::new()
    }
}

/// The `vbscript` lexer (the shared `LexerVB` with VBScript syntax).
pub struct LexerVbScript(LexerVb);

impl LexerVbScript {
    /// Create the `vbscript` lexer.
    #[must_use]
    pub fn new() -> Self {
        Self(LexerVb::with_syntax("vbscript", SCLEX_VBSCRIPT, true))
    }
}

impl Lexer5 for LexerVb {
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
        let word_list_n = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.keywords2),
            2 => Some(&mut self.keywords3),
            3 => Some(&mut self.keywords4),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, true) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.colourise_doc(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        self.fold_doc(start_pos, length, doc);
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        self.language_name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.language
    }
}

impl Lexer5 for LexerVbScript {
    fn property_names(&mut self) -> String {
        self.0.property_names()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.0.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.0.describe_property(name)
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        self.0.property_set(key, val)
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.0.property_get(key)
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.0.describe_word_list_sets()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        self.0.word_list_set(n, wl)
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.0.lex(start_pos, length, init_style, doc)
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.0.fold(start_pos, length, init_style, doc)
    }

    fn named_styles(&mut self) -> i32 {
        self.0.named_styles()
    }

    fn name_of_style(&mut self, style: i32) -> String {
        self.0.name_of_style(style)
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        self.0.tags_of_style(style)
    }

    fn description_of_style(&mut self, style: i32) -> String {
        self.0.description_of_style(style)
    }

    fn get_name(&mut self) -> String {
        self.0.get_name()
    }

    fn get_identifier(&mut self) -> i32 {
        self.0.get_identifier()
    }
}

/// Module descriptor for the `vb` lexer.
pub static LM_VB: LexerModule = LexerModule {
    language: SCLEX_VB,
    language_name: "vb",
    word_list_descriptions: Some(&VB_WORD_LIST_DESCRIPTION),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerVb::new()),
};

/// Module descriptor for the `vbscript` lexer.
pub static LM_VBSCRIPT: LexerModule = LexerModule {
    language: SCLEX_VBSCRIPT,
    language_name: "vbscript",
    word_list_descriptions: Some(&VB_WORD_LIST_DESCRIPTION),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerVbScript::new()),
};
