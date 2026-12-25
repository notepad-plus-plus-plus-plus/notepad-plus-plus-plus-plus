//! Lexer for COBOL.
//!
//! Port of Lexilla's `lexers/LexCOBOL.cxx`: fixed-form `*`/`/` comment
//! lines (column 7) and `*>` inline comments, `"strings"` and `'literals'`,
//! identifiers classified against the A/B/extended keyword lists with the
//! `PIC 9(4)V99`-style number detection, `?` column-0 preprocessor lines,
//! the division/declaratives/section/paragraph containment tracking that
//! rides the line state, and folding driven by the containment bit count
//! and the Area-A header rule.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::needless_return
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case, isoperator, isspacechar,
    make_lower_case_byte,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const COBOL_WORD_LIST_DESC: &[&str] = &["A Keywords", "B Keywords", "Extended Keywords"];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer COBOL SCLEX_COBOL SCE_COBOL_:
    LexicalClass {
        value: 0,
        name: "SCE_COBOL_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_COBOL_COMMENT",
        tags: "comment block",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_COBOL_COMMENTLINE",
        tags: "comment line",
        description: "Comment line",
    },
    LexicalClass {
        value: 3,
        name: "SCE_COBOL_COMMENTDOC",
        tags: "comment line documentation",
        description: "Comment documentation",
    },
    LexicalClass {
        value: 4,
        name: "SCE_COBOL_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 5,
        name: "SCE_COBOL_WORD",
        tags: "keyword",
        description: "A keyword",
    },
    LexicalClass {
        value: 6,
        name: "SCE_COBOL_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 7,
        name: "SCE_COBOL_CHARACTER",
        tags: "literal string",
        description: "Character",
    },
    LexicalClass {
        value: 8,
        name: "SCE_COBOL_WORD3",
        tags: "keyword",
        description: "Extended keyword",
    },
    LexicalClass {
        value: 9,
        name: "SCE_COBOL_PREPROCESSOR",
        tags: "keyword preprocessor",
        description: "Preprocessor",
    },
    LexicalClass {
        value: 10,
        name: "SCE_COBOL_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 11,
        name: "SCE_COBOL_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 16,
        name: "SCE_COBOL_WORD2",
        tags: "keyword",
        description: "B keyword",
    },
];

const IN_DIVISION: i32 = 0x01;
const IN_DECLARATIVES: i32 = 0x02;
const IN_SECTION: i32 = 0x04;
const IN_PARAGRAPH: i32 = 0x08;
const IN_FLAGS: i32 = 0xF;
const NOT_HEADER: i32 = 0x10;

/// `isCOBOLwordchar`.
fn is_cobol_wordchar(ch: i32) -> bool {
    is_ascii_char(ch) && (is_alpha_numeric(ch) || ch == i32::from(b'-'))
}

/// `isCOBOLwordstart`.
fn is_cobol_wordstart(ch: i32) -> bool {
    is_ascii_char(ch) && is_alpha_numeric(ch)
}

/// `CountBits`.
fn count_bits(n_bits: i32) -> i32 {
    let mut count = 0;
    let mut n_bits = n_bits;
    for _ in 0..32 {
        count += n_bits & 1;
        n_bits >>= 1;
    }
    count
}

/// `getRange`: lowercased word from `start..=end`, truncated like the
/// reference 100-byte buffer.
fn get_range(start: usize, end: usize, styler: &mut LexAccessor<'_>) -> Vec<u8> {
    let mut s = Vec::new();
    let mut i = 0usize;
    let len = 100usize;
    while (i < end - start + 1) && (i < len - 1) {
        s.push(make_lower_case_byte(styler.char_at((start + i) as isize)));
        i += 1;
    }
    s
}

pub struct LexerCobol {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerCobol {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCobol {
    pub fn new() -> Self {
        Self {
            keywords: (0..3).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `classifyWordCOBOL`.
    #[allow(clippy::too_many_arguments)]
    fn classify_word_cobol(
        &self,
        start: usize,
        end: usize,
        styler: &mut LexAccessor<'_>,
        n_containment: i32,
        b_aarea: &mut bool,
    ) -> (i32, i32) {
        let mut ret = 0i32;

        let s = get_range(start, end, styler);

        let mut ch_attr = SCE_COBOL_IDENTIFIER;
        if !s.is_empty() && (is_a_digit(i32::from(s[0])) || s[0] == b'.' || s[0] == b'v') {
            ch_attr = SCE_COBOL_NUMBER;
            for &p in s.iter().skip(1) {
                if (!is_a_digit(i32::from(p)) && p != b'v') && is_cobol_wordchar(i32::from(p)) {
                    ch_attr = SCE_COBOL_IDENTIFIER;
                    break;
                }
            }
        }
        if ch_attr == SCE_COBOL_IDENTIFIER {
            if self.keywords[0].in_list(&s) {
                ch_attr = SCE_COBOL_WORD;
            } else if self.keywords[1].in_list(&s) {
                ch_attr = SCE_COBOL_WORD2;
            } else if self.keywords[2].in_list(&s) {
                ch_attr = SCE_COBOL_WORD3;
            }
        }
        if *b_aarea {
            if s == b"division" {
                ret = IN_DIVISION;
                // we've determined the containment, anything else is just ignored for those purposes
                *b_aarea = false;
            } else if s == b"declaratives" {
                ret = IN_DIVISION | IN_DECLARATIVES;
                if (n_containment & IN_DECLARATIVES) != 0 {
                    ret |= NOT_HEADER | IN_SECTION;
                }
                // we've determined the containment, anything else is just ignored for those purposes
                *b_aarea = false;
            } else if s == b"section" {
                ret = (n_containment & !IN_PARAGRAPH) | IN_SECTION;
                // we've determined the containment, anything else is just ignored for those purposes
                *b_aarea = false;
            } else if s == b"end" && (n_containment & IN_DECLARATIVES) != 0 {
                ret = IN_DIVISION | IN_DECLARATIVES | IN_SECTION | NOT_HEADER;
            } else {
                ret = n_containment | IN_PARAGRAPH;
            }
        }
        styler.colour_to(end, ch_attr);
        (ret, ch_attr)
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        styler.start_at(start_pos);

        let mut state = init_style;
        if state == SCE_COBOL_CHARACTER {
            // Does not leak onto next line
            state = SCE_COBOL_DEFAULT;
        }
        let mut ch_prev: u8 = b' ';
        let mut ch_next = styler.char_at(start_pos as isize);
        let length_doc = start_pos as isize + length;

        let mut n_containment: i32;

        let mut current_line = styler.get_line(start_pos as isize);
        if current_line > 0 {
            styler.set_line_state(current_line, styler.get_line_state(current_line - 1));
            n_containment = styler.get_line_state(current_line);
            n_containment &= !NOT_HEADER;
        } else {
            styler.set_line_state(current_line, 0);
            n_containment = 0;
        }

        styler.start_segment(start_pos);
        let mut b_new_line = true;
        let mut b_aarea = !isspacechar(i32::from(ch_next));
        let mut column = 0i32;
        let mut i = start_pos as isize;
        while i < length_doc {
            let ch = ch_next;

            ch_next = styler.safe_get_char_at(i + 1, b' ');

            column += 1;

            if b_new_line {
                column = 0;
            }
            if column <= 1 && !b_aarea {
                b_aarea = !isspacechar(i32::from(ch));
            }
            let mut b_set_new_line = false;
            if (ch == b'\r' && ch_next != b'\n') || ch == b'\n' {
                // Trigger on CR only (Mac style) or either on LF from CR+LF (Dos/Win) or on LF alone (Unix)
                // Avoid triggering two times on Dos/Win
                // End of line
                if state == SCE_COBOL_CHARACTER {
                    styler.colour_to(i as usize, state);
                    state = SCE_COBOL_DEFAULT;
                }
                styler.set_line_state(current_line, n_containment);
                current_line += 1;
                b_set_new_line = true;
                if (n_containment & NOT_HEADER) != 0 {
                    n_containment &= !(NOT_HEADER | IN_DECLARATIVES | IN_SECTION);
                }
            }

            if styler.is_lead_byte(ch) {
                ch_next = styler.safe_get_char_at(i + 2, b' ');
                ch_prev = b' ';
                i += 1;
                i += 1;
                continue;
            }

            if state == SCE_COBOL_DEFAULT {
                if is_cobol_wordstart(i32::from(ch))
                    || (ch == b'$'
                        && is_ascii_char(i32::from(ch_next))
                        && is_upper_or_lower_case(i32::from(ch_next)))
                {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_IDENTIFIER;
                } else if column == 6 && (ch == b'*' || ch == b'/') {
                    // Cobol comment line: asterisk in column 7.
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_COMMENTLINE;
                } else if ch == b'*' && ch_next == b'>' {
                    // Cobol inline comment: asterisk, followed by greater than.
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_COMMENTLINE;
                } else if column == 0 && ch == b'*' && ch_next != b'*' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_COMMENTLINE;
                } else if column == 0 && ch == b'/' && ch_next != b'*' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_COMMENTLINE;
                } else if column == 0 && ch == b'*' && ch_next == b'*' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_COMMENTDOC;
                } else if column == 0 && ch == b'/' && ch_next == b'*' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_COMMENTDOC;
                } else if ch == b'"' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_STRING;
                } else if ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_CHARACTER;
                } else if ch == b'?' && column == 0 {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_PREPROCESSOR;
                } else if isoperator(i32::from(ch)) {
                    styler.colour_to((i - 1) as usize, state);
                    styler.colour_to(i as usize, SCE_COBOL_OPERATOR);
                }
            } else if state == SCE_COBOL_IDENTIFIER {
                if !is_cobol_wordchar(i32::from(ch)) {
                    let (l_state_change, _) = self.classify_word_cobol(
                        styler.get_start_segment(),
                        (i - 1) as usize,
                        &mut styler,
                        n_containment,
                        &mut b_aarea,
                    );

                    if l_state_change != 0 {
                        styler.set_line_state(current_line, l_state_change);
                        n_containment = l_state_change;
                    }

                    state = SCE_COBOL_DEFAULT;
                    ch_next = styler.safe_get_char_at(i + 1, b' ');
                    if column == 6 && (ch == b'*' || ch == b'/') {
                        state = SCE_COBOL_COMMENTLINE;
                    } else if ch == b'"' {
                        state = SCE_COBOL_STRING;
                    } else if ch == b'\'' {
                        state = SCE_COBOL_CHARACTER;
                    } else if isoperator(i32::from(ch)) {
                        styler.colour_to(i as usize, SCE_COBOL_OPERATOR);
                    }
                }
            } else if state == SCE_COBOL_PREPROCESSOR {
                if (ch == b'\r' || ch == b'\n') && !(ch_prev == b'\\' || ch_prev == b'\r') {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_DEFAULT;
                }
            } else if state == SCE_COBOL_COMMENT {
                if ch == b'\r' || ch == b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_DEFAULT;
                }
            } else if state == SCE_COBOL_COMMENTDOC {
                if ch == b'\r' || ch == b'\n' {
                    if (i > styler.get_start_segment() as isize + 2)
                        || ((init_style == SCE_COBOL_COMMENTDOC)
                            && (styler.get_start_segment() as isize == start_pos as isize))
                    {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_COBOL_DEFAULT;
                    }
                }
            } else if state == SCE_COBOL_COMMENTLINE {
                if ch == b'\r' || ch == b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_DEFAULT;
                }
            } else if state == SCE_COBOL_STRING {
                if ch == b'"' {
                    styler.colour_to(i as usize, state);
                    state = SCE_COBOL_DEFAULT;
                } else if ch == b'\r' || ch == b'\n' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_COBOL_DEFAULT;
                }
            } else if state == SCE_COBOL_CHARACTER && ch == b'\'' {
                styler.colour_to(i as usize, state);
                state = SCE_COBOL_DEFAULT;
            }
            ch_prev = ch;
            b_new_line = b_set_new_line;
            if b_new_line {
                b_aarea = false;
            }
            i += 1;
        }
        styler.colour_to((length_doc - 1) as usize, state);
        styler.flush();
    }

    /// `FoldCOBOLDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0isize;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = if line_current > 0 {
            styler.level_at(line_current - 1) & SC_FOLDLEVELNUMBERMASK
        } else {
            0xFFF
        };
        let mut ch_next = styler.char_at(start_pos as isize);

        let mut b_new_line = true;
        let mut b_aarea = !isspacechar(i32::from(ch_next));
        let mut column = 0i32;
        let mut b_comment = false;

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            column += 1;

            if b_new_line {
                column = 0;
                b_comment = ch == b'*' || ch == b'/' || ch == b'?';
            }
            if column <= 1 && !b_aarea {
                b_aarea = !isspacechar(i32::from(ch));
            }
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if at_eol {
                let n_containment = styler.get_line_state(line_current);
                let mut lev = count_bits(n_containment & IN_FLAGS) | SC_FOLDLEVELBASE;
                if b_aarea && !b_comment {
                    lev -= 1;
                }
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if b_aarea && visible_chars > 0 && (n_containment & NOT_HEADER) == 0 && !b_comment {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                if (lev & SC_FOLDLEVELNUMBERMASK) <= (level_prev & SC_FOLDLEVELNUMBERMASK) {
                    // this level is at the same level or less than the previous line
                    // therefore these is nothing for the previous header to collapse, so remove the header
                    styler.set_level(line_current - 1, level_prev & !SC_FOLDLEVELHEADERFLAG);
                }
                level_prev = lev;
                visible_chars = 0;
                b_aarea = false;
                b_new_line = true;
                line_current += 1;
            } else {
                b_new_line = false;
            }

            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerCobol {
    fn property_names(&mut self) -> String {
        // The reference lexer reads raw properties without an OptionSet.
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
        crate::option_set::join_word_list_descriptions(COBOL_WORD_LIST_DESC)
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
        "COBOL".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_COBOL
    }
}

/// Module descriptor for the `COBOL` lexer.
pub static LM_COBOL: LexerModule = LexerModule {
    language: SCLEX_COBOL,
    language_name: "COBOL",
    word_list_descriptions: Some(COBOL_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerCobol::new()),
};
