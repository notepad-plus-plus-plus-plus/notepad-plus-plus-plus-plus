//! Lexer for JSON and JSON-LD formats.
//!
//! Port of Lexilla's `lexers/LexJSON.cxx` (nkmathew).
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
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, isspacechar, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::lexers::shared::is_next_word_in_list;
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const WORD_LIST_DESC: [&str; 2] = ["JSON Keywords", "JSON-LD Keywords"];

/// Used to detect compact IRI/URLs in JSON-LD without first looking ahead for
/// the colon separating the prefix and suffix.
///
/// <https://www.w3.org/TR/json-ld/#dfn-compact-iri>
struct CompactIRI {
    colon_count: i32,
    found_invalid_char: bool,
    set_compact_iri: CharacterSet,
}

impl CompactIRI {
    fn new() -> Self {
        Self {
            colon_count: 0,
            found_invalid_char: false,
            set_compact_iri: CharacterSet::new(SetBase::Alpha, "$_-", false),
        }
    }

    fn reset_state(&mut self) {
        self.colon_count = 0;
        self.found_invalid_char = false;
    }

    fn check_char(&mut self, ch: i32) {
        if ch == i32::from(b':') {
            self.colon_count += 1;
        } else {
            self.found_invalid_char |= !self.set_compact_iri.contains(ch);
        }
    }

    fn should_highlight(&self) -> bool {
        !self.found_invalid_char && self.colon_count == 1
    }
}

/// Keeps track of escaped characters in strings.
///
/// <https://tools.ietf.org/html/rfc7159#section-7>
struct EscapeSequence {
    digits_left: i32,
    set_hex_digits: CharacterSet,
    set_escape_chars: CharacterSet,
}

impl EscapeSequence {
    fn new() -> Self {
        Self {
            digits_left: 0,
            set_hex_digits: CharacterSet::new(SetBase::Digits, "ABCDEFabcdef", false),
            set_escape_chars: CharacterSet::from_str("\\\"tnbfru/"),
        }
    }

    /// Returns true if the following character is a valid escaped character.
    fn new_sequence(&mut self, next_char: i32) -> bool {
        self.digits_left = 0;
        if next_char == i32::from(b'u') {
            self.digits_left = 5;
        } else if !self.set_escape_chars.contains(next_char) {
            return false;
        }
        true
    }

    fn at_escape_end(&self) -> bool {
        self.digits_left <= 0
    }

    fn is_invalid_char(&self, curr_char: i32) -> bool {
        !self.set_hex_digits.contains(curr_char)
    }
}

#[derive(Default)]
struct OptionsJSON {
    fold_compact: bool,
    fold: bool,
    allow_comments: bool,
    escape_sequence: bool,
}

fn make_option_set() -> OptionSet<OptionsJSON> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.json.escape.sequence",
        |o: &mut OptionsJSON, v| set_option_value_bool(&mut o.escape_sequence, v),
        "Set to 1 to enable highlighting of escape sequences in strings",
    );
    os.define_property_bool(
        "lexer.json.allow.comments",
        |o: &mut OptionsJSON, v| set_option_value_bool(&mut o.allow_comments, v),
        "Set to 1 to enable highlighting of line/block comments in JSON",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsJSON, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsJSON, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_word_list_sets(&WORD_LIST_DESC);
    os
}

/// The JSON lexer (`LexerJSON`).
pub struct LexerJSON {
    options: OptionsJSON,
    option_set: OptionSet<OptionsJSON>,
    escape_seq: EscapeSequence,
    keywords_json: WordList,
    keywords_jsonld: WordList,
    set_operators: CharacterSet,
    set_url: CharacterSet,
    set_keyword_jsonld: CharacterSet,
    set_keyword_json: CharacterSet,
    compact_iri: CompactIRI,
}

impl Default for LexerJSON {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerJSON {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            options: OptionsJSON::default(),
            option_set: make_option_set(),
            escape_seq: EscapeSequence::new(),
            keywords_json: WordList::new(false),
            keywords_jsonld: WordList::new(false),
            set_operators: CharacterSet::from_str("[{}]:,"),
            // The reference constructor passes "-._~:/?#[]@!$&'()*+,),=" which
            // includes a duplicated ')' character; kept byte-for-byte.
            set_url: CharacterSet::new(SetBase::AlphaNum, "-._~:/?#[]@!$&'()*+,),=", false),
            set_keyword_jsonld: CharacterSet::new(SetBase::Alpha, ":@", false),
            set_keyword_json: CharacterSet::new(SetBase::Alpha, "$_", false),
            compact_iri: CompactIRI::new(),
        }
    }

    fn is_next_non_whitespace(styler: &mut LexAccessor<'_>, start: isize, ch: u8) -> bool {
        let mut i = 0;
        while i < 50 {
            i += 1;
            let curr = styler.safe_get_char_at(start + i, 0);
            let next = styler.safe_get_char_at(start + i + 1, 0);
            let at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n');
            if curr == ch {
                return true;
            } else if !isspacechar(i32::from(curr)) || at_eol {
                return false;
            }
        }
        false
    }

    /// Looks for the colon following the end quote.
    ///
    /// Assumes property names of lengths no longer than a 100 characters.
    /// The colon is also expected to be less than 50 spaces after the end
    /// quote for the string to be considered a property name.
    fn at_property_name(styler: &mut LexAccessor<'_>, start: isize) -> bool {
        let mut i = 0;
        let mut escaped = false;
        while i < 100 {
            i += 1;
            let curr = styler.safe_get_char_at(start + i, 0);
            if escaped {
                escaped = false;
                continue;
            }
            escaped = curr == b'\\';
            if curr == b'"' {
                return Self::is_next_non_whitespace(styler, start + i, b':');
            } else if curr == 0 {
                return false;
            }
        }
        false
    }
}

impl Lexer5 for LexerJSON {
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
            0 => Some(&mut self.keywords_json),
            1 => Some(&mut self.keywords_jsonld),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn get_name(&mut self) -> String {
        "json".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_JSON
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let styler = LexAccessor::new(doc);
        let mut context = StyleContext::new(start_pos, length, init_style, styler);
        let mut string_style_before = SCE_JSON_STRING;

        while context.more() {
            match context.state {
                SCE_JSON_BLOCKCOMMENT => {
                    if context.matches(b"*/") {
                        context.forward();
                        context.forward_set_state(SCE_JSON_DEFAULT);
                    }
                }
                SCE_JSON_LINECOMMENT => {
                    if context.match_line_end() {
                        context.set_state(SCE_JSON_DEFAULT);
                    }
                }
                SCE_JSON_STRINGEOL => {
                    if context.at_line_start {
                        context.set_state(SCE_JSON_DEFAULT);
                    }
                }
                SCE_JSON_ESCAPESEQUENCE => {
                    self.escape_seq.digits_left -= 1;
                    if !self.escape_seq.at_escape_end() {
                        if self.escape_seq.is_invalid_char(context.ch) {
                            context.set_state(SCE_JSON_ERROR);
                        }
                    } else if context.ch == i32::from(b'"') {
                        context.set_state(string_style_before);
                        context.forward_set_state(SCE_JSON_DEFAULT);
                    } else if context.ch == i32::from(b'\\') {
                        if !self.escape_seq.new_sequence(context.ch_next) {
                            context.set_state(SCE_JSON_ERROR);
                        }
                        context.forward();
                    } else {
                        context.set_state(string_style_before);
                        if context.at_line_end {
                            context.change_state(SCE_JSON_STRINGEOL);
                        }
                    }
                }
                SCE_JSON_PROPERTYNAME | SCE_JSON_STRING => {
                    if context.ch == i32::from(b'"') {
                        if self.compact_iri.should_highlight() {
                            context.change_state(SCE_JSON_COMPACTIRI);
                            context.forward_set_state(SCE_JSON_DEFAULT);
                            self.compact_iri.reset_state();
                        } else {
                            context.forward_set_state(SCE_JSON_DEFAULT);
                        }
                    } else if context.at_line_end {
                        context.change_state(SCE_JSON_STRINGEOL);
                    } else if context.ch == i32::from(b'\\') {
                        string_style_before = context.state;
                        if self.options.escape_sequence {
                            context.set_state(SCE_JSON_ESCAPESEQUENCE);
                            if !self.escape_seq.new_sequence(context.ch_next) {
                                context.set_state(SCE_JSON_ERROR);
                            }
                        }
                        context.forward();
                    } else if context.matches(b"https://")
                        || context.matches(b"http://")
                        || context.matches(b"ssh://")
                        || context.matches(b"git://")
                        || context.matches(b"svn://")
                        || context.matches(b"ftp://")
                        || context.matches(b"mailto:")
                    {
                        // Handle most common URI schemes only
                        string_style_before = context.state;
                        context.set_state(SCE_JSON_URI);
                    } else if context.ch == i32::from(b'@') {
                        // https://www.w3.org/TR/json-ld/#dfn-keyword
                        let at_keyword = {
                            let current_pos = context.current_pos;
                            is_next_word_in_list(
                                &self.keywords_jsonld,
                                &self.set_keyword_jsonld,
                                current_pos,
                                &mut context.styler,
                                50,
                            )
                        };
                        if at_keyword {
                            string_style_before = context.state;
                            context.set_state(SCE_JSON_LDKEYWORD);
                        }
                    } else {
                        self.compact_iri.check_char(context.ch);
                    }
                }
                SCE_JSON_LDKEYWORD | SCE_JSON_URI => {
                    if (!self.set_keyword_jsonld.contains(context.ch)
                        && (context.state == SCE_JSON_LDKEYWORD))
                        || !self.set_url.contains(context.ch)
                    {
                        context.set_state(string_style_before);
                    }
                    if context.ch == i32::from(b'"') {
                        context.forward_set_state(SCE_JSON_DEFAULT);
                    } else if context.ch == i32::from(b'\\') {
                        if self.options.escape_sequence {
                            context.set_state(SCE_JSON_ESCAPESEQUENCE);
                            if !self.escape_seq.new_sequence(context.ch_next) {
                                context.set_state(SCE_JSON_ERROR);
                            }
                        }
                        context.forward();
                    } else if context.at_line_end {
                        context.change_state(SCE_JSON_STRINGEOL);
                    }
                }
                SCE_JSON_OPERATOR | SCE_JSON_NUMBER => {
                    context.set_state(SCE_JSON_DEFAULT);
                }
                SCE_JSON_ERROR => {
                    if context.match_line_end() {
                        context.set_state(SCE_JSON_DEFAULT);
                    }
                }
                SCE_JSON_KEYWORD => {
                    if !self.set_keyword_json.contains(context.ch) {
                        context.set_state(SCE_JSON_DEFAULT);
                    }
                }
                _ => {}
            }
            if context.state == SCE_JSON_DEFAULT {
                if context.ch == i32::from(b'"') {
                    self.compact_iri.reset_state();
                    context.set_state(SCE_JSON_STRING);
                    let curr_pos = context.current_pos as isize;
                    let at_prop = LexerJSON::at_property_name(&mut context.styler, curr_pos);
                    if at_prop {
                        context.set_state(SCE_JSON_PROPERTYNAME);
                    }
                } else if self.set_operators.contains(context.ch) {
                    context.set_state(SCE_JSON_OPERATOR);
                } else if self.options.allow_comments && context.matches(b"/*") {
                    context.set_state(SCE_JSON_BLOCKCOMMENT);
                    context.forward();
                } else if self.options.allow_comments && context.matches(b"//") {
                    context.set_state(SCE_JSON_LINECOMMENT);
                } else if self.set_keyword_json.contains(context.ch) {
                    let is_keyword = {
                        let current_pos = context.current_pos;
                        is_next_word_in_list(
                            &self.keywords_json,
                            &self.set_keyword_json,
                            current_pos,
                            &mut context.styler,
                            50,
                        )
                    };
                    if is_keyword {
                        context.set_state(SCE_JSON_KEYWORD);
                    }
                }

                let ch_prev = context.ch_prev;
                let ch_next = context.ch_next;
                let number_start = is_a_digit(context.ch)
                    && (ch_prev == i32::from(b'+')
                        || ch_prev == i32::from(b'-')
                        || context.at_line_start
                        || is_a_space(ch_prev)
                        || self.set_operators.contains(ch_prev));
                let exponent_part = make_lower_case(context.ch) == i32::from(b'e')
                    && is_a_digit(ch_prev)
                    && (is_a_digit(ch_next)
                        || ch_next == i32::from(b'+')
                        || ch_next == i32::from(b'-'));
                let sign_part = (context.ch == i32::from(b'-') || context.ch == i32::from(b'+'))
                    && ((make_lower_case(ch_prev) == i32::from(b'e') && is_a_digit(ch_next))
                        || ((is_a_space(ch_prev) || self.set_operators.contains(ch_prev))
                            && is_a_digit(ch_next)));
                let adjacent_digit = is_a_digit(context.ch) && is_a_digit(ch_prev);
                let after_exponent =
                    is_a_digit(context.ch) && make_lower_case(ch_prev) == i32::from(b'e');
                let dot_part =
                    context.ch == i32::from(b'.') && is_a_digit(ch_prev) && is_a_digit(ch_next);
                let after_dot = is_a_digit(context.ch) && ch_prev == i32::from(b'.');
                if number_start
                    || exponent_part
                    || sign_part
                    || adjacent_digit
                    || dot_part
                    || after_exponent
                    || after_dot
                {
                    context.set_state(SCE_JSON_NUMBER);
                } else if context.state == SCE_JSON_DEFAULT && !is_a_space(context.ch) {
                    context.set_state(SCE_JSON_ERROR);
                }
            }
            context.forward();
        }
        context.complete();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }
        let mut styler = LexAccessor::new(doc);
        let mut curr_line = styler.get_line(start_pos as isize);
        let end_pos = start_pos as isize + length;
        let mut curr_level = SC_FOLDLEVELBASE;
        if curr_line > 0 {
            curr_level = styler.level_at(curr_line - 1) >> 16;
        }
        let mut next_level = curr_level;
        let mut visible_chars = 0;
        let mut i = start_pos as isize;
        while i < end_pos {
            let curr = styler.safe_get_char_at(i, b' ');
            let next = styler.safe_get_char_at(i + 1, b' ');
            let at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n');
            if styler.style_at(i) as i32 == SCE_JSON_OPERATOR {
                if curr == b'{' || curr == b'[' {
                    next_level += 1;
                } else if curr == b'}' || curr == b']' {
                    next_level -= 1;
                }
            }
            if at_eol || i == end_pos - 1 {
                let mut level = curr_level | (next_level << 16);
                if visible_chars == 0 && self.options.fold_compact {
                    level |= SC_FOLDLEVELWHITEFLAG;
                } else if next_level > curr_level {
                    level |= SC_FOLDLEVELHEADERFLAG;
                }
                if level != styler.level_at(curr_line) {
                    styler.set_level(curr_line, level);
                }
                curr_line += 1;
                curr_level = next_level;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(curr)) {
                visible_chars += 1;
            }
            i += 1;
        }
    }
}

/// Module descriptor for the `json` lexer.
pub static LM_JSON: LexerModule = LexerModule {
    language: SCLEX_JSON,
    language_name: "json",
    word_list_descriptions: Some(&WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerJSON::new()),
};
