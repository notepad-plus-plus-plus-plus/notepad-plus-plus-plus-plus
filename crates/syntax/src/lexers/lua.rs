//! Lexer for Lua.
//!
//! Port of Lexilla's `lexers/LexLua.cxx` (Paul Winwood, Alexey Yutkin,
//! Marcos E. Wurzius, Philippe Lhoste): keywords in 8 word lists, long
//! strings and block comments with `[=...]` separators, `\z` whitespace
//! escaping, `::label::` and `goto label` recognition, and the word/brace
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
use crate::AnyOf;
use crate::alloc_compat::*;

use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, is_a_space_or_tab, is_upper_or_lower_case,
    isspacechar, iswordchar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition, fold_level_flags};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::{StyleContext, Transform};
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

/// Bytes read through `GetRelativeChar` feed the reference's
/// `CharacterSet::Contains(char)` overload, which converts to unsigned char:
/// values >= 0x80 hit the `valueAfter` rule of the Lua word sets (allowing
/// non-ASCII identifiers) rather than the ASCII ranges.
fn signed_char(value: u8) -> i32 {
    i32::from(value)
}

/// Test for [=[ ... ]=] delimiters; returns 0 if it's only a [ or ],
/// 1 for [[ or ]], >= 2 for [=[ or ]=] and so on.
/// The maximum number of '=' characters allowed is 254.
fn long_delim_check(sc: &mut StyleContext<'_>) -> SciPosition {
    const MAXIMUM_EQUAL_CHARACTERS: isize = 254;
    let mut sep: isize = 1;
    while sc.get_relative(sep, b'\0') == i32::from(b'=') && sep <= MAXIMUM_EQUAL_CHARACTERS {
        sep += 1;
    }
    if sc.get_relative(sep, b'\0') == sc.ch {
        sep
    } else {
        0
    }
}

const LUA_WORD_LIST_DESC: [&str; 8] = [
    "Keywords",
    "Basic functions",
    "String, (table) & math functions",
    "(coroutines), I/O & system facilities",
    "user1",
    "user2",
    "user3",
    "user4",
];

const STYLE_SUBABLE: [u8; 1] = [SCE_LUA_IDENTIFIER as u8];

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer Lua SCLEX_LUA SCE_LUA_:
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_LUA_DEFAULT",
        tags: "default",
        description: "White space: Visible only in View Whitespace mode (or if it has a back colour)",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_LUA_COMMENT",
        tags: "comment",
        description: "Block comment (Lua 5.0)",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_LUA_COMMENTLINE",
        tags: "comment line",
        description: "Line comment",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_LUA_COMMENTDOC",
        tags: "comment documentation",
        description: "Doc comment",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_LUA_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_LUA_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_LUA_STRING",
        tags: "literal string",
        description: "(Double quoted) String",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_LUA_CHARACTER",
        tags: "literal string character",
        description: "Character (Single quoted string)",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_LUA_LITERALSTRING",
        tags: "literal string",
        description: "Literal string",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_LUA_PREPROCESSOR",
        tags: "preprocessor",
        description: "Preprocessor (obsolete in Lua 4.0 and up)",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_LUA_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_LUA_IDENTIFIER",
        tags: "identifier",
        description: "Identifier (everything else...)",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_LUA_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_LUA_WORD2",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_LUA_WORD3",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_LUA_WORD4",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_LUA_WORD5",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_LUA_WORD6",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_LUA_WORD7",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_LUA_WORD8",
        tags: "identifier",
        description: "Other keywords",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_LUA_LABEL",
        tags: "label",
        description: "Labels",
    },
];

#[derive(Default)]
struct OptionsLua {
    fold_compact: bool,
}

impl OptionsLua {
    fn new() -> Self {
        Self { fold_compact: true }
    }
}

fn make_option_set() -> OptionSet<OptionsLua> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsLua, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_word_list_sets(&LUA_WORD_LIST_DESC);
    os
}

/// The Lua lexer (`LexerLua`).
pub struct LexerLua {
    keywords: [WordList; 8],
    options: OptionsLua,
    option_set: OptionSet<OptionsLua>,
    sub_styles: SubStyles,
}

impl Default for LexerLua {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerLua {
    /// Create a lexer with default options.
    #[must_use]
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
                WordList::new(false),
            ],
            options: OptionsLua::new(),
            option_set: make_option_set(),
            sub_styles: SubStyles::new(
                &[i32::from(STYLE_SUBABLE[0])],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                0,
            ),
        }
    }
}

const MASK_SEPARATOR: i32 = 0xFF;
const MASK_STRING_WS: i32 = 0x100;
const MASK_DOC_COMMENT: i32 = 0x200;

impl Lexer5 for LexerLua {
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
        let index = n as usize;
        let mut first_modification = -1;
        if index < self.keywords.len() && self.keywords[index].set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let styler = LexAccessor::new(doc);
        let mut init_style = init_style;

        // Accepts accented characters
        let set_word_start = CharacterSet::new(SetBase::Alpha, "_", true);
        let set_word = CharacterSet::new(SetBase::AlphaNum, "_", true);
        // Not exactly following number definition (several dots are seen as OK, etc.)
        // but probably enough in most cases. [pP] is for hex floats.
        let set_number = CharacterSet::new(SetBase::Digits, ".-+abcdefpABCDEFP", false);
        let set_exponent = CharacterSet::from_str("eEpP");
        let set_lua_operator = CharacterSet::from_str("*/-+()={}~[];<>,.^%:#&|");
        let set_escape_skip = CharacterSet::from_str("\"'\\");

        let mut current_line = styler.get_line(start_pos as SciPosition);
        // Initialize long string [[ ... ]] or block comment --[[ ... ]],
        // if we are inside such a string. Block comment was introduced in Lua 5.0,
        // blocks with separators [=[ ... ]=] in Lua 5.1.
        // Continuation of a string (\z whitespace escaping) is controlled by stringWs.
        let mut sep_count: isize = 0;
        let mut string_ws = 0;
        let mut last_line_doc_comment = 0;
        if current_line > 0
            && AnyOf!(
                init_style,
                SCE_LUA_DEFAULT,
                SCE_LUA_LITERALSTRING,
                SCE_LUA_COMMENT,
                SCE_LUA_COMMENTDOC,
                SCE_LUA_STRING,
                SCE_LUA_CHARACTER,
            )
        {
            let line_state = styler.get_line_state(current_line - 1);
            sep_count = i64::from(line_state & MASK_SEPARATOR) as isize;
            string_ws = line_state & MASK_STRING_WS;
            last_line_doc_comment = line_state & MASK_DOC_COMMENT;
        }

        // results of identifier/keyword matching
        let mut iden_pos: SciPosition = 0;
        let mut iden_start_char_width: SciPosition = 0;
        let mut iden_word_pos: SciPosition = 0;
        let mut iden_style = SCE_LUA_IDENTIFIER;
        let mut found_goto = false;

        // Do not leak onto next line
        if AnyOf!(
            init_style,
            SCE_LUA_STRINGEOL,
            SCE_LUA_COMMENTLINE,
            SCE_LUA_COMMENTDOC,
            SCE_LUA_PREPROCESSOR,
        ) {
            init_style = SCE_LUA_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        if start_pos == 0 && sc.ch == i32::from(b'#') && sc.ch_next == i32::from(b'!') {
            // shbang line: "#!" is a comment only if located at the start of the script
            sc.set_state(SCE_LUA_COMMENTLINE);
        }
        while sc.more() {
            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                current_line = sc.styler.get_line(sc.current_pos as SciPosition);
                match sc.state {
                    SCE_LUA_DEFAULT
                    | SCE_LUA_LITERALSTRING
                    | SCE_LUA_COMMENT
                    | SCE_LUA_COMMENTDOC
                    | SCE_LUA_STRING
                    | SCE_LUA_CHARACTER => {
                        // Inside a literal string, block comment or string, we set the line state
                        sc.styler.set_line_state(
                            current_line,
                            last_line_doc_comment | string_ws | (sep_count as i32),
                        );
                    }
                    _ => {
                        // Reset the line state
                        sc.styler.set_line_state(current_line, 0);
                    }
                }
            }
            if sc.at_line_start && sc.state == SCE_LUA_STRING {
                // Prevent SCE_LUA_STRINGEOL from leaking back to previous line
                sc.set_state(SCE_LUA_STRING);
            }

            // Handle string line continuation
            if (sc.state == SCE_LUA_STRING || sc.state == SCE_LUA_CHARACTER)
                && sc.ch == i32::from(b'\\')
            {
                if sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r') {
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        sc.forward();
                    }
                    sc.forward();
                    continue;
                }
            }

            // Determine if the current state should terminate.
            if sc.state == SCE_LUA_OPERATOR {
                if sc.ch == i32::from(b':') && sc.ch_prev == i32::from(b':') {
                    // :: <label> :: forward scan
                    sc.forward();
                    let mut ln: SciPosition = 0;
                    while is_a_space_or_tab(signed_char(sc.get_relative_char(ln, b'\0'))) {
                        // skip over spaces/tabs
                        ln += 1;
                    }
                    let ws1 = ln;
                    if set_word_start.contains(signed_char(sc.get_relative_char(ln, b'\0'))) {
                        let mut s: Vec<u8> = Vec::new();
                        let mut c_label;
                        loop {
                            c_label = signed_char(sc.get_relative_char(ln, b'\0'));
                            if !set_word.contains(c_label) {
                                break;
                            }
                            s.push(sc.get_relative_char(ln, b'\0') as u8);
                            ln += 1;
                        }
                        let lbl = ln;
                        if !self.keywords[0].in_list(&s) {
                            while is_a_space_or_tab(signed_char(sc.get_relative_char(ln, b'\0'))) {
                                // skip over spaces/tabs
                                ln += 1;
                            }
                            let ws2 = ln - lbl;
                            if sc.get_relative_char(ln, b'\0') == b':'
                                && sc.get_relative_char(ln + 1, b'\0') == b':'
                            {
                                // final :: found, complete valid label construct
                                sc.change_state(SCE_LUA_LABEL);
                                if ws1 != 0 {
                                    sc.set_state(SCE_LUA_DEFAULT);
                                    sc.forward_bytes(ws1);
                                }
                                sc.set_state(SCE_LUA_LABEL);
                                sc.forward_bytes(lbl - ws1);
                                if ws2 != 0 {
                                    sc.set_state(SCE_LUA_DEFAULT);
                                    sc.forward_bytes(ws2);
                                }
                                sc.set_state(SCE_LUA_LABEL);
                                sc.forward_bytes(2);
                            }
                        }
                    }
                }
                sc.set_state(SCE_LUA_DEFAULT);
            } else if sc.state == SCE_LUA_NUMBER {
                // We stop the number definition on non-numerical non-dot non-eEpP
                // non-sign non-hexdigit char
                if !set_number.contains(sc.ch) {
                    sc.set_state(SCE_LUA_DEFAULT);
                } else if sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+') {
                    if !set_exponent.contains(sc.ch_prev) {
                        sc.set_state(SCE_LUA_DEFAULT);
                    }
                }
            } else if sc.state == SCE_LUA_IDENTIFIER {
                iden_pos -= iden_start_char_width; // commit already-scanned identifier/word parts
                if iden_word_pos > 0 {
                    iden_word_pos -= 1;
                    sc.change_state(iden_style);
                    sc.forward_bytes(iden_word_pos);
                    iden_pos -= iden_word_pos;
                    if iden_pos > 0 {
                        sc.set_state(SCE_LUA_IDENTIFIER);
                        sc.forward_bytes(iden_pos);
                    }
                } else {
                    sc.forward_bytes(iden_pos);
                }
                sc.set_state(SCE_LUA_DEFAULT);
                if found_goto {
                    // goto <label> forward scan
                    while is_a_space_or_tab(sc.ch) && !sc.at_line_end {
                        sc.forward();
                    }
                    if set_word_start.contains(sc.ch) {
                        sc.set_state(SCE_LUA_LABEL);
                        sc.forward();
                        while set_word.contains(sc.ch) {
                            sc.forward();
                        }
                        let s = sc.get_current_string(Transform::None);
                        if self.keywords[0].in_list(&s) {
                            // labels cannot be keywords
                            sc.change_state(SCE_LUA_WORD);
                        }
                    }
                    sc.set_state(SCE_LUA_DEFAULT);
                }
            } else if AnyOf!(
                sc.state,
                SCE_LUA_COMMENTLINE,
                SCE_LUA_COMMENTDOC,
                SCE_LUA_PREPROCESSOR
            ) {
                if sc.at_line_end {
                    sc.forward_set_state(SCE_LUA_DEFAULT);
                }
            } else if sc.state == SCE_LUA_STRING {
                if string_ws != 0 {
                    if !is_a_space(sc.ch) {
                        string_ws = 0;
                    }
                }
                if sc.ch == i32::from(b'\\') {
                    if set_escape_skip.contains(sc.ch_next) {
                        sc.forward();
                    } else if sc.ch_next == i32::from(b'z') {
                        sc.forward();
                        string_ws = MASK_STRING_WS;
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_LUA_DEFAULT);
                } else if string_ws == 0 && sc.at_line_end {
                    sc.change_state(SCE_LUA_STRINGEOL);
                    sc.forward_set_state(SCE_LUA_DEFAULT);
                }
            } else if sc.state == SCE_LUA_CHARACTER {
                if string_ws != 0 {
                    if !is_a_space(sc.ch) {
                        string_ws = 0;
                    }
                }
                if sc.ch == i32::from(b'\\') {
                    if set_escape_skip.contains(sc.ch_next) {
                        sc.forward();
                    } else if sc.ch_next == i32::from(b'z') {
                        sc.forward();
                        string_ws = MASK_STRING_WS;
                    }
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_LUA_DEFAULT);
                } else if string_ws == 0 && sc.at_line_end {
                    sc.change_state(SCE_LUA_STRINGEOL);
                    sc.forward_set_state(SCE_LUA_DEFAULT);
                }
            } else if sc.ch == i32::from(b']')
                && (sc.state == SCE_LUA_LITERALSTRING || sc.state == SCE_LUA_COMMENT)
            {
                let sep = long_delim_check(&mut sc);
                if sep == sep_count {
                    // ]=]-style delim
                    sc.forward_by(sep);
                    sc.forward_set_state(SCE_LUA_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_LUA_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    sc.set_state(SCE_LUA_NUMBER);
                    if sc.ch == i32::from(b'0')
                        && AnyOf!(sc.ch_next, i32::from(b'x'), i32::from(b'X'))
                    {
                        sc.forward();
                    }
                } else if set_word_start.contains(sc.ch) {
                    // For matching various identifiers with dots and colons, multiple
                    // matches are done as identifier segments are added. Longest match is
                    // set to a word style. The non-matched part is in identifier style.
                    let mut ident: Vec<u8> = Vec::new();
                    iden_pos = 0;
                    iden_start_char_width = sc.width;
                    iden_word_pos = 0;
                    iden_style = SCE_LUA_IDENTIFIER;
                    found_goto = false;
                    // The reference do-while runs the body first; the
                    // sentinel value only gates the loop repetition.
                    #[allow(unused_assignments)]
                    let mut c_next = 0u8;
                    loop {
                        #[allow(unused_assignments)]
                        let mut c_ident = 0i32;
                        let iden_pos_old = iden_pos;
                        let mut ident_seg: Vec<u8> = Vec::new();
                        ident_seg.push(sc.get_relative_char(iden_pos, b'\0') as u8);
                        iden_pos += 1;
                        loop {
                            c_ident = signed_char(sc.get_relative_char(iden_pos, b'\0'));
                            if !set_word.contains(c_ident) {
                                break;
                            }
                            ident_seg.push(sc.get_relative_char(iden_pos, b'\0') as u8);
                            iden_pos += 1;
                        }
                        if self.keywords[0].in_list(&ident_seg) && iden_pos_old > 0 {
                            // keywords cannot mix
                            iden_pos = iden_pos_old - 1;
                            ident.pop();
                            break;
                        }
                        ident.extend_from_slice(&ident_seg);
                        let mut new_style = SCE_LUA_IDENTIFIER;
                        if self.keywords[0].in_list(&ident) {
                            new_style = SCE_LUA_WORD;
                        } else if self.keywords[1].in_list(&ident) {
                            new_style = SCE_LUA_WORD2;
                        } else if self.keywords[2].in_list(&ident) {
                            new_style = SCE_LUA_WORD3;
                        } else if self.keywords[3].in_list(&ident) {
                            new_style = SCE_LUA_WORD4;
                        } else if self.keywords[4].in_list(&ident) {
                            new_style = SCE_LUA_WORD5;
                        } else if self.keywords[5].in_list(&ident) {
                            new_style = SCE_LUA_WORD6;
                        } else if self.keywords[6].in_list(&ident) {
                            new_style = SCE_LUA_WORD7;
                        } else if self.keywords[7].in_list(&ident) {
                            new_style = SCE_LUA_WORD8;
                        } else {
                            let sub_style = self
                                .sub_styles
                                .classifier(i32::from(STYLE_SUBABLE[0]))
                                .value_for(&ident);
                            if sub_style >= 0 {
                                new_style = sub_style;
                            }
                        }
                        if new_style != SCE_LUA_IDENTIFIER {
                            iden_style = new_style;
                            iden_word_pos = iden_pos;
                        }
                        if iden_style == SCE_LUA_WORD {
                            // keywords cannot mix
                            break;
                        }
                        c_next = sc.get_relative_char(iden_pos + 1, b'\0') as u8;
                        if (c_ident == i32::from(b'.') || c_ident == i32::from(b':'))
                            && set_word_start.contains(signed_char(c_next))
                        {
                            ident.push(sc.get_relative_char(iden_pos, b'\0') as u8);
                            iden_pos += 1;
                        } else {
                            c_next = 0;
                        }
                        if c_next == 0 {
                            break;
                        }
                    }
                    if iden_style == SCE_LUA_WORD && ident == b"goto" {
                        found_goto = true;
                    }
                    sc.set_state(SCE_LUA_IDENTIFIER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_LUA_STRING);
                    string_ws = 0;
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_LUA_CHARACTER);
                    string_ws = 0;
                } else if sc.ch == i32::from(b'[') {
                    sep_count = long_delim_check(&mut sc);
                    if sep_count == 0 {
                        sc.set_state(SCE_LUA_OPERATOR);
                    } else {
                        sc.set_state(SCE_LUA_LITERALSTRING);
                        sc.forward_by(sep_count);
                    }
                } else if sc.matches2(b'-', b'-') {
                    sc.set_state(if last_line_doc_comment != 0 {
                        SCE_LUA_COMMENTDOC
                    } else {
                        SCE_LUA_COMMENTLINE
                    });
                    if sc.matches(b"--[") {
                        sc.forward_by(2);
                        sep_count = long_delim_check(&mut sc);
                        if sep_count > 0 {
                            sc.change_state(SCE_LUA_COMMENT);
                            sc.forward_by(sep_count);
                        }
                    } else if sc.matches(b"---") {
                        sc.set_state(SCE_LUA_COMMENTDOC);
                        last_line_doc_comment = MASK_DOC_COMMENT;
                    } else {
                        sc.forward();
                    }
                } else if sc.at_line_start && sc.matches_char(b'$') {
                    sc.set_state(SCE_LUA_PREPROCESSOR); // Obsolete since Lua 4.0, but still in old code
                } else if set_lua_operator.contains(sc.ch) {
                    sc.set_state(SCE_LUA_OPERATOR);
                }
                if !AnyOf!(sc.state, SCE_LUA_DEFAULT, SCE_LUA_COMMENTDOC) {
                    last_line_doc_comment = 0;
                }
            }
            sc.forward();
        }

        sc.complete();
    }

    fn fold(&mut self, start_pos_: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let start_pos = start_pos_ as SciPosition;
        let length_doc = start_pos + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos);
        let level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_prev = level_prev;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos);
        let fold_compact = self.options.fold_compact;
        let mut style = init_style;
        let mut style_next = styler.style_index_at(start_pos);

        let mut i = start_pos;
        while i < length_doc {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            if i + 1 < length_doc {
                // Only read styles that have been set, otherwise treat style as continuing
                style_next = styler.style_index_at(i + 1);
            }
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');
            if style == SCE_LUA_WORD {
                // Fixed list of folding words: if, do, function, repeat, end, until
                // Must fix up next line with initial characters if any new words added.
                if style != style_prev
                    && AnyOf!(
                        i32::from(ch),
                        i32::from(b'i'),
                        i32::from(b'd'),
                        i32::from(b'f'),
                        i32::from(b'e'),
                        i32::from(b'r'),
                        i32::from(b'u')
                    )
                {
                    const MAX_FOLD_WORD: SciPosition = 9; // "function".len() + 1
                    let mut s: Vec<u8> = Vec::new();
                    for j in 0..MAX_FOLD_WORD {
                        // styler[i + j] returns char (signed) in C++;
                        // iswordchar of sign-extended high bytes is false.
                        let b = styler.char_at(i + j);
                        if !iswordchar(signed_char(b)) {
                            break;
                        }
                        s.push(b);
                    }

                    if s == b"if" || s == b"do" || s == b"function" || s == b"repeat" {
                        level_current += 1;
                    }
                    if s == b"end" || s == b"until" {
                        level_current -= 1;
                    }
                }
            } else if style == SCE_LUA_OPERATOR {
                if ch == b'{' || ch == b'(' {
                    level_current += 1;
                } else if ch == b'}' || ch == b')' {
                    level_current -= 1;
                }
            } else if style == SCE_LUA_LITERALSTRING || style == SCE_LUA_COMMENT {
                if style_prev != style {
                    level_current += 1;
                } else if style_next != style {
                    level_current -= 1;
                }
            }

            if at_eol {
                let lev = level_prev
                    | fold_level_flags(
                        level_prev,
                        level_current,
                        visible_chars == 0 && fold_compact,
                        visible_chars > 0,
                    );
                styler.set_level_if_different(line_current, lev);
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }

    // The reference LexerLua does not override LineEndTypesSupported, so it
    // reports the default (not Unicode line ends).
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

    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        style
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
        "lua".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_LUA
    }
}

// isspacechar/is_upper_or_lower_case parity with the reference include set.
const _: fn(i32) -> bool = isspacechar;
const _: fn(i32) -> bool = is_upper_or_lower_case;

/// Module descriptor for the `lua` lexer.
pub static LM_LUA: LexerModule = LexerModule {
    language: SCLEX_LUA,
    language_name: "lua",
    word_list_descriptions: Some(&LUA_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerLua::new()),
};
