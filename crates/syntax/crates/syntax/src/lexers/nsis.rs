//! Lexer for NSIS.
//!
//! Port of Lexilla's `lexers/LexNsis.cxx`: `;`/`#` line comments with `\`
//! continuations, `/* */` comment boxes, the three quote styles with
//! `$\` escapes and `$VAR`/`${VAR}` highlighting inside strings,
//! `!macro`/`!if`/`Section`/`Function`/`PageEx` word classification with
//! the `nsis.ignorecase` and `nsis.uservars` properties, numbers, and
//! argument-word folding with next-line `!else` handling.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::needless_return
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{equal_case_insensitive, make_lower_case_byte};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const NSIS_WORD_LISTS: &[&str] = &["Functions", "Variables", "Lables", "UserDefined"];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer NSIS SCLEX_NSIS SCE_NSIS_:
    LexicalClass {
        value: 0,
        name: "SCE_NSIS_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_NSIS_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_NSIS_STRINGDQ",
        tags: "literal string",
        description: "String double quoted",
    },
    LexicalClass {
        value: 3,
        name: "SCE_NSIS_STRINGLQ",
        tags: "literal string",
        description: "String left quoted",
    },
    LexicalClass {
        value: 4,
        name: "SCE_NSIS_STRINGRQ",
        tags: "literal string",
        description: "String right quoted",
    },
    LexicalClass {
        value: 5,
        name: "SCE_NSIS_FUNCTION",
        tags: "keyword",
        description: "Function",
    },
    LexicalClass {
        value: 6,
        name: "SCE_NSIS_VARIABLE",
        tags: "identifier",
        description: "Variable",
    },
    LexicalClass {
        value: 7,
        name: "SCE_NSIS_LABEL",
        tags: "label",
        description: "Label",
    },
    LexicalClass {
        value: 8,
        name: "SCE_NSIS_USERDEFINED",
        tags: "identifier",
        description: "User defined",
    },
    LexicalClass {
        value: 9,
        name: "SCE_NSIS_SECTIONDEF",
        tags: "keyword",
        description: "Section",
    },
    LexicalClass {
        value: 10,
        name: "SCE_NSIS_SUBSECTIONDEF",
        tags: "keyword",
        description: "Sub section",
    },
    LexicalClass {
        value: 11,
        name: "SCE_NSIS_IFDEFINEDEF",
        tags: "keyword preprocessor",
        description: "If define",
    },
    LexicalClass {
        value: 12,
        name: "SCE_NSIS_MACRODEF",
        tags: "keyword preprocessor",
        description: "Macro",
    },
    LexicalClass {
        value: 13,
        name: "SCE_NSIS_STRINGVAR",
        tags: "identifier",
        description: "String variable",
    },
    LexicalClass {
        value: 14,
        name: "SCE_NSIS_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 15,
        name: "SCE_NSIS_SECTIONGROUP",
        tags: "keyword",
        description: "Section group",
    },
    LexicalClass {
        value: 16,
        name: "SCE_NSIS_PAGEEX",
        tags: "keyword",
        description: "PageEx",
    },
    LexicalClass {
        value: 17,
        name: "SCE_NSIS_FUNCTIONDEF",
        tags: "keyword",
        description: "Function definition",
    },
    LexicalClass {
        value: 18,
        name: "SCE_NSIS_COMMENTBOX",
        tags: "comment block",
        description: "Comment box",
    },
];

fn is_nsis_number(ch: u8) -> bool {
    ch.is_ascii_digit()
}

fn is_nsis_char(ch: u8) -> bool {
    ch == b'.'
        || ch == b'_'
        || is_nsis_number(ch)
        || ch.is_ascii_uppercase()
        || ch.is_ascii_lowercase()
}

fn is_nsis_letter(ch: u8) -> bool {
    ch.is_ascii_uppercase() || ch.is_ascii_lowercase()
}

/// `NsisNextLineHasElse`.
fn nsis_next_line_has_else(start: usize, end: usize, styler: &mut LexAccessor<'_>) -> bool {
    let mut n_next_line: isize = -1;
    for i in start..end {
        let c_next = styler.safe_get_char_at(i as isize, b' ');
        if c_next == b'\n' {
            n_next_line = i as isize + 1;
            break;
        }
    }

    if n_next_line == -1 {
        // We never found the next line...
        return false;
    }

    for first_char in n_next_line..end as isize {
        let c_next = styler.safe_get_char_at(first_char, b' ');
        if c_next == b' ' {
            continue;
        }
        if c_next == b'\t' {
            continue;
        }
        if c_next == b'!' && styler.matches(first_char, b"!else") {
            return true;
        }
        break;
    }

    false
}

/// `NsisCmp` (0 when equal).
fn nsis_cmp(s1: &[u8], s2: &[u8], b_ignore_case: bool) -> bool {
    if b_ignore_case {
        let s1_str = String::from_utf8_lossy(s1).into_owned();
        let s2_str = String::from_utf8_lossy(s2).into_owned();
        equal_case_insensitive(&s1_str, &s2_str)
    } else {
        s1 == s2
    }
}

/// `calculateFoldNsis`.
#[allow(clippy::too_many_arguments)]
fn calculate_fold_nsis(
    start: usize,
    end: usize,
    foldlevel: i32,
    styler: &mut LexAccessor<'_>,
    b_else: bool,
    fold_utility_cmd: bool,
    ignore_case: bool,
) -> i32 {
    let style = styler.style_index_at(end as isize);

    // If the word is too long, it is not what we are looking for
    if end - start > 20 {
        return foldlevel;
    }

    if fold_utility_cmd {
        // Check the style at this point, if it is not valid, then return zero
        if style != SCE_NSIS_FUNCTIONDEF
            && style != SCE_NSIS_SECTIONDEF
            && style != SCE_NSIS_SUBSECTIONDEF
            && style != SCE_NSIS_IFDEFINEDEF
            && style != SCE_NSIS_MACRODEF
            && style != SCE_NSIS_SECTIONGROUP
            && style != SCE_NSIS_PAGEEX
        {
            return foldlevel;
        }
    } else if style != SCE_NSIS_FUNCTIONDEF
        && style != SCE_NSIS_SECTIONDEF
        && style != SCE_NSIS_SUBSECTIONDEF
        && style != SCE_NSIS_SECTIONGROUP
        && style != SCE_NSIS_PAGEEX
    {
        return foldlevel;
    }

    let mut new_foldlevel = foldlevel;

    let mut s = [0u8; 20]; // The key word we are looking for has atmost 13 characters
    for (i, item) in s.iter_mut().enumerate().take((end - start + 1).min(19)) {
        *item = styler.char_at((start + i) as isize);
        if ignore_case {
            *item = make_lower_case_byte(*item);
        }
    }
    let s_len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
    let word = &s[..s_len];

    if word.first() == Some(&b'!') {
        if nsis_cmp(word, b"!ifndef", ignore_case)
            || nsis_cmp(word, b"!ifdef", ignore_case)
            || nsis_cmp(word, b"!ifmacrodef", ignore_case)
            || nsis_cmp(word, b"!ifmacrondef", ignore_case)
            || nsis_cmp(word, b"!if", ignore_case)
            || nsis_cmp(word, b"!macro", ignore_case)
        {
            new_foldlevel += 1;
        } else if nsis_cmp(word, b"!endif", ignore_case)
            || nsis_cmp(word, b"!macroend", ignore_case)
        {
            new_foldlevel -= 1;
        } else if b_else && nsis_cmp(word, b"!else", ignore_case) {
            new_foldlevel += 1;
        }
    } else if nsis_cmp(word, b"Section", ignore_case)
        || nsis_cmp(word, b"SectionGroup", ignore_case)
        || nsis_cmp(word, b"Function", ignore_case)
        || nsis_cmp(word, b"SubSection", ignore_case)
        || nsis_cmp(word, b"PageEx", ignore_case)
    {
        new_foldlevel += 1;
    } else if nsis_cmp(word, b"SectionGroupEnd", ignore_case)
        || nsis_cmp(word, b"SubSectionEnd", ignore_case)
        || nsis_cmp(word, b"FunctionEnd", ignore_case)
        || nsis_cmp(word, b"SectionEnd", ignore_case)
        || nsis_cmp(word, b"PageExEnd", ignore_case)
    {
        new_foldlevel -= 1;
    }

    new_foldlevel
}

/// `classifyWordNsis`.
fn classify_word_nsis(
    start: usize,
    end: usize,
    keyword_lists: &[&WordList],
    styler: &mut LexAccessor<'_>,
    ignore_case: bool,
    user_vars: bool,
) -> i32 {
    let functions = &keyword_lists[0];
    let variables = &keyword_lists[1];
    let lables = &keyword_lists[2];
    let user_defined = &keyword_lists[3];

    // C++ counts `end - start + 1` in unsigned arithmetic; callers can pass
    // `end < start` (the segment start may sit past the current position
    // after in-string colouring), which wraps the bound to a huge value and
    // makes the loop read 99 bytes from `start` regardless.
    let count = if end >= start {
        (end - start + 1).min(99)
    } else {
        99
    };
    let mut s = [0u8; 100];
    for (i, item) in s.iter_mut().enumerate().take(count) {
        *item = styler.char_at((start + i) as isize);
        if ignore_case {
            *item = make_lower_case_byte(*item);
        }
    }
    let s_len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
    let s = &s[..s_len];

    // Check for special words...
    if nsis_cmp(s, b"!macro", ignore_case) || nsis_cmp(s, b"!macroend", ignore_case) {
        return SCE_NSIS_MACRODEF;
    }

    if nsis_cmp(s, b"!ifdef", ignore_case)
        || nsis_cmp(s, b"!ifndef", ignore_case)
        || nsis_cmp(s, b"!endif", ignore_case)
    {
        return SCE_NSIS_IFDEFINEDEF;
    }

    if nsis_cmp(s, b"!if", ignore_case) || nsis_cmp(s, b"!else", ignore_case) {
        return SCE_NSIS_IFDEFINEDEF;
    }

    if nsis_cmp(s, b"!ifmacrodef", ignore_case) || nsis_cmp(s, b"!ifmacrondef", ignore_case) {
        return SCE_NSIS_IFDEFINEDEF;
    }

    if nsis_cmp(s, b"SectionGroup", ignore_case) || nsis_cmp(s, b"SectionGroupEnd", ignore_case) {
        return SCE_NSIS_SECTIONGROUP;
    }

    if nsis_cmp(s, b"Section", ignore_case) || nsis_cmp(s, b"SectionEnd", ignore_case) {
        return SCE_NSIS_SECTIONDEF;
    }

    if nsis_cmp(s, b"SubSection", ignore_case) || nsis_cmp(s, b"SubSectionEnd", ignore_case) {
        return SCE_NSIS_SUBSECTIONDEF;
    }

    if nsis_cmp(s, b"PageEx", ignore_case) || nsis_cmp(s, b"PageExEnd", ignore_case) {
        return SCE_NSIS_PAGEEX;
    }

    if nsis_cmp(s, b"Function", ignore_case) || nsis_cmp(s, b"FunctionEnd", ignore_case) {
        return SCE_NSIS_FUNCTIONDEF;
    }

    if functions.in_list(s) {
        return SCE_NSIS_FUNCTION;
    }

    if variables.in_list(s) {
        return SCE_NSIS_VARIABLE;
    }

    if lables.in_list(s) {
        return SCE_NSIS_LABEL;
    }

    if user_defined.in_list(s) {
        return SCE_NSIS_USERDEFINED;
    }

    if s.len() > 3 && s[1] == b'{' && s[s.len() - 1] == b'}' {
        return SCE_NSIS_VARIABLE;
    }

    // See if the variable is a user defined variable
    if s[0] == b'$' && user_vars {
        let mut b_has_simple_nsis_chars = true;
        for &c in s[1..count].iter() {
            if !is_nsis_char(c) {
                b_has_simple_nsis_chars = false;
                break;
            }
        }

        if b_has_simple_nsis_chars {
            return SCE_NSIS_VARIABLE;
        }
    }

    // To check for numbers
    if is_nsis_number(s[0]) {
        let mut b_has_simple_nsis_number = true;
        for &c in s[1..count].iter() {
            if !is_nsis_number(c) {
                b_has_simple_nsis_number = false;
                break;
            }
        }

        if b_has_simple_nsis_number {
            return SCE_NSIS_NUMBER;
        }
    }

    SCE_NSIS_DEFAULT
}

pub struct LexerNsis {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerNsis {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerNsis {
    pub fn new() -> Self {
        Self {
            keywords: (0..4).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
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

        let ignore_case = self.props.get_int("nsis.ignorecase", 0) == 1;
        let user_vars = self.props.get_int("nsis.uservars", 0) == 1;
        let keyword_refs: Vec<&WordList> = self.keywords.iter().collect();

        let mut state = SCE_NSIS_DEFAULT;
        if start_pos > 0 {
            state = styler.style_index_at(start_pos as isize - 1); // Use the style from the previous line, usually default, but could be commentbox
        }

        styler.start_at(start_pos);
        let _warm_line = styler.get_line(start_pos as isize);

        let n_length_doc = start_pos as isize + length;
        styler.start_segment(start_pos);

        let mut b_var_in_string = false;
        let mut b_classic_var_in_string = false;

        let mut i = start_pos as isize;
        while i < n_length_doc {
            let c_curr_char = styler.safe_get_char_at(i, b' ');
            let c_next_char = styler.safe_get_char_at(i + 1, b' ');

            match state {
                SCE_NSIS_DEFAULT => {
                    if c_curr_char == b';' || c_curr_char == b'#' {
                        // we have a comment line
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_NSIS_COMMENT;
                    } else if c_curr_char == b'"' {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_NSIS_STRINGDQ;
                        b_var_in_string = false;
                        b_classic_var_in_string = false;
                    } else if c_curr_char == b'\'' {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_NSIS_STRINGRQ;
                        b_var_in_string = false;
                        b_classic_var_in_string = false;
                    } else if c_curr_char == b'`' {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_NSIS_STRINGLQ;
                        b_var_in_string = false;
                        b_classic_var_in_string = false;
                    } else if c_curr_char == b'$'
                        || is_nsis_char(c_curr_char)
                        || c_curr_char == b'!'
                    {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_NSIS_FUNCTION;

                        // If it is a number, we must check and set style here first...
                        if is_nsis_number(c_curr_char)
                            && (c_next_char == b'\t'
                                || c_next_char == b' '
                                || c_next_char == b'\r'
                                || c_next_char == b'\n')
                        {
                            styler.colour_to(i as usize, SCE_NSIS_NUMBER);
                        }
                    } else if c_curr_char == b'/' && c_next_char == b'*' {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_NSIS_COMMENTBOX;
                    }
                }
                SCE_NSIS_COMMENT => {
                    if c_next_char == b'\n' || c_next_char == b'\r' {
                        // Special case:
                        if c_curr_char == b'\\' {
                            styler.colour_to((i - 2) as usize, state);
                            styler.colour_to(i as usize, SCE_NSIS_DEFAULT);
                        } else {
                            styler.colour_to(i as usize, state);
                            state = SCE_NSIS_DEFAULT;
                        }
                    }
                }
                SCE_NSIS_STRINGDQ | SCE_NSIS_STRINGLQ | SCE_NSIS_STRINGRQ => {
                    if styler.safe_get_char_at(i - 1, b' ') == b'\\'
                        && styler.safe_get_char_at(i - 2, b' ') == b'$'
                    {
                        // Ignore the next character, even if it is a quote of some sort
                    } else if c_curr_char == b'"' && state == SCE_NSIS_STRINGDQ {
                        styler.colour_to(i as usize, state);
                        state = SCE_NSIS_DEFAULT;
                    } else if c_curr_char == b'`' && state == SCE_NSIS_STRINGLQ {
                        styler.colour_to(i as usize, state);
                        state = SCE_NSIS_DEFAULT;
                    } else if c_curr_char == b'\'' && state == SCE_NSIS_STRINGRQ {
                        styler.colour_to(i as usize, state);
                        state = SCE_NSIS_DEFAULT;
                    } else if c_next_char == b'\r' || c_next_char == b'\n' {
                        let n_cur_line = styler.get_line(i + 1);
                        let mut n_back = i;
                        // We need to check if the previous line has a \ in it...
                        let mut b_next_line = false;

                        while n_back > 0 {
                            if styler.get_line(n_back) != n_cur_line {
                                break;
                            }

                            let c_temp = styler.safe_get_char_at(n_back, b'a'); // Letter 'a' is safe here

                            if c_temp == b'\\' {
                                b_next_line = true;
                                break;
                            }
                            if c_temp != b'\r'
                                && c_temp != b'\n'
                                && c_temp != b'\t'
                                && c_temp != b' '
                            {
                                break;
                            }

                            n_back -= 1;
                        }

                        if b_next_line {
                            styler.colour_to((i + 1) as usize, state);
                        }
                        if !b_next_line {
                            styler.colour_to(i as usize, state);
                            state = SCE_NSIS_DEFAULT;
                        }
                    }
                }
                SCE_NSIS_FUNCTION => {
                    // NSIS KeyWord:
                    if c_curr_char == b'$' {
                        state = SCE_NSIS_DEFAULT;
                    } else if c_curr_char == b'\\'
                        && (c_next_char == b'n' || c_next_char == b'r' || c_next_char == b't')
                    {
                        state = SCE_NSIS_DEFAULT;
                    } else if (is_nsis_char(c_curr_char)
                        && !is_nsis_char(c_next_char)
                        && c_next_char != b'}')
                        || c_curr_char == b'}'
                    {
                        state = classify_word_nsis(
                            styler.get_start_segment(),
                            i as usize,
                            &keyword_refs,
                            &mut styler,
                            ignore_case,
                            user_vars,
                        );
                        styler.colour_to(i as usize, state);
                        state = SCE_NSIS_DEFAULT;
                    } else if !is_nsis_char(c_curr_char)
                        && c_curr_char != b'{'
                        && c_curr_char != b'}'
                    {
                        if classify_word_nsis(
                            styler.get_start_segment(),
                            (i - 1) as usize,
                            &keyword_refs,
                            &mut styler,
                            ignore_case,
                            user_vars,
                        ) == SCE_NSIS_NUMBER
                        {
                            styler.colour_to((i - 1) as usize, SCE_NSIS_NUMBER);
                        }

                        state = SCE_NSIS_DEFAULT;

                        if c_curr_char == b'"' {
                            state = SCE_NSIS_STRINGDQ;
                            b_var_in_string = false;
                            b_classic_var_in_string = false;
                        } else if c_curr_char == b'`' {
                            state = SCE_NSIS_STRINGLQ;
                            b_var_in_string = false;
                            b_classic_var_in_string = false;
                        } else if c_curr_char == b'\'' {
                            state = SCE_NSIS_STRINGRQ;
                            b_var_in_string = false;
                            b_classic_var_in_string = false;
                        } else if c_curr_char == b'#' || c_curr_char == b';' {
                            state = SCE_NSIS_COMMENT;
                        }
                    }
                }
                SCE_NSIS_COMMENTBOX
                    if styler.safe_get_char_at(i - 1, b' ') == b'*' && c_curr_char == b'/' =>
                {
                    styler.colour_to(i as usize, state);
                    state = SCE_NSIS_DEFAULT;
                }
                _ => {}
            }

            if state == SCE_NSIS_COMMENT || state == SCE_NSIS_COMMENTBOX {
                styler.colour_to(i as usize, state);
            } else if state == SCE_NSIS_STRINGDQ
                || state == SCE_NSIS_STRINGLQ
                || state == SCE_NSIS_STRINGRQ
            {
                let mut b_ignore_next_dollar_sign = false;

                if b_var_in_string && c_curr_char == b'$' {
                    b_var_in_string = false;
                    b_ignore_next_dollar_sign = true;
                } else if b_var_in_string
                    && c_curr_char == b'\\'
                    && (c_next_char == b'n'
                        || c_next_char == b'r'
                        || c_next_char == b't'
                        || c_next_char == b'"'
                        || c_next_char == b'`'
                        || c_next_char == b'\'')
                {
                    styler.colour_to((i + 1) as usize, SCE_NSIS_STRINGVAR);
                    b_var_in_string = false;
                    b_ignore_next_dollar_sign = false;
                } else if b_var_in_string && !is_nsis_char(c_next_char) {
                    // Covers "$INSTDIR and user vars like $MYVAR"
                    let n_word_state = classify_word_nsis(
                        styler.get_start_segment(),
                        i as usize,
                        &keyword_refs,
                        &mut styler,
                        ignore_case,
                        user_vars,
                    );
                    if n_word_state == SCE_NSIS_VARIABLE {
                        styler.colour_to(i as usize, SCE_NSIS_STRINGVAR);
                    } else if user_vars {
                        styler.colour_to(i as usize, SCE_NSIS_STRINGVAR);
                    }
                    b_var_in_string = false;
                } else if b_classic_var_in_string && c_next_char == b'}' {
                    // Covers "${TEST}..."
                    styler.colour_to((i + 1) as usize, SCE_NSIS_STRINGVAR);
                    b_classic_var_in_string = false;
                }

                // Start of var in string
                if !b_ignore_next_dollar_sign && c_curr_char == b'$' && c_next_char == b'{' {
                    styler.colour_to((i - 1) as usize, state);
                    b_classic_var_in_string = true;
                    b_var_in_string = false;
                } else if !b_ignore_next_dollar_sign && c_curr_char == b'$' {
                    styler.colour_to((i - 1) as usize, state);
                    b_var_in_string = true;
                    b_classic_var_in_string = false;
                }
            }

            i += 1;
        }

        // Colourise remaining document
        styler.colour_to((n_length_doc - 1) as usize, state);
        styler.flush();
    }

    /// `FoldNsisDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        // No folding enabled, no reason to continue...
        if self.props.get_int("fold", 0) == 0 {
            return;
        }

        let fold_at_else = self.props.get_int("fold.at.else", 0) == 1;
        let fold_utility_cmd = self.props.get_int("nsis.foldutilcmd", 1) == 1;
        let ignore_case = self.props.get_int("nsis.ignorecase", 0) == 1;

        let mut styler = LexAccessor::new(doc);

        let mut block_comment = false;

        let mut line_current = styler.get_line(start_pos as isize);
        let safe_start_pos = styler.line_start(line_current);

        let mut b_arg1 = true;
        let mut n_word_start: isize = -1;

        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_next = level_current;
        let style = styler.style_index_at(safe_start_pos);
        if style == SCE_NSIS_COMMENTBOX {
            if styler.safe_get_char_at(safe_start_pos, b' ') == b'/'
                && styler.safe_get_char_at(safe_start_pos + 1, b' ') == b'*'
            {
                level_next += 1;
            }
            block_comment = true;
        }

        let mut i = safe_start_pos;
        let end = start_pos as isize + length;
        while i < end {
            let ch_curr = styler.safe_get_char_at(i, b' ');
            let style = styler.style_index_at(i);
            if block_comment && style != SCE_NSIS_COMMENTBOX {
                level_next -= 1;
                block_comment = false;
            } else if !block_comment && style == SCE_NSIS_COMMENTBOX {
                level_next += 1;
                block_comment = true;
            }

            if b_arg1 && !block_comment {
                if n_word_start == -1 && (is_nsis_letter(ch_curr) || ch_curr == b'!') {
                    n_word_start = i;
                } else if !is_nsis_letter(ch_curr) && n_word_start > -1 {
                    let new_level = calculate_fold_nsis(
                        n_word_start as usize,
                        (i - 1) as usize,
                        level_next,
                        &mut styler,
                        fold_at_else,
                        fold_utility_cmd,
                        ignore_case,
                    );

                    if new_level == level_next {
                        if fold_at_else && fold_utility_cmd {
                            if nsis_next_line_has_else(i as usize, end as usize, &mut styler) {
                                level_next -= 1;
                            }
                        }
                    } else {
                        level_next = new_level;
                    }
                    b_arg1 = false;
                }
            }

            if ch_curr == b'\n' {
                if b_arg1 && fold_at_else && fold_utility_cmd && !block_comment {
                    if nsis_next_line_has_else(i as usize, end as usize, &mut styler) {
                        level_next -= 1;
                    }
                }

                // If we are on a new line...
                let level_use = level_current;
                let mut lev = level_use | (level_next << 16);
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                line_current += 1;
                level_current = level_next;
                b_arg1 = true; // New line, lets look at first argument again
                n_word_start = -1;
            }
            i += 1;
        }

        let level_use = level_current;
        let mut lev = level_use | (level_next << 16);
        if level_use < level_next {
            lev |= SC_FOLDLEVELHEADERFLAG;
        }
        if lev != styler.level_at(line_current) {
            styler.set_level(line_current, lev);
        }
        styler.flush();
    }
}

impl Lexer5 for LexerNsis {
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
        crate::option_set::join_word_list_descriptions(NSIS_WORD_LISTS)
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
        "nsis".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_NSIS
    }
}

/// Module descriptor for the `nsis` lexer.
pub static LM_NSIS: LexerModule = LexerModule {
    language: SCLEX_NSIS,
    language_name: "nsis",
    word_list_descriptions: Some(NSIS_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerNsis::new()),
};
