//! Lexer for Inno Setup scripts.
//!
//! Port of Lexilla's `lexers/LexInno.cxx`: `[Section]` headers with the
//! code/messages mode switches, `;` comments, `#` preprocessor directives,
//! `{...}` inline expansions, `"double"`/`'single'` strings, identifiers
//! classified against keyword/parameter/pascal/user lists with the
//! next-non-blank `=`/`:` lookahead, Pascal `{ }`/`(* *)`/`//` comments
//! inside the code section riding the line state, and section-header
//! folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::needless_return
)]

use crate::character_category::LexicalClass;
use crate::character_set::{
    equal_case_insensitive, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const INNO_WORD_LIST_DESC: &[&str] = &[
    "Sections",
    "Keywords",
    "Parameters",
    "Preprocessor directives",
    "Pascal keywords",
    "User defined keywords",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Inno SCLEX_INNOSETUP SCE_INNO_:
    LexicalClass {
        value: 0,
        name: "SCE_INNO_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_INNO_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_INNO_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 3,
        name: "SCE_INNO_PARAMETER",
        tags: "keyword",
        description: "Parameter",
    },
    LexicalClass {
        value: 4,
        name: "SCE_INNO_SECTION",
        tags: "keyword section",
        description: "Section",
    },
    LexicalClass {
        value: 5,
        name: "SCE_INNO_PREPROC",
        tags: "keyword preprocessor",
        description: "Preprocessor",
    },
    LexicalClass {
        value: 6,
        name: "SCE_INNO_INLINE_EXPANSION",
        tags: "constant",
        description: "Inline expansion",
    },
    LexicalClass {
        value: 7,
        name: "SCE_INNO_COMMENT_PASCAL",
        tags: "comment commentblock",
        description: "Comment (Pascal)",
    },
    LexicalClass {
        value: 8,
        name: "SCE_INNO_KEYWORD_PASCAL",
        tags: "keyword",
        description: "Keyword (Pascal)",
    },
    LexicalClass {
        value: 9,
        name: "SCE_INNO_KEYWORD_USER",
        tags: "keyword",
        description: "Keyword (user)",
    },
    LexicalClass {
        value: 10,
        name: "SCE_INNO_STRING_DOUBLE",
        tags: "literal string",
        description: "Double quoted string",
    },
    LexicalClass {
        value: 11,
        name: "SCE_INNO_STRING_SINGLE",
        tags: "literal string",
        description: "Single quoted string",
    },
    LexicalClass {
        value: 12,
        name: "SCE_INNO_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
];

fn inno_is_blank(ch: i32) -> bool {
    ch == i32::from(b' ') || ch == i32::from(b'\t')
}

/// `innoNextNotBlankIs`.
fn inno_next_not_blank_is(mut i: isize, styler: &mut LexAccessor<'_>, needle: u8) -> bool {
    while i < styler.length() {
        let ch = styler.safe_get_char_at(i, b' ');

        if ch == needle {
            return true;
        }

        if !inno_is_blank(i32::from(ch)) {
            return false;
        }

        i += 1;
    }
    false
}

pub struct LexerInno {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerInno {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerInno {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let mut state = SCE_INNO_DEFAULT;
        #[allow(unused_assignments)]
        let mut ch_prev: u8 = 0;
        let mut ch: u8 = 0;
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;
        let mut buffer: Vec<u8> = Vec::new();

        // Save line state later with bitState and bitand with bit... to get line state
        let bit_code = 1;
        let bit_messages = 2;
        let bit_comment_curly = 4;
        let bit_comment_round = 8;

        let section_keywords = &self.keywords[0];
        let standard_keywords = &self.keywords[1];
        let parameter_keywords = &self.keywords[2];
        let preprocessor_keywords = &self.keywords[3];
        let pascal_keywords = &self.keywords[4];
        let user_keywords = &self.keywords[5];

        // Get line state
        let mut cur_line = styler.get_line(start_pos as isize);
        let cur_line_state = if cur_line > 0 {
            styler.get_line_state(cur_line - 1)
        } else {
            0
        };
        let mut is_code = (cur_line_state & bit_code) != 0;
        let mut is_messages = (cur_line_state & bit_messages) != 0;
        let mut is_comment_curly = (cur_line_state & bit_comment_curly) != 0;
        let mut is_comment_round = (cur_line_state & bit_comment_round) != 0;
        let mut is_comment_slash = false;

        // Continue Pascal multline comment state
        if is_comment_curly || is_comment_round {
            state = SCE_INNO_COMMENT_PASCAL;
        }

        // Go through all provided text segment
        // using the hand-written state machine shown below
        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let mut i = start_pos as isize;
        let mut is_bol_ws = false;
        while i < length_doc {
            ch_prev = ch;
            ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b' ');
                // skip the lead byte and its continuation (the loop step adds one more)
                i += 1;
                continue;
            }

            let is_bol = ch_prev == 0 || ch_prev == b'\n' || (ch_prev == b'\r' && ch != b'\n');
            is_bol_ws = if is_bol {
                true
            } else {
                is_bol_ws && (ch_prev == b' ' || ch_prev == b'\t')
            };
            let is_eol = ch == b'\n' || ch == b'\r';
            let is_ws = ch == b' ' || ch == b'\t';

            if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' {
                // Remember the line state for future incremental lexing
                cur_line = styler.get_line(i);
                let mut bit_state = 0;

                if is_code {
                    bit_state |= bit_code;
                }

                if is_messages {
                    bit_state |= bit_messages;
                }

                if is_comment_curly {
                    bit_state |= bit_comment_curly;
                }

                if is_comment_round {
                    bit_state |= bit_comment_round;
                }

                styler.set_line_state(cur_line, bit_state);
            }

            match state {
                SCE_INNO_DEFAULT => {
                    if !is_code && ch == b';' && is_bol_ws {
                        // Start of a comment
                        state = SCE_INNO_COMMENT;
                        styler.colour_to(i as usize, SCE_INNO_COMMENT);
                    } else if ch == b'[' && is_bol_ws {
                        // Start of a section name
                        state = SCE_INNO_SECTION;
                        buffer.clear();
                    } else if ch == b'#' && is_bol_ws {
                        // Start of a preprocessor directive
                        state = SCE_INNO_PREPROC;
                    } else if !is_code && ch == b'{' && ch_next != b'{' && ch_prev != b'{' {
                        // Start of an inline expansion
                        state = SCE_INNO_INLINE_EXPANSION;
                    } else if is_code && ch == b'{' {
                        // Start of a Pascal comment
                        state = SCE_INNO_COMMENT_PASCAL;
                        is_comment_curly = true;
                        styler.colour_to(i as usize, SCE_INNO_COMMENT_PASCAL);
                    } else if is_code && ch == b'(' && ch_next == b'*' {
                        // Start of a Pascal comment
                        state = SCE_INNO_COMMENT_PASCAL;
                        is_comment_round = true;
                        styler.colour_to((i + 1) as usize, SCE_INNO_COMMENT_PASCAL);
                    } else if is_code && ch == b'/' && ch_next == b'/' {
                        // Start of C-style comment
                        state = SCE_INNO_COMMENT_PASCAL;
                        is_comment_slash = true;
                        styler.colour_to((i + 1) as usize, SCE_INNO_COMMENT_PASCAL);
                    } else if !is_messages && ch == b'"' {
                        // Start of a double-quote string
                        state = SCE_INNO_STRING_DOUBLE;
                        styler.colour_to(i as usize, SCE_INNO_STRING_DOUBLE);
                    } else if !is_messages && ch == b'\'' {
                        // Start of a single-quote string
                        state = SCE_INNO_STRING_SINGLE;
                        styler.colour_to(i as usize, SCE_INNO_STRING_SINGLE);
                    } else if !is_messages
                        && is_ascii_char(i32::from(ch))
                        && (is_upper_or_lower_case(i32::from(ch)) || ch == b'_')
                    {
                        // Start of an identifier
                        state = SCE_INNO_IDENTIFIER;
                        buffer.clear();
                        buffer.push(make_lower_case_byte(ch));
                    } else {
                        // Style it the default style
                        styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                    }
                }

                SCE_INNO_COMMENT => {
                    if is_eol {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to((i - 1) as usize, SCE_INNO_COMMENT);
                        styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                    } else {
                        styler.colour_to(i as usize, SCE_INNO_COMMENT);
                    }
                }

                SCE_INNO_IDENTIFIER => {
                    if is_ascii_char(i32::from(ch))
                        && (is_alpha_numeric(i32::from(ch)) || ch == b'_')
                    {
                        buffer.push(make_lower_case_byte(ch));
                    } else {
                        state = SCE_INNO_DEFAULT;
                        let word = String::from_utf8_lossy(&buffer).into_owned();

                        // Check if the buffer contains a keyword
                        if !is_code
                            && standard_keywords.in_list_str(&word)
                            && inno_next_not_blank_is(i, &mut styler, b'=')
                        {
                            styler.colour_to((i - 1) as usize, SCE_INNO_KEYWORD);
                        } else if !is_code
                            && parameter_keywords.in_list_str(&word)
                            && inno_next_not_blank_is(i, &mut styler, b':')
                        {
                            styler.colour_to((i - 1) as usize, SCE_INNO_PARAMETER);
                        } else if is_code && pascal_keywords.in_list_str(&word) {
                            styler.colour_to((i - 1) as usize, SCE_INNO_KEYWORD_PASCAL);
                        } else if !is_code && user_keywords.in_list_str(&word) {
                            styler.colour_to((i - 1) as usize, SCE_INNO_KEYWORD_USER);
                        } else {
                            styler.colour_to((i - 1) as usize, SCE_INNO_DEFAULT);
                        }

                        // Push back the faulty character
                        ch_next = styler.char_at(i);
                        i -= 1;
                        ch = ch_prev;
                    }
                }

                SCE_INNO_SECTION => {
                    if ch == b']' {
                        state = SCE_INNO_DEFAULT;
                        let word = String::from_utf8_lossy(&buffer).into_owned();

                        // Check if the buffer contains a section name
                        if section_keywords.in_list_str(&word) {
                            styler.colour_to(i as usize, SCE_INNO_SECTION);
                            is_code = equal_case_insensitive(&word, "code");

                            is_messages = if is_code {
                                false
                            } else {
                                equal_case_insensitive(&word, "custommessages")
                                    || equal_case_insensitive(&word, "messages")
                            };
                        } else {
                            styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                        }
                    } else if is_ascii_char(i32::from(ch))
                        && (is_alpha_numeric(i32::from(ch)) || ch == b'_')
                    {
                        buffer.push(make_lower_case_byte(ch));
                    } else {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                    }
                }

                SCE_INNO_PREPROC => {
                    if is_ws || is_eol {
                        if is_ascii_char(i32::from(ch_prev))
                            && is_upper_or_lower_case(i32::from(ch_prev))
                        {
                            state = SCE_INNO_DEFAULT;

                            // Check if the buffer contains a preprocessor directive
                            if preprocessor_keywords.in_list(&buffer) {
                                styler.colour_to((i - 1) as usize, SCE_INNO_PREPROC);
                            } else {
                                styler.colour_to((i - 1) as usize, SCE_INNO_DEFAULT);
                            }

                            // Push back the faulty character
                            ch_next = styler.char_at(i);
                            i -= 1;
                            ch = ch_prev;
                        }
                    } else if is_ascii_char(i32::from(ch)) && is_upper_or_lower_case(i32::from(ch))
                    {
                        if ch_prev == b'#' || ch_prev == b' ' || ch_prev == b'\t' {
                            buffer.clear();
                        }
                        buffer.push(make_lower_case_byte(ch));
                    }
                }

                SCE_INNO_STRING_DOUBLE => {
                    if ch == b'"' {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to(i as usize, SCE_INNO_STRING_DOUBLE);
                    } else if is_eol {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to((i - 1) as usize, SCE_INNO_STRING_DOUBLE);
                        styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                    } else {
                        styler.colour_to(i as usize, SCE_INNO_STRING_DOUBLE);
                    }
                }

                SCE_INNO_STRING_SINGLE => {
                    if ch == b'\'' {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to(i as usize, SCE_INNO_STRING_SINGLE);
                    } else if is_eol {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to((i - 1) as usize, SCE_INNO_STRING_SINGLE);
                        styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                    } else {
                        styler.colour_to(i as usize, SCE_INNO_STRING_SINGLE);
                    }
                }

                SCE_INNO_INLINE_EXPANSION => {
                    if ch == b'}' {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to(i as usize, SCE_INNO_INLINE_EXPANSION);
                    } else if is_eol {
                        state = SCE_INNO_DEFAULT;
                        styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                    }
                }

                SCE_INNO_COMMENT_PASCAL => {
                    if is_comment_slash {
                        if is_eol {
                            state = SCE_INNO_DEFAULT;
                            is_comment_slash = false;
                            styler.colour_to((i - 1) as usize, SCE_INNO_COMMENT_PASCAL);
                            styler.colour_to(i as usize, SCE_INNO_DEFAULT);
                        } else {
                            styler.colour_to(i as usize, SCE_INNO_COMMENT_PASCAL);
                        }
                    } else if is_comment_curly {
                        if ch == b'}' {
                            state = SCE_INNO_DEFAULT;
                            is_comment_curly = false;
                        }
                        styler.colour_to(i as usize, SCE_INNO_COMMENT_PASCAL);
                    } else if is_comment_round {
                        if ch == b')' && ch_prev == b'*' {
                            state = SCE_INNO_DEFAULT;
                            is_comment_round = false;
                        }
                        styler.colour_to(i as usize, SCE_INNO_COMMENT_PASCAL);
                    }
                }

                _ => {}
            }

            i += 1;
        }
        styler.flush();
    }

    /// `FoldInnoDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut ch_next = styler.char_at(start_pos as isize);

        let mut line_current = styler.get_line(start_pos as isize);

        let mut section_flag = false;
        let mut level_prev = if line_current > 0 {
            styler.level_at(line_current - 1)
        } else {
            SC_FOLDLEVELBASE
        };
        let mut level;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.char_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            let style = styler.style_index_at(i);

            if style == SCE_INNO_SECTION {
                section_flag = true;
            }

            if at_eol || i == end_pos - 1 {
                if section_flag {
                    level = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
                    if level == level_prev {
                        styler.set_level(line_current - 1, level_prev & !SC_FOLDLEVELHEADERFLAG);
                    }
                } else {
                    level = level_prev & SC_FOLDLEVELNUMBERMASK;
                    if (level_prev & SC_FOLDLEVELHEADERFLAG) != 0 {
                        level += 1;
                    }
                }

                styler.set_level(line_current, level);

                level_prev = level;
                line_current += 1;
                section_flag = false;
            }
            i += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerInno {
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
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(INNO_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < self.keywords.len() {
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

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold(start_pos, length_doc, doc);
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
        "inno".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_INNOSETUP
    }
}

/// Module descriptor for the `inno` lexer.
pub static LM_INNO: LexerModule = LexerModule {
    language: SCLEX_INNOSETUP,
    language_name: "inno",
    word_list_descriptions: Some(INNO_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerInno::new()),
};
