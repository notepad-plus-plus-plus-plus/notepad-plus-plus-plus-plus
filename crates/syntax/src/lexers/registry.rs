//! Lexer for Windows registration files (`.reg`).
//!
//! Port of Lexilla's `lexers/LexRegistry.cxx`: `;` comments, value names
//! detected by the trailing `=` lookahead, value types by the `:` within
//! 10 characters, `[-HKEY…]` deleted keys, `{GUID}` detection inside
//! strings and key paths, `\\`-escaped characters, `%1`/`%*` string
//! parameters, hex digits only while highlighting after `=` or `@`, and
//! key-path folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_hex_digit, is_ascii_char, is_upper_or_lower_case, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, join_word_list_descriptions, set_option_value_bool};
use crate::style_context::StyleContext;

const REGISTRY_WORD_LIST_DESC: &[&str] = &[];

#[derive(Default)]
struct OptionsRegistry {
    fold_compact: bool,
    fold: bool,
}

fn make_option_set() -> OptionSet<OptionsRegistry> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsRegistry, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsRegistry, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os
}

/// `IsStringState`.
fn is_string_state(state: i32) -> bool {
    state == SCE_REG_VALUENAME || state == SCE_REG_STRING
}

/// `IsKeyPathState`.
fn is_key_path_state(state: i32) -> bool {
    state == SCE_REG_ADDEDKEY || state == SCE_REG_DELETEDKEY
}

/// `AtValueType`.
fn at_value_type(styler: &mut LexAccessor<'_>, start: isize) -> bool {
    let mut i = 0;
    while i < 10 {
        i += 1;
        let curr = styler.safe_get_char_at(start + i, b'\0');
        if curr == b':' {
            return true;
        } else if curr == 0 {
            return false;
        }
    }
    false
}

/// `IsNextNonWhitespace`.
fn is_next_non_whitespace(styler: &mut LexAccessor<'_>, start: isize, ch: u8) -> bool {
    let mut i = 0;
    while i < 100 {
        i += 1;
        let curr = styler.safe_get_char_at(start + i, b'\0');
        let next = styler.safe_get_char_at(start + i + 1, b'\0');
        let at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n');
        if curr == ch {
            return true;
        } else if !isspacechar(i32::from(curr)) || at_eol {
            return false;
        }
    }
    false
}

/// `AtValueName` — looks for the equal sign at the end of the string.
fn at_value_name(styler: &mut LexAccessor<'_>, start: isize) -> bool {
    let mut at_eol = false;
    let mut i = 0;
    let mut escaped = false;
    while !at_eol {
        i += 1;
        let curr = styler.safe_get_char_at(start + i, b'\0');
        let next = styler.safe_get_char_at(start + i + 1, b'\0');
        at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n');
        if escaped {
            escaped = false;
            continue;
        }
        escaped = curr == b'\\';
        if curr == b'"' {
            return is_next_non_whitespace(styler, start + i, b'=');
        } else if curr == 0 {
            return false;
        }
    }
    false
}

/// `AtKeyPathEnd`.
fn at_key_path_end(styler: &mut LexAccessor<'_>, start: isize) -> bool {
    let mut at_eol = false;
    let mut i = 0;
    while !at_eol {
        i += 1;
        let curr = styler.safe_get_char_at(start + i, b'\0');
        let next = styler.safe_get_char_at(start + i + 1, b'\0');
        at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n');
        if curr == b']' || curr == 0 {
            // There's still at least one or more square brackets ahead
            return false;
        }
    }
    true
}

/// `AtGUID`.
fn at_guid(styler: &mut LexAccessor<'_>, start: isize) -> bool {
    let mut count = 8;
    let mut portion = 0;
    let mut offset = 1;
    while portion < 5 {
        let mut i = 0;
        while i < count {
            let digit = styler.safe_get_char_at(start + offset, b'\0');
            if !(is_a_hex_digit(i32::from(digit)) || digit == b'-') {
                return false;
            }
            offset += 1;
            i += 1;
        }
        portion += 1;
        count = if portion == 4 { 13 } else { 5 };
    }
    let digit = styler.safe_get_char_at(start + offset, b'\0');
    digit == b'}'
}

pub struct LexerRegistry {
    options: OptionsRegistry,
    option_set: OptionSet<OptionsRegistry>,
}

impl Default for LexerRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerRegistry {
    pub fn new() -> Self {
        Self {
            options: OptionsRegistry::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerRegistry::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut before_guid = SCE_REG_DEFAULT;
        let mut before_escape = SCE_REG_DEFAULT;
        let styler = LexAccessor::new(doc);
        let mut context = StyleContext::new(start_pos, length, init_style, styler);
        let mut highlight = true;
        let mut after_equal_sign = false;
        while context.more() {
            if context.at_line_start {
                let curr_pos = context.current_pos as isize;
                let continued = context.styler.safe_get_char_at(curr_pos - 3, b'\0') == b'\\';
                highlight = continued;
            }
            match context.state {
                SCE_REG_COMMENT => {
                    if context.at_line_end {
                        context.set_state(SCE_REG_DEFAULT);
                    }
                }
                SCE_REG_VALUENAME | SCE_REG_STRING => {
                    let curr_pos = context.current_pos as isize;
                    if context.ch == i32::from(b'"') {
                        context.forward_set_state(SCE_REG_DEFAULT);
                    } else if context.ch == i32::from(b'\\') {
                        before_escape = context.state;
                        context.set_state(SCE_REG_ESCAPED);
                        context.forward();
                    } else if context.ch == i32::from(b'{') {
                        if at_guid(&mut context.styler, curr_pos) {
                            before_guid = context.state;
                            context.set_state(SCE_REG_STRING_GUID);
                        }
                    }
                    if context.state == SCE_REG_STRING
                        && context.ch == i32::from(b'%')
                        && (is_a_digit(context.ch_next) || context.ch_next == i32::from(b'*'))
                    {
                        context.set_state(SCE_REG_PARAMETER);
                    }
                }
                SCE_REG_PARAMETER => {
                    context.forward_set_state(SCE_REG_STRING);
                    if context.ch == i32::from(b'"') {
                        context.forward_set_state(SCE_REG_DEFAULT);
                    }
                }
                SCE_REG_VALUETYPE => {
                    if context.ch == i32::from(b':') {
                        context.set_state(SCE_REG_DEFAULT);
                        after_equal_sign = false;
                    }
                }
                SCE_REG_HEXDIGIT | SCE_REG_OPERATOR => {
                    context.set_state(SCE_REG_DEFAULT);
                }
                SCE_REG_DELETEDKEY | SCE_REG_ADDEDKEY => {
                    let curr_pos = context.current_pos as isize;
                    if context.ch == i32::from(b']')
                        && at_key_path_end(&mut context.styler, curr_pos)
                    {
                        context.forward_set_state(SCE_REG_DEFAULT);
                    } else if context.ch == i32::from(b'{') {
                        if at_guid(&mut context.styler, curr_pos) {
                            before_guid = context.state;
                            context.set_state(SCE_REG_KEYPATH_GUID);
                        }
                    }
                }
                SCE_REG_ESCAPED => {
                    if context.ch == i32::from(b'"') {
                        context.set_state(before_escape);
                        context.forward_set_state(SCE_REG_DEFAULT);
                    } else if context.ch == i32::from(b'\\') {
                        context.forward();
                    } else {
                        context.set_state(before_escape);
                        before_escape = SCE_REG_DEFAULT;
                    }
                }
                SCE_REG_STRING_GUID | SCE_REG_KEYPATH_GUID => {
                    if context.ch == i32::from(b'}') {
                        context.forward_set_state(before_guid);
                        before_guid = SCE_REG_DEFAULT;
                    }
                    let curr_pos = context.current_pos as isize;
                    if context.ch == i32::from(b'"') && is_string_state(context.state) {
                        context.forward_set_state(SCE_REG_DEFAULT);
                    } else if context.ch == i32::from(b']')
                        && at_key_path_end(&mut context.styler, curr_pos)
                        && is_key_path_state(context.state)
                    {
                        context.forward_set_state(SCE_REG_DEFAULT);
                    } else if context.ch == i32::from(b'\\') && is_string_state(context.state) {
                        before_escape = context.state;
                        context.set_state(SCE_REG_ESCAPED);
                        context.forward();
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            if context.state == SCE_REG_DEFAULT {
                let curr_pos = context.current_pos as isize;
                if context.ch == i32::from(b';') {
                    context.set_state(SCE_REG_COMMENT);
                } else if context.ch == i32::from(b'"') {
                    if at_value_name(&mut context.styler, curr_pos) {
                        context.set_state(SCE_REG_VALUENAME);
                    } else {
                        context.set_state(SCE_REG_STRING);
                    }
                } else if context.ch == i32::from(b'[') {
                    if is_next_non_whitespace(&mut context.styler, curr_pos, b'-') {
                        context.set_state(SCE_REG_DELETEDKEY);
                    } else {
                        context.set_state(SCE_REG_ADDEDKEY);
                    }
                } else if context.ch == i32::from(b'=') {
                    after_equal_sign = true;
                    highlight = true;
                } else if after_equal_sign {
                    let word_start = is_upper_or_lower_case(context.ch)
                        && !is_upper_or_lower_case(context.ch_prev);
                    if word_start && at_value_type(&mut context.styler, curr_pos) {
                        context.set_state(SCE_REG_VALUETYPE);
                    }
                } else if is_a_hex_digit(context.ch) && highlight {
                    context.set_state(SCE_REG_HEXDIGIT);
                }
                if context.ch == i32::from(b'@') {
                    highlight = true;
                }
                if registry_is_operator(context.ch) && highlight {
                    context.set_state(SCE_REG_OPERATOR);
                }
            }
            context.forward();
        }
        context.complete();
    }

    /// `LexerRegistry::Fold` — similar to that of FoldPropsDoc in LexOthers.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }
        let mut styler = LexAccessor::new(doc);
        let mut curr_line = styler.get_line(start_pos as isize);
        let mut visible_chars = 0;
        let end_pos = start_pos as isize + length;
        let mut at_key_path = false;
        let mut i = start_pos as isize;
        while i < end_pos {
            at_key_path = if is_key_path_state(i32::from(styler.style_at(i))) {
                true
            } else {
                at_key_path
            };
            let curr = styler.safe_get_char_at(i, b'\0');
            let next = styler.safe_get_char_at(i + 1, b'\0');
            let at_eol = (curr == b'\r' && next != b'\n') || (curr == b'\n');
            if at_eol || i == end_pos - 1 {
                let mut level = SC_FOLDLEVELBASE;
                if curr_line > 0 {
                    let prev_level = styler.level_at(curr_line - 1);
                    if prev_level & SC_FOLDLEVELHEADERFLAG != 0 {
                        level += 1;
                    } else {
                        level = prev_level;
                    }
                }
                if visible_chars == 0 && self.options.fold_compact {
                    level |= SC_FOLDLEVELWHITEFLAG;
                } else if at_key_path {
                    level = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
                }
                if level != styler.level_at(curr_line) {
                    styler.set_level(curr_line, level);
                }
                curr_line += 1;
                visible_chars = 0;
                at_key_path = false;
            }
            if !isspacechar(i32::from(curr)) {
                visible_chars += 1;
            }
            i += 1;
        }

        // Make the folding reach the last line in the file
        let mut level = SC_FOLDLEVELBASE;
        if curr_line > 0 {
            let prev_level = styler.level_at(curr_line - 1);
            if prev_level & SC_FOLDLEVELHEADERFLAG != 0 {
                level += 1;
            } else {
                level = prev_level;
            }
        }
        styler.set_level(curr_line, level);
    }
}

/// `setOperators` = `CharacterSet(setNone, "-,.=:\\@()")`.
fn registry_is_operator(ch: i32) -> bool {
    is_ascii_char(ch)
        && crate::AnyOf!(
            ch,
            i32::from(b'-'),
            i32::from(b','),
            i32::from(b'.'),
            i32::from(b'='),
            i32::from(b':'),
            i32::from(b'\\'),
            i32::from(b'@'),
            i32::from(b'('),
            i32::from(b')')
        )
}

impl Lexer5 for LexerRegistry {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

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
        join_word_list_descriptions(REGISTRY_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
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
        "registry".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_REGISTRY
    }
}

/// Module descriptor for the `registry` lexer.
pub static LM_REGISTRY: LexerModule = LexerModule {
    language: SCLEX_REGISTRY,
    language_name: "registry",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerRegistry::new()),
};
