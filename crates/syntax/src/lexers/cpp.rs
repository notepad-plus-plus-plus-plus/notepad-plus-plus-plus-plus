//! Lexer for C++, C, Java, and JavaScript.
//!
//! Port of Lexilla's `lexers/LexCPP.cxx`, including the preprocessor
//! expression evaluator, raw strings, inactive-code styling and the
//! syntax-based folder.
// Structure parity note: these modules are ports of the C++ reference
// implementations. Their branch nesting mirrors the upstream code so that
// behavioural review and future upstream diffs stay straightforward, so the
// structure-only clippy lints below are consciously allowed here rather
// than rewriting the control flow.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use std::collections::BTreeMap;

use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric,
    is_lower_case, isoperator,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{
    LexAccessor, fold_level_flags, fold_level_for_current, fold_level_for_current_next,
    fold_level_start,
};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{
    OptionSet, set_option_value_bool, set_option_value_bytes, set_option_value_int,
};
use crate::sparse_state::SparseState;
use crate::style_context::StyleContext;
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

fn is_space_equiv(state: i32) -> bool {
    (state <= SCE_C_COMMENTDOC)
        // including SCE_C_DEFAULT, SCE_C_COMMENT, SCE_C_COMMENTLINE
        || (state == SCE_C_COMMENTLINEDOC)
        || (state == SCE_C_COMMENTDOCKEYWORD)
        || (state == SCE_C_COMMENTDOCKEYWORDERROR)
}

// Preconditions: sc.current_pos points to a character after '+' or '-'.
// The test for pos reaching 0 should be redundant,
// and is in only for safety measures.
// Limitation: this code will give the incorrect answer for code like
// binaryOperator = 2 + 3;
fn follows_postfix_operator(sc_current_pos: usize, styler: &mut LexAccessor<'_>) -> bool {
    let mut pos = sc_current_pos as isize;
    loop {
        pos -= 1;
        if pos <= 0 {
            break;
        }
        let ch = styler.char_at(pos);
        if ch == b'+' || ch == b'-' {
            return styler.char_at(pos - 1) == ch;
        }
    }
    false
}

fn follows_return_keyword(sc_current_pos: usize, styler: &mut LexAccessor<'_>) -> bool {
    // Don't look at styles, so no need to flush.
    let mut pos = sc_current_pos as isize;
    let current_line = styler.get_line(pos);
    let line_start_pos = styler.line_start(current_line);
    loop {
        pos -= 1;
        if pos <= line_start_pos {
            break;
        }
        let ch = styler.safe_get_char_at(pos, b'\0');
        if ch != b' ' && ch != b'\t' {
            break;
        }
    }
    // "return" reversed
    let ret_back = b"nruter";
    let mut s_index = 0usize;
    while s_index < ret_back.len()
        && pos >= line_start_pos
        && styler.safe_get_char_at(pos, b'\0') == ret_back[s_index]
    {
        s_index += 1;
        pos -= 1;
    }
    s_index == ret_back.len()
}

fn check_regex_closed(
    sc_line_end: isize,
    sc_current_pos: usize,
    styler: &mut LexAccessor<'_>,
) -> bool {
    let length = sc_line_end - sc_current_pos as isize;
    for pos in 1..length {
        if styler.safe_get_char_at(sc_current_pos as isize + pos, b'\0') == b'/' {
            return true;
        }
    }
    false
}

fn is_operator_or_space(ch: i32) -> bool {
    isoperator(ch) || is_a_space(ch)
}

fn only_space_or_tab(s: &[u8]) -> bool {
    s.iter().all(|ch| is_a_space_or_tab(i32::from(*ch)))
}

fn string_split(text: &str, separator: u8) -> Vec<String> {
    let mut vs: Vec<String> = if text.is_empty() {
        Vec::new()
    } else {
        vec![String::new()]
    };
    for ch in text.bytes() {
        if ch == separator {
            vs.push(String::new());
        } else {
            vs.last_mut().expect("non-empty").push(ch as char);
        }
    }
    vs
}

struct BracketPair {
    it_bracket: usize,
    it_end_bracket: usize,
}

fn find_bracket_pair(tokens: &[String]) -> BracketPair {
    if let Some(it_bracket) = tokens.iter().position(|t| t == "(") {
        let mut nest = 0isize;
        for (offset, it_tok) in tokens[it_bracket..].iter().enumerate() {
            if it_tok == "(" {
                nest += 1;
            } else if it_tok == ")" {
                nest -= 1;
                if nest == 0 {
                    return BracketPair {
                        it_bracket,
                        it_end_bracket: it_bracket + offset,
                    };
                }
            }
        }
    }
    BracketPair {
        it_bracket: tokens.len(),
        it_end_bracket: tokens.len(),
    }
}

const SET_HEX_DIGITS: CharacterSet = CharacterSet::new(SetBase::Digits, "ABCDEFabcdef", false);
const SET_OCT_DIGITS: CharacterSet = CharacterSet::new(SetBase::None, "01234567", false);
const SET_NONE_NUMERIC: CharacterSet = CharacterSet::new(SetBase::None, "", false);

/// Escape sequence state shared across the Lex loop (`EscapeSequence`).
struct EscapeSequence {
    escape_set_valid: &'static CharacterSet,
    digits_left: i32,
    outer_state: i32,
}

impl EscapeSequence {
    fn new() -> Self {
        Self {
            escape_set_valid: &SET_NONE_NUMERIC,
            digits_left: 0,
            outer_state: SCE_C_DEFAULT,
        }
    }

    fn reset_escape_state(&mut self, state: i32, next_char: i32) {
        self.digits_left = 0;
        self.outer_state = state;
        self.escape_set_valid = &SET_NONE_NUMERIC;
        const LENGTH_U: i32 = 9;
        const LENGTH_XU: i32 = 5;
        if next_char == i32::from(b'U') {
            self.digits_left = LENGTH_U;
            self.escape_set_valid = &SET_HEX_DIGITS;
        } else if next_char == i32::from(b'u') {
            self.digits_left = LENGTH_XU;
            self.escape_set_valid = &SET_HEX_DIGITS;
        } else if next_char == i32::from(b'x') {
            self.digits_left = LENGTH_XU;
            self.escape_set_valid = &SET_HEX_DIGITS;
        } else if SET_OCT_DIGITS.contains(next_char) {
            self.digits_left = 3;
            self.escape_set_valid = &SET_OCT_DIGITS;
        }
    }

    fn at_escape_end(&self, curr_char: i32) -> bool {
        (self.digits_left <= 0) || !self.escape_set_valid.contains(curr_char)
    }

    fn consume_digit(&mut self) {
        self.digits_left -= 1;
    }
}

fn get_rest_of_line(styler: &mut LexAccessor<'_>, start: isize, allow_space: bool) -> Vec<u8> {
    let mut rest_of_line: Vec<u8> = Vec::new();
    let mut line = styler.get_line(start);
    let mut pos = start;
    let mut end_line = styler.line_end(line);
    let mut ch = styler.safe_get_char_at(start, b'\n');
    while pos < end_line {
        if ch == b'\\' && ((pos + 1) == end_line) {
            // Continuation line
            line += 1;
            pos = styler.line_start(line);
            end_line = styler.line_end(line);
            ch = styler.safe_get_char_at(pos, b'\n');
        } else {
            let ch_next = styler.safe_get_char_at(pos + 1, b'\n');
            if ch == b'/' && (ch_next == b'/' || ch_next == b'*') {
                break;
            }
            if allow_space || ch != b' ' {
                rest_of_line.push(ch);
            }
            pos += 1;
            ch = ch_next;
        }
    }
    rest_of_line
}

fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_C_COMMENT
        || style == SCE_C_COMMENTDOC
        || style == SCE_C_COMMENTDOCKEYWORD
        || style == SCE_C_COMMENTDOCKEYWORDERROR
}

fn is_string_style(style: i32) -> bool {
    in_list_i32(style, &[SCE_C_STRING, SCE_C_CHARACTER, SCE_C_STRINGRAW])
}

fn in_list_i32(value: i32, list: &[i32]) -> bool {
    list.contains(&value)
}

/// A preprocessor definition recorded during lexing.
struct PPDefinition {
    line: isize,
    key: String,
    value: String,
    is_undef: bool,
    arguments: String,
}

const INACTIVE_FLAG: i32 = 0x40;

/// Track the state of preprocessor conditionals to allow showing active and
/// inactive code in different styles. Only works up to 31 levels of
/// conditional nesting (`LinePPState`).
#[derive(Debug, Clone)]
struct LinePPState {
    // state is a bit mask with 1 bit per level
    // bit is 1 for level if section inactive, so any bits set = inactive style
    state: i32,
    // ifTaken is a bit mask with 1 bit per level
    // bit is 1 for level if some branch at this level has been taken
    if_taken: i32,
    // level is the nesting level of #if constructs
    level: i32,
}

impl LinePPState {
    const MAXIMUM_NESTING_LEVEL: i32 = 31;
}

impl Default for LinePPState {
    fn default() -> Self {
        // The reference starts one level below the first `#if` so that stray
        // `#else`/`#elif` directives are invalid (`ValidLevel` is false) and
        // take no action.
        Self {
            state: 0,
            if_taken: 0,
            level: -1,
        }
    }
}

impl LinePPState {
    fn mask_level(&self) -> i32 {
        if self.level >= 0 { 1 << self.level } else { 1 }
    }

    fn valid_level(&self) -> bool {
        self.level >= 0 && self.level < Self::MAXIMUM_NESTING_LEVEL
    }

    fn is_active(&self) -> bool {
        self.state == 0
    }

    fn is_inactive(&self) -> bool {
        self.state != 0
    }

    fn active_state(&self) -> i32 {
        if self.state != 0 { INACTIVE_FLAG } else { 0 }
    }

    fn current_if_taken(&self) -> bool {
        (self.if_taken & self.mask_level()) != 0
    }

    fn start_section(&mut self, on: bool) {
        self.level += 1;
        if self.valid_level() {
            if on {
                self.state &= !self.mask_level();
                self.if_taken |= self.mask_level();
            } else {
                self.state |= self.mask_level();
                self.if_taken &= !self.mask_level();
            }
        }
    }

    fn end_section(&mut self) {
        if self.valid_level() {
            self.state &= !self.mask_level();
            self.if_taken &= !self.mask_level();
        }
        self.level -= 1;
    }

    fn invert_current_level(&mut self) {
        if self.valid_level() {
            self.state ^= self.mask_level();
            self.if_taken |= self.mask_level();
        }
    }
}

/// Hold the preprocessor state for each line seen (`PPStates`).
#[derive(Debug, Default)]
struct PPStates {
    vlls: Vec<LinePPState>,
}

impl PPStates {
    fn for_line(&self, line: isize) -> LinePPState {
        if (line > 0) && (self.vlls.len() > line as usize) {
            return self.vlls[line as usize].clone();
        }
        LinePPState::default()
    }

    fn add(&mut self, line: isize, lls: LinePPState) {
        if self.vlls.len() <= line as usize {
            self.vlls.resize(line as usize + 1, LinePPState::default());
        }
        self.vlls[line as usize] = lls;
    }
}

/// string interpolating state (`InterpolatingState`).
#[derive(Debug, Clone, Copy)]
struct InterpolatingState {
    state: i32,
    brace_count: i32,
}

/// Parsed macro definition (`Definition`).
struct Definition<'a> {
    name: &'a [u8],
    value: &'a [u8],
    arguments: &'a [u8],
}

fn trim_space_tab(sv: &[u8]) -> &[u8] {
    let mut start = 0;
    while start < sv.len() && is_a_space_or_tab(i32::from(sv[start])) {
        start += 1;
    }
    &sv[start..]
}

fn find_first_of(definition: &[u8], end_name: &[u8]) -> Option<usize> {
    definition.iter().position(|c| end_name.contains(c))
}

/// Parse a macro definition, either from a #define line in a file or from
/// keywords (`ParseDefine`).
///
/// Either an object macro `<NAME> <VALUE>` or a function macro
/// `<NAME>(<ARGUMENTS>) <VALUE>`. VALUE is optional and is treated as "1" if
/// missing. Whitespace separates macro and value in files but keywords use
/// '=' separator. `end_name` contains a set of characters that terminate the
/// name of the macro.
fn parse_define<'a>(definition: &'a [u8], end_name: &'a [u8]) -> Definition<'a> {
    let definition = trim_space_tab(definition);
    match find_first_of(definition, end_name) {
        Some(after_name) => {
            let name = &definition[..after_name];
            if definition[after_name] == b'(' {
                // Macro
                let mut definition = &definition[after_name + 1..];
                match definition.iter().position(|c| *c == b')') {
                    Some(close_bracket) => {
                        let arguments = &definition[..close_bracket];
                        definition = &definition[close_bracket + 1..];
                        if !definition.is_empty() && end_name.contains(&definition[0]) {
                            definition = &definition[1..];
                        }
                        Definition {
                            name,
                            value: definition,
                            arguments,
                        }
                    }
                    // else malformed as requires closing bracket
                    None => Definition {
                        name,
                        value: b"",
                        arguments: b"",
                    },
                }
            } else {
                Definition {
                    name,
                    value: &definition[after_name + 1..],
                    arguments: b"",
                }
            }
        }
        None => Definition {
            name: definition,
            value: b"1",
            arguments: b"",
        },
    }
}

#[derive(Default)]
#[allow(clippy::struct_field_names)]
struct OptionsCPP {
    styling_within_preprocessor: bool,
    identifiers_allow_dollars: bool,
    identifiers_allow_hashes: bool,
    enable_preprocessor: bool,
    track_preprocessor: bool,
    update_preprocessor: bool,
    verbatim_strings_allow_escapes: bool,
    triplequoted_strings: bool,
    hashquoted_strings: bool,
    back_quoted_strings: i32,
    escape_sequence: bool,
    continuation_only_strings: bool,
    digit_separator: Vec<u8>,
    fold: bool,
    fold_syntax_based: bool,
    fold_comment: bool,
    fold_comment_multiline: bool,
    fold_comment_explicit: bool,
    fold_explicit_start: Vec<u8>,
    fold_explicit_end: Vec<u8>,
    fold_explicit_anywhere: bool,
    fold_preprocessor: bool,
    fold_preprocessor_at_else: bool,
    fold_compact: bool,
    fold_at_else: bool,
}

impl OptionsCPP {
    fn new() -> Self {
        Self {
            styling_within_preprocessor: false,
            identifiers_allow_dollars: true,
            identifiers_allow_hashes: false,
            enable_preprocessor: true,
            track_preprocessor: true,
            update_preprocessor: true,
            verbatim_strings_allow_escapes: false,
            triplequoted_strings: false,
            hashquoted_strings: false,
            back_quoted_strings: 0,
            escape_sequence: false,
            continuation_only_strings: false,
            digit_separator: b"'".to_vec(),
            fold: false,
            fold_syntax_based: true,
            fold_comment: false,
            fold_comment_multiline: true,
            fold_comment_explicit: true,
            fold_explicit_start: Vec::new(),
            fold_explicit_end: Vec::new(),
            fold_explicit_anywhere: false,
            fold_preprocessor: false,
            fold_preprocessor_at_else: false,
            fold_compact: false,
            fold_at_else: false,
        }
    }
}

const CPP_WORD_LISTS: [&str; 6] = [
    "Primary keywords and identifiers",
    "Secondary keywords and identifiers",
    "Documentation comment keywords",
    "Global classes and typedefs",
    "Preprocessor definitions",
    "Task marker and error marker keywords",
];

fn make_option_set() -> OptionSet<OptionsCPP> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "styling.within.preprocessor",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.styling_within_preprocessor, v),
        "For C++ code, determines whether all preprocessor code is styled in the \
         preprocessor style (0, the default) or only from the initial # to the end \
         of the command word(1).",
    );
    os.define_property_bool(
        "lexer.cpp.allow.dollars",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.identifiers_allow_dollars, v),
        "Set to 0 to disallow the '$' character in identifiers with the cpp lexer.",
    );
    os.define_property_bool(
        "lexer.cpp.allow.hashes",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.identifiers_allow_hashes, v),
        "Set to 1 to allow the '#' character in identifiers.",
    );
    os.define_property_bool(
        "lexer.cpp.enable.preprocessor",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.enable_preprocessor, v),
        "Set to 0 to disable recognition of preprocessor directives.",
    );
    os.define_property_bool(
        "lexer.cpp.track.preprocessor",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.track_preprocessor, v),
        "Set to 1 to interpret #if/#else/#endif to grey out code that is not active.",
    );
    os.define_property_bool(
        "lexer.cpp.update.preprocessor",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.update_preprocessor, v),
        "Set to 1 to update preprocessor definitions when #define found.",
    );
    os.define_property_bool(
        "lexer.cpp.verbatim.strings.allow.escapes",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.verbatim_strings_allow_escapes, v),
        "Set to 1 to allow verbatim strings to contain escape sequences.",
    );
    os.define_property_bool(
        "lexer.cpp.triplequoted.strings",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.triplequoted_strings, v),
        "Set to 1 to enable highlighting of triple-quoted strings.",
    );
    os.define_property_bool(
        "lexer.cpp.hashquoted.strings",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.hashquoted_strings, v),
        "Set to 1 to enable highlighting of hash-quoted strings.",
    );
    os.define_property_int(
        "lexer.cpp.backquoted.strings",
        |o: &mut OptionsCPP, v| set_option_value_int(&mut o.back_quoted_strings, v),
        "Set how to highlighting back-quoted strings. \
         0 (the default) no highlighting. \
         1 highlighted as Go raw string. \
         2 highlighted as JavaScript template literal.",
    );
    os.define_property_bool(
        "lexer.cpp.escape.sequence",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.escape_sequence, v),
        "Set to 1 to enable highlighting of escape sequences in strings",
    );
    os.define_property_bool(
        "lexer.cpp.continuation.only.in.strings",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.continuation_only_strings, v),
        "Set to 1 to only handle line continuation inside string literals",
    );
    os.define_property_string(
        "lexer.cpp.digit.separator",
        |o: &mut OptionsCPP, v| set_option_value_bytes(&mut o.digit_separator, v),
        "Set which character may separate digits in numeric literals. \
         \"'\" (the default) allows separation with single quotes. \
         \"_\" allows separation with underscores. \
         \"\" disallows separating by any character.",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.cpp.syntax.based",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding.",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_comment, v),
        "This option enables folding multi-line comments and explicit fold points when using the C++ lexer. \
         Explicit fold points allows adding extra folding by placing a //{ comment at the start and a //} \
         at the end of a section that should fold.",
    );
    os.define_property_bool(
        "fold.cpp.comment.multiline",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
        "Set this property to 0 to disable folding multi-line comments when fold.comment=1.",
    );
    os.define_property_bool(
        "fold.cpp.comment.explicit",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_comment_explicit, v),
        "Set this property to 0 to disable folding explicit fold points when fold.comment=1.",
    );
    os.define_property_string(
        "fold.cpp.explicit.start",
        |o: &mut OptionsCPP, v| set_option_value_bytes(&mut o.fold_explicit_start, v),
        "The string to use for explicit fold start points, replacing the standard //{.",
    );
    os.define_property_string(
        "fold.cpp.explicit.end",
        |o: &mut OptionsCPP, v| set_option_value_bytes(&mut o.fold_explicit_end, v),
        "The string to use for explicit fold end points, replacing the standard //}.",
    );
    os.define_property_bool(
        "fold.cpp.explicit.anywhere",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_explicit_anywhere, v),
        "Set this property to 1 to enable explicit fold points anywhere, not just in line comments.",
    );
    os.define_property_bool(
        "fold.cpp.preprocessor.at.else",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_preprocessor_at_else, v),
        "This option enables folding on a preprocessor #else or #endif line of an #if statement.",
    );
    os.define_property_bool(
        "fold.preprocessor",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_preprocessor, v),
        "This option enables folding preprocessor directives when using the C++ lexer. \
         Includes C#'s explicit #region and #endregion folding directives.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.at.else",
        |o: &mut OptionsCPP, v| set_option_value_bool(&mut o.fold_at_else, v),
        "This option enables C++ folding on a \"} else {\" line of an if statement.",
    );
    os.define_word_list_sets(&CPP_WORD_LISTS);
    os
}

const STYLE_SUBABLE: [u8; 2] = [SCE_C_IDENTIFIER as u8, SCE_C_COMMENTDOCKEYWORD as u8];

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer Cpp SCLEX_CPP SCE_C_:
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_C_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_C_COMMENT",
        tags: "comment",
        description: "Comment: /* */.",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_C_COMMENTLINE",
        tags: "comment line",
        description: "Line Comment: //.",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_C_COMMENTDOC",
        tags: "comment documentation",
        description: "Doc comment: block comments beginning with /** or /*!",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_C_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_C_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_C_STRING",
        tags: "literal string",
        description: "Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_C_CHARACTER",
        tags: "literal string character",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_C_UUID",
        tags: "literal uuid",
        description: "UUIDs (only in IDL)",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_C_PREPROCESSOR",
        tags: "preprocessor",
        description: "Preprocessor",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_C_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_C_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_C_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_C_VERBATIM",
        tags: "literal string multiline raw",
        description: "Verbatim strings for C#",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_C_REGEX",
        tags: "literal regex",
        description: "Regular expressions for JavaScript",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_C_COMMENTLINEDOC",
        tags: "comment documentation line",
        description: "Doc Comment Line: line comments beginning with /// or //!.",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_C_WORD2",
        tags: "identifier",
        description: "Keywords2",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_C_COMMENTDOCKEYWORD",
        tags: "comment documentation keyword",
        description: "Comment keyword",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_C_COMMENTDOCKEYWORDERROR",
        tags: "error comment documentation keyword",
        description: "Comment keyword error",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_C_GLOBALCLASS",
        tags: "identifier",
        description: "Global class",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_C_STRINGRAW",
        tags: "literal string multiline raw",
        description: "Raw strings for C++0x",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_C_TRIPLEVERBATIM",
        tags: "literal string multiline raw",
        description: "Triple-quoted strings for Vala",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_C_HASHQUOTEDSTRING",
        tags: "literal string",
        description: "Hash-quoted strings for Pike",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_C_PREPROCESSORCOMMENT",
        tags: "comment preprocessor",
        description: "Preprocessor stream comment",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_C_PREPROCESSORCOMMENTDOC",
        tags: "comment preprocessor documentation",
        description: "Preprocessor stream doc comment",
    },
    crate::character_category::LexicalClass {
        value: 25,
        name: "SCE_C_USERLITERAL",
        tags: "literal",
        description: "User defined literals",
    },
    crate::character_category::LexicalClass {
        value: 26,
        name: "SCE_C_TASKMARKER",
        tags: "comment taskmarker",
        description: "Task Marker",
    },
    crate::character_category::LexicalClass {
        value: 27,
        name: "SCE_C_ESCAPESEQUENCE",
        tags: "literal string escapesequence",
        description: "Escape sequence",
    },
];

const SIZE_LEXICAL_CLASSES: i32 = LEXICAL_CLASSES.len() as i32;

/// A macro symbol value from keyword definitions or #define lines
/// (`SymbolValue`).
#[derive(Debug, Clone, Default)]
struct SymbolValue {
    value: String,
    arguments: String,
}

impl SymbolValue {
    fn new(value: &str, arguments: &str) -> Self {
        Self {
            value: value.to_string(),
            arguments: arguments.to_string(),
        }
    }

    fn is_macro(&self) -> bool {
        !self.arguments.is_empty()
    }
}

type SymbolTable = BTreeMap<String, SymbolValue>;

/// The C++ lexer (`LexerCPP`).
pub struct LexerCPP {
    case_sensitive: bool,
    set_word: CharacterSet,
    set_negation_op: CharacterSet,
    set_add_op: CharacterSet,
    set_mult_op: CharacterSet,
    set_rel_op: CharacterSet,
    set_logical_op: CharacterSet,
    vlls: PPStates,
    pp_define_history: Vec<PPDefinition>,
    interpolating_at_eol: BTreeMap<isize, Vec<InterpolatingState>>,
    keywords: WordList,
    keywords2: WordList,
    keywords3: WordList,
    keywords4: WordList,
    pp_definitions: WordList,
    marker_list: WordList,
    preprocessor_definitions_start: SymbolTable,
    options: OptionsCPP,
    option_set: OptionSet<OptionsCPP>,
    escape_seq: EscapeSequence,
    raw_string_terminators: SparseState<String>,
    sub_styles: SubStyles,
    /// Behavioural mode (roadmap Phase 3); see `docs/compatibility.md`.
    mode: crate::lexer_module::Mode,
    /// Property names set in refined mode that this lexer does not know
    /// (strict diagnostics; the reference silently accepts unknown
    /// names).
    unknown_properties: Vec<String>,
}

impl LexerCPP {
    /// Create a lexer; `case_sensitive` false produces the `cppnocase`
    /// variant.
    #[must_use]
    pub fn new(case_sensitive: bool) -> Self {
        Self {
            case_sensitive,
            set_word: CharacterSet::new(SetBase::AlphaNum, "._", true),
            set_negation_op: CharacterSet::from_str("!"),
            set_add_op: CharacterSet::from_str("+-"),
            set_mult_op: CharacterSet::from_str("*/%"),
            set_rel_op: CharacterSet::from_str("=!<>"),
            set_logical_op: CharacterSet::from_str("|&"),
            vlls: PPStates::default(),
            pp_define_history: Vec::new(),
            interpolating_at_eol: BTreeMap::new(),
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            keywords3: WordList::new(false),
            keywords4: WordList::new(false),
            pp_definitions: WordList::new(false),
            marker_list: WordList::new(false),
            preprocessor_definitions_start: BTreeMap::new(),
            options: OptionsCPP::new(),
            option_set: make_option_set(),
            escape_seq: EscapeSequence::new(),
            raw_string_terminators: SparseState::new(-1),
            sub_styles: SubStyles::new(
                &[i32::from(STYLE_SUBABLE[0]), i32::from(STYLE_SUBABLE[1])],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                INACTIVE_FLAG,
            ),
            mode: crate::lexer_module::Mode::Classic,
            unknown_properties: Vec::new(),
        }
    }

    fn mask_active(style: i32) -> i32 {
        style & !INACTIVE_FLAG
    }

    /// Refined-mode name of a style at or above the lexical-class range:
    /// inactive base styles and sub-styles are named after their base
    /// style, with the `inactive ` prefix when the inactive flag is set
    /// — the same convention `tags_of_style` already applies. Returns
    /// `None` when the style number resolves to no base style.
    fn refined_style_base_name(&self, style: i32) -> Option<String> {
        let inactive = style & INACTIVE_FLAG;
        let active = Self::mask_active(style);
        let style_main = if active < SIZE_LEXICAL_CLASSES {
            active
        } else {
            // A sub-style: resolve to the base style it extends.
            let base = self.sub_styles.base_style(active);
            if base == active {
                return None; // not a sub-style either: unmapped
            }
            base
        };
        if !(0..SIZE_LEXICAL_CLASSES).contains(&style_main) {
            return None;
        }
        let name = LEXICAL_CLASSES[style_main as usize].name;
        Some(if inactive != 0 {
            format!("inactive {name}")
        } else {
            name.to_string()
        })
    }

    fn set_word_start(&self) -> CharacterSet {
        let mut set = CharacterSet::new(SetBase::Alpha, "_", true);
        if self.options.identifiers_allow_dollars {
            set.add(i32::from(b'$'));
        }
        if self.options.identifiers_allow_hashes {
            set.add(i32::from(b'#'));
        }
        set
    }

    fn evaluate_tokens(&self, tokens: &mut Vec<String>, preprocessor_definitions: &SymbolTable) {
        // Remove whitespace tokens
        tokens.retain(|t| !only_space_or_tab(t.as_bytes()));

        // Evaluate defined statements to either 0 or 1
        let mut i = 0usize;
        while i + 1 < tokens.len() {
            if tokens[i] == "defined" {
                let mut val = "0";
                if tokens[i + 1] == "(" {
                    if (i + 2 < tokens.len()) && (tokens[i + 2] == ")") {
                        // defined()
                        tokens.drain(i + 1..i + 3);
                    } else if (i + 3 < tokens.len()) && (tokens[i + 3] == ")") {
                        // defined(<identifier>)
                        if preprocessor_definitions.contains_key(&tokens[i + 2]) {
                            val = "1";
                        }
                        tokens.drain(i + 1..i + 4);
                    } else {
                        // Spurious '(' so erase as more likely to result in false
                        tokens.drain(i + 1..i + 2);
                    }
                } else {
                    // defined <identifier>
                    if preprocessor_definitions.contains_key(&tokens[i + 1]) {
                        val = "1";
                    }
                    tokens.drain(i + 1..i + 2);
                }
                tokens[i] = val.to_string();
            } else {
                i += 1;
            }
        }

        // Evaluate identifiers
        const MAX_ITERATIONS: usize = 100;
        let mut iterations = 0usize; // Limit number of iterations in case there is a recursive macro.
        let set_word_start = self.set_word_start();
        let mut i = 0usize;
        while i < tokens.len() && iterations < MAX_ITERATIONS {
            iterations += 1;
            let token_first = tokens[i].bytes().next().unwrap_or(0);
            if set_word_start.contains(i32::from(token_first)) {
                if let Some(symbol) = preprocessor_definitions.get(&tokens[i]) {
                    // Tokenize value
                    let mut macro_tokens = tokenize(
                        symbol.value.as_bytes(),
                        &set_word_start,
                        &self.set_rel_op,
                        &self.set_logical_op,
                    );
                    if symbol.is_macro() {
                        if (i + 1 < tokens.len()) && (tokens[i + 1] == "(") {
                            // Create map of argument name to value
                            let argument_names = string_split(&symbol.arguments, b',');
                            let mut arguments: BTreeMap<String, String> = BTreeMap::new();
                            let mut arg = 0usize;
                            let mut tok = i + 2;
                            while tok < tokens.len()
                                && arg < argument_names.len()
                                && tokens[tok] != ")"
                            {
                                if tokens[tok] != "," {
                                    if let Some(name) = argument_names.get(arg) {
                                        arguments.insert(name.clone(), tokens[tok].clone());
                                    }
                                    arg += 1;
                                }
                                tok += 1;
                            }

                            // Remove invocation
                            if tok >= tokens.len() {
                                // Incomplete invocation, possibly missing ) like MACRO( so remove it and don't insert value.
                                tokens.truncate(i);
                                continue;
                            }
                            tokens.drain(i..tok + 1);

                            // Substitute values into macro
                            macro_tokens.retain(|t| !only_space_or_tab(t.as_bytes()));

                            for macro_token in macro_tokens.iter_mut() {
                                let first = macro_token.bytes().next().unwrap_or(0);
                                if set_word_start.contains(i32::from(first)) {
                                    if let Some(value) = arguments.get(macro_token) {
                                        // TODO: Possible that value will be expression so should insert tokenized form
                                        *macro_token = value.clone();
                                    }
                                }
                            }

                            // Insert results back into tokens
                            let insert_at = i.min(tokens.len());
                            let tail = tokens.split_off(insert_at);
                            tokens.extend(macro_tokens);
                            tokens.extend(tail);
                        } else {
                            i += 1;
                        }
                    } else {
                        // Remove invocation
                        tokens.remove(i);
                        // Insert results back into tokens
                        let insert_at = i.min(tokens.len());
                        let tail = tokens.split_off(insert_at);
                        tokens.extend(macro_tokens);
                        tokens.extend(tail);
                    }
                } else {
                    // Identifier not found and value defaults to zero
                    tokens[i] = "0".to_string();
                }
            } else {
                i += 1;
            }
        }

        // Find bracketed subexpressions and recurse on them
        let mut bracket_pair = find_bracket_pair(tokens);
        while bracket_pair.it_bracket != tokens.len() {
            let mut in_bracket: Vec<String> =
                tokens[bracket_pair.it_bracket + 1..bracket_pair.it_end_bracket].to_vec();
            self.evaluate_tokens(&mut in_bracket, preprocessor_definitions);

            // The insertion is done before the removal because there were failures with the opposite approach
            let tail = tokens.split_off(bracket_pair.it_bracket);
            tokens.extend(in_bracket);
            tokens.extend(tail);

            // insert invalidated bracketPair. Use a new variable to avoid warning from Coverity.
            let pair_to_erase = find_bracket_pair(tokens);
            tokens.drain(pair_to_erase.it_bracket..pair_to_erase.it_end_bracket + 1);

            bracket_pair = find_bracket_pair(tokens);
        }

        // Evaluate logical negations
        let mut j = 0usize;
        while j + 1 < tokens.len() {
            let op_first = tokens[j].bytes().next().unwrap_or(0);
            if self.set_negation_op.contains(i32::from(op_first)) && (tokens[j] != "!=") {
                let mut is_true = atoi_cpp(&tokens[j + 1]) != 0;
                if tokens[j] == "!" {
                    is_true = !is_true;
                }
                tokens.drain(j..j + 2);
                tokens.insert(j, if is_true { "1" } else { "0" }.to_string());
            } else {
                j += 1;
            }
        }

        // Evaluate expressions in precedence order
        const PREC_MULT: i32 = 0;
        const PREC_ADD: i32 = 1;
        const PREC_RELATIVE: i32 = 2;
        const PREC_LOGICAL: i32 = 3;
        const PREC_LAST: i32 = 4;
        let mut prec = PREC_MULT;
        while prec < PREC_LAST {
            // Looking at 3 tokens at a time so end at 2 before end
            let mut k = 0usize;
            while k + 2 < tokens.len() {
                let ch_op = tokens[k + 1].bytes().next().unwrap_or(0);
                let op_matches = ((prec == PREC_MULT)
                    && self.set_mult_op.contains(i32::from(ch_op)))
                    || ((prec == PREC_ADD) && self.set_add_op.contains(i32::from(ch_op)))
                    || ((prec == PREC_RELATIVE) && self.set_rel_op.contains(i32::from(ch_op)))
                    || ((prec == PREC_LOGICAL) && self.set_logical_op.contains(i32::from(ch_op)));
                if op_matches {
                    let val_a = atoi_cpp(&tokens[k]);
                    let val_b = atoi_cpp(&tokens[k + 2]);
                    let result: i32 = if tokens[k + 1] == "+" {
                        val_a.wrapping_add(val_b)
                    } else if tokens[k + 1] == "-" {
                        val_a.wrapping_sub(val_b)
                    } else if tokens[k + 1] == "*" {
                        val_a.wrapping_mul(val_b)
                    } else if tokens[k + 1] == "/" {
                        val_a / if val_b != 0 { val_b } else { 1 }
                    } else if tokens[k + 1] == "%" {
                        val_a % if val_b != 0 { val_b } else { 1 }
                    } else if tokens[k + 1] == "<" {
                        i32::from(val_a < val_b)
                    } else if tokens[k + 1] == "<=" {
                        i32::from(val_a <= val_b)
                    } else if tokens[k + 1] == ">" {
                        i32::from(val_a > val_b)
                    } else if tokens[k + 1] == ">=" {
                        i32::from(val_a >= val_b)
                    } else if tokens[k + 1] == "==" {
                        i32::from(val_a == val_b)
                    } else if tokens[k + 1] == "!=" {
                        i32::from(val_a != val_b)
                    } else if tokens[k + 1] == "||" {
                        i32::from(val_a != 0 || val_b != 0)
                    } else if tokens[k + 1] == "&&" {
                        i32::from(val_a != 0 && val_b != 0)
                    } else {
                        0
                    };
                    tokens.drain(k..k + 3);
                    tokens.insert(k, result.to_string());
                } else {
                    k += 1;
                }
            }
            prec += 1;
        }
    }

    fn tokenize(&self, expr: &[u8]) -> Vec<String> {
        let set_word = self.set_word.clone();
        tokenize(expr, &set_word, &self.set_rel_op, &self.set_logical_op)
    }

    fn evaluate_expression(&self, expr: &[u8], preprocessor_definitions: &SymbolTable) -> bool {
        let mut tokens = self.tokenize(expr);
        self.evaluate_tokens(&mut tokens, preprocessor_definitions);

        // "0" or "" -> false else true
        let is_false = tokens.is_empty()
            || ((tokens.len() == 1) && (tokens[0].is_empty() || tokens[0] == "0"));
        !is_false
    }

    /// Rebuild the preprocessor symbol table from keyword list 4
    /// (`WordListSet` behaviour for list 4).
    fn rebuild_definitions(&mut self) {
        self.preprocessor_definitions_start.clear();
        for n_definition in 0..self.pp_definitions.len() {
            let def = parse_define(self.pp_definitions.word_at(n_definition), b"(=");
            self.preprocessor_definitions_start.insert(
                String::from_utf8_lossy(def.name).to_string(),
                SymbolValue::new(
                    std::str::from_utf8(def.value).unwrap_or(""),
                    std::str::from_utf8(def.arguments).unwrap_or(""),
                ),
            );
        }
    }
}

fn tokenize(
    expr: &[u8],
    set_word: &CharacterSet,
    set_rel_op: &CharacterSet,
    set_logical_op: &CharacterSet,
) -> Vec<String> {
    // Break into tokens
    let mut tokens: Vec<String> = Vec::new();
    let mut cp = 0usize;
    while cp < expr.len() {
        let mut word: Vec<u8> = Vec::new();
        if set_word.contains(i32::from(expr[cp])) {
            // Identifiers and numbers
            while cp < expr.len() && set_word.contains(i32::from(expr[cp])) {
                word.push(expr[cp]);
                cp += 1;
            }
        } else if is_a_space_or_tab(i32::from(expr[cp])) {
            while cp < expr.len() && is_a_space_or_tab(i32::from(expr[cp])) {
                word.push(expr[cp]);
                cp += 1;
            }
        } else if set_rel_op.contains(i32::from(expr[cp])) {
            word.push(expr[cp]);
            cp += 1;
            if cp < expr.len() && set_rel_op.contains(i32::from(expr[cp])) {
                word.push(expr[cp]);
                cp += 1;
            }
        } else if set_logical_op.contains(i32::from(expr[cp])) {
            word.push(expr[cp]);
            cp += 1;
            if cp < expr.len() && set_logical_op.contains(i32::from(expr[cp])) {
                word.push(expr[cp]);
                cp += 1;
            }
        } else {
            // Should handle strings, characters, and comments here
            word.push(expr[cp]);
            cp += 1;
        }
        tokens.push(String::from_utf8_lossy(&word).to_string());
    }
    tokens
}

/// C `atoi` over a token (see `prop_set::atoi`).
fn atoi_cpp(token: &str) -> i32 {
    crate::prop_set::atoi(token.as_bytes())
}

impl Lexer5 for LexerCPP {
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
            if key == "lexer.cpp.allow.dollars" || key == "lexer.cpp.allow.hashes" {
                let mut set_word = CharacterSet::new(SetBase::AlphaNum, "._", true);
                if self.options.identifiers_allow_dollars {
                    set_word.add(i32::from(b'$'));
                }
                if self.options.identifiers_allow_hashes {
                    set_word.add(i32::from(b'#'));
                }
                self.set_word = set_word;
            }
            0
        } else {
            // Refined mode reports unknown property names through the
            // diagnostics surface instead of silently accepting them
            // (classic keeps the reference's silent behaviour).
            if self.mode == crate::lexer_module::Mode::Refined {
                self.unknown_properties.push(key.to_string());
            }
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
            4 => Some(&mut self.pp_definitions),
            5 => Some(&mut self.marker_list),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
                first_modification = 0;
                if n == 4 {
                    // Rebuild preprocessorDefinitions
                    self.rebuild_definitions();
                }
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let transform_lower = !self.case_sensitive;

        let set_ok_before_re = CharacterSet::from_str("([{=,:;!%^&*|?~+-> ");
        let set_could_be_post_op = CharacterSet::from_str("+-");

        let set_doxygen = CharacterSet::new(SetBase::Alpha, "$@\\&<>#{}[]", false);

        let set_word_start = self.set_word_start();

        let set_invalid_raw_first = CharacterSet::from_str(" )\\\t\x0b\x0c\n");

        let digit_sep = if self.options.digit_separator.is_empty() {
            0u8
        } else {
            self.options.digit_separator[0]
        };
        // Refined mode: the reference's digit-separator default (`'`)
        // stays — refined Go hosts use the `go` alias, which applies
        // `lexer.cpp.digit.separator = "_"` through the ordinary,
        // observable property path (ledger L5).

        let mut ch_prev_non_white = i32::from(b' ');
        let mut visible_chars = 0;
        let mut last_word_was_uuid = false;
        let mut style_before_dc_keyword = SCE_C_DEFAULT;
        let mut style_before_task_marker = SCE_C_DEFAULT;
        let mut continuation_line = false;
        let mut is_include_preprocessor = false;
        let mut is_string_in_preprocessor = false;
        let mut inside_regex_character_class = false; // inside regex character class []
        let mut seen_doc_key_brace = false;

        let mut interpolating_stack: Vec<InterpolatingState> = Vec::new();

        let mut line_current = styler.get_line(start_pos as isize);
        if self.options.back_quoted_strings == 2 {
            // code copied from LexPython
            if let Some(stack) = self.interpolating_at_eol.get(&(line_current - 1)) {
                interpolating_stack = stack.clone();
            }
            let split_key = self
                .interpolating_at_eol
                .range(line_current..)
                .next()
                .map(|(k, _)| *k);
            if let Some(key) = split_key {
                let _ = self.interpolating_at_eol.split_off(&key);
            }
        }

        if in_list_i32(
            Self::mask_active(init_style),
            &[SCE_C_PREPROCESSOR, SCE_C_COMMENTLINE, SCE_C_COMMENTLINEDOC],
        ) {
            // Set continuationLine if last character of previous line is '\'
            if line_current > 0 {
                let last_of_line_previous = styler.line_end(line_current - 1) - 1;
                if last_of_line_previous >= 0 {
                    if styler.safe_get_char_at(last_of_line_previous, b'\0') == b'\\' {
                        if !self.options.continuation_only_strings
                            || is_string_style(styler.style_at(last_of_line_previous) as i32)
                        {
                            continuation_line = true;
                        }
                    }
                }
            }
        }

        // look back to set chPrevNonWhite properly for better regex colouring
        if start_pos > 0 {
            let mut back = start_pos as isize;
            let mut style = 0;
            loop {
                back -= 1;
                if back <= 0 {
                    break;
                }
                style = Self::mask_active(styler.style_at(back) as i32);
                if !is_space_equiv(style) {
                    break;
                }
            }
            if in_list_i32(
                style,
                &[
                    SCE_C_OPERATOR,
                    SCE_C_NUMBER,
                    SCE_C_IDENTIFIER,
                    SCE_C_WORD,
                    SCE_C_WORD2,
                ],
            ) {
                ch_prev_non_white = i32::from(styler.safe_get_char_at(back, b'\0'));
            }
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut preproc = self.vlls.for_line(line_current);

        let mut definitions_changed = false;

        // Truncate ppDefineHistory before current line

        if !self.options.update_preprocessor {
            self.pp_define_history.clear();
        }

        let invalid_index = self
            .pp_define_history
            .iter()
            .position(|p| p.line >= line_current);
        if let Some(index) = invalid_index {
            self.pp_define_history.truncate(index);
            definitions_changed = true;
        }

        let mut preprocessor_definitions = self.preprocessor_definitions_start.clone();
        for pp_def in &self.pp_define_history {
            if pp_def.is_undef {
                preprocessor_definitions.remove(&pp_def.key);
            } else {
                preprocessor_definitions.insert(
                    pp_def.key.clone(),
                    SymbolValue::new(&pp_def.value, &pp_def.arguments),
                );
            }
        }

        let mut raw_string_terminator = self
            .raw_string_terminators
            .value_at(line_current - 1)
            .clone();
        let mut raw_st_new = SparseState::new(line_current);

        let activity_set_initial = preproc.active_state();
        let mut activity_set = activity_set_initial;

        let classifier_identifiers_base = i32::from(STYLE_SUBABLE[0]);
        let classifier_doc_keywords_base = i32::from(STYLE_SUBABLE[1]);

        let mut line_end_next = sc.styler.line_end(line_current);

        if sc.current_pos == 0 && sc.matches2(b'#', b'!') {
            // Shell Shebang at beginning of file
            sc.set_state(SCE_C_COMMENTLINE);
            sc.forward();
        }

        while sc.more() {
            if sc.at_line_start {
                // Using MaskActive() is not needed in the following statement.
                // Inside inactive preprocessor declaration, state will be reset anyway at the end of this block.
                if (sc.state == SCE_C_STRING) || (sc.state == SCE_C_CHARACTER) {
                    // Prevent SCE_C_STRINGEOL from leaking back to previous line which
                    // ends with a line continuation by locking in the state up to this position.
                    let state = sc.state;
                    sc.set_state(state);
                }
                if (Self::mask_active(sc.state) == SCE_C_PREPROCESSOR) && (!continuation_line) {
                    sc.set_state(SCE_C_DEFAULT | activity_set);
                }
                // Reset states to beginning of colourise so no surprises
                // if different sets of lines lexed.
                visible_chars = 0;
                last_word_was_uuid = false;
                is_include_preprocessor = false;
                inside_regex_character_class = false;
                if preproc.is_inactive() {
                    activity_set = INACTIVE_FLAG;
                    let state = sc.state;
                    sc.set_state(state | activity_set);
                }
            }

            if sc.at_line_end {
                line_current += 1;
                line_end_next = sc.styler.line_end(line_current);
                self.vlls.add(line_current, preproc.clone());
                if !raw_string_terminator.is_empty() {
                    raw_st_new.set(line_current - 1, raw_string_terminator.clone());
                }
                if !interpolating_stack.is_empty() {
                    self.interpolating_at_eol
                        .insert(sc.current_line, interpolating_stack.clone());
                }
            }

            // Handle line continuation generically.
            if (sc.ch == i32::from(b'\\')) && ((sc.current_pos as isize + 1) >= line_end_next) {
                if !self.options.continuation_only_strings || is_string_style(sc.state) {
                    // Handle line continuation when option disabled or inside string literals
                    // For C++, all \ at line end are continuations but,
                    // for JavaScript, \ is only a continuation inside string literals.
                    line_current += 1;
                    line_end_next = sc.styler.line_end(line_current);
                    self.vlls.add(line_current, preproc.clone());
                    if !raw_string_terminator.is_empty() {
                        raw_st_new.set(line_current - 1, raw_string_terminator.clone());
                    }
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        // Even in UTF-8, \r and \n are separate
                        sc.forward();
                    }
                    continuation_line = true;
                    sc.forward();
                    continue;
                }
            }

            let at_line_end_before_switch = sc.at_line_end;

            // Determine if the current state should terminate.
            let masked_state = Self::mask_active(sc.state);
            match masked_state {
                SCE_C_OPERATOR => {
                    sc.set_state(SCE_C_DEFAULT | activity_set);
                }
                SCE_C_NUMBER => {
                    // We accept almost anything because of hex. and number suffixes
                    if sc.ch == i32::from(b'_') && digit_sep != b'_' {
                        sc.change_state(SCE_C_USERLITERAL | activity_set);
                    } else if !((self.set_word.contains(sc.ch) && sc.ch != i32::from(b'_'))
                        || (sc.ch == i32::from(digit_sep))
                        || (in_list_i32(
                            sc.ch_prev,
                            &[
                                i32::from(b'e'),
                                i32::from(b'E'),
                                i32::from(b'p'),
                                i32::from(b'P'),
                            ],
                        ) && in_list_i32(sc.ch, &[i32::from(b'+'), i32::from(b'-')])))
                    {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    }
                }
                SCE_C_USERLITERAL => {
                    if !self.set_word.contains(sc.ch) {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    }
                }
                SCE_C_IDENTIFIER => {
                    if sc.at_line_start
                        || sc.at_line_end
                        || !self.set_word.contains(sc.ch)
                        || (sc.ch == i32::from(b'.'))
                    {
                        let transform = if transform_lower {
                            crate::style_context::Transform::Lower
                        } else {
                            crate::style_context::Transform::None
                        };
                        let current_text_bytes = sc.get_current_string(transform);
                        let current_text = String::from_utf8_lossy(&current_text_bytes).to_string();
                        if self.keywords.in_list(current_text.as_bytes()) {
                            last_word_was_uuid = current_text == "uuid";
                            sc.change_state(SCE_C_WORD | activity_set);
                        } else if self.keywords2.in_list(current_text.as_bytes()) {
                            sc.change_state(SCE_C_WORD2 | activity_set);
                        } else if self.keywords4.in_list(current_text.as_bytes()) {
                            sc.change_state(SCE_C_GLOBALCLASS | activity_set);
                        } else {
                            let sub_style = self
                                .sub_styles
                                .classifier(classifier_identifiers_base)
                                .value_for(&current_text_bytes);
                            if sub_style >= 0 {
                                sc.change_state(sub_style | activity_set);
                            }
                        }
                        let literal_string = sc.ch == i32::from(b'"');
                        if literal_string || sc.ch == i32::from(b'\'') {
                            let mut s: &[u8] = &current_text_bytes;
                            let mut len_s = s.len();
                            let raw = literal_string
                                && sc.ch_prev == i32::from(b'R')
                                && !set_invalid_raw_first.contains(sc.ch_next);
                            if raw {
                                s = &s[..s.len().saturating_sub(1)];
                                len_s -= 1;
                            }
                            let valid = (len_s == 0)
                                || ((len_s == 1)
                                    && ((s[0] == b'L') || (s[0] == b'u') || (s[0] == b'U')))
                                || ((len_s == 2)
                                    && literal_string
                                    && (s[0] == b'u')
                                    && (s[1] == b'8'));
                            if valid {
                                if literal_string {
                                    if raw {
                                        // Set the style of the string prefix to SCE_C_STRINGRAW but then change to
                                        // SCE_C_DEFAULT as that allows the raw string start code to run.
                                        sc.change_state(SCE_C_STRINGRAW | activity_set);
                                        sc.set_state(SCE_C_DEFAULT | activity_set);
                                    } else {
                                        sc.change_state(SCE_C_STRING | activity_set);
                                    }
                                } else {
                                    sc.change_state(SCE_C_CHARACTER | activity_set);
                                }
                            } else {
                                sc.set_state(SCE_C_DEFAULT | activity_set);
                            }
                        } else {
                            sc.set_state(SCE_C_DEFAULT | activity_set);
                        }
                    }
                }
                SCE_C_PREPROCESSOR => {
                    if self.options.styling_within_preprocessor {
                        if is_a_space(sc.ch) || (sc.ch == i32::from(b'(')) {
                            sc.set_state(SCE_C_DEFAULT | activity_set);
                        }
                    } else if is_string_in_preprocessor
                        && (sc.matches(b">") || sc.matches(b"\"") || sc.at_line_end)
                    {
                        is_string_in_preprocessor = false;
                    } else if !is_string_in_preprocessor {
                        if (is_include_preprocessor && sc.matches(b"<")) || sc.matches(b"\"") {
                            is_string_in_preprocessor = true;
                        } else if sc.matches2(b'/', b'*') {
                            if sc.matches(b"/**") || sc.matches(b"/*!") {
                                sc.set_state(SCE_C_PREPROCESSORCOMMENTDOC | activity_set);
                            } else {
                                sc.set_state(SCE_C_PREPROCESSORCOMMENT | activity_set);
                            }
                            sc.forward(); // Eat the *
                        } else if sc.matches2(b'/', b'/') {
                            sc.set_state(SCE_C_DEFAULT | activity_set);
                        }
                    }
                }
                SCE_C_PREPROCESSORCOMMENT | SCE_C_PREPROCESSORCOMMENTDOC => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_C_PREPROCESSOR | activity_set);
                        continue; // Without advancing in case of '\'.
                    }
                }
                SCE_C_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                    } else {
                        style_before_task_marker = SCE_C_COMMENT;
                        highlight_task_marker(
                            &mut sc,
                            activity_set,
                            &self.marker_list,
                            self.case_sensitive,
                        );
                    }
                }
                SCE_C_COMMENTDOC => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev) || sc.ch_prev == i32::from(b'*'))
                            && (!is_a_space(sc.ch_next))
                        {
                            style_before_dc_keyword = SCE_C_COMMENTDOC;
                            sc.set_state(SCE_C_COMMENTDOCKEYWORD | activity_set);
                        }
                    } else if (sc.ch == i32::from(b'<')
                        && !(is_a_space(sc.ch_next) || sc.ch_next == i32::from(b'/')))
                        || (sc.ch == i32::from(b'/') && sc.ch_prev == i32::from(b'<'))
                    {
                        // XML comment style
                        style_before_dc_keyword = SCE_C_COMMENTDOC;
                        sc.forward_set_state(SCE_C_COMMENTDOCKEYWORD | activity_set);
                    }
                }
                SCE_C_COMMENTLINE => {
                    if sc.at_line_start && !continuation_line {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    } else {
                        style_before_task_marker = SCE_C_COMMENTLINE;
                        highlight_task_marker(
                            &mut sc,
                            activity_set,
                            &self.marker_list,
                            self.case_sensitive,
                        );
                    }
                }
                SCE_C_COMMENTLINEDOC => {
                    if sc.at_line_start && !continuation_line {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    } else if sc.ch == i32::from(b'@') || sc.ch == i32::from(b'\\') {
                        // JavaDoc and Doxygen support
                        // Verify that we have the conditions to mark a comment-doc-keyword
                        if (is_a_space(sc.ch_prev)
                            || sc.ch_prev == i32::from(b'/')
                            || sc.ch_prev == i32::from(b'!'))
                            && (!is_a_space(sc.ch_next))
                        {
                            style_before_dc_keyword = SCE_C_COMMENTLINEDOC;
                            sc.set_state(SCE_C_COMMENTDOCKEYWORD | activity_set);
                        }
                    } else if (sc.ch == i32::from(b'<') && sc.ch_next != i32::from(b'/'))
                        || (sc.ch == i32::from(b'/') && sc.ch_prev == i32::from(b'<'))
                    {
                        // XML comment style
                        style_before_dc_keyword = SCE_C_COMMENTLINEDOC;
                        sc.forward_set_state(SCE_C_COMMENTDOCKEYWORD | activity_set);
                    }
                }
                SCE_C_COMMENTDOCKEYWORD => {
                    if (style_before_dc_keyword == SCE_C_COMMENTDOC) && sc.matches2(b'*', b'/') {
                        sc.change_state(SCE_C_COMMENTDOCKEYWORDERROR);
                        sc.forward();
                        sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                        seen_doc_key_brace = false;
                    } else if sc.ch == i32::from(b'[') || sc.ch == i32::from(b'{') {
                        seen_doc_key_brace = true;
                    } else if !set_doxygen.contains(sc.ch)
                        && !(seen_doc_key_brace
                            && in_list_i32(sc.ch, &[i32::from(b','), i32::from(b'.')]))
                    {
                        if !(is_a_space(sc.ch) || (sc.ch == 0)) {
                            sc.change_state(SCE_C_COMMENTDOCKEYWORDERROR | activity_set);
                        } else {
                            let transform = if transform_lower {
                                crate::style_context::Transform::Lower
                            } else {
                                crate::style_context::Transform::None
                            };
                            let current_text_bytes = sc.get_current_string(transform);
                            debug_assert!(!current_text_bytes.is_empty());
                            let current_text =
                                String::from_utf8_lossy(&current_text_bytes).to_string();
                            // The reference drops the first byte of the current
                            // text (the doxygen marker character).
                            let current_suffix = if current_text_bytes.len() > 1 {
                                String::from_utf8_lossy(&current_text_bytes[1..]).to_string()
                            } else {
                                String::new()
                            };
                            if !self.keywords3.in_list(current_suffix.as_bytes())
                                && !self.keywords3.in_list(current_text.as_bytes())
                            {
                                let sub_style_cdkw = self
                                    .sub_styles
                                    .classifier(classifier_doc_keywords_base)
                                    .value_for(current_suffix.as_bytes());
                                if sub_style_cdkw >= 0 {
                                    sc.change_state(sub_style_cdkw | activity_set);
                                } else {
                                    sc.change_state(SCE_C_COMMENTDOCKEYWORDERROR | activity_set);
                                }
                            }
                        }
                        sc.set_state(style_before_dc_keyword | activity_set);
                        seen_doc_key_brace = false;
                    } else if sc.ch == i32::from(b'>') {
                        let transform = if transform_lower {
                            crate::style_context::Transform::Lower
                        } else {
                            crate::style_context::Transform::None
                        };
                        let current_text_bytes = sc.get_current_string(transform);
                        let current_text = String::from_utf8_lossy(&current_text_bytes).to_string();
                        if !self.keywords3.in_list(current_text.as_bytes()) {
                            let suffix = if current_text.len() > 1 {
                                String::from_utf8_lossy(&current_text_bytes[1..]).to_string()
                            } else {
                                String::new()
                            };
                            let sub_style_cdkw = self
                                .sub_styles
                                .classifier(classifier_doc_keywords_base)
                                .value_for(suffix.as_bytes());
                            if sub_style_cdkw >= 0 {
                                sc.change_state(sub_style_cdkw | activity_set);
                            } else {
                                sc.change_state(SCE_C_COMMENTDOCKEYWORDERROR | activity_set);
                            }
                        }
                        sc.set_state(style_before_dc_keyword | activity_set);
                        seen_doc_key_brace = false;
                    }
                }
                SCE_C_STRING => {
                    if sc.at_line_end {
                        sc.change_state(SCE_C_STRINGEOL | activity_set);
                    } else if is_include_preprocessor {
                        if sc.ch == i32::from(b'>') {
                            sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                            is_include_preprocessor = false;
                        }
                    } else if sc.ch == i32::from(b'\\') {
                        if self.options.escape_sequence {
                            self.escape_seq.reset_escape_state(sc.state, sc.ch_next);
                            sc.set_state(SCE_C_ESCAPESEQUENCE | activity_set);
                        }
                        sc.forward(); // Skip all characters after the backslash
                    } else if sc.ch == i32::from(b'"') {
                        if sc.ch_next == i32::from(b'_') && digit_sep != b'_' {
                            sc.change_state(SCE_C_USERLITERAL | activity_set);
                        } else {
                            sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                        }
                    }
                }
                SCE_C_ESCAPESEQUENCE => {
                    self.escape_seq.consume_digit();
                    if self.escape_seq.at_escape_end(sc.ch) {
                        let outer = self.escape_seq.outer_state;
                        sc.set_state(outer);
                        continue;
                    }
                }
                SCE_C_HASHQUOTEDSTRING => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                    }
                }
                SCE_C_STRINGRAW => {
                    let terminator: Vec<u8> = raw_string_terminator.bytes().collect();
                    if sc.matches(&terminator) {
                        for _ in 0..terminator.len() {
                            sc.forward();
                        }
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                        if interpolating_stack.is_empty() {
                            raw_string_terminator.clear();
                        }
                    } else if self.options.back_quoted_strings == 2 {
                        if sc.ch == i32::from(b'\\') {
                            if self.options.escape_sequence {
                                self.escape_seq.reset_escape_state(sc.state, sc.ch_next);
                                sc.set_state(SCE_C_ESCAPESEQUENCE | activity_set);
                            }
                            sc.forward(); // Skip all characters after the backslash
                        } else if sc.matches2(b'$', b'{') {
                            interpolating_stack.push(InterpolatingState {
                                state: sc.state,
                                brace_count: 1,
                            });
                            sc.set_state(SCE_C_OPERATOR | activity_set);
                            sc.forward();
                        }
                    }
                }
                SCE_C_CHARACTER => {
                    if sc.at_line_end {
                        sc.change_state(SCE_C_STRINGEOL | activity_set);
                    } else if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        if sc.ch_next == i32::from(b'_') && digit_sep != b'_' {
                            sc.change_state(SCE_C_USERLITERAL | activity_set);
                        } else {
                            sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                        }
                    }
                }
                SCE_C_REGEX => {
                    if sc.at_line_start {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    } else if !inside_regex_character_class && sc.ch == i32::from(b'/') {
                        sc.forward();
                        while is_lower_case(sc.ch) {
                            sc.forward(); // gobble regex flags
                        }
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    } else if sc.ch == i32::from(b'\\')
                        && ((sc.current_pos as isize + 1) < line_end_next)
                    {
                        // Gobble up the escaped character
                        sc.forward();
                    } else if sc.ch == i32::from(b'[') {
                        inside_regex_character_class = true;
                    } else if sc.ch == i32::from(b']') {
                        inside_regex_character_class = false;
                    }
                }
                SCE_C_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    }
                }
                SCE_C_VERBATIM => {
                    if self.options.verbatim_strings_allow_escapes && (sc.ch == i32::from(b'\\')) {
                        sc.forward(); // Skip all characters after the backslash
                    } else if sc.ch == i32::from(b'"') {
                        if sc.ch_next == i32::from(b'"') {
                            sc.forward();
                        } else {
                            sc.forward_set_state(SCE_C_DEFAULT | activity_set);
                        }
                    }
                }
                SCE_C_TRIPLEVERBATIM => {
                    if sc.matches(b"\"\"\"") {
                        while sc.matches_char(b'"') {
                            sc.forward();
                        }
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    }
                }
                SCE_C_UUID => {
                    if sc.at_line_end || sc.ch == i32::from(b')') {
                        sc.set_state(SCE_C_DEFAULT | activity_set);
                    }
                }
                SCE_C_TASKMARKER => {
                    if is_operator_or_space(sc.ch) {
                        sc.set_state(style_before_task_marker | activity_set);
                        style_before_task_marker = SCE_C_DEFAULT;
                    }
                }
                _ => {}
            }

            if sc.at_line_end && !at_line_end_before_switch {
                // State exit processing consumed characters up to end of line.
                line_current += 1;
                line_end_next = sc.styler.line_end(line_current);
                self.vlls.add(line_current, preproc.clone());
            }

            let at_line_end_before_state_entry = sc.at_line_end;

            // Determine if a new state should be entered.
            if Self::mask_active(sc.state) == SCE_C_DEFAULT {
                if sc.matches2(b'@', b'"') {
                    sc.set_state(SCE_C_VERBATIM | activity_set);
                    sc.forward();
                } else if self.options.triplequoted_strings && sc.matches(b"\"\"\"") {
                    sc.set_state(SCE_C_TRIPLEVERBATIM | activity_set);
                    sc.forward_by(2);
                } else if self.options.hashquoted_strings && sc.matches2(b'#', b'"') {
                    sc.set_state(SCE_C_HASHQUOTEDSTRING | activity_set);
                    sc.forward();
                } else if (self.options.back_quoted_strings != 0) && sc.matches_char(b'`') {
                    sc.set_state(SCE_C_STRINGRAW | activity_set);
                    raw_string_terminator = "`".to_string();
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    if last_word_was_uuid {
                        sc.set_state(SCE_C_UUID | activity_set);
                        last_word_was_uuid = false;
                    } else {
                        sc.set_state(SCE_C_NUMBER | activity_set);
                    }
                } else if !sc.at_line_end
                    && (set_word_start.contains(sc.ch) || (sc.ch == i32::from(b'@')))
                {
                    if last_word_was_uuid {
                        sc.set_state(SCE_C_UUID | activity_set);
                        last_word_was_uuid = false;
                    } else {
                        sc.set_state(SCE_C_IDENTIFIER | activity_set);
                    }
                } else if sc.matches2(b'/', b'*') {
                    if sc.matches(b"/**") || sc.matches(b"/*!") {
                        // Support of Qt/Doxygen doc. style
                        sc.set_state(SCE_C_COMMENTDOC | activity_set);
                    } else {
                        sc.set_state(SCE_C_COMMENT | activity_set);
                    }
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.matches2(b'/', b'/') {
                    if (sc.matches(b"///") && !sc.matches(b"////")) || sc.matches(b"//!") {
                        // Support of Qt/Doxygen doc. style
                        sc.set_state(SCE_C_COMMENTLINEDOC | activity_set);
                    } else {
                        sc.set_state(SCE_C_COMMENTLINE | activity_set);
                    }
                } else if sc.ch == i32::from(b'/')
                    && (set_ok_before_re.contains(ch_prev_non_white) || {
                        let current_pos = sc.current_pos;
                        follows_return_keyword(current_pos, &mut sc.styler)
                    })
                    && (!set_could_be_post_op.contains(ch_prev_non_white) || {
                        let current_pos = sc.current_pos;
                        !follows_postfix_operator(current_pos, &mut sc.styler)
                    })
                    && {
                        let line_end = sc.line_end;
                        let current_pos = sc.current_pos;
                        check_regex_closed(line_end, current_pos, &mut sc.styler)
                    }
                {
                    sc.set_state(SCE_C_REGEX | activity_set); // JavaScript's RegEx
                    inside_regex_character_class = false;
                } else if sc.ch == i32::from(b'"') {
                    if sc.ch_prev == i32::from(b'R') {
                        sc.styler.flush();
                        let style_before = Self::mask_active(
                            sc.styler.style_at(sc.current_pos as isize - 1) as i32,
                        );
                        if style_before == SCE_C_STRINGRAW {
                            sc.set_state(SCE_C_STRINGRAW | activity_set);
                            raw_string_terminator = ")".to_string();
                            let mut term_pos = sc.current_pos as isize + 1;
                            loop {
                                let ch_terminator = sc.styler.safe_get_char_at(term_pos, b'(');
                                if ch_terminator == b'(' {
                                    break;
                                }
                                raw_string_terminator.push(ch_terminator as char);
                                term_pos += 1;
                            }
                            raw_string_terminator.push('"');
                        } else {
                            sc.set_state(SCE_C_STRING | activity_set);
                        }
                    } else {
                        sc.set_state(SCE_C_STRING | activity_set);
                    }
                    is_include_preprocessor = false; // ensure that '>' won't end the string
                } else if is_include_preprocessor && sc.ch == i32::from(b'<') {
                    sc.set_state(SCE_C_STRING | activity_set);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_C_CHARACTER | activity_set);
                } else if sc.ch == i32::from(b'#')
                    && visible_chars == 0
                    && self.options.enable_preprocessor
                {
                    // Preprocessor commands are alone on their line
                    sc.set_state(SCE_C_PREPROCESSOR | activity_set);
                    // Skip whitespace between # and preprocessor word
                    loop {
                        sc.forward();
                        if !(sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) || !sc.more() {
                            break;
                        }
                    }
                    if sc.matches(b"include") {
                        is_include_preprocessor = true;
                    } else {
                        if self.options.track_preprocessor && is_alpha_numeric(sc.ch) {
                            // If #if is nested too deeply (>31 levels) the active/inactive appearance
                            // will stop reflecting the code.
                            if sc.matches(b"ifdef") || sc.matches(b"ifndef") {
                                let is_if_def = sc.matches(b"ifdef");
                                let start_rest = if is_if_def { 5 } else { 6 };
                                let rest_of_line = {
                                    let current_pos = sc.current_pos as isize;
                                    get_rest_of_line(
                                        &mut sc.styler,
                                        current_pos + start_rest + 1,
                                        false,
                                    )
                                };
                                let found_def = preprocessor_definitions.contains_key(
                                    &String::from_utf8_lossy(&rest_of_line).to_string(),
                                );
                                preproc.start_section(is_if_def == found_def);
                            } else if sc.matches(b"if") {
                                let rest_of_line = {
                                    let current_pos = sc.current_pos as isize;
                                    get_rest_of_line(&mut sc.styler, current_pos + 2, true)
                                };
                                let if_good = self
                                    .evaluate_expression(&rest_of_line, &preprocessor_definitions);
                                preproc.start_section(if_good);
                            } else if sc.matches(b"else") {
                                // #else is shown as active if either preceding or following section is active
                                // as that means that it contributed to the result.
                                if preproc.valid_level() {
                                    // If #else has no corresponding #if then take no action as invalid
                                    if !preproc.current_if_taken() {
                                        // Inactive, may become active if parent scope active
                                        preproc.invert_current_level();
                                        activity_set = preproc.active_state();
                                        // If following is active then show "else" as active
                                        if activity_set == 0 {
                                            sc.change_state(SCE_C_PREPROCESSOR);
                                        }
                                    } else if preproc.is_active() {
                                        // Active -> inactive
                                        preproc.invert_current_level();
                                        activity_set = preproc.active_state();
                                        // Continue to show "else" as active as it ends active section.
                                    }
                                }
                            } else if sc.matches(b"elif") {
                                // Ensure only one chosen out of #if .. #elif .. #elif .. #else .. #endif
                                // #elif is shown as active if either preceding or following section is active
                                // as that means that it contributed to the result.
                                if preproc.valid_level() {
                                    if !preproc.current_if_taken() {
                                        // Inactive, if expression true then may become active if parent scope active
                                        // Similar to #if
                                        let rest_of_line = {
                                            let current_pos = sc.current_pos as isize;
                                            get_rest_of_line(&mut sc.styler, current_pos + 4, true)
                                        };
                                        let if_good = self.evaluate_expression(
                                            &rest_of_line,
                                            &preprocessor_definitions,
                                        );
                                        if if_good {
                                            preproc.invert_current_level();
                                            activity_set = preproc.active_state();
                                            if activity_set == 0 {
                                                sc.change_state(SCE_C_PREPROCESSOR);
                                            }
                                        }
                                    } else if preproc.is_active() {
                                        // Active -> inactive
                                        preproc.invert_current_level();
                                        activity_set = preproc.active_state();
                                        // Continue to show "elif" as active as it ends active section.
                                    }
                                }
                            } else if sc.matches(b"endif") {
                                preproc.end_section();
                                activity_set = preproc.active_state();
                                sc.change_state(SCE_C_PREPROCESSOR | activity_set);
                            } else if sc.matches(b"define") {
                                if self.options.update_preprocessor && preproc.is_active() {
                                    let rest_of_line = {
                                        let current_pos = sc.current_pos as isize;
                                        get_rest_of_line(&mut sc.styler, current_pos + 6, true)
                                    };
                                    let def = parse_define(&rest_of_line, b"( \t");
                                    let name = String::from_utf8_lossy(def.name).to_string();
                                    let value = String::from_utf8_lossy(def.value).to_string();
                                    let arguments =
                                        String::from_utf8_lossy(def.arguments).to_string();
                                    preprocessor_definitions
                                        .insert(name.clone(), SymbolValue::new(&value, &arguments));
                                    self.pp_define_history.push(PPDefinition {
                                        line: line_current,
                                        key: name,
                                        value,
                                        is_undef: false,
                                        arguments,
                                    });
                                    definitions_changed = true;
                                }
                            } else if sc.matches(b"undef") {
                                if self.options.update_preprocessor && preproc.is_active() {
                                    let rest_of_line = {
                                        let current_pos = sc.current_pos as isize;
                                        get_rest_of_line(&mut sc.styler, current_pos + 5, false)
                                    };
                                    let tokens = self.tokenize(&rest_of_line);
                                    if !tokens.is_empty() {
                                        let key = tokens[0].clone();
                                        preprocessor_definitions.remove(&key);
                                        self.pp_define_history.push(PPDefinition {
                                            line: line_current,
                                            key,
                                            value: String::new(),
                                            is_undef: true,
                                            arguments: String::new(),
                                        });
                                        definitions_changed = true;
                                    }
                                }
                            }
                        }
                    }
                } else if isoperator(sc.ch) {
                    sc.set_state(SCE_C_OPERATOR | activity_set);
                    if !interpolating_stack.is_empty()
                        && in_list_i32(sc.ch, &[i32::from(b'{'), i32::from(b'}')])
                    {
                        let current_brace_count =
                            interpolating_stack.last().expect("checked").brace_count;
                        if sc.ch == i32::from(b'{') {
                            interpolating_stack.last_mut().expect("checked").brace_count += 1;
                        } else {
                            interpolating_stack.last_mut().expect("checked").brace_count -= 1;
                            if current_brace_count - 1 == 0 {
                                let state = interpolating_stack.last().expect("checked").state;
                                sc.forward_set_state(state);
                                interpolating_stack.pop();
                                continue;
                            }
                        }
                    }
                }
            }

            if sc.at_line_end && !at_line_end_before_state_entry {
                // State entry processing consumed characters up to end of line.
                line_current += 1;
                line_end_next = sc.styler.line_end(line_current);
                self.vlls.add(line_current, preproc.clone());
            }

            if !is_a_space(sc.ch) && !is_space_equiv(Self::mask_active(sc.state)) {
                ch_prev_non_white = sc.ch;
                visible_chars += 1;
            }
            continuation_line = false;
            sc.forward();
        }
        let raw_strings_changed = self.raw_string_terminators.merge(&raw_st_new, line_current);
        if definitions_changed || raw_strings_changed {
            sc.styler
                .change_lexer_state(start_pos as isize, start_pos as isize + length);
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
        let mut in_line_comment = false;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = fold_level_start(styler.level_at(line_current - 1));
        }
        let mut line_start_next = styler.line_start(line_current + 1);
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as isize);
        let mut style_next = Self::mask_active(styler.style_at(start_pos as isize) as i32);
        let mut style = Self::mask_active(init_style);
        let user_defined_fold_markers = !self.options.fold_explicit_start.is_empty()
            && !self.options.fold_explicit_end.is_empty();
        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            let style_prev = style;
            style = style_next;
            style_next = Self::mask_active(styler.style_at(i + 1) as i32);
            let at_eol = i == line_start_next - 1;
            if (style == SCE_C_COMMENTLINE) || (style == SCE_C_COMMENTLINEDOC) {
                in_line_comment = true;
            }
            if self.options.fold_comment
                && self.options.fold_comment_multiline
                && is_stream_comment_style(style)
                && !in_line_comment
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
                && ((style == SCE_C_COMMENTLINE) || self.options.fold_explicit_anywhere)
            {
                if user_defined_fold_markers {
                    if styler.matches(i, &self.options.fold_explicit_start) {
                        level_next += 1;
                    } else if styler.matches(i, &self.options.fold_explicit_end) {
                        level_next -= 1;
                    }
                } else if (ch == b'/') && (ch_next == b'/') {
                    let ch_next2 = styler.safe_get_char_at(i + 2, b'\0');
                    if ch_next2 == b'{' {
                        level_next += 1;
                    } else if ch_next2 == b'}' {
                        level_next -= 1;
                    }
                }
            }
            if self.options.fold_preprocessor && (style == SCE_C_PREPROCESSOR) && (ch == b'#') {
                let mut j = i + 1;
                while (j < end_pos)
                    && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b'\0')))
                {
                    j += 1;
                }
                if styler.matches(j, b"region") || styler.matches(j, b"if") {
                    level_next += 1;
                } else if styler.matches(j, b"end") {
                    level_next -= 1;
                } else if styler.matches(j, b"pragma") {
                    j += 6;
                    if is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b'\0'))) {
                        while (j < end_pos)
                            && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b'\0')))
                        {
                            j += 1;
                        }
                        if styler.matches(j, b"region") {
                            level_next += 1;
                        } else if styler.matches(j, b"endregion") {
                            level_next -= 1;
                        }
                    }
                }

                if self.options.fold_preprocessor_at_else
                    && (styler.matches(j, b"else") || styler.matches(j, b"elif"))
                {
                    level_min_current -= 1;
                }
            }
            if self.options.fold_syntax_based && (style == SCE_C_OPERATOR) {
                if ch == b'{' || ch == b'[' || ch == b'(' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if self.options.fold_at_else && level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' || ch == b']' || ch == b')' {
                    level_next -= 1;
                }
            }
            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            if at_eol || (i == end_pos - 1) {
                let mut level_use = level_current;
                if (self.options.fold_syntax_based && self.options.fold_at_else)
                    || (self.options.fold_preprocessor && self.options.fold_preprocessor_at_else)
                {
                    level_use = level_min_current;
                }
                let lev = fold_level_for_current_next(level_use, level_next)
                    | fold_level_flags(
                        level_use,
                        level_next,
                        visible_chars == 0 && self.options.fold_compact,
                        true,
                    );
                styler.set_level_if_different(line_current, lev);
                line_current += 1;
                line_start_next = styler.line_start(line_current + 1);
                level_current = level_next;
                level_min_current = level_current;
                if at_eol && ((i + 1) == styler.length()) {
                    // There is an empty line at end of file so give it same level and empty
                    styler.set_level(
                        line_current,
                        fold_level_for_current(level_current) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
                visible_chars = 0;
                in_line_comment = false;
            }
            i += 1;
        }
    }

    fn private_call(&mut self, _operation: i32, _pointer: usize) -> usize {
        0
    }

    fn line_end_types_supported(&mut self) -> i32 {
        SC_LINE_END_TYPE_UNICODE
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
        let style_base = self.sub_styles.base_style(Self::mask_active(sub_style));
        let inactive = sub_style & INACTIVE_FLAG;
        style_base | inactive
    }

    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        Self::mask_active(style)
    }

    fn free_sub_styles(&mut self) {
        self.sub_styles.free();
    }

    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.sub_styles.set_identifiers(style, identifiers, false);
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        INACTIVE_FLAG
    }

    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        STYLE_SUBABLE.to_vec()
    }

    fn named_styles(&mut self) -> i32 {
        (self.sub_styles.last_allocated() + 1).max(SIZE_LEXICAL_CLASSES) + INACTIVE_FLAG
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if style >= self.named_styles() {
            return String::new();
        }
        if style < SIZE_LEXICAL_CLASSES {
            return LEXICAL_CLASSES[style as usize].name.to_string();
        }
        // Classic keeps the reference's TODO: no names for inactive
        // styles and sub-styles. Refined names them after the base
        // style, mirroring the "inactive " convention `tags_of_style`
        // already uses.
        if self.mode == crate::lexer_module::Mode::Refined {
            if let Some(name) = self.refined_style_base_name(style) {
                return name;
            }
        }
        String::new()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if style >= self.named_styles() {
            return "Excess".to_string();
        }
        let first_sub_style = self.sub_styles.first_allocated();
        if first_sub_style >= 0 {
            let last_sub_style = self.sub_styles.last_allocated();
            if ((style >= first_sub_style) && (style <= last_sub_style))
                || ((style >= first_sub_style + INACTIVE_FLAG)
                    && (style <= (last_sub_style + INACTIVE_FLAG)))
            {
                let mut style_active = style;
                let mut buffer = String::new();
                if style > last_sub_style {
                    buffer = "inactive ".to_string();
                    style_active -= INACTIVE_FLAG;
                }
                let style_main = self.style_from_sub_style(style_active);
                buffer += LEXICAL_CLASSES[style_main as usize].tags;
                return buffer;
            }
        }
        if style < SIZE_LEXICAL_CLASSES {
            return LEXICAL_CLASSES[style as usize].tags.to_string();
        }
        if style >= INACTIVE_FLAG {
            let style_active = style - INACTIVE_FLAG;
            let mut buffer = "inactive ".to_string();
            if style_active < SIZE_LEXICAL_CLASSES {
                buffer += LEXICAL_CLASSES[style_active as usize].tags;
            } else {
                buffer.clear();
            }
            return buffer;
        }
        String::new()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if style >= self.named_styles() {
            return String::new();
        }
        if style < SIZE_LEXICAL_CLASSES {
            return LEXICAL_CLASSES[style as usize].description.to_string();
        }
        // Classic keeps the reference's TODO (no descriptions for
        // inactive styles and sub-styles); refined describes them after
        // the base style like `name_of_style`.
        if self.mode == crate::lexer_module::Mode::Refined {
            if let Some(name) = self.refined_style_base_name(style) {
                return name;
            }
        }
        String::new()
    }

    fn get_name(&mut self) -> String {
        if self.case_sensitive {
            "cpp"
        } else {
            "cppnocase"
        }
        .to_string()
    }

    fn set_mode(&mut self, mode: crate::lexer_module::Mode) {
        self.mode = mode;
    }

    fn unknown_properties(&mut self) -> Vec<String> {
        self.unknown_properties.clone()
    }

    fn get_identifier(&mut self) -> i32 {
        if self.case_sensitive {
            SCLEX_CPP
        } else {
            SCLEX_CPPNOCASE
        }
    }
}

/// `highlightTaskMarker`: style task markers such as TODO inside comments.
fn highlight_task_marker(
    sc: &mut StyleContext<'_>,
    activity: i32,
    marker_list: &WordList,
    case_sensitive: bool,
) {
    if is_operator_or_space(sc.ch_prev) && !is_operator_or_space(sc.ch) && !marker_list.is_empty() {
        let mut marker: Vec<u8> = Vec::new();
        let mut curr_pos = sc.current_pos as isize;
        loop {
            // Bounded at the document end: the reference scan relies on
            // `SafeGetCharAt` returning NUL past EOF, but NUL is neither
            // an operator nor a space, so a document that ends inside a
            // word of a line comment makes the reference loop (and grow
            // the marker buffer) without bound — the same never-reproduce
            // class as its 2024–26 endless-loop fixes. We stop at the
            // document end instead; inputs that terminate before EOF are
            // byte-identical.
            if curr_pos >= sc.styler.length() {
                break;
            }
            let ch = sc.styler.safe_get_char_at(curr_pos, b'\0');
            if is_operator_or_space(i32::from(ch)) {
                break;
            }
            if case_sensitive {
                marker.push(ch);
            } else {
                marker.push(crate::character_set::make_lower_case_byte(ch));
            }
            curr_pos += 1;
        }
        if marker_list.in_list(&marker) {
            sc.set_state(SCE_C_TASKMARKER | activity);
        }
    }
}

/// Module descriptors for the `cpp` and `cppnocase` lexers.
pub static LM_CPP: LexerModule = LexerModule {
    language: SCLEX_CPP,
    language_name: "cpp",
    word_list_descriptions: Some(&CPP_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerCPP::new(true)),
};

/// Module descriptor for the case insensitive `cppnocase` lexer.
pub static LM_CPP_NOCASE: LexerModule = LexerModule {
    language: SCLEX_CPPNOCASE,
    language_name: "cppnocase",
    word_list_descriptions: Some(&CPP_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerCPP::new(false)),
};
