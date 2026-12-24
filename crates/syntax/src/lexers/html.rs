//! Lexer for HTML, XML and plain PHP script files.
//!
//! Port of Lexilla's `lexers/LexHTML.cxx`: tag/attribute classification with
//! keyword lists and substyles, entities, comments, CDATA, SGML (DTD)
//! sections, embedded client/server JavaScript, VBScript and Python, ASP and
//! PHP pre-processor blocks (`<?php ... ?>`, `<% ... %>`), heredocs, Mako and
//! Django template fragments, and HTML folding performed inside `Lex`.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::len_zero,
    clippy::identity_op,
    clippy::int_plus_one,
    clippy::needless_range_loop,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::never_loop,
    clippy::while_let_on_iterator
)]

use crate::alloc_compat::*;
use std::collections::BTreeMap;

use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_space, is_alpha_numeric, is_ascii_char, is_lower_case,
    is_upper_case, is_upper_or_lower_case, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::in_list::in_list;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool, set_option_value_int};
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SubStyles};
use crate::word_list::WordList;

// The offsets applied to script states to build their "alternate" (ASP
// server side) variants (`SCE_HA_JS`/`SCE_HA_VBS`/`SCE_HA_PYTHON`).
const SCE_HA_JS: i32 = SCE_HJA_START - SCE_HJ_START;
const SCE_HA_VBS: i32 = SCE_HBA_START - SCE_HB_START;
const SCE_HA_PYTHON: i32 = SCE_HPA_START - SCE_HP_START;

/// Scripting language inside the HTML document (`script_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum ScriptType {
    None = 0,
    Js = 1,
    Vbs = 2,
    Python = 3,
    Php = 4,
    Xml = 5,
    Sgml = 6,
    SgmlBlock = 7,
    Comment = 8,
}

impl ScriptType {
    fn as_i32(self) -> i32 {
        self as i32
    }

    fn from_i32(value: i32) -> ScriptType {
        match value {
            1 => ScriptType::Js,
            2 => ScriptType::Vbs,
            3 => ScriptType::Python,
            4 => ScriptType::Php,
            5 => ScriptType::Xml,
            6 => ScriptType::Sgml,
            7 => ScriptType::SgmlBlock,
            8 => ScriptType::Comment,
            _ => ScriptType::None,
        }
    }
}

/// How the styled states are offset (`script_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptMode {
    Html = 0,
    NonHtmlScript = 1,
    NonHtmlPreProc = 2,
    NonHtmlScriptPreProc = 3,
}

impl ScriptMode {
    fn as_i32(self) -> i32 {
        self as i32
    }

    fn from_i32(value: i32) -> ScriptMode {
        match value {
            1 => ScriptMode::NonHtmlScript,
            2 => ScriptMode::NonHtmlPreProc,
            3 => ScriptMode::NonHtmlScriptPreProc,
            _ => ScriptMode::Html,
        }
    }
}

/// Tag open/close state (`TagState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagState {
    None = 0,
    Close = -1,
    Open = 1,
}

fn is_a_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_')
}

fn is_a_word_start(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

fn is_js_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch)
        || ch == i32::from(b'.')
        || ch == i32::from(b'_')
        || ch == i32::from(b'$')
        || ch > 0x7f
}

fn is_js_word_start(ch: i32) -> bool {
    is_alpha_numeric(ch)
        || ch == i32::from(b'_')
        || ch == i32::from(b'$')
        || ch == i32::from(b'#')
        || ch > 0x7f
}

fn is_operator(ch: i32) -> bool {
    if is_alpha_numeric(ch) {
        return false;
    }
    // '.' left out as it is used to make up numbers
    crate::AnyOf!(
        ch,
        i32::from(b'%'),
        i32::from(b'^'),
        i32::from(b'&'),
        i32::from(b'*'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'='),
        i32::from(b'|'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b':'),
        i32::from(b';'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'/'),
        i32::from(b'?'),
        i32::from(b'!'),
        i32::from(b'.'),
        i32::from(b'~')
    )
}

/// Put an upper limit to bound time taken for unexpected text.
const MAX_LENGTH_CHECK: SciPosition = 200;

fn get_next_word(styler: &mut LexAccessor<'_>, start: SciPosition) -> Vec<u8> {
    let mut ret = Vec::new();
    for i in 0..MAX_LENGTH_CHECK {
        let ch = styler.safe_get_char_at(start + i, b' ');
        if i == 0 && !is_a_word_start(i32::from(ch)) {
            break;
        }
        if i > 0 && !is_a_word_char(i32::from(ch)) {
            break;
        }
        ret.push(ch);
    }
    ret
}

fn contains_sub(s: &[u8], search: &[u8]) -> bool {
    if search.is_empty() {
        return true;
    }
    if search.len() > s.len() {
        return false;
    }
    let first = search[0];
    let last = s.len() - search.len();
    let mut i = 0;
    while i <= last {
        let p = match s[i..=last].iter().position(|&b| b == first) {
            Some(p) => p,
            None => return false,
        };
        i += p;
        if s[i..].starts_with(search) {
            return true;
        }
        i += 1;
    }
    false
}

fn seg_is_scripting_indicator(
    styler: &mut LexAccessor<'_>,
    end: SciPosition,
    prev_value: ScriptType,
    asp_script: ScriptType,
) -> ScriptType {
    let start = styler.get_start_segment() as SciPosition;
    let s = styler.get_range_lowered(start, end + 1);
    if contains_sub(&s, b"java") {
        return ScriptType::Js;
    }
    if contains_sub(&s, b"vb") {
        return ScriptType::Vbs;
    }
    if contains_sub(&s, b"python") {
        return ScriptType::Python;
    }
    // https://html.spec.whatwg.org/multipage/scripting.html#attr-script-type
    // https://mimesniff.spec.whatwg.org/#javascript-mime-type
    if contains_sub(&s, b"ecma") {
        return ScriptType::Js;
    }
    if contains_sub(&s, b"module") {
        return ScriptType::Js;
    }
    if contains_sub(&s, b"php") {
        return ScriptType::Php;
    }
    if contains_sub(&s, b"c#") {
        return ScriptType::Js;
    }
    if contains_sub(&s, b"script") {
        return ScriptType::Js;
    }
    if contains_sub(&s, b"server") {
        // ASP.NET runat="server"
        return asp_script;
    }

    if let Some(xml) = s.windows(3).position(|w| w == b"xml") {
        for t in 0..xml {
            if !is_a_space(i32::from(s[t])) {
                return prev_value;
            }
        }
        return ScriptType::Xml;
    }

    prev_value
}

fn is_php_script_state(state: i32) -> bool {
    (state >= SCE_HPHP_DEFAULT && state <= SCE_HPHP_OPERATOR)
        || (state == SCE_HPHP_COMPLEX_VARIABLE)
}

fn script_of_state(state: i32) -> ScriptType {
    if (state >= SCE_HP_START) && (state <= SCE_HP_IDENTIFIER) {
        ScriptType::Python
    } else if (state >= SCE_HB_START && state <= SCE_HB_STRINGEOL)
        || (state == SCE_H_ASPAT || state == SCE_H_XCCOMMENT)
    {
        ScriptType::Vbs
    } else if (state >= SCE_HJ_START) && (state <= SCE_HJ_TEMPLATELITERAL) {
        ScriptType::Js
    } else if is_php_script_state(state) {
        ScriptType::Php
    } else if (state >= SCE_H_SGML_DEFAULT) && (state < SCE_H_SGML_BLOCK_DEFAULT) {
        ScriptType::Sgml
    } else if state == SCE_H_SGML_BLOCK_DEFAULT {
        ScriptType::SgmlBlock
    } else {
        ScriptType::None
    }
}

fn state_print_for_state(state: i32, in_script_type: ScriptMode) -> i32 {
    let mut state_to_print = state;

    if state >= SCE_HJ_START {
        if (state >= SCE_HP_START) && (state <= SCE_HP_IDENTIFIER) {
            state_to_print = state
                + (if in_script_type == ScriptMode::NonHtmlScript {
                    0
                } else {
                    SCE_HA_PYTHON
                });
        } else if (state >= SCE_HB_START) && (state <= SCE_HB_STRINGEOL) {
            state_to_print = state
                + (if in_script_type == ScriptMode::NonHtmlScript {
                    0
                } else {
                    SCE_HA_VBS
                });
        } else if (state >= SCE_HJ_START) && (state <= SCE_HJ_TEMPLATELITERAL) {
            state_to_print = state
                + (if in_script_type == ScriptMode::NonHtmlScript {
                    0
                } else {
                    SCE_HA_JS
                });
        }
    }

    state_to_print
}

fn state_for_print_state(state_to_print: i32) -> i32 {
    let mut state = state_to_print;

    if (state_to_print >= SCE_HPA_START) && (state_to_print <= SCE_HPA_IDENTIFIER) {
        state = state_to_print - SCE_HA_PYTHON;
    } else if (state_to_print >= SCE_HBA_START) && (state_to_print <= SCE_HBA_STRINGEOL) {
        state = state_to_print - SCE_HA_VBS;
    } else if (state_to_print >= SCE_HJA_START) && (state_to_print <= SCE_HJA_TEMPLATELITERAL) {
        state = state_to_print - SCE_HA_JS;
    }

    state
}

fn is_number_char(ch: i32) -> bool {
    is_a_digit(ch) || ch == i32::from(b'.') || ch == i32::from(b'-') || ch == i32::from(b'#')
}

fn is_string_state(state: i32) -> bool {
    matches!(
        state,
        SCE_HJ_DOUBLESTRING
            | SCE_HJ_SINGLESTRING
            | SCE_HJ_REGEX
            | SCE_HJ_TEMPLATELITERAL
            | SCE_HJA_DOUBLESTRING
            | SCE_HJA_SINGLESTRING
            | SCE_HJA_REGEX
            | SCE_HJA_TEMPLATELITERAL
            | SCE_HB_STRING
            | SCE_HBA_STRING
            | SCE_HP_STRING
            | SCE_HP_CHARACTER
            | SCE_HP_TRIPLE
            | SCE_HP_TRIPLEDOUBLE
            | SCE_HPA_STRING
            | SCE_HPA_CHARACTER
            | SCE_HPA_TRIPLE
            | SCE_HPA_TRIPLEDOUBLE
            | SCE_HPHP_HSTRING
            | SCE_HPHP_SIMPLESTRING
            | SCE_HPHP_HSTRING_VARIABLE
            | SCE_HPHP_COMPLEX_VARIABLE
    )
}

fn state_allows_termination(state: i32) -> bool {
    let mut allow_termination = !is_string_state(state);
    if allow_termination {
        match state {
            SCE_HPHP_COMMENT | SCE_HP_COMMENTLINE | SCE_HPA_COMMENTLINE => {
                allow_termination = false;
            }
            _ => {}
        }
    }
    allow_termination
}

fn is_pre_processor_end_tag(state: i32, ch: i32) -> bool {
    let type_ = script_of_state(state);
    if state == SCE_H_ASP
        || type_ == ScriptType::Vbs
        || type_ == ScriptType::Js
        || type_ == ScriptType::Python
    {
        return ch == i32::from(b'%');
    }
    if type_ == ScriptType::Php {
        return ch == i32::from(b'%') || ch == i32::from(b'?');
    }
    ch == i32::from(b'?')
}

// not really well done, since it's only comments that should lex the %> and <%
fn is_comment_asp_state(state: i32) -> bool {
    matches!(
        state,
        SCE_HJ_COMMENT
            | SCE_HJ_COMMENTLINE
            | SCE_HJ_COMMENTDOC
            | SCE_HB_COMMENTLINE
            | SCE_HP_COMMENTLINE
            | SCE_HPHP_COMMENT
            | SCE_HPHP_COMMENTLINE
    )
}

#[allow(clippy::too_many_arguments)]
fn classify_attrib_html(
    in_script_type: ScriptMode,
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    classifier: &crate::sub_styles::WordClassifier,
    styler: &mut LexAccessor<'_>,
    tag: &[u8],
) -> bool {
    let mut ch_attr = SCE_H_ATTRIBUTEUNKNOWN;
    let mut is_language_type = false;
    if is_number_char(i32::from(styler.char_at(start))) {
        ch_attr = SCE_H_NUMBER;
    } else {
        let s = styler.get_range_lowered(start, end + 1);
        if keywords.in_list(&s) {
            ch_attr = SCE_H_ATTRIBUTE;
        } else {
            let mut sub_style = classifier.value_for(&s);
            if sub_style < 0 {
                // Didn't find attribute, check for tag.attribute
                let mut tag_attribute = tag.to_vec();
                tag_attribute.push(b'.');
                tag_attribute.extend_from_slice(&s);
                sub_style = classifier.value_for(&tag_attribute);
            }
            if sub_style >= 0 {
                ch_attr = sub_style;
            }
        }

        if in_script_type == ScriptMode::NonHtmlScript {
            // see https://html.spec.whatwg.org/multipage/scripting.html#script-processing-model
            if in_list(&String::from_utf8_lossy(&s), &["type", "language", "runat"]) {
                is_language_type = true;
            }
        }
    }
    if ch_attr == SCE_H_ATTRIBUTEUNKNOWN && keywords.is_empty() {
        // No keywords -> all are known
        ch_attr = SCE_H_ATTRIBUTE;
    }
    styler.colour_to(end as usize, ch_attr);
    is_language_type
}

// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-elements-core-concepts
fn is_html_custom_element(tag: &[u8]) -> bool {
    // check valid HTML custom element name: starts with an ASCII lower alpha and contains hyphen.
    // IsUpperOrLowerCase() is used for `html.tags.case.sensitive=1`.
    if tag.len() < 2 || !is_upper_or_lower_case(i32::from(tag[0])) {
        return false;
    }
    if !tag.contains(&b'-') {
        return false;
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn classify_tag_html(
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    classifier: &crate::sub_styles::WordClassifier,
    styler: &mut LexAccessor<'_>,
    tag_dont_fold: &mut bool,
    case_sensitive: bool,
    is_xml: bool,
    allow_scripts: bool,
    non_folding_tags: &[&'static str],
    tag: &mut Vec<u8>,
) -> i32 {
    tag.clear();
    // Copy after the '<' and stop before ' '
    for c_pos in start..=end {
        let ch = styler.char_at(c_pos);
        if is_a_space(i32::from(ch)) {
            break;
        }
        if ch != b'<' && ch != b'/' {
            let lowered = if case_sensitive {
                ch
            } else {
                make_lower_case_byte_for_tag(ch)
            };
            tag.push(lowered);
        }
    }
    // if the current language is XML, I can fold any tag
    // if the current language is HTML, I don't want to fold certain tags (input, meta, etc.)
    //...to find it in the list of no-container-tags
    let tag_str = String::from_utf8_lossy(tag).into_owned();
    *tag_dont_fold = !is_xml && non_folding_tags.contains(&tag_str.as_str());
    // No keywords -> all are known
    let mut ch_attr = SCE_H_TAGUNKNOWN;
    if !tag.is_empty() && tag[0] == b'!' {
        ch_attr = SCE_H_SGML_DEFAULT;
    } else if keywords.is_empty() || keywords.in_list(tag) {
        ch_attr = SCE_H_TAG;
    } else if !is_xml && is_html_custom_element(tag) {
        ch_attr = SCE_H_TAG;
    } else {
        let sub_style = classifier.value_for(tag_str.as_bytes());
        if sub_style >= 0 {
            ch_attr = sub_style;
        }
    }
    if ch_attr != SCE_H_TAGUNKNOWN {
        styler.colour_to(end as usize, ch_attr);
    }
    if ch_attr == SCE_H_TAG {
        if allow_scripts && tag == b"script" {
            // check to see if this is a self-closing tag by sniffing ahead
            let mut is_self_close = false;
            for c_pos in end..=end + MAX_LENGTH_CHECK {
                let ch = styler.safe_get_char_at(c_pos, b'\0');
                if ch == b'\0' || ch == b'>' {
                    break;
                }
                if ch == b'/' && styler.safe_get_char_at(c_pos + 1, b'\0') == b'>' {
                    is_self_close = true;
                    break;
                }
            }

            // do not enter a script state if the tag self-closed
            if !is_self_close {
                ch_attr = SCE_H_SCRIPT;
            }
        } else if !is_xml && tag == b"comment" {
            ch_attr = SCE_H_COMMENT;
        }
    }
    ch_attr
}

fn make_lower_case_byte_for_tag(ch: u8) -> u8 {
    crate::character_set::make_lower_case_byte(ch)
}

fn classify_word_htjs(
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    classifier: &crate::sub_styles::WordClassifier,
    classifier_server: &crate::sub_styles::WordClassifier,
    styler: &mut LexAccessor<'_>,
    in_script_type: ScriptMode,
) {
    let s = styler.range_view(start, end + 1).to_vec();
    let mut ch_attr = SCE_HJ_WORD;
    if !s.is_empty() {
        let word_is_number = is_a_digit(i32::from(s[0]))
            || (s.len() > 1 && s[0] == b'.' && is_a_digit(i32::from(s[1])));
        if word_is_number {
            ch_attr = SCE_HJ_NUMBER;
        } else if keywords.in_list(&s) {
            ch_attr = SCE_HJ_KEYWORD;
        } else {
            let sub_style = if in_script_type == ScriptMode::NonHtmlScript {
                classifier.value_for(&s)
            } else {
                classifier_server.value_for(&s)
            };
            if sub_style >= 0 {
                ch_attr = sub_style;
            }
        }
    }

    styler.colour_to(end as usize, state_print_for_state(ch_attr, in_script_type));
}

fn classify_word_htvb(
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    classifier: &crate::sub_styles::WordClassifier,
    styler: &mut LexAccessor<'_>,
    in_script_type: ScriptMode,
) -> i32 {
    let mut ch_attr = SCE_HB_IDENTIFIER;
    let first = styler.char_at(start);
    let word_is_number = is_a_digit(i32::from(first)) || first == b'.';
    if word_is_number {
        ch_attr = SCE_HB_NUMBER;
    } else {
        let s = styler.get_range_lowered(start, end + 1);
        if keywords.in_list(&s) {
            ch_attr = SCE_HB_WORD;
            if s == b"rem" {
                ch_attr = SCE_HB_COMMENTLINE;
            }
        } else {
            let sub_style = classifier.value_for(&s);
            if sub_style >= 0 {
                ch_attr = sub_style;
            }
        }
    }
    styler.colour_to(end as usize, state_print_for_state(ch_attr, in_script_type));
    if ch_attr == SCE_HB_COMMENTLINE {
        SCE_HB_COMMENTLINE
    } else {
        SCE_HB_DEFAULT
    }
}

fn classify_word_htpy(
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    classifier: &crate::sub_styles::WordClassifier,
    styler: &mut LexAccessor<'_>,
    prev_word: &mut Vec<u8>,
    in_script_type: ScriptMode,
    is_mako: bool,
) {
    let word_is_number = is_a_digit(i32::from(styler.char_at(start)));
    let s = styler.range_view(start, end + 1).to_vec();
    let mut ch_attr = SCE_HP_IDENTIFIER;
    if prev_word == b"class" {
        ch_attr = SCE_HP_CLASSNAME;
    } else if prev_word == b"def" {
        ch_attr = SCE_HP_DEFNAME;
    } else if word_is_number {
        ch_attr = SCE_HP_NUMBER;
    } else if keywords.in_list(&s) {
        ch_attr = SCE_HP_WORD;
    } else if is_mako && s == b"block" {
        ch_attr = SCE_HP_WORD;
    } else {
        let sub_style = classifier.value_for(&s);
        if sub_style >= 0 {
            ch_attr = sub_style;
        }
    }
    styler.colour_to(end as usize, state_print_for_state(ch_attr, in_script_type));
    *prev_word = s;
}

// Update the word colour to default or keyword
// Called when in a PHP word
fn classify_word_htphp(
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    classifier: &crate::sub_styles::WordClassifier,
    styler: &mut LexAccessor<'_>,
) {
    let mut ch_attr = SCE_HPHP_DEFAULT;
    let first = styler.char_at(start);
    let word_is_number = is_a_digit(i32::from(first))
        || (first == b'.' && start + 1 <= end && is_a_digit(i32::from(styler.char_at(start + 1))));
    if word_is_number {
        ch_attr = SCE_HPHP_NUMBER;
    } else {
        let s = styler.get_range_lowered(start, end + 1);
        if keywords.in_list(&s) {
            ch_attr = SCE_HPHP_WORD;
        } else {
            let sub_style = classifier.value_for(&s);
            if sub_style >= 0 {
                ch_attr = sub_style;
            }
        }
    }
    styler.colour_to(end as usize, ch_attr);
}

fn is_word_hsgml(
    start: SciPosition,
    end: SciPosition,
    keywords: &WordList,
    styler: &mut LexAccessor<'_>,
) -> bool {
    let s = styler.range_view(start, end + 1).to_vec();
    keywords.in_list(&s)
}

fn is_word_cdata(start: SciPosition, end: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let s = styler.range_view(start, end + 1).to_vec();
    s == b"[CDATA["
}

// Return the first state to reach when entering a scripting language
fn state_for_script(script_language: ScriptType) -> i32 {
    match script_language {
        ScriptType::Vbs => SCE_HB_START,
        ScriptType::Python => SCE_HP_START,
        ScriptType::Php => SCE_HPHP_DEFAULT,
        ScriptType::Xml => SCE_H_TAGUNKNOWN,
        ScriptType::Sgml => SCE_H_SGML_DEFAULT,
        ScriptType::Comment => SCE_H_COMMENT,
        _ => SCE_HJ_START,
    }
}

fn default_state_for_sgml(script_language: ScriptType) -> i32 {
    if script_language == ScriptType::SgmlBlock {
        SCE_H_SGML_BLOCK_DEFAULT
    } else {
        SCE_H_SGML_DEFAULT
    }
}

fn issgmlwordchar(ch: i32) -> bool {
    !is_ascii_char(ch)
        || (is_alpha_numeric(ch)
            || ch == i32::from(b'.')
            || ch == i32::from(b'_')
            || ch == i32::from(b':')
            || ch == i32::from(b'!')
            || ch == i32::from(b'#'))
}

fn is_php_word_start(ch: i32) -> bool {
    is_upper_or_lower_case(ch) || ch == i32::from(b'_') || ch > 0x7f
}

fn is_php_word_char(ch: i32) -> bool {
    is_a_digit(ch) || is_php_word_start(ch)
}

fn in_tag_state(state: i32) -> bool {
    crate::AnyOf!(
        state,
        SCE_H_TAG,
        SCE_H_TAGUNKNOWN,
        SCE_H_SCRIPT,
        SCE_H_ATTRIBUTE,
        SCE_H_ATTRIBUTEUNKNOWN,
        SCE_H_NUMBER,
        SCE_H_OTHER,
        SCE_H_DOUBLESTRING,
        SCE_H_SINGLESTRING
    )
}

fn is_line_end(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

// Find whether there is a closing '/' for a regex starting at start.
fn check_regex_closed(styler: &mut LexAccessor<'_>, start: SciPosition) -> bool {
    let mut pos = 1;
    loop {
        let ch = styler.safe_get_char_at(start + pos, b'\n');
        if ch == b'/' {
            return true;
        }
        if is_line_end(i32::from(ch)) {
            return false;
        }
        pos += 1;
    }
}

fn is_mako_block_end(ch: i32, ch_next: i32, block_type: &[u8]) -> bool {
    if block_type.is_empty() {
        ch == i32::from(b'%') && ch_next == i32::from(b'>')
    } else if in_list(
        &String::from_utf8_lossy(block_type),
        &["inherit", "namespace", "include", "page"],
    ) {
        ch == i32::from(b'/') && ch_next == i32::from(b'>')
    } else if block_type == b"%" {
        if ch == i32::from(b'/') && is_line_end(ch_next) {
            true
        } else {
            is_line_end(ch)
        }
    } else if block_type == b"{" {
        ch == i32::from(b'}')
    } else {
        ch == i32::from(b'>')
    }
}

fn is_django_block_end(ch: i32, ch_next: i32, block_type: &[u8]) -> bool {
    if block_type.is_empty() {
        false
    } else if block_type == b"%" {
        ch == i32::from(b'%') && ch_next == i32::from(b'}')
    } else if block_type == b"{" {
        ch == i32::from(b'}') && ch_next == i32::from(b'}')
    } else {
        false
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NumberBase {
    Base10 = 0,
    Base2 = 1,
    Base8 = 2,
    Base16 = 3,
}

impl NumberBase {
    fn digits(self) -> &'static [u8] {
        match self {
            NumberBase::Base10 => b"_0123456789",
            NumberBase::Base2 => b"_01",
            NumberBase::Base8 => b"_01234567",
            NumberBase::Base16 => b"_0123456789abcdefABCDEF",
        }
    }
}

/// PHP number lexing state (`PhpNumberState`).
struct PhpNumberState {
    base: NumberBase,
    decimal_part: bool,
    exponent_part: bool,
    invalid: bool,
    finished: bool,

    leading_zero: bool,
    invalid_base8: bool,

    between_digits: bool,
    decimal_char: bool,
    exponent_char: bool,
}

impl Default for PhpNumberState {
    fn default() -> Self {
        Self::new()
    }
}

impl PhpNumberState {
    const fn new() -> Self {
        Self {
            base: NumberBase::Base10,
            decimal_part: false,
            exponent_part: false,
            invalid: false,
            finished: false,
            leading_zero: false,
            invalid_base8: false,
            between_digits: false,
            decimal_char: false,
            exponent_char: false,
        }
    }

    fn is_invalid(&self) -> bool {
        self.invalid
    }

    fn is_finished(&self) -> bool {
        self.finished
    }

    /// The `strchr(digitList[base] + !betweenDigits, ch)` idiom: when
    /// `between_digits` is false the leading `_` is skipped so the digit list
    /// only accepts digits, and when it is true the `_` is allowed.
    fn digit_allowed(&self, ch: i32) -> bool {
        let list = self.base.digits();
        let list = if self.between_digits {
            &list[0..]
        } else {
            &list[1..]
        };
        list.contains(&(ch as u8))
    }

    fn init(&mut self, ch: i32, ch_plus1: i32, ch_plus2: i32) -> bool {
        self.base = NumberBase::Base10;
        self.decimal_part = false;
        self.exponent_part = false;
        self.invalid = false;
        self.finished = false;

        self.leading_zero = false;
        self.invalid_base8 = false;

        self.between_digits = false;
        self.decimal_char = false;
        self.exponent_char = false;

        // strchr(digitList[BASE_10] + !betweenDigits, chPlus1)
        let base10 = NumberBase::Base10.digits();
        let base10_digits = if self.between_digits {
            &base10[0..]
        } else {
            &base10[1..]
        };
        if ch == i32::from(b'.') && base10_digits.contains(&(ch_plus1 as u8)) {
            self.decimal_part = true;
            self.between_digits = true;
        } else if ch == i32::from(b'0') && crate::AnyOf!(ch_plus1, i32::from(b'b'), i32::from(b'B'))
        {
            self.base = NumberBase::Base2;
        } else if ch == i32::from(b'0') && crate::AnyOf!(ch_plus1, i32::from(b'o'), i32::from(b'O'))
        {
            self.base = NumberBase::Base8;
        } else if ch == i32::from(b'0') && crate::AnyOf!(ch_plus1, i32::from(b'x'), i32::from(b'X'))
        {
            self.base = NumberBase::Base16;
        } else if base10_digits.contains(&(ch as u8)) {
            self.leading_zero = ch == i32::from(b'0');
            self.between_digits = true;
            self.check(ch_plus1, ch_plus2);
            if self.finished && self.leading_zero {
                // single zero should be base 10
                self.base = NumberBase::Base10;
            }
        } else {
            return false;
        }
        true
    }

    fn check(&mut self, ch: i32, ch_plus1: i32) -> bool {
        if self.digit_allowed(ch) {
            if self.leading_zero {
                let base8 = NumberBase::Base8.digits();
                let base8_digits = if self.between_digits {
                    &base8[0..]
                } else {
                    &base8[1..]
                };
                self.invalid_base8 = self.invalid_base8 || !base8_digits.contains(&(ch as u8));
            }

            self.between_digits = ch != i32::from(b'_');
            self.decimal_char = false;
            self.exponent_char = false;
        } else if ch == i32::from(b'_') {
            self.invalid = true;

            self.between_digits = false;
            self.decimal_char = false;
            // exponent_char is unchanged
        } else if self.base == NumberBase::Base10
            && ch == i32::from(b'.')
            && (!(self.decimal_part || self.exponent_part) || {
                let base10 = NumberBase::Base10.digits();
                let base10_digits = if self.between_digits {
                    &base10[0..]
                } else {
                    &base10[1..]
                };
                base10_digits.contains(&(ch_plus1 as u8))
            })
        {
            self.invalid =
                self.invalid || !self.between_digits || self.decimal_part || self.exponent_part;
            self.decimal_part = true;

            self.between_digits = false;
            self.decimal_char = true;
            self.exponent_char = false;
        } else if self.base == NumberBase::Base10
            && crate::AnyOf!(ch, i32::from(b'e'), i32::from(b'E'))
        {
            self.invalid =
                self.invalid || !(self.between_digits || self.decimal_char) || self.exponent_part;
            self.exponent_part = true;

            self.between_digits = false;
            self.decimal_char = false;
            self.exponent_char = true;
        } else if self.base == NumberBase::Base10
            && crate::AnyOf!(ch, i32::from(b'-'), i32::from(b'+'))
            && self.exponent_char
        {
            let base10 = NumberBase::Base10.digits();
            let base10_digits = if self.between_digits {
                &base10[0..]
            } else {
                &base10[1..]
            };
            self.invalid = self.invalid || !base10_digits.contains(&(ch_plus1 as u8));

            self.between_digits = false;
            self.decimal_char = false;
            // exponent_char is unchanged
        } else if is_php_word_char(ch) {
            self.invalid = true;

            self.between_digits = false;
            self.decimal_char = false;
            self.exponent_char = false;
        } else {
            self.invalid = self.invalid || !(self.between_digits || self.decimal_char);
            self.finished = true;
            if self.base == NumberBase::Base10
                && self.leading_zero
                && !self.decimal_part
                && !self.exponent_part
            {
                self.base = NumberBase::Base8;
                self.invalid = self.invalid || self.invalid_base8;
            }
        }
        self.finished
    }
}

fn is_php_string_state(state: i32) -> bool {
    state == SCE_HPHP_HSTRING
        || state == SCE_HPHP_SIMPLESTRING
        || state == SCE_HPHP_HSTRING_VARIABLE
        || state == SCE_HPHP_COMPLEX_VARIABLE
}

fn style_needs_backtrack(state: i32) -> bool {
    in_tag_state(state) || is_php_string_state(state)
}

/// PHP support inside XML/HTML (`AllowPHP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AllowPhp {
    None = 0,
    Php = 1,
    Question = 2,
}

impl AllowPhp {
    fn from_i32(value: i32) -> AllowPhp {
        match value {
            1 => AllowPhp::Php,
            2 => AllowPhp::Question,
            _ => AllowPhp::None,
        }
    }
}

/// The kind of `<?` instruction detected (`InstructionTag`); the ordering
/// matters, `>=` compares against [`InstructionTag::Echo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum InstructionTag {
    None = 0,
    Xml = 1,
    Open = 2,
    Echo = 3,
    Php = 4,
}

fn seg_is_script_instruction(
    allow_php: AllowPhp,
    state: i32,
    styler: &mut LexAccessor<'_>,
    start: SciPosition,
    is_xml: bool,
) -> InstructionTag {
    const PHP_TAG: &[u8] = b"php";
    const XML_TAG: &[u8] = b"xml";
    let tag = styler.get_range_lowered(start, start + PHP_TAG.len() as SciPosition);
    if allow_php != AllowPhp::None {
        // Require <?php or <?=
        if tag == PHP_TAG {
            return InstructionTag::Php;
        }
        if !tag.is_empty() && tag[0] == b'=' {
            return InstructionTag::Echo;
        }
    }
    if is_xml || tag == XML_TAG {
        return if crate::AnyOf!(state, SCE_H_DEFAULT, SCE_H_SGML_BLOCK_DEFAULT) {
            InstructionTag::Xml
        } else {
            InstructionTag::None
        };
    }
    if allow_php == AllowPhp::Question {
        InstructionTag::Open
    } else {
        InstructionTag::None
    }
}

fn find_php_string_delimiter(
    php_string_delimiter: &mut Vec<u8>,
    mut i: SciPosition,
    length_doc: SciPosition,
    styler: &mut LexAccessor<'_>,
    is_simple_string: &mut bool,
) -> SciPosition {
    let beginning = i - 1;
    let mut is_quoted = false;

    while i < length_doc && crate::AnyOf!(styler.char_at(i), b' ', b'\t') {
        i += 1;
    }
    let mut ch = styler.safe_get_char_at(i, b' ');
    let ch_next = styler.safe_get_char_at(i + 1, b' ');
    php_string_delimiter.clear();
    if !is_php_word_start(i32::from(ch)) {
        if (ch == b'\'' || ch == b'"') && is_php_word_start(i32::from(ch_next)) {
            *is_simple_string = ch == b'\'';
            is_quoted = true;
            i += 1;
            ch = ch_next;
        } else {
            return beginning;
        }
    }
    php_string_delimiter.push(ch);
    i += 1;
    let mut j = i;
    while j < length_doc && !is_line_end(i32::from(styler.char_at(j))) {
        if !is_php_word_char(i32::from(styler.char_at(j))) && is_quoted {
            let here = styler.char_at(j);
            if (if *is_simple_string {
                here == b'\''
            } else {
                here == b'"'
            }) && is_line_end(i32::from(styler.safe_get_char_at(j + 1, b' ')))
            {
                is_quoted = false;
                j += 1;
                break;
            }
            php_string_delimiter.clear();
            return beginning;
        }
        php_string_delimiter.push(styler.char_at(j));
        j += 1;
    }
    if is_quoted {
        php_string_delimiter.clear();
        return beginning;
    }
    j - 1
}

/// Options used for the HTML lexer (`OptionsHTML`).
#[derive(Clone, Copy)]
struct OptionsHtml {
    asp_default_language: i32,
    case_sensitive: bool,
    allow_scripts: bool,
    allow_php_in_xml: AllowPhp,
    allow_php_in_html: AllowPhp,
    is_mako: bool,
    is_django: bool,
    allow_asp_in_xml: bool,
    allow_asp_in_html: bool,
    fold: bool,
    fold_html: bool,
    fold_html_preprocessor: bool,
    fold_compact: bool,
    fold_comment: bool,
    fold_heredoc: bool,
    fold_xml_at_tag_open: bool,
}

impl Default for OptionsHtml {
    fn default() -> Self {
        Self {
            asp_default_language: ScriptType::Js.as_i32(),
            case_sensitive: false,
            allow_scripts: true,
            allow_php_in_xml: AllowPhp::Question,
            allow_php_in_html: AllowPhp::Question,
            is_mako: false,
            is_django: false,
            allow_asp_in_xml: true,
            allow_asp_in_html: true,
            fold: false,
            fold_html: false,
            fold_html_preprocessor: true,
            fold_compact: true,
            fold_comment: false,
            fold_heredoc: false,
            fold_xml_at_tag_open: false,
        }
    }
}

const HTML_WORD_LIST_DESC: [&str; 6] = [
    "HTML elements and attributes",
    "JavaScript keywords",
    "VBScript keywords",
    "Python keywords",
    "PHP keywords",
    "SGML and DTD keywords",
];

const PHPSCRIPT_WORD_LIST_DESC: [&str; 6] = [
    "", //Unused
    "", //Unused
    "", //Unused
    "", //Unused
    "PHP keywords",
    "", //Unused
];

fn make_option_set(is_php_script: bool) -> OptionSet<OptionsHtml> {
    let mut os = OptionSet::new();
    os.define_property_int(
        "asp.default.language",
        |o: &mut OptionsHtml, v| set_option_value_int(&mut o.asp_default_language, v),
        "Script in ASP code is initially assumed to be in JavaScript. To change this to VBScript set asp.default.language to 2. Python is 3.",
    );
    os.define_property_bool(
        "html.tags.case.sensitive",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.case_sensitive, v),
        "For XML and HTML, setting this property to 1 will make tags match in a case sensitive way which is the expected behaviour for XML and XHTML.",
    );
    os.define_property_bool(
        "lexer.xml.allow.scripts",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.allow_scripts, v),
        "Set to 0 to disable scripts in XML.",
    );
    os.define_property_int(
        "lexer.xml.allow.php",
        |o: &mut OptionsHtml, v| {
            let parsed = std::str::from_utf8(v).unwrap_or("0");
            o.allow_php_in_xml = AllowPhp::from_i32(parsed.trim().parse().unwrap_or(0));
            true
        },
        "Set to 0 to disable PHP in XML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.",
    );
    os.define_property_int(
        "lexer.html.allow.php",
        |o: &mut OptionsHtml, v| {
            let parsed = std::str::from_utf8(v).unwrap_or("0");
            o.allow_php_in_html = AllowPhp::from_i32(parsed.trim().parse().unwrap_or(0));
            true
        },
        "Set to 0 to disable PHP in HTML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.",
    );
    os.define_property_bool(
        "lexer.html.mako",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.is_mako, v),
        "Set to 1 to enable the mako template language.",
    );
    os.define_property_bool(
        "lexer.html.django",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.is_django, v),
        "Set to 1 to enable the django template language.",
    );
    os.define_property_bool(
        "lexer.xml.allow.asp",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.allow_asp_in_xml, v),
        "Set to 0 to disable ASP in XML.",
    );
    os.define_property_bool(
        "lexer.html.allow.asp",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.allow_asp_in_html, v),
        "Set to 0 to disable ASP in HTML.",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.html",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold_html, v),
        "Folding is turned on or off for HTML and XML files with this option. The fold option must also be on for folding to occur.",
    );
    os.define_property_bool(
        "fold.html.preprocessor",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold_html_preprocessor, v),
        "Folding is turned on or off for scripts embedded in HTML files with this option. The default is on.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.hypertext.comment",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold_comment, v),
        "Allow folding for comments in scripts embedded in HTML. The default is off.",
    );
    os.define_property_bool(
        "fold.hypertext.heredoc",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold_heredoc, v),
        "Allow folding for heredocs in scripts embedded in HTML. The default is off.",
    );
    os.define_property_bool(
        "fold.xml.at.tag.open",
        |o: &mut OptionsHtml, v| set_option_value_bool(&mut o.fold_xml_at_tag_open, v),
        "Enable folding for XML at the start of open tag. The default is off.",
    );
    if is_php_script {
        os.define_word_list_sets(&PHPSCRIPT_WORD_LIST_DESC);
    } else {
        os.define_word_list_sets(&HTML_WORD_LIST_DESC);
    }
    os
}

/// Base styles that support sub-styles (`styleSubable`).
const STYLE_SUBABLE: [i32; 7] = [
    SCE_H_TAG,
    SCE_H_ATTRIBUTE,
    SCE_HJ_WORD,
    SCE_HJA_WORD,
    SCE_HB_WORD,
    SCE_HP_WORD,
    SCE_HPHP_WORD,
];
// Allow normal styles to be contiguous using 0x80 to 0xBF by assigning sub-styles from 0xC0 to 0xFF
const SUB_STYLES_HTML: i32 = 0xC0;

const LEXICAL_CLASSES_HTML: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_H_DEFAULT",
        tags: "default",
        description: "Text",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_H_TAG",
        tags: "tag",
        description: "Tags",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_H_TAGUNKNOWN",
        tags: "error tag",
        description: "Unknown Tags",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_H_ATTRIBUTE",
        tags: "attribute",
        description: "Attributes",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_H_ATTRIBUTEUNKNOWN",
        tags: "error attribute",
        description: "Unknown Attributes",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_H_NUMBER",
        tags: "literal numeric",
        description: "Numbers",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_H_DOUBLESTRING",
        tags: "literal string",
        description: "Double quoted strings",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_H_SINGLESTRING",
        tags: "literal string",
        description: "Single quoted strings",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_H_OTHER",
        tags: "tag operator",
        description: "Other inside tag, including space and '='",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_H_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_H_ENTITY",
        tags: "literal",
        description: "Entities",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_H_TAGEND",
        tags: "tag",
        description: "XML style tag ends '/>'",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_H_XMLSTART",
        tags: "identifier",
        description: "XML identifier start '<?'",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_H_XMLEND",
        tags: "identifier",
        description: "XML identifier end '?>'",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_H_SCRIPT",
        tags: "error",
        description: "Internal state which should never be visible",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_H_ASP",
        tags: "preprocessor",
        description: "ASP <% ... %>",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_H_ASPAT",
        tags: "preprocessor",
        description: "ASP <%@ ... %>",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_H_CDATA",
        tags: "literal",
        description: "CDATA",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_H_QUESTION",
        tags: "preprocessor",
        description: "PHP",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_H_VALUE",
        tags: "literal string",
        description: "Unquoted values",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_H_XCCOMMENT",
        tags: "comment",
        description: "ASP.NET, JSP Comment <%-- ... --%>",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_H_SGML_DEFAULT",
        tags: "default",
        description: "SGML tags <! ... >",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_H_SGML_COMMAND",
        tags: "preprocessor",
        description: "SGML command",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_H_SGML_1ST_PARAM",
        tags: "preprocessor",
        description: "SGML 1st param",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_H_SGML_DOUBLESTRING",
        tags: "literal string",
        description: "SGML double string",
    },
    crate::character_category::LexicalClass {
        value: 25,
        name: "SCE_H_SGML_SIMPLESTRING",
        tags: "literal string",
        description: "SGML single string",
    },
    crate::character_category::LexicalClass {
        value: 26,
        name: "SCE_H_SGML_ERROR",
        tags: "error",
        description: "SGML error",
    },
    crate::character_category::LexicalClass {
        value: 27,
        name: "SCE_H_SGML_SPECIAL",
        tags: "literal",
        description: "SGML special (#XXXX type)",
    },
    crate::character_category::LexicalClass {
        value: 28,
        name: "SCE_H_SGML_ENTITY",
        tags: "literal",
        description: "SGML entity",
    },
    crate::character_category::LexicalClass {
        value: 29,
        name: "SCE_H_SGML_COMMENT",
        tags: "comment",
        description: "SGML comment",
    },
    crate::character_category::LexicalClass {
        value: 30,
        name: "SCE_H_SGML_1ST_PARAM_COMMENT",
        tags: "error comment",
        description: "SGML first parameter - lexer internal. It is an error if any text is in this style.",
    },
    crate::character_category::LexicalClass {
        value: 31,
        name: "SCE_H_SGML_BLOCK_DEFAULT",
        tags: "default",
        description: "SGML block",
    },
    crate::character_category::LexicalClass {
        value: 32,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 33,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 34,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 35,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 36,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 37,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 38,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 39,
        name: "",
        tags: "predefined",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 40,
        name: "SCE_HJ_START",
        tags: "client javascript default",
        description: "JS Start - allows eol filled background to not start on same line as SCRIPT tag",
    },
    crate::character_category::LexicalClass {
        value: 41,
        name: "SCE_HJ_DEFAULT",
        tags: "client javascript default",
        description: "JS Default",
    },
    crate::character_category::LexicalClass {
        value: 42,
        name: "SCE_HJ_COMMENT",
        tags: "client javascript comment",
        description: "JS Comment",
    },
    crate::character_category::LexicalClass {
        value: 43,
        name: "SCE_HJ_COMMENTLINE",
        tags: "client javascript comment line",
        description: "JS Line Comment",
    },
    crate::character_category::LexicalClass {
        value: 44,
        name: "SCE_HJ_COMMENTDOC",
        tags: "client javascript comment documentation",
        description: "JS Doc comment",
    },
    crate::character_category::LexicalClass {
        value: 45,
        name: "SCE_HJ_NUMBER",
        tags: "client javascript literal numeric",
        description: "JS Number",
    },
    crate::character_category::LexicalClass {
        value: 46,
        name: "SCE_HJ_WORD",
        tags: "client javascript identifier",
        description: "JS Word",
    },
    crate::character_category::LexicalClass {
        value: 47,
        name: "SCE_HJ_KEYWORD",
        tags: "client javascript keyword",
        description: "JS Keyword",
    },
    crate::character_category::LexicalClass {
        value: 48,
        name: "SCE_HJ_DOUBLESTRING",
        tags: "client javascript literal string",
        description: "JS Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 49,
        name: "SCE_HJ_SINGLESTRING",
        tags: "client javascript literal string",
        description: "JS Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 50,
        name: "SCE_HJ_SYMBOLS",
        tags: "client javascript operator",
        description: "JS Symbols",
    },
    crate::character_category::LexicalClass {
        value: 51,
        name: "SCE_HJ_STRINGEOL",
        tags: "client javascript error literal string",
        description: "JavaScript EOL",
    },
    crate::character_category::LexicalClass {
        value: 52,
        name: "SCE_HJ_REGEX",
        tags: "client javascript literal regex",
        description: "JavaScript RegEx",
    },
    crate::character_category::LexicalClass {
        value: 53,
        name: "SCE_HJ_TEMPLATELITERAL",
        tags: "client javascript literal template",
        description: "JS Template Literal",
    },
    crate::character_category::LexicalClass {
        value: 54,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 55,
        name: "SCE_HJA_START",
        tags: "server javascript default",
        description: "JS Start - allows eol filled background to not start on same line as SCRIPT tag",
    },
    crate::character_category::LexicalClass {
        value: 56,
        name: "SCE_HJA_DEFAULT",
        tags: "server javascript default",
        description: "JS Default",
    },
    crate::character_category::LexicalClass {
        value: 57,
        name: "SCE_HJA_COMMENT",
        tags: "server javascript comment",
        description: "JS Comment",
    },
    crate::character_category::LexicalClass {
        value: 58,
        name: "SCE_HJA_COMMENTLINE",
        tags: "server javascript comment line",
        description: "JS Line Comment",
    },
    crate::character_category::LexicalClass {
        value: 59,
        name: "SCE_HJA_COMMENTDOC",
        tags: "server javascript comment documentation",
        description: "JS Doc comment",
    },
    crate::character_category::LexicalClass {
        value: 60,
        name: "SCE_HJA_NUMBER",
        tags: "server javascript literal numeric",
        description: "JS Number",
    },
    crate::character_category::LexicalClass {
        value: 61,
        name: "SCE_HJA_WORD",
        tags: "server javascript identifier",
        description: "JS Word",
    },
    crate::character_category::LexicalClass {
        value: 62,
        name: "SCE_HJA_KEYWORD",
        tags: "server javascript keyword",
        description: "JS Keyword",
    },
    crate::character_category::LexicalClass {
        value: 63,
        name: "SCE_HJA_DOUBLESTRING",
        tags: "server javascript literal string",
        description: "JS Double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 64,
        name: "SCE_HJA_SINGLESTRING",
        tags: "server javascript literal string",
        description: "JS Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 65,
        name: "SCE_HJA_SYMBOLS",
        tags: "server javascript operator",
        description: "JS Symbols",
    },
    crate::character_category::LexicalClass {
        value: 66,
        name: "SCE_HJA_STRINGEOL",
        tags: "server javascript error literal string",
        description: "JavaScript EOL",
    },
    crate::character_category::LexicalClass {
        value: 67,
        name: "SCE_HJA_REGEX",
        tags: "server javascript literal regex",
        description: "JavaScript RegEx",
    },
    crate::character_category::LexicalClass {
        value: 68,
        name: "SCE_HJA_TEMPLATELITERAL",
        tags: "server javascript literal template",
        description: "JS Template Literal",
    },
    crate::character_category::LexicalClass {
        value: 69,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 70,
        name: "SCE_HB_START",
        tags: "client basic default",
        description: "Start",
    },
    crate::character_category::LexicalClass {
        value: 71,
        name: "SCE_HB_DEFAULT",
        tags: "client basic default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 72,
        name: "SCE_HB_COMMENTLINE",
        tags: "client basic comment line",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 73,
        name: "SCE_HB_NUMBER",
        tags: "client basic literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 74,
        name: "SCE_HB_WORD",
        tags: "client basic keyword",
        description: "KeyWord",
    },
    crate::character_category::LexicalClass {
        value: 75,
        name: "SCE_HB_STRING",
        tags: "client basic literal string",
        description: "String",
    },
    crate::character_category::LexicalClass {
        value: 76,
        name: "SCE_HB_IDENTIFIER",
        tags: "client basic identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 77,
        name: "SCE_HB_STRINGEOL",
        tags: "client basic literal string",
        description: "Unterminated string",
    },
    crate::character_category::LexicalClass {
        value: 78,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 79,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 80,
        name: "SCE_HBA_START",
        tags: "server basic default",
        description: "Start",
    },
    crate::character_category::LexicalClass {
        value: 81,
        name: "SCE_HBA_DEFAULT",
        tags: "server basic default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 82,
        name: "SCE_HBA_COMMENTLINE",
        tags: "server basic comment line",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 83,
        name: "SCE_HBA_NUMBER",
        tags: "server basic literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 84,
        name: "SCE_HBA_WORD",
        tags: "server basic keyword",
        description: "KeyWord",
    },
    crate::character_category::LexicalClass {
        value: 85,
        name: "SCE_HBA_STRING",
        tags: "server basic literal string",
        description: "String",
    },
    crate::character_category::LexicalClass {
        value: 86,
        name: "SCE_HBA_IDENTIFIER",
        tags: "server basic identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 87,
        name: "SCE_HBA_STRINGEOL",
        tags: "server basic literal string",
        description: "Unterminated string",
    },
    crate::character_category::LexicalClass {
        value: 88,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 89,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 90,
        name: "SCE_HP_START",
        tags: "client python default",
        description: "Embedded Python",
    },
    crate::character_category::LexicalClass {
        value: 91,
        name: "SCE_HP_DEFAULT",
        tags: "client python default",
        description: "Embedded Python",
    },
    crate::character_category::LexicalClass {
        value: 92,
        name: "SCE_HP_COMMENTLINE",
        tags: "client python comment line",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 93,
        name: "SCE_HP_NUMBER",
        tags: "client python literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 94,
        name: "SCE_HP_STRING",
        tags: "client python literal string",
        description: "String",
    },
    crate::character_category::LexicalClass {
        value: 95,
        name: "SCE_HP_CHARACTER",
        tags: "client python literal string character",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 96,
        name: "SCE_HP_WORD",
        tags: "client python keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 97,
        name: "SCE_HP_TRIPLE",
        tags: "client python literal string",
        description: "Triple quotes",
    },
    crate::character_category::LexicalClass {
        value: 98,
        name: "SCE_HP_TRIPLEDOUBLE",
        tags: "client python literal string",
        description: "Triple double quotes",
    },
    crate::character_category::LexicalClass {
        value: 99,
        name: "SCE_HP_CLASSNAME",
        tags: "client python identifier",
        description: "Class name definition",
    },
    crate::character_category::LexicalClass {
        value: 100,
        name: "SCE_HP_DEFNAME",
        tags: "client python identifier",
        description: "Function or method name definition",
    },
    crate::character_category::LexicalClass {
        value: 101,
        name: "SCE_HP_OPERATOR",
        tags: "client python operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 102,
        name: "SCE_HP_IDENTIFIER",
        tags: "client python identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 103,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 104,
        name: "SCE_HPHP_COMPLEX_VARIABLE",
        tags: "server php identifier",
        description: "PHP complex variable",
    },
    crate::character_category::LexicalClass {
        value: 105,
        name: "SCE_HPA_START",
        tags: "server python default",
        description: "ASP Python",
    },
    crate::character_category::LexicalClass {
        value: 106,
        name: "SCE_HPA_DEFAULT",
        tags: "server python default",
        description: "ASP Python",
    },
    crate::character_category::LexicalClass {
        value: 107,
        name: "SCE_HPA_COMMENTLINE",
        tags: "server python comment line",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 108,
        name: "SCE_HPA_NUMBER",
        tags: "server python literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 109,
        name: "SCE_HPA_STRING",
        tags: "server python literal string",
        description: "String",
    },
    crate::character_category::LexicalClass {
        value: 110,
        name: "SCE_HPA_CHARACTER",
        tags: "server python literal string character",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 111,
        name: "SCE_HPA_WORD",
        tags: "server python keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 112,
        name: "SCE_HPA_TRIPLE",
        tags: "server python literal string",
        description: "Triple quotes",
    },
    crate::character_category::LexicalClass {
        value: 113,
        name: "SCE_HPA_TRIPLEDOUBLE",
        tags: "server python literal string",
        description: "Triple double quotes",
    },
    crate::character_category::LexicalClass {
        value: 114,
        name: "SCE_HPA_CLASSNAME",
        tags: "server python identifier",
        description: "Class name definition",
    },
    crate::character_category::LexicalClass {
        value: 115,
        name: "SCE_HPA_DEFNAME",
        tags: "server python identifier",
        description: "Function or method name definition",
    },
    crate::character_category::LexicalClass {
        value: 116,
        name: "SCE_HPA_OPERATOR",
        tags: "server python operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 117,
        name: "SCE_HPA_IDENTIFIER",
        tags: "server python identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 118,
        name: "SCE_HPHP_DEFAULT",
        tags: "server php default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 119,
        name: "SCE_HPHP_HSTRING",
        tags: "server php literal string",
        description: "Double quoted String",
    },
    crate::character_category::LexicalClass {
        value: 120,
        name: "SCE_HPHP_SIMPLESTRING",
        tags: "server php literal string",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 121,
        name: "SCE_HPHP_WORD",
        tags: "server php keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 122,
        name: "SCE_HPHP_NUMBER",
        tags: "server php literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 123,
        name: "SCE_HPHP_VARIABLE",
        tags: "server php identifier",
        description: "Variable",
    },
    crate::character_category::LexicalClass {
        value: 124,
        name: "SCE_HPHP_COMMENT",
        tags: "server php comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 125,
        name: "SCE_HPHP_COMMENTLINE",
        tags: "server php comment line",
        description: "One line comment",
    },
    crate::character_category::LexicalClass {
        value: 126,
        name: "SCE_HPHP_HSTRING_VARIABLE",
        tags: "server php literal string identifier",
        description: "PHP variable in double quoted string",
    },
    crate::character_category::LexicalClass {
        value: 127,
        name: "SCE_HPHP_OPERATOR",
        tags: "server php operator",
        description: "PHP operator",
    },
];

const LEXICAL_CLASSES_XML: &[crate::character_category::LexicalClass] = &[
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_H_DEFAULT",
        tags: "default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_H_TAG",
        tags: "tag",
        description: "Tags",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_H_TAGUNKNOWN",
        tags: "error tag",
        description: "Unknown Tags",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_H_ATTRIBUTE",
        tags: "attribute",
        description: "Attributes",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_H_ATTRIBUTEUNKNOWN",
        tags: "error attribute",
        description: "Unknown Attributes",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_H_NUMBER",
        tags: "literal numeric",
        description: "Numbers",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_H_DOUBLESTRING",
        tags: "literal string",
        description: "Double quoted strings",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_H_SINGLESTRING",
        tags: "literal string",
        description: "Single quoted strings",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_H_OTHER",
        tags: "tag operator",
        description: "Other inside tag, including space and '='",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_H_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_H_ENTITY",
        tags: "literal",
        description: "Entities",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_H_TAGEND",
        tags: "tag",
        description: "XML style tag ends '/>'",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_H_XMLSTART",
        tags: "identifier",
        description: "XML identifier start '<?'",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_H_XMLEND",
        tags: "identifier",
        description: "XML identifier end '?>'",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_H_CDATA",
        tags: "literal",
        description: "CDATA",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_H_QUESTION",
        tags: "preprocessor",
        description: "Question",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_H_VALUE",
        tags: "literal string",
        description: "Unquoted Value",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_H_SGML_DEFAULT",
        tags: "default",
        description: "SGML tags <! ... >",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_H_SGML_COMMAND",
        tags: "preprocessor",
        description: "SGML command",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_H_SGML_1ST_PARAM",
        tags: "preprocessor",
        description: "SGML 1st param",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_H_SGML_DOUBLESTRING",
        tags: "literal string",
        description: "SGML double string",
    },
    crate::character_category::LexicalClass {
        value: 25,
        name: "SCE_H_SGML_SIMPLESTRING",
        tags: "literal string",
        description: "SGML single string",
    },
    crate::character_category::LexicalClass {
        value: 26,
        name: "SCE_H_SGML_ERROR",
        tags: "error",
        description: "SGML error",
    },
    crate::character_category::LexicalClass {
        value: 27,
        name: "SCE_H_SGML_SPECIAL",
        tags: "literal",
        description: "SGML special (#XXXX type)",
    },
    crate::character_category::LexicalClass {
        value: 28,
        name: "SCE_H_SGML_ENTITY",
        tags: "literal",
        description: "SGML entity",
    },
    crate::character_category::LexicalClass {
        value: 29,
        name: "SCE_H_SGML_COMMENT",
        tags: "comment",
        description: "SGML comment",
    },
    crate::character_category::LexicalClass {
        value: 30,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 31,
        name: "SCE_H_SGML_BLOCK_DEFAULT",
        tags: "default",
        description: "SGML block",
    },
];

const TAGS_THAT_DO_NOT_FOLD: [&str; 19] = [
    "area", "base", "basefont", "br", "col", "command", "embed", "frame", "hr", "img", "input",
    "isindex", "keygen", "link", "meta", "param", "source", "track", "wbr",
];

// string interpolating state
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum InterpolatingType {
    ClientJavaScript = 0,
    ServerJavaScript = 1,
}

#[derive(Clone, Debug)]
struct InterpolatingState {
    type_: InterpolatingType,
    brace_count: i32,
}

/// The HTML / XML / PHP script lexer (`LexerHTML`).
pub struct LexerHtml {
    is_xml: bool,
    is_php_script: bool,
    keywords_html: WordList,
    keywords_js: WordList,
    keywords_vb: WordList,
    keywords_py: WordList,
    keywords_php: WordList,
    keywords_sgml: WordList,
    options: OptionsHtml,
    option_set: OptionSet<OptionsHtml>,
    interpolating_at_eol: BTreeMap<SciPosition, Vec<InterpolatingState>>,
    sub_styles: SubStyles,
}

impl LexerHtml {
    fn with_variant(is_xml: bool, is_php_script: bool) -> Self {
        Self {
            is_xml,
            is_php_script,
            keywords_html: WordList::new(false),
            keywords_js: WordList::new(false),
            keywords_vb: WordList::new(false),
            keywords_py: WordList::new(false),
            keywords_php: WordList::new(false),
            keywords_sgml: WordList::new(false),
            options: OptionsHtml::default(),
            option_set: make_option_set(is_php_script),
            interpolating_at_eol: BTreeMap::new(),
            sub_styles: SubStyles::new(&STYLE_SUBABLE, SUB_STYLES_HTML, SUB_STYLES_AVAILABLE, 0),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos_arg: usize,
        length_arg: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut start_pos = start_pos_arg as SciPosition;
        let mut length = length_arg;

        let mut init_style = init_style;
        if self.is_php_script && start_pos == 0 {
            init_style = SCE_HPHP_DEFAULT;
        }

        let mut last_tag: Vec<u8> = Vec::new();
        let mut prev_word: Vec<u8> = Vec::new();
        let mut php_number = PhpNumberState::new();
        let mut php_string_delimiter: Vec<u8> = Vec::new();
        let mut state_to_print = init_style;
        let mut state = state_for_print_state(state_to_print);
        let mut mako_block_type: Vec<u8> = Vec::new();
        let mut mako_comment = 0;
        let mut django_block_type: Vec<u8> = Vec::new();
        // If inside a tag, it may be a script tag, so reread from the start of line starting tag to ensure any language tags are seen
        // PHP string can be heredoc, must find a delimiter first. Reread from beginning of line containing the string, to get the correct lineState
        if style_needs_backtrack(state) {
            while start_pos > 0 && style_needs_backtrack(styler.style_index_at(start_pos - 1)) {
                let back_line_start = styler.line_start(styler.get_line(start_pos - 1));
                length += start_pos - back_line_start;
                start_pos = back_line_start;
            }
            if start_pos > 0 {
                state = styler.style_index_at(start_pos - 1);
            } else {
                state = if self.is_php_script {
                    SCE_HPHP_DEFAULT
                } else {
                    SCE_H_DEFAULT
                };
            }
        }
        styler.start_at(start_pos as usize);

        /* Nothing handles getting out of these, so we need not start in any of them.
         * As we're at line start and they can't span lines, we'll re-detect them anyway */
        match state {
            SCE_H_QUESTION | SCE_H_XMLSTART | SCE_H_XMLEND | SCE_H_ASP => {
                state = SCE_H_DEFAULT;
            }
            _ => {}
        }

        let mut line_current = styler.get_line(start_pos);
        let line_state = if line_current > 0 {
            styler.get_line_state(line_current - 1)
        } else {
            // Default client and ASP scripting language is JavaScript
            (ScriptType::Js.as_i32() << 8) | (self.options.asp_default_language << 4)
        };
        let mut in_script_type = ScriptMode::from_i32(line_state & 0x03);

        let mut tag_state = TagState::None;
        let mut tag_dont_fold = false; //some HTML tags should not be folded
        let mut asp_script = ScriptType::from_i32((line_state >> 4) & 0x0F); // 4 bits of script name
        let mut client_script = ScriptType::from_i32((line_state >> 8) & 0x0F); // 4 bits of script name
        let mut before_pre_proc = (line_state >> 12) & 0xFF; // 8 bits of state
        let mut is_language_type = false; // type or language attribute for script tag
        let mut sgml_block_level = line_state >> 21;

        let mut script_language = script_of_state(state);
        // If eNonHtmlScript coincides with SCE_H_COMMENT, assume eScriptComment
        if in_script_type == ScriptMode::NonHtmlScript && state == SCE_H_COMMENT {
            script_language = ScriptType::Comment;
        }
        let mut before_language = script_of_state(before_pre_proc);
        let fold_html = self.options.fold_html;
        let fold = fold_html && self.options.fold;
        let fold_html_preprocessor = fold_html && self.options.fold_html_preprocessor;
        let fold_compact = self.options.fold_compact;
        let fold_comment = fold && self.options.fold_comment;
        let fold_heredoc = fold && self.options.fold_heredoc;
        let fold_xml_at_tag_open = self.is_xml && fold && self.options.fold_xml_at_tag_open;
        let case_sensitive = self.options.case_sensitive;
        let allow_scripts = self.options.allow_scripts;
        let allow_php = if self.is_xml {
            self.options.allow_php_in_xml
        } else {
            self.options.allow_php_in_html
        };
        let is_mako = self.options.is_mako;
        let is_django = self.options.is_django;
        let allow_asp = (if self.is_xml {
            self.options.allow_asp_in_xml
        } else {
            self.options.allow_asp_in_html
        }) && !is_mako
            && !is_django;
        let set_html_word = CharacterSet::new(SetBase::AlphaNum, ".-_:!#", true);
        let set_tag_continue = CharacterSet::new(SetBase::AlphaNum, ".-_:!#[", true);
        let set_attribute_continue = CharacterSet::new(SetBase::AlphaNum, ".-_:!#/", true);
        // TODO: also handle + and - (except if they're part of ++ or --) and return keywords
        let set_ok_before_jsre = CharacterSet::new(SetBase::None, "([{=,:;!%^&*|?~> ", false);
        // Only allow [A-Za-z0-9.#-_:] in entities
        let set_entity = CharacterSet::new(SetBase::AlphaNum, ".#-_:", false);

        let mut interpolating_stack: Vec<InterpolatingState> = Vec::new();
        // code copied from LexCPP
        {
            if let Some(stack) = self.interpolating_at_eol.get(&(line_current - 1)) {
                interpolating_stack = stack.clone();
            }
            self.interpolating_at_eol
                .retain(|line, _| *line < line_current);
        }
        // Deferred writes to self.interpolating_at_eol (the loop below only
        // borrows `self` immutably; the C++ map is only re-read on the next
        // Lex call, so flushing at the end is behaviour-equivalent).
        let mut pending_interpolating_writes: Vec<(SciPosition, Vec<InterpolatingState>)> =
            Vec::new();

        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut visible_chars: i32 = 0;
        let mut line_start_visible_chars: i32 = 0;
        let mut inside_regex_character_class = false; // inside regex character class []

        let mut ch_prev = i32::from(b' ');
        let mut ch = i32::from(b' ');
        let mut ch_prev_non_white = i32::from(b' ');
        // look back to set chPrevNonWhite properly for better regex colouring
        if script_language == ScriptType::Js && start_pos > 0 {
            let mut back: SciPosition = start_pos;
            let mut style = 0;
            loop {
                back -= 1;
                if back == 0 {
                    break;
                }
                style = styler.style_index_at(back);
                if style >= SCE_HJA_START && style <= SCE_HJA_TEMPLATELITERAL {
                    style -= SCE_HA_JS;
                }
                if style < SCE_HJ_DEFAULT || style > SCE_HJ_COMMENTDOC {
                    // includes SCE_HJ_COMMENT & SCE_HJ_COMMENTLINE
                    break;
                }
            }
            if crate::AnyOf!(
                style,
                SCE_HJ_SYMBOLS,
                SCE_HJ_NUMBER,
                SCE_HJ_WORD,
                SCE_HJ_KEYWORD
            ) {
                ch_prev_non_white = i32::from(styler.safe_get_char_at(back, b' '));
            }
        }

        let classifier_tags = self.sub_styles.classifier(SCE_H_TAG);
        let classifier_attributes = self.sub_styles.classifier(SCE_H_ATTRIBUTE);
        let classifier_javascript = self.sub_styles.classifier(SCE_HJ_WORD);
        let classifier_javascript_server = self.sub_styles.classifier(SCE_HJA_WORD);
        let classifier_basic = self.sub_styles.classifier(SCE_HB_WORD);
        let classifier_python = self.sub_styles.classifier(SCE_HP_WORD);
        let classifier_php = self.sub_styles.classifier(SCE_HPHP_WORD);

        styler.start_segment(start_pos as usize);
        let length_doc = start_pos + length;
        let mut i: SciPosition = start_pos;
        'main_loop: while i < length_doc {
            let ch_prev2 = ch_prev;
            ch_prev = ch;
            if !is_a_space(ch)
                && !crate::AnyOf!(state, SCE_HJ_COMMENT, SCE_HJ_COMMENTLINE, SCE_HJ_COMMENTDOC)
            {
                ch_prev_non_white = ch;
            }
            ch = i32::from(styler.char_at(i));
            let mut ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
            let ch_next2 = i32::from(styler.safe_get_char_at(i + 2, b' '));

            // Handle DBCS codepages
            if styler.is_lead_byte((ch as u8) as i8 as u8) {
                ch_prev = i32::from(b' ');
                i += 2;
                continue 'main_loop;
            }

            if (!is_a_space(ch) || !fold_compact) && fold {
                visible_chars += 1;
            }
            if !is_a_space(ch) {
                line_start_visible_chars += 1;
            }

            // decide what is the current state to print (depending of the script tag)
            state_to_print = state_print_for_state(state, in_script_type);

            // handle script folding
            if fold {
                match script_language {
                    ScriptType::Js | ScriptType::Php => {
                        //not currently supported                               case eScriptVBS:

                        if !crate::AnyOf!(
                            state,
                            SCE_HPHP_COMMENT,
                            SCE_HPHP_COMMENTLINE,
                            SCE_HJ_COMMENT,
                            SCE_HJ_COMMENTLINE,
                            SCE_HJ_COMMENTDOC
                        ) && !is_string_state(state)
                        {
                            if ch == i32::from(b'#') {
                                let mut j = i + 1;
                                while j < length_doc
                                    && crate::character_set::is_a_space_or_tab(i32::from(
                                        styler.safe_get_char_at(j, b' '),
                                    ))
                                {
                                    j += 1;
                                }
                                if styler.matches(j, b"region") || styler.matches(j, b"if") {
                                    level_current += 1;
                                } else if styler.matches(j, b"end") {
                                    level_current -= 1;
                                }
                            } else if crate::AnyOf!(ch, i32::from(b'{'), i32::from(b'}'))
                                || (fold_comment
                                    && ch == i32::from(b'/')
                                    && ch_next == i32::from(b'*'))
                            {
                                level_current +=
                                    if crate::AnyOf!(ch, i32::from(b'{'), i32::from(b'/')) {
                                        1
                                    } else {
                                        -1
                                    };
                            }
                        } else if crate::AnyOf!(
                            state,
                            SCE_HPHP_COMMENT,
                            SCE_HJ_COMMENT,
                            SCE_HJ_COMMENTDOC
                        ) && fold_comment
                            && ch == i32::from(b'*')
                            && ch_next == i32::from(b'/')
                        {
                            level_current -= 1;
                        }
                    }
                    ScriptType::Python => {
                        if state != SCE_HP_COMMENTLINE && !is_mako {
                            if ch == i32::from(b':')
                                && (ch_next == i32::from(b'\n')
                                    || (ch_next == i32::from(b'\r')
                                        && ch_next2 == i32::from(b'\n')))
                            {
                                level_current += 1;
                            } else if ch == i32::from(b'\n')
                                && !((ch_next == i32::from(b'\r'))
                                    && (ch_next2 == i32::from(b'\n')))
                                && (ch_next != i32::from(b'\n'))
                            {
                                // check if the number of tabs is lower than the level
                                const TAB_WIDTH: i32 = 8;
                                let mut find_level =
                                    (level_current & !SC_FOLDLEVELBASE) * TAB_WIDTH;
                                let mut j: SciPosition = 0;
                                while find_level > 0 {
                                    let ch_tmp = styler.safe_get_char_at(i + j + 1, b' ');
                                    if ch_tmp == b'\t' {
                                        find_level -= TAB_WIDTH;
                                    } else if ch_tmp == b' ' {
                                        find_level -= 1;
                                    } else {
                                        break;
                                    }
                                    j += 1;
                                }

                                if find_level > 0 {
                                    level_current -= find_level / TAB_WIDTH;
                                    if find_level % TAB_WIDTH != 0 {
                                        level_current -= 1;
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            if (ch == i32::from(b'\r') && ch_next != i32::from(b'\n')) || ch == i32::from(b'\n') {
                // Trigger on CR only (Mac style) or either on LF from CR+LF (Dos/Win) or on LF alone (Unix)
                // Avoid triggering two times on Dos/Win
                // New line -> record any line state onto /next/ line
                if fold {
                    let mut lev = level_prev;
                    if visible_chars == 0 {
                        lev |= SC_FOLDLEVELWHITEFLAG;
                    }
                    if level_current > level_prev && visible_chars > 0 {
                        lev |= SC_FOLDLEVELHEADERFLAG;
                    }

                    styler.set_level(line_current, lev);
                    visible_chars = 0;
                    level_prev = level_current;
                }
                styler.set_line_state(
                    line_current,
                    ((in_script_type.as_i32() & 0x03) << 0)
                        | ((asp_script.as_i32() & 0x0F) << 4)
                        | ((client_script.as_i32() & 0x0F) << 8)
                        | ((before_pre_proc & 0xFF) << 12)
                        | (sgml_block_level << 21),
                );
                if !interpolating_stack.is_empty() {
                    pending_interpolating_writes.push((line_current, interpolating_stack.clone()));
                }
                line_current += 1;
                line_start_visible_chars = 0;
            }

            // handle start of Mako comment line
            if is_mako && ch == i32::from(b'#') && ch_next == i32::from(b'#') {
                mako_comment = 1;
                state = SCE_HP_COMMENTLINE;
            }
            // handle end of Mako comment line
            else if is_mako
                && mako_comment != 0
                && crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n'))
            {
                mako_comment = 0;
                styler.colour_to((i - 1) as usize, state_to_print);
                if script_language == ScriptType::Python {
                    state = SCE_HP_DEFAULT;
                } else {
                    state = SCE_H_DEFAULT;
                }
            }
            // Allow falling through to mako handling code if newline is going to end a block
            if ((ch == i32::from(b'\r') && ch_next != i32::from(b'\n')) || ch == i32::from(b'\n'))
                && (!is_mako || mako_block_type != b"%")
            {
                // (no action, like upstream)
            }
            // Ignore everything in mako comment until the line ends
            else if is_mako && mako_comment != 0 {
                // (no action, like upstream)
            }
            // generic end of script processing
            else if (in_script_type == ScriptMode::NonHtmlScript)
                && ch == i32::from(b'<')
                && ch_next == i32::from(b'/')
            {
                // Check if it's the end of the script tag (or any other HTML tag)
                let embed_html = match state {
                    // in these cases, you can embed HTML tags (to confirm !!!!!!!!!!!!!!!!!!!!!!)
                    SCE_H_DOUBLESTRING
                    | SCE_H_SINGLESTRING
                    | SCE_HJ_COMMENT
                    | SCE_HJ_COMMENTDOC
                    //case SCE_HJ_COMMENTLINE: // removed as this is a common thing done to hide
                    // the end of script marker from some JS interpreters.
                    //case SCE_HB_COMMENTLINE:
                    | SCE_HBA_COMMENTLINE
                    | SCE_HJ_DOUBLESTRING
                    | SCE_HJ_SINGLESTRING
                    | SCE_HJ_REGEX
                    | SCE_HJ_TEMPLATELITERAL
                    | SCE_HB_STRING
                    | SCE_HBA_STRING
                    | SCE_HP_STRING
                    | SCE_HP_TRIPLE
                    | SCE_HP_TRIPLEDOUBLE
                    | SCE_HPHP_HSTRING
                    | SCE_HPHP_SIMPLESTRING
                    | SCE_HPHP_COMMENT
                    | SCE_HPHP_COMMENTLINE => true,
                    _ => {
                        // check if the closing tag is a script tag; a state
                        // without a tag name (nullptr in the reference) falls
                        // through to the end-of-script handling.
                        let tag: &[u8] = if crate::AnyOf!(state, SCE_HJ_COMMENTLINE, SCE_HB_COMMENTLINE)
                            || self.is_xml
                        {
                            b"script"
                        } else if state == SCE_H_COMMENT {
                            b"comment"
                        } else {
                            b""
                        };
                        let mut mismatch = false;
                        if !tag.is_empty() {
                            let mut j = i + 2;
                            let mut chr: i32;
                            let mut idx = 0usize;
                            loop {
                                chr = i32::from(tag[idx]);
                                idx += 1;
                                if chr == 0 {
                                    break;
                                }
                                let doc_ch = styler.safe_get_char_at(j, b' ');
                                j += 1;
                                if chr != make_lower_case(i32::from(doc_ch)) {
                                    mismatch = true;
                                    break;
                                }
                            }
                        }
                        mismatch
                    }
                };
                if !embed_html {
                    // closing tag of the script (it's a closing HTML tag anyway)
                    styler.colour_to((i - 1) as usize, state_to_print);
                    state = SCE_H_TAGUNKNOWN;
                    in_script_type = ScriptMode::Html;
                    script_language = ScriptType::None;
                    client_script = ScriptType::Js;
                    is_language_type = false;
                    i += 2;
                    visible_chars += 2;
                    tag_state = TagState::Close;
                    if fold_xml_at_tag_open {
                        level_current -= 1;
                    }
                    if !interpolating_stack.is_empty() {
                        pending_interpolating_writes
                            .push((line_current, interpolating_stack.clone()));
                        interpolating_stack.clear();
                    }
                    i += 1;
                    continue 'main_loop;
                }
            }
            /////////////////////////////////////
            // handle the start of PHP pre-processor = Non-HTML
            else if (ch == i32::from(b'<'))
                && (ch_next == i32::from(b'?'))
                && !is_php_script_state(state)
            {
                let tag =
                    seg_is_script_instruction(allow_php, state, &mut styler, i + 2, self.is_xml);
                if tag != InstructionTag::None {
                    before_language = script_language;
                    script_language = if tag == InstructionTag::Xml {
                        ScriptType::Xml
                    } else {
                        ScriptType::Php
                    };
                    styler.colour_to((i - 1) as usize, state_to_print);
                    before_pre_proc = state;
                    i += 1;
                    visible_chars += 1;
                    if tag >= InstructionTag::Echo {
                        i += if tag == InstructionTag::Echo { 1 } else { 3 };
                    }
                    if script_language == ScriptType::Xml {
                        styler.colour_to(i as usize, SCE_H_XMLSTART);
                    } else {
                        styler.colour_to(i as usize, SCE_H_QUESTION);
                    }
                    state = state_for_script(script_language);
                    in_script_type = if in_script_type == ScriptMode::NonHtmlScript {
                        ScriptMode::NonHtmlScriptPreProc
                    } else {
                        ScriptMode::NonHtmlPreProc
                    };
                    // Fold whole script, but not if the XML first tag (all XML-like tags in this case)
                    if fold_html_preprocessor && (script_language != ScriptType::Xml) {
                        level_current += 1;
                    }
                    // should be better
                    ch = i32::from(styler.safe_get_char_at(i, b' '));
                    i += 1;
                    continue 'main_loop;
                }
            }
            // handle the start Mako template Python code
            else if is_mako
                && script_language == ScriptType::None
                && ((ch == i32::from(b'<') && ch_next == i32::from(b'%'))
                    || (line_start_visible_chars == 1 && ch == i32::from(b'%'))
                    || (line_start_visible_chars == 1
                        && ch == i32::from(b'/')
                        && ch_next == i32::from(b'%'))
                    || (ch == i32::from(b'$') && ch_next == i32::from(b'{'))
                    || (ch == i32::from(b'<')
                        && ch_next == i32::from(b'/')
                        && ch_next2 == i32::from(b'%')))
            {
                if ch == i32::from(b'%') || ch == i32::from(b'/') {
                    mako_block_type = b"%".to_vec();
                } else if ch == i32::from(b'$') {
                    mako_block_type = b"{".to_vec();
                } else if ch_next == i32::from(b'/') {
                    mako_block_type = get_next_word(&mut styler, i + 3); // Tag end: </%tag>
                } else {
                    mako_block_type = get_next_word(&mut styler, i + 2); // Tag: <%tag...>
                }
                styler.colour_to((i - 1) as usize, state_to_print);
                before_pre_proc = state;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScript {
                    ScriptMode::NonHtmlScriptPreProc
                } else {
                    ScriptMode::NonHtmlPreProc
                };

                if ch_next == i32::from(b'/') {
                    i += 2;
                    visible_chars += 2;
                } else if ch != i32::from(b'%') {
                    i += 1;
                    visible_chars += 1;
                }
                state = SCE_HP_START;
                script_language = ScriptType::Python;
                styler.colour_to(i as usize, SCE_H_ASP);
                if !crate::AnyOf!(ch, i32::from(b'%'), i32::from(b'$'), i32::from(b'/')) {
                    i += mako_block_type.len() as SciPosition;
                    visible_chars += mako_block_type.len() as i32;
                    if self.keywords_py.in_list(&mako_block_type) {
                        styler.colour_to(i as usize, SCE_HP_WORD);
                    } else {
                        styler.colour_to(i as usize, SCE_H_TAGUNKNOWN);
                    }
                }

                ch = i32::from(styler.safe_get_char_at(i, b' '));
                i += 1;
                continue 'main_loop;
            }
            // handle the start/end of Django comment
            else if is_django
                && state != SCE_H_COMMENT
                && (ch == i32::from(b'{') && ch_next == i32::from(b'#'))
            {
                styler.colour_to((i - 1) as usize, state_to_print);
                before_pre_proc = state;
                before_language = script_language;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScript {
                    ScriptMode::NonHtmlScriptPreProc
                } else {
                    ScriptMode::NonHtmlPreProc
                };
                i += 1;
                visible_chars += 1;
                script_language = ScriptType::Comment;
                state = SCE_H_COMMENT;
                styler.colour_to(i as usize, SCE_H_ASP);
                ch = i32::from(styler.safe_get_char_at(i, b' '));
                i += 1;
                continue 'main_loop;
            } else if is_django
                && state == SCE_H_COMMENT
                && (ch == i32::from(b'#') && ch_next == i32::from(b'}'))
            {
                styler.colour_to((i - 1) as usize, state_to_print);
                i += 1;
                visible_chars += 1;
                styler.colour_to(i as usize, SCE_H_ASP);
                state = before_pre_proc;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScriptPreProc {
                    ScriptMode::NonHtmlScript
                } else {
                    ScriptMode::Html
                };
                script_language = before_language;
                i += 1;
                continue 'main_loop;
            }
            // handle the start Django template code
            else if is_django
                && script_language != ScriptType::Python
                && script_language != ScriptType::Comment
                && (ch == i32::from(b'{')
                    && crate::AnyOf!(ch_next, i32::from(b'%'), i32::from(b'{')))
            {
                if ch_next == i32::from(b'%') {
                    django_block_type = b"%".to_vec();
                } else {
                    django_block_type = b"{".to_vec();
                }
                styler.colour_to((i - 1) as usize, state_to_print);
                before_pre_proc = state;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScript {
                    ScriptMode::NonHtmlScriptPreProc
                } else {
                    ScriptMode::NonHtmlPreProc
                };

                i += 1;
                visible_chars += 1;
                state = SCE_HP_START;
                before_language = script_language;
                script_language = ScriptType::Python;
                styler.colour_to(i as usize, SCE_H_ASP);

                ch = i32::from(styler.safe_get_char_at(i, b' '));
                i += 1;
                continue 'main_loop;
            }
            // handle the start of ASP pre-processor = Non-HTML
            else if (ch == i32::from(b'<'))
                && (ch_next == i32::from(b'%'))
                && allow_asp
                && !is_comment_asp_state(state)
                && !is_php_string_state(state)
            {
                styler.colour_to((i - 1) as usize, state_to_print);
                before_pre_proc = state;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScript {
                    ScriptMode::NonHtmlScriptPreProc
                } else {
                    ScriptMode::NonHtmlPreProc
                };
                // fold whole script
                if fold_html_preprocessor {
                    level_current += 1;
                }
                if ch_next2 == i32::from(b'@') {
                    i += 2; // place as if it was the second next char treated
                    visible_chars += 2;
                    state = SCE_H_ASPAT;
                    script_language = ScriptType::Vbs;
                } else if (ch_next2 == i32::from(b'-'))
                    && (styler.safe_get_char_at(i + 3, b' ') == b'-')
                {
                    styler.colour_to((i + 3) as usize, SCE_H_ASP);
                    state = SCE_H_XCCOMMENT;
                    script_language = ScriptType::Vbs;
                    i += 1;
                    continue 'main_loop;
                } else {
                    if crate::AnyOf!(
                        ch_next2,
                        i32::from(b'='),
                        i32::from(b'!'),
                        i32::from(b'#'),
                        i32::from(b'$'),
                        i32::from(b':')
                    ) {
                        i += 2; // place as if it was the second next char treated
                        visible_chars += 2;
                    } else {
                        i += 1; // place as if it was the next char treated
                        visible_chars += 1;
                    }

                    state = state_for_script(asp_script);
                    script_language = asp_script;
                }
                styler.colour_to(i as usize, SCE_H_ASP);
                // should be better
                ch = i32::from(styler.safe_get_char_at(i, b' '));
                i += 1;
                continue 'main_loop;
            }
            /////////////////////////////////////
            // handle the start of SGML language (DTD)
            else if crate::AnyOf!(
                script_language,
                ScriptType::None,
                ScriptType::Xml,
                ScriptType::SgmlBlock
            ) && (ch_prev == i32::from(b'<'))
                && (ch == i32::from(b'!'))
                && crate::AnyOf!(state, SCE_H_DEFAULT, SCE_H_SGML_BLOCK_DEFAULT)
            {
                before_pre_proc = state;
                styler.colour_to((i - 2) as usize, state_to_print);
                if (state != SCE_H_SGML_BLOCK_DEFAULT)
                    && (ch_next == i32::from(b'-'))
                    && (ch_next2 == i32::from(b'-'))
                {
                    state = SCE_H_COMMENT; // wait for a pending command
                    styler.colour_to((i + 2) as usize, SCE_H_COMMENT);
                    i += 2; // follow styling after the --
                    if !self.is_xml {
                        // handle empty comment: <!-->, <!--->
                        // https://html.spec.whatwg.org/multipage/parsing.html#parse-error-abrupt-closing-of-empty-comment
                        let ch_next_ahead = i32::from(styler.safe_get_char_at(i + 1, b' '));
                        if (ch_next_ahead == i32::from(b'>'))
                            || (ch_next_ahead == i32::from(b'-')
                                && styler.safe_get_char_at(i + 2, b' ') == b'>')
                        {
                            if ch_next_ahead == i32::from(b'-') {
                                i += 1;
                            }
                            ch_prev = i32::from(b'-');
                            ch = i32::from(b'-');
                        }
                    }
                } else if (state != SCE_H_SGML_BLOCK_DEFAULT)
                    && is_word_cdata(i + 1, i + 7, &mut styler)
                {
                    state = SCE_H_CDATA;
                    styler.colour_to((i + 1) as usize, SCE_H_SGML_DEFAULT);
                    styler.colour_to((i + 1 + 5) as usize, SCE_H_SGML_COMMAND);
                    styler.colour_to((i + 1 + 5 + 1) as usize, SCE_H_SGML_DEFAULT);
                } else {
                    styler.colour_to(i as usize, SCE_H_SGML_DEFAULT); // <! is default
                    before_language = script_language;
                    script_language = ScriptType::Sgml;
                    if (ch_next == i32::from(b'-')) && (ch_next2 == i32::from(b'-')) {
                        i += 2;
                        state = SCE_H_SGML_COMMENT;
                    } else {
                        state = if ch_next == i32::from(b'[') {
                            SCE_H_SGML_DEFAULT
                        } else {
                            SCE_H_SGML_COMMAND
                        }; // wait for a pending command
                    }
                }
                // fold whole tag (-- when closing the tag)
                if fold_html_preprocessor || state == SCE_H_COMMENT || state == SCE_H_CDATA {
                    level_current += 1;
                }
                i += 1;
                continue 'main_loop;
            }
            // handle the end of Mako Python code
            else if is_mako
                && crate::AnyOf!(
                    in_script_type,
                    ScriptMode::NonHtmlPreProc,
                    ScriptMode::NonHtmlScriptPreProc
                )
                && (script_language != ScriptType::None)
                && state_allows_termination(state)
                && is_mako_block_end(ch, ch_next, &mako_block_type)
            {
                if state == SCE_H_ASPAT {
                    asp_script =
                        seg_is_scripting_indicator(&mut styler, i - 1, asp_script, asp_script);
                }
                if state == SCE_HP_WORD {
                    classify_word_htpy(
                        styler.get_start_segment() as SciPosition,
                        i - 1,
                        &self.keywords_py,
                        classifier_python,
                        &mut styler,
                        &mut prev_word,
                        in_script_type,
                        is_mako,
                    );
                } else {
                    styler.colour_to((i - 1) as usize, state_to_print);
                }
                if (mako_block_type != b"%") && (mako_block_type != b"{") && ch != i32::from(b'>') {
                    i += 1;
                    visible_chars += 1;
                } else if (mako_block_type == b"%") && ch == i32::from(b'/') {
                    i += 1;
                    visible_chars += 1;
                }
                if (mako_block_type != b"%") || ch == i32::from(b'/') {
                    styler.colour_to(i as usize, SCE_H_ASP);
                }
                state = before_pre_proc;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScriptPreProc {
                    ScriptMode::NonHtmlScript
                } else {
                    ScriptMode::Html
                };
                script_language = ScriptType::None;
                i += 1;
                continue 'main_loop;
            }
            // handle the end of Django template code
            else if is_django
                && crate::AnyOf!(
                    in_script_type,
                    ScriptMode::NonHtmlPreProc,
                    ScriptMode::NonHtmlScriptPreProc
                )
                && (script_language != ScriptType::None)
                && state_allows_termination(state)
                && is_django_block_end(ch, ch_next, &django_block_type)
            {
                if state == SCE_H_ASPAT {
                    asp_script =
                        seg_is_scripting_indicator(&mut styler, i - 1, asp_script, asp_script);
                }
                if state == SCE_HP_WORD {
                    classify_word_htpy(
                        styler.get_start_segment() as SciPosition,
                        i - 1,
                        &self.keywords_py,
                        classifier_python,
                        &mut styler,
                        &mut prev_word,
                        in_script_type,
                        is_mako,
                    );
                } else {
                    styler.colour_to((i - 1) as usize, state_to_print);
                }
                i += 1;
                visible_chars += 1;
                styler.colour_to(i as usize, SCE_H_ASP);
                state = before_pre_proc;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScriptPreProc {
                    ScriptMode::NonHtmlScript
                } else {
                    ScriptMode::Html
                };
                script_language = before_language;
                i += 1;
                continue 'main_loop;
            }
            // handle the end of a pre-processor = Non-HTML
            else if (!is_mako
                && !is_django
                && crate::AnyOf!(
                    in_script_type,
                    ScriptMode::NonHtmlPreProc,
                    ScriptMode::NonHtmlScriptPreProc
                )
                && (script_language != ScriptType::None)
                && state_allows_termination(state)
                && (ch_next == i32::from(b'>') && is_pre_processor_end_tag(state, ch)))
                || ((script_language == ScriptType::Sgml)
                    && (ch == i32::from(b'>'))
                    && !crate::AnyOf!(
                        state,
                        SCE_H_SGML_COMMENT,
                        SCE_H_SGML_DOUBLESTRING,
                        SCE_H_SGML_SIMPLESTRING
                    ))
            {
                if state == SCE_H_ASPAT {
                    asp_script =
                        seg_is_scripting_indicator(&mut styler, i - 1, asp_script, asp_script);
                }
                // Bounce out of any ASP mode
                match state {
                    SCE_HJ_WORD => classify_word_htjs(
                        styler.get_start_segment() as SciPosition,
                        i - 1,
                        &self.keywords_js,
                        classifier_javascript,
                        classifier_javascript_server,
                        &mut styler,
                        in_script_type,
                    ),
                    SCE_HB_WORD => {
                        classify_word_htvb(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_vb,
                            classifier_basic,
                            &mut styler,
                            in_script_type,
                        );
                    }
                    SCE_HP_WORD => classify_word_htpy(
                        styler.get_start_segment() as SciPosition,
                        i - 1,
                        &self.keywords_py,
                        classifier_python,
                        &mut styler,
                        &mut prev_word,
                        in_script_type,
                        is_mako,
                    ),
                    SCE_HPHP_WORD => classify_word_htphp(
                        styler.get_start_segment() as SciPosition,
                        i - 1,
                        &self.keywords_php,
                        classifier_php,
                        &mut styler,
                    ),
                    SCE_H_XCCOMMENT => {
                        styler.colour_to((i - 1) as usize, state);
                    }
                    _ => {
                        styler.colour_to((i - 1) as usize, state_to_print);
                    }
                }
                if script_language != ScriptType::Sgml {
                    i += 1;
                    visible_chars += 1;
                }
                if script_language == ScriptType::Js
                    && !interpolating_stack.is_empty()
                    && interpolating_stack.last().unwrap().type_
                        > InterpolatingType::ClientJavaScript
                {
                    pending_interpolating_writes.push((line_current, interpolating_stack.clone()));
                    while !interpolating_stack.is_empty() {
                        if interpolating_stack.last().unwrap().type_
                            <= InterpolatingType::ClientJavaScript
                        {
                            break;
                        }
                        interpolating_stack.pop();
                    }
                }
                if ch == i32::from(b'%') {
                    styler.colour_to(i as usize, SCE_H_ASP);
                } else if script_language == ScriptType::Xml {
                    styler.colour_to(i as usize, SCE_H_XMLEND);
                } else if script_language == ScriptType::Sgml {
                    styler.colour_to(i as usize, SCE_H_SGML_DEFAULT);
                } else {
                    styler.colour_to(i as usize, SCE_H_QUESTION);
                }
                state = before_pre_proc;
                in_script_type = if in_script_type == ScriptMode::NonHtmlScriptPreProc {
                    ScriptMode::NonHtmlScript
                } else {
                    ScriptMode::Html
                };
                // Unfold all scripting languages, except for XML tag
                if fold_html_preprocessor && (script_language != ScriptType::Xml) {
                    level_current -= 1;
                }
                script_language = before_language;
                i += 1;
                continue 'main_loop;
            }
            /////////////////////////////////////

            //////////////////////////////////////////////////////
            // per-state handling (the C++ switch over `state`)
            match state {
                SCE_H_DEFAULT => {
                    if ch == i32::from(b'<') {
                        // in HTML, fold on tag open and unfold on tag close
                        tag_state = if ch_next == i32::from(b'/') {
                            TagState::Close
                        } else {
                            TagState::Open
                        };
                        if fold_xml_at_tag_open
                            && !crate::AnyOf!(
                                ch_next,
                                i32::from(b'/'),
                                i32::from(b'?'),
                                i32::from(b'!'),
                                i32::from(b'-'),
                                i32::from(b'%')
                            )
                        {
                            level_current += 1;
                        }
                        if fold_xml_at_tag_open && ch_next == i32::from(b'/') {
                            level_current -= 1;
                        }
                        styler.colour_to((i - 1) as usize, state_to_print);
                        if ch_next != i32::from(b'!') {
                            state = SCE_H_TAGUNKNOWN;
                        }
                    } else if ch == i32::from(b'&') {
                        styler.colour_to((i - 1) as usize, SCE_H_DEFAULT);
                        state = SCE_H_ENTITY;
                    }
                }
                SCE_H_SGML_DEFAULT | SCE_H_SGML_BLOCK_DEFAULT => {
                    if ch == i32::from(b'"') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_SGML_DOUBLESTRING;
                    } else if ch == i32::from(b'\'') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_SGML_SIMPLESTRING;
                    } else if (ch == i32::from(b'-')) && (ch_prev == i32::from(b'-')) {
                        if (styler.get_start_segment() as SciPosition) <= (i - 2) {
                            styler.colour_to((i - 2) as usize, state_to_print);
                        }
                        state = SCE_H_SGML_COMMENT;
                    } else if ch == i32::from(b'%') && is_upper_or_lower_case(ch_next) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_SGML_ENTITY;
                    } else if ch == i32::from(b'#') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_SGML_SPECIAL;
                    } else if ch == i32::from(b'[') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        styler.colour_to(i as usize, SCE_H_SGML_DEFAULT);
                        sgml_block_level += 1;
                        script_language = ScriptType::SgmlBlock;
                        state = SCE_H_SGML_BLOCK_DEFAULT;
                    } else if ch == i32::from(b']') {
                        if sgml_block_level > 0 {
                            sgml_block_level -= 1;
                            if sgml_block_level == 0 {
                                before_pre_proc = SCE_H_DEFAULT;
                            }
                            styler.colour_to((i - 1) as usize, state_to_print);
                            styler.colour_to(i as usize, SCE_H_SGML_DEFAULT);
                            script_language = ScriptType::Sgml;
                        } else {
                            styler.colour_to((i - 1) as usize, state_to_print);
                            styler.colour_to(i as usize, SCE_H_SGML_ERROR);
                        }
                        state = SCE_H_SGML_DEFAULT;
                    }
                }
                SCE_H_SGML_COMMAND => {
                    if !issgmlwordchar(ch) {
                        if is_word_hsgml(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_sgml,
                            &mut styler,
                        ) {
                            styler.colour_to((i - 1) as usize, state_to_print);
                            state = SCE_H_SGML_1ST_PARAM;
                        } else {
                            state = SCE_H_SGML_ERROR;
                        }
                    }
                }
                SCE_H_SGML_1ST_PARAM => {
                    // wait for the beginning of the word
                    if (ch == i32::from(b'-')) && (ch_prev == i32::from(b'-')) {
                        styler.colour_to((i - 2) as usize, SCE_H_SGML_DEFAULT);
                        state = SCE_H_SGML_1ST_PARAM_COMMENT;
                    } else if issgmlwordchar(ch) {
                        styler.colour_to((i - 1) as usize, SCE_H_SGML_DEFAULT);
                        // find the length of the word
                        let mut size: SciPosition = 1;
                        while set_html_word
                            .contains(i32::from(styler.safe_get_char_at(i + size, b' ')))
                        {
                            size += 1;
                        }
                        styler.colour_to((i + size - 1) as usize, state_to_print);
                        i += size - 1;
                        visible_chars += (size - 1) as i32;
                        ch = i32::from(styler.safe_get_char_at(i, b' '));
                        state = SCE_H_SGML_DEFAULT;
                        i += 1;
                        continue 'main_loop;
                    }
                }
                SCE_H_SGML_ERROR => {
                    if (ch == i32::from(b'-')) && (ch_prev == i32::from(b'-')) {
                        styler.colour_to((i - 2) as usize, state_to_print);
                        state = SCE_H_SGML_COMMENT;
                    }
                }
                SCE_H_SGML_DOUBLESTRING => {
                    if ch == i32::from(b'"') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_H_SGML_DEFAULT;
                    }
                }
                SCE_H_SGML_SIMPLESTRING => {
                    if ch == i32::from(b'\'') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_H_SGML_DEFAULT;
                    }
                }
                SCE_H_SGML_COMMENT => {
                    if (ch == i32::from(b'-')) && (ch_prev == i32::from(b'-')) {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_H_SGML_DEFAULT;
                    }
                }
                SCE_H_CDATA => {
                    if (ch_prev2 == i32::from(b']'))
                        && (ch_prev == i32::from(b']'))
                        && (ch == i32::from(b'>'))
                    {
                        styler.colour_to((i - 3) as usize, state_to_print);
                        styler.colour_to(i as usize, SCE_H_SGML_DEFAULT);
                        state = SCE_H_DEFAULT;
                        level_current -= 1;
                    }
                }
                SCE_H_COMMENT => {
                    if (script_language != ScriptType::Comment)
                        && (ch_prev2 == i32::from(b'-'))
                        && (ch_prev == i32::from(b'-'))
                        && (ch == i32::from(b'>')
                            || (!self.is_xml
                                && ch == i32::from(b'!')
                                && ch_next == i32::from(b'>')))
                    {
                        // close HTML comment with --!>
                        // https://html.spec.whatwg.org/multipage/parsing.html#parse-error-incorrectly-closed-comment
                        if ch == i32::from(b'!') {
                            i += 1;
                        }
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_H_DEFAULT;
                        level_current -= 1;
                    }
                }
                SCE_H_SGML_1ST_PARAM_COMMENT => {
                    if (ch == i32::from(b'-')) && (ch_prev == i32::from(b'-')) {
                        styler.colour_to(i as usize, SCE_H_SGML_COMMENT);
                        state = SCE_H_SGML_1ST_PARAM;
                    }
                }
                SCE_H_SGML_SPECIAL => {
                    if !is_upper_case(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        if is_alpha_numeric(ch) {
                            state = SCE_H_SGML_ERROR;
                        } else {
                            state = SCE_H_SGML_DEFAULT;
                        }
                    }
                }
                SCE_H_SGML_ENTITY => {
                    if !is_alpha_numeric(ch)
                        && ch != i32::from(b'-')
                        && ch != i32::from(b'.')
                        && ch != i32::from(b'_')
                    {
                        styler.colour_to(
                            i as usize,
                            if ch == i32::from(b';') {
                                state_to_print
                            } else {
                                SCE_H_SGML_ERROR
                            },
                        );
                        state = default_state_for_sgml(script_language);
                    }
                }
                SCE_H_ENTITY => {
                    if ch == i32::from(b';') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_H_DEFAULT;
                    } else if !set_entity.contains(ch) {
                        styler.colour_to((i - 1) as usize, SCE_H_TAGUNKNOWN);
                        state = SCE_H_DEFAULT;
                        if !is_line_end(ch) {
                            // Retreat one byte so the character that is invalid inside entity
                            // may start something else like a tag.
                            continue 'main_loop;
                        }
                    }
                }
                SCE_H_TAGUNKNOWN => {
                    if !set_tag_continue.contains(ch)
                        && !((ch == i32::from(b'/')) && (ch_prev == i32::from(b'<')))
                    {
                        let mut e_class = classify_tag_html(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_html,
                            classifier_tags,
                            &mut styler,
                            &mut tag_dont_fold,
                            case_sensitive,
                            self.is_xml,
                            allow_scripts,
                            &TAGS_THAT_DO_NOT_FOLD,
                            &mut last_tag,
                        );
                        if crate::AnyOf!(e_class, SCE_H_SCRIPT, SCE_H_COMMENT) {
                            if tag_state == TagState::Open {
                                in_script_type = ScriptMode::NonHtmlScript;
                                script_language = if e_class == SCE_H_SCRIPT {
                                    client_script
                                } else {
                                    ScriptType::Comment
                                };
                            } else {
                                script_language = ScriptType::None;
                            }
                            is_language_type = false;
                            e_class = SCE_H_TAG;
                        }
                        if ch == i32::from(b'>') {
                            styler.colour_to(i as usize, e_class);
                            if in_script_type == ScriptMode::NonHtmlScript {
                                state = state_for_script(script_language);
                            } else {
                                state = SCE_H_DEFAULT;
                            }
                            if !(fold_xml_at_tag_open || tag_dont_fold) {
                                level_current += tag_state as i32;
                            }
                            tag_state = TagState::None;
                        } else if (ch == i32::from(b'/')) && (ch_next == i32::from(b'>')) {
                            if e_class == SCE_H_TAGUNKNOWN {
                                styler.colour_to((i + 1) as usize, SCE_H_TAGUNKNOWN);
                            } else {
                                styler.colour_to((i - 1) as usize, state_to_print);
                                styler.colour_to((i + 1) as usize, SCE_H_TAGEND);
                            }
                            i += 1;
                            ch = ch_next;
                            state = SCE_H_DEFAULT;
                            tag_state = TagState::None;
                            if fold_xml_at_tag_open {
                                level_current -= 1;
                            }
                        } else {
                            if e_class != SCE_H_TAGUNKNOWN {
                                if e_class == SCE_H_SGML_DEFAULT {
                                    tag_state = TagState::None;
                                    state = SCE_H_SGML_DEFAULT;
                                } else {
                                    state = SCE_H_OTHER;
                                }
                            }
                        }
                    }
                }
                SCE_H_ATTRIBUTE => {
                    if !set_attribute_continue.contains(ch) {
                        is_language_type = classify_attrib_html(
                            in_script_type,
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_html,
                            classifier_attributes,
                            &mut styler,
                            &last_tag,
                        );
                        if ch == i32::from(b'>') {
                            styler.colour_to(i as usize, SCE_H_TAG);
                            if in_script_type == ScriptMode::NonHtmlScript {
                                state = state_for_script(script_language);
                            } else {
                                state = SCE_H_DEFAULT;
                            }
                            if !(fold_xml_at_tag_open || tag_dont_fold) {
                                level_current += tag_state as i32;
                            }
                            tag_state = TagState::None;
                        } else if ch == i32::from(b'=') {
                            styler.colour_to(i as usize, SCE_H_OTHER);
                            state = SCE_H_VALUE;
                        } else {
                            state = SCE_H_OTHER;
                        }
                    }
                }
                SCE_H_OTHER => {
                    if ch == i32::from(b'>') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        styler.colour_to(i as usize, SCE_H_TAG);
                        if in_script_type == ScriptMode::NonHtmlScript {
                            state = state_for_script(script_language);
                        } else {
                            state = SCE_H_DEFAULT;
                        }
                        if !(fold_xml_at_tag_open || tag_dont_fold) {
                            level_current += tag_state as i32;
                        }
                        tag_state = TagState::None;
                    } else if ch == i32::from(b'"') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_DOUBLESTRING;
                    } else if ch == i32::from(b'\'') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_SINGLESTRING;
                    } else if ch == i32::from(b'=') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_H_VALUE;
                    } else if (ch == i32::from(b'/')) && (ch_next == i32::from(b'>')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        styler.colour_to((i + 1) as usize, SCE_H_TAGEND);
                        i += 1;
                        ch = ch_next;
                        state = SCE_H_DEFAULT;
                        tag_state = TagState::None;
                        if fold_xml_at_tag_open {
                            level_current -= 1;
                        }
                    } else if (ch == i32::from(b'?')) && (ch_next == i32::from(b'>')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        styler.colour_to((i + 1) as usize, SCE_H_XMLEND);
                        i += 1;
                        ch = ch_next;
                        state = SCE_H_DEFAULT;
                        tag_state = TagState::None;
                    } else if set_html_word.contains(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_H_ATTRIBUTE;
                    }
                }
                SCE_H_DOUBLESTRING => {
                    if ch == i32::from(b'"') {
                        if is_language_type {
                            script_language = seg_is_scripting_indicator(
                                &mut styler,
                                i,
                                script_language,
                                asp_script,
                            );
                            client_script = script_language;
                            is_language_type = false;
                        }
                        styler.colour_to(i as usize, SCE_H_DOUBLESTRING);
                        state = SCE_H_OTHER;
                    }
                }
                SCE_H_SINGLESTRING => {
                    if ch == i32::from(b'\'') {
                        if is_language_type {
                            script_language = seg_is_scripting_indicator(
                                &mut styler,
                                i,
                                script_language,
                                asp_script,
                            );
                            client_script = script_language;
                            is_language_type = false;
                        }
                        styler.colour_to(i as usize, SCE_H_SINGLESTRING);
                        state = SCE_H_OTHER;
                    }
                }
                SCE_H_VALUE => {
                    if !set_html_word.contains(ch) {
                        if (ch == i32::from(b'"')) && (ch_prev == i32::from(b'=')) {
                            // Should really test for being first character
                            state = SCE_H_DOUBLESTRING;
                        } else if (ch == i32::from(b'\'')) && (ch_prev == i32::from(b'=')) {
                            state = SCE_H_SINGLESTRING;
                        } else {
                            if is_number_char(i32::from(
                                styler.char_at(styler.get_start_segment() as SciPosition),
                            )) {
                                styler.colour_to((i - 1) as usize, SCE_H_NUMBER);
                            } else {
                                styler.colour_to((i - 1) as usize, state_to_print);
                            }
                            if ch == i32::from(b'>') {
                                styler.colour_to(i as usize, SCE_H_TAG);
                                if in_script_type == ScriptMode::NonHtmlScript {
                                    state = state_for_script(script_language);
                                } else {
                                    state = SCE_H_DEFAULT;
                                }
                                if !tag_dont_fold {
                                    level_current += tag_state as i32;
                                }
                                tag_state = TagState::None;
                            } else {
                                state = SCE_H_OTHER;
                            }
                        }
                    }
                }
                SCE_HJ_DEFAULT | SCE_HJ_START | SCE_HJ_SYMBOLS => {
                    if ch > i32::from(b' ')
                        || (state == SCE_HJ_START
                            && crate::AnyOf!(ch, i32::from(b' '), i32::from(b'\t')))
                    {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HJ_DEFAULT;
                    }
                }
                SCE_HJ_WORD => {
                    if !is_js_word_char(ch) {
                        classify_word_htjs(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_js,
                            classifier_javascript,
                            classifier_javascript_server,
                            &mut styler,
                            in_script_type,
                        );
                        state = SCE_HJ_DEFAULT;
                    }
                }
                SCE_HJ_COMMENT | SCE_HJ_COMMENTDOC => {
                    if (ch == i32::from(b'/')) && (ch_prev == i32::from(b'*')) {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HJ_DEFAULT;
                        ch = i32::from(b' ');
                    }
                }
                SCE_HJ_COMMENTLINE => {
                    if crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n')) {
                        styler.colour_to(
                            (i - 1) as usize,
                            state_print_for_state(SCE_HJ_COMMENTLINE, in_script_type),
                        );
                        state = SCE_HJ_DEFAULT;
                        ch = i32::from(b' ');
                    }
                }
                SCE_HJ_DOUBLESTRING => {
                    if ch == i32::from(b'\\') {
                        if crate::AnyOf!(
                            ch_next,
                            i32::from(b'"'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            i += 1;
                        }
                    } else if ch == i32::from(b'"') {
                        styler.colour_to(
                            i as usize,
                            state_print_for_state(SCE_HJ_DOUBLESTRING, in_script_type),
                        );
                        state = SCE_HJ_DEFAULT;
                        i += 1;
                        continue 'main_loop;
                    } else if is_line_end(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        if ch_prev != i32::from(b'\\')
                            && (ch_prev2 != i32::from(b'\\')
                                || ch_prev != i32::from(b'\r')
                                || ch != i32::from(b'\n'))
                        {
                            state = SCE_HJ_STRINGEOL;
                        }
                    }
                }
                SCE_HJ_SINGLESTRING => {
                    if ch == i32::from(b'\\') {
                        if crate::AnyOf!(
                            ch_next,
                            i32::from(b'"'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            i += 1;
                        }
                    } else if ch == i32::from(b'\'') {
                        styler.colour_to(
                            i as usize,
                            state_print_for_state(SCE_HJ_SINGLESTRING, in_script_type),
                        );
                        state = SCE_HJ_DEFAULT;
                        i += 1;
                        continue 'main_loop;
                    } else if is_line_end(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        if ch_prev != i32::from(b'\\')
                            && (ch_prev2 != i32::from(b'\\')
                                || ch_prev != i32::from(b'\r')
                                || ch != i32::from(b'\n'))
                        {
                            state = SCE_HJ_STRINGEOL;
                        }
                    }
                }
                SCE_HJ_TEMPLATELITERAL => {
                    if ch == i32::from(b'\\') {
                        if crate::AnyOf!(
                            ch_next,
                            i32::from(b'$'),
                            i32::from(b'`'),
                            i32::from(b'\\')
                        ) {
                            i += 1;
                        }
                    } else if (ch == i32::from(b'$')) && (ch_next == i32::from(b'{')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        styler.colour_to(
                            i as usize,
                            state_print_for_state(SCE_HJ_SYMBOLS, in_script_type),
                        );
                        let type_ = if in_script_type == ScriptMode::NonHtmlScript {
                            InterpolatingType::ClientJavaScript
                        } else {
                            InterpolatingType::ServerJavaScript
                        };
                        interpolating_stack.push(InterpolatingState {
                            type_,
                            brace_count: 0,
                        }); // braceCount will be increased later
                        level_current += 1; // fix code folding
                        i += 1;
                        ch = ch_next;
                        state = SCE_HJ_DEFAULT;
                    } else if ch == i32::from(b'`') {
                        styler.colour_to(
                            i as usize,
                            state_print_for_state(SCE_HJ_TEMPLATELITERAL, in_script_type),
                        );
                        state = SCE_HJ_DEFAULT;
                        i += 1;
                        continue 'main_loop;
                    }
                }
                SCE_HJ_STRINGEOL => {
                    if !is_line_end(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HJ_DEFAULT;
                    } else if !is_line_end(ch_next) {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HJ_DEFAULT;
                    }
                }
                SCE_HJ_REGEX => {
                    if crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n'))
                        || (ch == i32::from(b'/') && !inside_regex_character_class)
                    {
                        if ch == i32::from(b'/') {
                            while is_lower_case(ch_next) {
                                // gobble regex flags
                                i += 1;
                                ch = ch_next;
                                ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                            }
                        }
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HJ_DEFAULT;
                        i += 1;
                        continue 'main_loop;
                    } else if ch == i32::from(b'\\') {
                        // Gobble up the quoted character
                        if crate::AnyOf!(
                            ch_next,
                            i32::from(b'\\'),
                            i32::from(b'/'),
                            i32::from(b'['),
                            i32::from(b']')
                        ) {
                            i += 1;
                            ch = ch_next;
                            ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                        }
                    } else if crate::AnyOf!(ch, i32::from(b'['), i32::from(b']')) {
                        inside_regex_character_class = ch == i32::from(b'[');
                    }
                }
                SCE_HB_DEFAULT | SCE_HB_START => {
                    if ch > i32::from(b' ')
                        || (state == SCE_HB_START
                            && crate::AnyOf!(ch, i32::from(b' '), i32::from(b'\t')))
                    {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HB_DEFAULT;
                    }
                }
                SCE_HB_WORD => {
                    if !is_a_word_char(ch) {
                        state = classify_word_htvb(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_vb,
                            classifier_basic,
                            &mut styler,
                            in_script_type,
                        );
                    }
                }
                SCE_HB_STRING => {
                    if ch == i32::from(b'"') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HB_DEFAULT;
                        i += 1;
                        continue 'main_loop;
                    } else if crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HB_STRINGEOL;
                    }
                }
                SCE_HB_COMMENTLINE => {
                    if crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HB_DEFAULT;
                    }
                }
                SCE_HB_STRINGEOL => {
                    if !is_line_end(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HB_DEFAULT;
                    } else if !is_line_end(ch_next) {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HB_DEFAULT;
                    }
                }
                SCE_HP_DEFAULT | SCE_HP_START => {
                    if is_a_word_start(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HP_WORD;
                    } else if (ch == i32::from(b'<'))
                        && (ch_next == i32::from(b'!'))
                        && (ch_next2 == i32::from(b'-'))
                        && styler.safe_get_char_at(i + 3, b' ') == b'-'
                    {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HP_COMMENTLINE;
                    } else if ch == i32::from(b'#') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HP_COMMENTLINE;
                    } else if ch == i32::from(b'"') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        if (ch_next == i32::from(b'"')) && (ch_next2 == i32::from(b'"')) {
                            i += 2;
                            state = SCE_HP_TRIPLEDOUBLE;
                            ch = i32::from(b' ');
                            ch_prev = i32::from(b' ');
                            ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                        } else {
                            state = SCE_HP_STRING;
                        }
                    } else if ch == i32::from(b'\'') {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        if (ch_next == i32::from(b'\'')) && (ch_next2 == i32::from(b'\'')) {
                            i += 2;
                            state = SCE_HP_TRIPLE;
                            ch = i32::from(b' ');
                            ch_prev = i32::from(b' ');
                            ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                        } else {
                            state = SCE_HP_CHARACTER;
                        }
                    } else if is_operator(ch) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        styler.colour_to(
                            i as usize,
                            state_print_for_state(SCE_HP_OPERATOR, in_script_type),
                        );
                    } else if crate::AnyOf!(ch, i32::from(b' '), i32::from(b'\t')) {
                        if state == SCE_HP_START {
                            styler.colour_to((i - 1) as usize, state_to_print);
                            state = SCE_HP_DEFAULT;
                        }
                    }
                }
                SCE_HP_WORD => {
                    if !is_a_word_char(ch) {
                        classify_word_htpy(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_py,
                            classifier_python,
                            &mut styler,
                            &mut prev_word,
                            in_script_type,
                            is_mako,
                        );
                        state = SCE_HP_DEFAULT;
                        if ch == i32::from(b'#') {
                            state = SCE_HP_COMMENTLINE;
                        } else if ch == i32::from(b'"') {
                            if (ch_next == i32::from(b'"')) && (ch_next2 == i32::from(b'"')) {
                                i += 2;
                                state = SCE_HP_TRIPLEDOUBLE;
                                ch = i32::from(b' ');
                                ch_prev = i32::from(b' ');
                                ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                            } else {
                                state = SCE_HP_STRING;
                            }
                        } else if ch == i32::from(b'\'') {
                            if (ch_next == i32::from(b'\'')) && (ch_next2 == i32::from(b'\'')) {
                                i += 2;
                                state = SCE_HP_TRIPLE;
                                ch = i32::from(b' ');
                                ch_prev = i32::from(b' ');
                                ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                            } else {
                                state = SCE_HP_CHARACTER;
                            }
                        } else if is_operator(ch) {
                            styler.colour_to(
                                i as usize,
                                state_print_for_state(SCE_HP_OPERATOR, in_script_type),
                            );
                        }
                    }
                }
                SCE_HP_COMMENTLINE => {
                    if crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HP_DEFAULT;
                    }
                }
                SCE_HP_STRING => {
                    if ch == i32::from(b'\\') {
                        if crate::AnyOf!(
                            ch_next,
                            i32::from(b'"'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            i += 1;
                            ch = ch_next;
                            ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                        }
                    } else if ch == i32::from(b'"') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HP_DEFAULT;
                    }
                }
                SCE_HP_CHARACTER => {
                    if ch == i32::from(b'\\') {
                        if crate::AnyOf!(
                            ch_next,
                            i32::from(b'"'),
                            i32::from(b'\''),
                            i32::from(b'\\')
                        ) {
                            i += 1;
                            ch = ch_next;
                            ch_next = i32::from(styler.safe_get_char_at(i + 1, b' '));
                        }
                    } else if ch == i32::from(b'\'') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HP_DEFAULT;
                    }
                }
                SCE_HP_TRIPLE => {
                    if (ch == i32::from(b'\''))
                        && (ch_prev == i32::from(b'\''))
                        && (ch_prev2 == i32::from(b'\''))
                    {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HP_DEFAULT;
                    }
                }
                SCE_HP_TRIPLEDOUBLE => {
                    if (ch == i32::from(b'"'))
                        && (ch_prev == i32::from(b'"'))
                        && (ch_prev2 == i32::from(b'"'))
                    {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HP_DEFAULT;
                    }
                }
                ///////////// start - PHP state handling
                SCE_HPHP_WORD => {
                    if !is_php_word_char(ch) {
                        classify_word_htphp(
                            styler.get_start_segment() as SciPosition,
                            i - 1,
                            &self.keywords_php,
                            classifier_php,
                            &mut styler,
                        );
                        if (ch == i32::from(b'/')) && (ch_next == i32::from(b'*')) {
                            i += 1;
                            state = SCE_HPHP_COMMENT;
                        } else if (ch == i32::from(b'/')) && (ch_next == i32::from(b'/')) {
                            i += 1;
                            state = SCE_HPHP_COMMENTLINE;
                        } else if (ch == i32::from(b'#')) && (ch_next != i32::from(b'[')) {
                            state = SCE_HPHP_COMMENTLINE;
                        } else if ch == i32::from(b'"') {
                            state = SCE_HPHP_HSTRING;
                            php_string_delimiter = b"\"".to_vec();
                        } else if styler.matches(i, b"<<<") {
                            let mut is_simple_string = false;
                            i = find_php_string_delimiter(
                                &mut php_string_delimiter,
                                i + 3,
                                length_doc,
                                &mut styler,
                                &mut is_simple_string,
                            );
                            if !php_string_delimiter.is_empty() {
                                state = if is_simple_string {
                                    SCE_HPHP_SIMPLESTRING
                                } else {
                                    SCE_HPHP_HSTRING
                                };
                                if fold_heredoc {
                                    level_current += 1;
                                }
                            }
                        } else if ch == i32::from(b'\'') {
                            state = SCE_HPHP_SIMPLESTRING;
                            php_string_delimiter = b"\'".to_vec();
                        } else if (ch == i32::from(b'$'))
                            && (is_php_word_start(ch_next) || ch_next == i32::from(b'$'))
                        {
                            state = SCE_HPHP_VARIABLE;
                        } else if is_operator(ch) {
                            state = SCE_HPHP_OPERATOR;
                        } else {
                            state = SCE_HPHP_DEFAULT;
                        }
                    }
                }
                SCE_HPHP_NUMBER => {
                    if php_number.check(ch_next, ch_next2) {
                        styler.colour_to(
                            i as usize,
                            if php_number.is_invalid() {
                                SCE_HPHP_DEFAULT
                            } else {
                                SCE_HPHP_NUMBER
                            },
                        );
                        state = SCE_HPHP_DEFAULT;
                    }
                }
                SCE_HPHP_VARIABLE => {
                    if !is_php_word_char(ch_next) {
                        styler.colour_to(i as usize, SCE_HPHP_VARIABLE);
                        state = SCE_HPHP_DEFAULT;
                    }
                }
                SCE_HPHP_COMMENT => {
                    if (ch == i32::from(b'/')) && (ch_prev == i32::from(b'*')) {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HPHP_DEFAULT;
                    }
                }
                SCE_HPHP_COMMENTLINE => {
                    if crate::AnyOf!(ch, i32::from(b'\r'), i32::from(b'\n')) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HPHP_DEFAULT;
                    }
                }
                SCE_HPHP_HSTRING => {
                    if (ch == i32::from(b'\\'))
                        && ((php_string_delimiter == b"\"")
                            || ch_next == i32::from(b'$')
                            || ch_next == i32::from(b'{'))
                    {
                        // skip the next char
                        i += 1;
                    } else if (((ch == i32::from(b'{')) && (ch_next == i32::from(b'$')))
                        || ((ch == i32::from(b'$')) && (ch_next == i32::from(b'{'))))
                        && is_php_word_start(ch_next2)
                    {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HPHP_COMPLEX_VARIABLE;
                    } else if (ch == i32::from(b'$')) && is_php_word_start(ch_next) {
                        styler.colour_to((i - 1) as usize, state_to_print);
                        state = SCE_HPHP_HSTRING_VARIABLE;
                    } else if styler.matches(i, &php_string_delimiter) {
                        if php_string_delimiter == b"\"" {
                            styler.colour_to(i as usize, state_to_print);
                            state = SCE_HPHP_DEFAULT;
                        } else if line_start_visible_chars == 1 {
                            let psd_length = php_string_delimiter.len() as SciPosition;
                            if !is_php_word_char(i32::from(
                                styler.safe_get_char_at(i + psd_length, b' '),
                            )) {
                                i += (if (i + psd_length) < length_doc {
                                    psd_length
                                } else {
                                    length_doc
                                }) - 1;
                                styler.colour_to(i as usize, state_to_print);
                                state = SCE_HPHP_DEFAULT;
                                if fold_heredoc {
                                    level_current -= 1;
                                }
                            }
                        }
                    }
                }
                SCE_HPHP_SIMPLESTRING => {
                    if php_string_delimiter == b"\'" {
                        if ch == i32::from(b'\\') {
                            // skip the next char
                            i += 1;
                        } else if ch == i32::from(b'\'') {
                            styler.colour_to(i as usize, state_to_print);
                            state = SCE_HPHP_DEFAULT;
                        }
                    } else if (line_start_visible_chars == 1)
                        && styler.matches(i, &php_string_delimiter)
                    {
                        let psd_length = php_string_delimiter.len() as SciPosition;
                        if !is_php_word_char(i32::from(
                            styler.safe_get_char_at(i + psd_length, b' '),
                        )) {
                            i += (if (i + psd_length) < length_doc {
                                psd_length
                            } else {
                                length_doc
                            }) - 1;
                            styler.colour_to(i as usize, state_to_print);
                            state = SCE_HPHP_DEFAULT;
                            if fold_heredoc {
                                level_current -= 1;
                            }
                        }
                    }
                }
                SCE_HPHP_HSTRING_VARIABLE => {
                    if !is_php_word_char(ch_next) {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HPHP_HSTRING;
                    }
                }
                SCE_HPHP_COMPLEX_VARIABLE => {
                    if ch == i32::from(b'}') {
                        styler.colour_to(i as usize, state_to_print);
                        state = SCE_HPHP_HSTRING;
                    }
                }
                SCE_HPHP_OPERATOR | SCE_HPHP_DEFAULT => {
                    styler.colour_to((i - 1) as usize, state_to_print);
                    if php_number.init(ch, ch_next, ch_next2) {
                        if php_number.is_finished() {
                            styler.colour_to(
                                i as usize,
                                if php_number.is_invalid() {
                                    SCE_HPHP_DEFAULT
                                } else {
                                    SCE_HPHP_NUMBER
                                },
                            );
                            state = SCE_HPHP_DEFAULT;
                        } else {
                            state = SCE_HPHP_NUMBER;
                        }
                    } else if is_php_word_start(ch) {
                        state = SCE_HPHP_WORD;
                    } else if (ch == i32::from(b'/')) && (ch_next == i32::from(b'*')) {
                        i += 1;
                        state = SCE_HPHP_COMMENT;
                    } else if (ch == i32::from(b'/')) && (ch_next == i32::from(b'/')) {
                        i += 1;
                        state = SCE_HPHP_COMMENTLINE;
                    } else if (ch == i32::from(b'#')) && (ch_next != i32::from(b'[')) {
                        state = SCE_HPHP_COMMENTLINE;
                    } else if ch == i32::from(b'"') {
                        state = SCE_HPHP_HSTRING;
                        php_string_delimiter = b"\"".to_vec();
                    } else if styler.matches(i, b"<<<") {
                        let mut is_simple_string = false;
                        i = find_php_string_delimiter(
                            &mut php_string_delimiter,
                            i + 3,
                            length_doc,
                            &mut styler,
                            &mut is_simple_string,
                        );
                        if !php_string_delimiter.is_empty() {
                            state = if is_simple_string {
                                SCE_HPHP_SIMPLESTRING
                            } else {
                                SCE_HPHP_HSTRING
                            };
                            if fold_heredoc {
                                level_current += 1;
                            }
                        }
                    } else if ch == i32::from(b'\'') {
                        state = SCE_HPHP_SIMPLESTRING;
                        php_string_delimiter = b"\'".to_vec();
                    } else if (ch == i32::from(b'$'))
                        && (is_php_word_start(ch_next) || ch_next == i32::from(b'$'))
                    {
                        state = SCE_HPHP_VARIABLE;
                    } else if is_operator(ch) {
                        state = SCE_HPHP_OPERATOR;
                    } else if (state == SCE_HPHP_OPERATOR) && (is_a_space(ch)) {
                        state = SCE_HPHP_DEFAULT;
                    }
                }
                _ => {}
            }

            // Some of the above terminated their lexeme
            if state == SCE_HJ_DEFAULT {
                // One of the above succeeded
                if ch == i32::from(b'/') && ch_next == i32::from(b'*') {
                    i += 1;
                    if ch_next2 == i32::from(b'*') {
                        state = SCE_HJ_COMMENTDOC;
                    } else {
                        state = SCE_HJ_COMMENT;
                    }
                } else if ch == i32::from(b'/') && ch_next == i32::from(b'/') {
                    state = SCE_HJ_COMMENTLINE;
                } else if ch == i32::from(b'/')
                    && set_ok_before_jsre.contains(ch_prev_non_white)
                    && check_regex_closed(&mut styler, i)
                {
                    inside_regex_character_class = false;
                    state = SCE_HJ_REGEX;
                } else if ch == i32::from(b'"') {
                    state = SCE_HJ_DOUBLESTRING;
                } else if ch == i32::from(b'\'') {
                    state = SCE_HJ_SINGLESTRING;
                } else if ch == i32::from(b'`') {
                    state = SCE_HJ_TEMPLATELITERAL;
                } else if is_js_word_start(ch) {
                    state = SCE_HJ_WORD;
                } else if (ch == i32::from(b'<'))
                    && (ch_next == i32::from(b'!'))
                    && (ch_next2 == i32::from(b'-'))
                    && styler.safe_get_char_at(i + 3, b' ') == b'-'
                {
                    state = SCE_HJ_COMMENTLINE;
                } else if (ch == i32::from(b'-'))
                    && (ch_next == i32::from(b'-'))
                    && (ch_next2 == i32::from(b'>'))
                {
                    state = SCE_HJ_COMMENTLINE;
                } else if is_operator(ch) {
                    if !interpolating_stack.is_empty() {
                        if ch == i32::from(b'{') {
                            interpolating_stack.last_mut().unwrap().brace_count += 1;
                        } else if ch == i32::from(b'}') {
                            interpolating_stack.last_mut().unwrap().brace_count -= 1;
                            if interpolating_stack.last().unwrap().brace_count == 0 {
                                interpolating_stack.pop();
                                state = SCE_HJ_TEMPLATELITERAL;
                            }
                        }
                    }
                    styler.colour_to(
                        i as usize,
                        state_print_for_state(SCE_HJ_SYMBOLS, in_script_type),
                    );
                }
            } else if state == SCE_HB_DEFAULT {
                // One of the above succeeded
                if ch == i32::from(b'"') {
                    state = SCE_HB_STRING;
                } else if ch == i32::from(b'\'') {
                    state = SCE_HB_COMMENTLINE;
                } else if is_a_word_start(ch) {
                    state = SCE_HB_WORD;
                } else if (ch == i32::from(b'<'))
                    && (ch_next == i32::from(b'!'))
                    && (ch_next2 == i32::from(b'-'))
                    && styler.safe_get_char_at(i + 3, b' ') == b'-'
                {
                    state = SCE_HB_COMMENTLINE;
                } else if (ch == i32::from(b'-'))
                    && (ch_next == i32::from(b'-'))
                    && (ch_next2 == i32::from(b'>'))
                {
                    state = SCE_HB_COMMENTLINE;
                } else if is_operator(ch) {
                    styler.colour_to(
                        i as usize,
                        state_print_for_state(SCE_HB_DEFAULT, in_script_type),
                    );
                }
            }

            i += 1;
        }

        match state {
            SCE_HJ_WORD => classify_word_htjs(
                styler.get_start_segment() as SciPosition,
                length_doc - 1,
                &self.keywords_js,
                classifier_javascript,
                classifier_javascript_server,
                &mut styler,
                in_script_type,
            ),
            SCE_HB_WORD => {
                classify_word_htvb(
                    styler.get_start_segment() as SciPosition,
                    length_doc - 1,
                    &self.keywords_vb,
                    classifier_basic,
                    &mut styler,
                    in_script_type,
                );
            }
            SCE_HP_WORD => classify_word_htpy(
                styler.get_start_segment() as SciPosition,
                length_doc - 1,
                &self.keywords_py,
                classifier_python,
                &mut styler,
                &mut prev_word,
                in_script_type,
                is_mako,
            ),
            SCE_HPHP_WORD => classify_word_htphp(
                styler.get_start_segment() as SciPosition,
                length_doc - 1,
                &self.keywords_php,
                classifier_php,
                &mut styler,
            ),
            _ => {
                state_to_print = state_print_for_state(state, in_script_type);
                if (styler.get_start_segment() as SciPosition) < length_doc {
                    styler.colour_to((length_doc - 1) as usize, state_to_print);
                }
            }
        }

        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        if fold {
            let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
            styler.set_level(line_current, level_prev | flags_next);
        }
        styler.flush();
        for (line, stack) in pending_interpolating_writes {
            self.interpolating_at_eol.insert(line, stack);
        }
    }
}

impl Default for LexerHtml {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerHtml {
    /// Create the `hypertext` (HTML) lexer.
    pub fn new() -> Self {
        Self::with_variant(false, false)
    }

    /// Create the `xml` lexer.
    pub fn new_xml() -> Self {
        Self::with_variant(true, false)
    }

    /// Create the `phpscript` lexer.
    pub fn new_php_script() -> Self {
        Self::with_variant(false, true)
    }

    fn lexical_classes(&self) -> &'static [crate::character_category::LexicalClass] {
        if self.is_xml {
            LEXICAL_CLASSES_XML
        } else {
            LEXICAL_CLASSES_HTML
        }
    }
}

impl Lexer5 for LexerHtml {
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
        let target = match n {
            0 => Some((&mut self.keywords_html, true)),
            1 => Some((&mut self.keywords_js, false)),
            2 => Some((&mut self.keywords_vb, true)),
            3 => Some((&mut self.keywords_py, false)),
            4 => Some((&mut self.keywords_php, false)),
            5 => Some((&mut self.keywords_sgml, false)),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some((word_list, lower_case)) = target {
            if word_list.set(wl, lower_case) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.colourise(start_pos, length, init_style, doc);
    }

    // No Fold: all folding performs in Lex, like the reference lexer.
    fn fold(
        &mut self,
        _start_pos: usize,
        _length: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
    }

    fn named_styles(&mut self) -> i32 {
        self.lexical_classes().len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        let classes = self.lexical_classes();
        if (style as usize) < classes.len() {
            classes[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        let classes = self.lexical_classes();
        if (style as usize) < classes.len() {
            classes[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        let classes = self.lexical_classes();
        if (style as usize) < classes.len() {
            classes[style as usize].description.to_string()
        } else {
            String::new()
        }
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
        let style_base = self.sub_styles.base_style(style);
        let lower_case = crate::AnyOf!(style_base, SCE_H_TAG, SCE_H_ATTRIBUTE, SCE_HB_WORD);
        self.sub_styles
            .set_identifiers(style, identifiers, lower_case);
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        0
    }

    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        STYLE_SUBABLE.iter().map(|v| *v as u8).collect()
    }

    fn get_name(&mut self) -> String {
        if self.is_xml {
            "xml".to_string()
        } else if self.is_php_script {
            "phpscript".to_string()
        } else {
            "hypertext".to_string()
        }
    }

    fn get_identifier(&mut self) -> i32 {
        if self.is_xml {
            SCLEX_XML
        } else if self.is_php_script {
            SCLEX_PHPSCRIPT
        } else {
            SCLEX_HTML
        }
    }
}

/// The `hypertext` lexer (HTML with embedded scripts).
pub struct LexerHypertext(LexerHtml);

impl Default for LexerHypertext {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerHypertext {
    /// Create the `hypertext` lexer.
    pub fn new() -> Self {
        Self(LexerHtml::new())
    }
}

/// The `xml` lexer.
pub struct LexerXml(LexerHtml);

impl Default for LexerXml {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerXml {
    /// Create the `xml` lexer.
    pub fn new() -> Self {
        Self(LexerHtml::new_xml())
    }
}

/// The `phpscript` lexer (a plain PHP file).
pub struct LexerPhpScript(LexerHtml);

impl Default for LexerPhpScript {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPhpScript {
    /// Create the `phpscript` lexer.
    pub fn new() -> Self {
        Self(LexerHtml::new_php_script())
    }
}

impl Lexer5 for LexerHypertext {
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
    fn allocate_sub_styles(&mut self, style_base: i32, number_styles: i32) -> i32 {
        self.0.allocate_sub_styles(style_base, number_styles)
    }
    fn sub_styles_start(&mut self, style_base: i32) -> i32 {
        self.0.sub_styles_start(style_base)
    }
    fn sub_styles_length(&mut self, style_base: i32) -> i32 {
        self.0.sub_styles_length(style_base)
    }
    fn style_from_sub_style(&mut self, sub_style: i32) -> i32 {
        self.0.style_from_sub_style(sub_style)
    }
    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        self.0.primary_style_from_style(style)
    }
    fn free_sub_styles(&mut self) {
        self.0.free_sub_styles()
    }
    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.0.set_identifiers(style, identifiers)
    }
    fn distance_to_secondary_styles(&mut self) -> i32 {
        self.0.distance_to_secondary_styles()
    }
    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        self.0.get_sub_style_bases()
    }
    fn get_name(&mut self) -> String {
        self.0.get_name()
    }
    fn get_identifier(&mut self) -> i32 {
        self.0.get_identifier()
    }
}

impl Lexer5 for LexerXml {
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
    fn allocate_sub_styles(&mut self, style_base: i32, number_styles: i32) -> i32 {
        self.0.allocate_sub_styles(style_base, number_styles)
    }
    fn sub_styles_start(&mut self, style_base: i32) -> i32 {
        self.0.sub_styles_start(style_base)
    }
    fn sub_styles_length(&mut self, style_base: i32) -> i32 {
        self.0.sub_styles_length(style_base)
    }
    fn style_from_sub_style(&mut self, sub_style: i32) -> i32 {
        self.0.style_from_sub_style(sub_style)
    }
    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        self.0.primary_style_from_style(style)
    }
    fn free_sub_styles(&mut self) {
        self.0.free_sub_styles()
    }
    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.0.set_identifiers(style, identifiers)
    }
    fn distance_to_secondary_styles(&mut self) -> i32 {
        self.0.distance_to_secondary_styles()
    }
    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        self.0.get_sub_style_bases()
    }
    fn get_name(&mut self) -> String {
        self.0.get_name()
    }
    fn get_identifier(&mut self) -> i32 {
        self.0.get_identifier()
    }
}

impl Lexer5 for LexerPhpScript {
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
    fn allocate_sub_styles(&mut self, style_base: i32, number_styles: i32) -> i32 {
        self.0.allocate_sub_styles(style_base, number_styles)
    }
    fn sub_styles_start(&mut self, style_base: i32) -> i32 {
        self.0.sub_styles_start(style_base)
    }
    fn sub_styles_length(&mut self, style_base: i32) -> i32 {
        self.0.sub_styles_length(style_base)
    }
    fn style_from_sub_style(&mut self, sub_style: i32) -> i32 {
        self.0.style_from_sub_style(sub_style)
    }
    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        self.0.primary_style_from_style(style)
    }
    fn free_sub_styles(&mut self) {
        self.0.free_sub_styles()
    }
    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.0.set_identifiers(style, identifiers)
    }
    fn distance_to_secondary_styles(&mut self) -> i32 {
        self.0.distance_to_secondary_styles()
    }
    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        self.0.get_sub_style_bases()
    }
    fn get_name(&mut self) -> String {
        self.0.get_name()
    }
    fn get_identifier(&mut self) -> i32 {
        self.0.get_identifier()
    }
}

/// Module descriptor for the `hypertext` (HTML) lexer.
pub static LM_HYPERTEXT: LexerModule = LexerModule {
    language: SCLEX_HTML,
    language_name: "hypertext",
    word_list_descriptions: Some(&HTML_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES_HTML,
    factory: || Box::new(LexerHypertext::new()),
};

/// Module descriptor for the `xml` lexer.
pub static LM_XML: LexerModule = LexerModule {
    language: SCLEX_XML,
    language_name: "xml",
    word_list_descriptions: Some(&HTML_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES_XML,
    factory: || Box::new(LexerXml::new()),
};

/// Module descriptor for the `phpscript` lexer.
pub static LM_PHPSCRIPT: LexerModule = LexerModule {
    language: SCLEX_PHPSCRIPT,
    language_name: "phpscript",
    word_list_descriptions: Some(&PHPSCRIPT_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES_HTML,
    factory: || Box::new(LexerPhpScript::new()),
};
