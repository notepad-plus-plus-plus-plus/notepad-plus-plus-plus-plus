//! Lexer for CMake.
//!
//! Port of Lexilla's `lexers/LexCmake.cxx`: comments with `\` continuation,
//! three string quote kinds with `$var`/`${var}` highlighting inside, word
//! classification (commands, parameters, user defined, if/while/macro/foreach
//! keywords, `${}` variables, numbers), and keyword-driven folding with an
//! `else` lookahead.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::too_many_arguments
)]

use crate::alloc_compat::*;
use crate::character_set::equal_case_insensitive_bytes;
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPositionU;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

fn is_cmake_number(ch: i32) -> bool {
    (i32::from(b'0')..=i32::from(b'9')).contains(&ch)
}

fn is_cmake_char(ch: i32) -> bool {
    ch == i32::from(b'.')
        || ch == i32::from(b'_')
        || is_cmake_number(ch)
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
        || (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
}

fn is_cmake_letter(ch: i32) -> bool {
    (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
        || (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
}

fn cmake_next_line_has_else(
    start: SciPositionU,
    end: SciPositionU,
    styler: &mut LexAccessor<'_>,
) -> bool {
    let mut n_next_line: SciPosition = -1;
    for i in (start as SciPosition)..(end as SciPosition) {
        let c_next = styler.safe_get_char_at(i, b' ');
        if c_next == b'\n' {
            n_next_line = i + 1;
            break;
        }
    }

    if n_next_line == -1 {
        // We never foudn the next line...
        return false;
    }

    for first_char in n_next_line..(end as SciPosition) {
        let c_next = styler.safe_get_char_at(first_char, b' ');
        if c_next == b' ' {
            continue;
        }
        if c_next == b'\t' {
            continue;
        }
        if styler.matches(first_char, b"ELSE") || styler.matches(first_char, b"else") {
            return true;
        }
        break;
    }

    false
}

fn calculate_fold_cmake(
    start: SciPositionU,
    end: SciPositionU,
    foldlevel: i32,
    styler: &mut LexAccessor<'_>,
    b_else: bool,
) -> i32 {
    // If the word is too long, it is not what we are looking for
    if end - start > 20 {
        return foldlevel;
    }

    let mut new_foldlevel = foldlevel;

    // The key word we are looking for has atmost 13 characters
    let mut s = Vec::new();
    for i in 0..(end - start + 1).min(19) {
        s.push(styler.char_at((start + i) as SciPosition));
    }

    if equal_case_insensitive_bytes(&s, b"IF")
        || equal_case_insensitive_bytes(&s, b"WHILE")
        || equal_case_insensitive_bytes(&s, b"MACRO")
        || equal_case_insensitive_bytes(&s, b"FOREACH")
        || equal_case_insensitive_bytes(&s, b"FUNCTION")
    {
        new_foldlevel += 1;
    } else if equal_case_insensitive_bytes(&s, b"ENDIF")
        || equal_case_insensitive_bytes(&s, b"ENDWHILE")
        || equal_case_insensitive_bytes(&s, b"ENDMACRO")
        || equal_case_insensitive_bytes(&s, b"ENDFOREACH")
        || equal_case_insensitive_bytes(&s, b"ENDFUNCTION")
    {
        new_foldlevel -= 1;
    } else if b_else && equal_case_insensitive_bytes(&s, b"ELSEIF") {
        new_foldlevel += 1;
    } else if b_else && equal_case_insensitive_bytes(&s, b"ELSE") {
        new_foldlevel += 1;
    }

    new_foldlevel
}

fn classify_word_cmake(
    start: SciPositionU,
    end: SciPositionU,
    keyword_lists: &[&WordList],
    styler: &mut LexAccessor<'_>,
) -> i32 {
    let mut word = Vec::new();
    let mut lowercase_word = Vec::new();

    let commands = keyword_lists[0];
    let parameters = keyword_lists[1];
    let user_defined = keyword_lists[2];

    let mut i = 0usize;
    while start + i as SciPositionU <= end && i < 99 {
        let ch = styler.char_at((start + i as SciPositionU) as SciPosition);
        word.push(ch);
        lowercase_word.push(crate::character_set::make_lower_case_byte(ch));
        i += 1;
    }

    // Check for special words...
    if equal_case_insensitive_bytes(&word, b"MACRO")
        || equal_case_insensitive_bytes(&word, b"ENDMACRO")
    {
        return SCE_CMAKE_MACRODEF;
    }

    if equal_case_insensitive_bytes(&word, b"IF") || equal_case_insensitive_bytes(&word, b"ENDIF") {
        return SCE_CMAKE_IFDEFINEDEF;
    }

    if equal_case_insensitive_bytes(&word, b"ELSEIF")
        || equal_case_insensitive_bytes(&word, b"ELSE")
    {
        return SCE_CMAKE_IFDEFINEDEF;
    }

    if equal_case_insensitive_bytes(&word, b"WHILE")
        || equal_case_insensitive_bytes(&word, b"ENDWHILE")
    {
        return SCE_CMAKE_WHILEDEF;
    }

    if equal_case_insensitive_bytes(&word, b"FOREACH")
        || equal_case_insensitive_bytes(&word, b"ENDFOREACH")
    {
        return SCE_CMAKE_FOREACHDEF;
    }

    if commands.in_list(&lowercase_word) {
        return SCE_CMAKE_COMMANDS;
    }

    if parameters.in_list(&word) {
        return SCE_CMAKE_PARAMETERS;
    }

    if user_defined.in_list(&word) {
        return SCE_CMAKE_USERDEFINED;
    }

    if word.len() > 3 && word[1] == b'{' && word[word.len() - 1] == b'}' {
        return SCE_CMAKE_VARIABLE;
    }

    // To check for numbers. The reference reads from a zero-initialised
    // `char word[100]`, so an empty word reads as NUL, which is not a
    // CMake number digit.
    if is_cmake_number(i32::from(word.first().copied().unwrap_or(0))) {
        let mut b_has_simple_cmake_number = true;
        let mut j = 1usize;
        while start + j as SciPositionU <= end && j < 99 {
            if !is_cmake_number(i32::from(word[j])) {
                b_has_simple_cmake_number = false;
                break;
            }
            j += 1;
        }

        if b_has_simple_cmake_number {
            return SCE_CMAKE_NUMBER;
        }
    }

    SCE_CMAKE_DEFAULT
}

const CMAKE_WORD_LISTS: [&str; 3] = ["Commands", "Parameters", "UserDefined"];

/// The CMake lexer (`LexerCmake` equivalent: upstream registers the raw
/// colourise/fold pair).
pub struct LexerCmake {
    keywords: [WordList; 3],
    props: PropSet,
}

impl Default for LexerCmake {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerCmake {
    /// Create the `cmake` lexer.
    pub fn new() -> Self {
        Self {
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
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

        let mut state = SCE_CMAKE_DEFAULT;
        if start_pos > 0 {
            // Use the style from the previous line, usually default, but could be commentbox
            state = styler.style_at(start_pos as SciPosition - 1) as i32;
        }

        styler.start_at(start_pos);
        let _ = styler.get_line(start_pos as SciPosition); // warm the line cache like the reference

        let n_length_doc = start_pos as SciPosition + length;
        styler.start_segment(start_pos);

        let mut b_var_in_string = false;
        let mut b_classic_var_in_string = false;

        let keyword_lists: [&WordList; 3] =
            [&self.keywords[0], &self.keywords[1], &self.keywords[2]];

        let mut i: SciPositionU = start_pos;
        while i < n_length_doc as SciPositionU {
            let c_curr_char = styler.safe_get_char_at(i as SciPosition, b' ');
            let c_next_char = styler.safe_get_char_at(i as SciPosition + 1, b' ');

            match state {
                SCE_CMAKE_DEFAULT => {
                    if c_curr_char == b'#' {
                        // we have a comment line
                        styler.colour_to((i as SciPosition - 1) as usize, state);
                        state = SCE_CMAKE_COMMENT;
                    } else if c_curr_char == b'"' {
                        styler.colour_to((i as SciPosition - 1) as usize, state);
                        state = SCE_CMAKE_STRINGDQ;
                        b_var_in_string = false;
                        b_classic_var_in_string = false;
                    } else if c_curr_char == b'\'' {
                        styler.colour_to((i as SciPosition - 1) as usize, state);
                        state = SCE_CMAKE_STRINGRQ;
                        b_var_in_string = false;
                        b_classic_var_in_string = false;
                    } else if c_curr_char == b'`' {
                        styler.colour_to((i as SciPosition - 1) as usize, state);
                        state = SCE_CMAKE_STRINGLQ;
                        b_var_in_string = false;
                        b_classic_var_in_string = false;
                    } else if c_curr_char == b'$' || is_cmake_char(i32::from(c_curr_char)) {
                        // CMake Variable
                        styler.colour_to((i as SciPosition - 1) as usize, state);
                        state = SCE_CMAKE_VARIABLE;

                        // If it is a number, we must check and set style here first...
                        if is_cmake_number(i32::from(c_curr_char))
                            && crate::AnyOf!(
                                i32::from(c_next_char),
                                i32::from(b'\t'),
                                i32::from(b' '),
                                i32::from(b'\r'),
                                i32::from(b'\n')
                            )
                        {
                            styler.colour_to(i as usize, SCE_CMAKE_NUMBER);
                        }
                    }
                }
                SCE_CMAKE_COMMENT => {
                    if c_curr_char == b'\n' || c_curr_char == b'\r' {
                        if styler.safe_get_char_at(i as SciPosition - 1, b' ') == b'\\' {
                            styler.colour_to((i as SciPosition - 2) as usize, state);
                            styler.colour_to((i as SciPosition - 1) as usize, SCE_CMAKE_DEFAULT);
                        } else {
                            styler.colour_to((i as SciPosition - 1) as usize, state);
                            state = SCE_CMAKE_DEFAULT;
                        }
                    }
                }
                SCE_CMAKE_STRINGDQ | SCE_CMAKE_STRINGLQ | SCE_CMAKE_STRINGRQ => {
                    if styler.safe_get_char_at(i as SciPosition - 1, b' ') == b'\\'
                        && styler.safe_get_char_at(i as SciPosition - 2, b' ') == b'$'
                    {
                        // Ignore the next character, even if it is a quote of some sort
                    } else if c_curr_char == b'"' && state == SCE_CMAKE_STRINGDQ {
                        styler.colour_to(i as usize, state);
                        state = SCE_CMAKE_DEFAULT;
                    } else if c_curr_char == b'`' && state == SCE_CMAKE_STRINGLQ {
                        styler.colour_to(i as usize, state);
                        state = SCE_CMAKE_DEFAULT;
                    } else if c_curr_char == b'\'' && state == SCE_CMAKE_STRINGRQ {
                        styler.colour_to(i as usize, state);
                        state = SCE_CMAKE_DEFAULT;
                    } else if c_next_char == b'\r' || c_next_char == b'\n' {
                        let n_cur_line = styler.get_line(i as SciPosition + 1);
                        let mut n_back = i as SciPosition;
                        // We need to check if the previous line has a \ in it...
                        let mut b_next_line = false;

                        while n_back > 0 {
                            if styler.get_line(n_back) != n_cur_line {
                                break;
                            }

                            // Letter 'a' is safe here
                            let c_temp = styler.safe_get_char_at(n_back, b'a');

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
                            state = SCE_CMAKE_DEFAULT;
                        }
                    }
                }
                SCE_CMAKE_VARIABLE => {
                    // CMake Variable:
                    if c_curr_char == b'$' {
                        state = SCE_CMAKE_DEFAULT;
                    } else if c_curr_char == b'\\'
                        && crate::AnyOf!(
                            i32::from(c_next_char),
                            i32::from(b'n'),
                            i32::from(b'r'),
                            i32::from(b't')
                        )
                    {
                        state = SCE_CMAKE_DEFAULT;
                    } else if (is_cmake_char(i32::from(c_curr_char))
                        && !is_cmake_char(i32::from(c_next_char))
                        && c_next_char != b'}')
                        || c_curr_char == b'}'
                    {
                        state = classify_word_cmake(
                            styler.get_start_segment() as SciPositionU,
                            i,
                            &keyword_lists,
                            &mut styler,
                        );
                        styler.colour_to(i as usize, state);
                        state = SCE_CMAKE_DEFAULT;
                    } else if !is_cmake_char(i32::from(c_curr_char))
                        && c_curr_char != b'{'
                        && c_curr_char != b'}'
                    {
                        if classify_word_cmake(
                            styler.get_start_segment() as SciPositionU,
                            (i as SciPosition - 1) as SciPositionU,
                            &keyword_lists,
                            &mut styler,
                        ) == SCE_CMAKE_NUMBER
                        {
                            styler.colour_to((i as SciPosition - 1) as usize, SCE_CMAKE_NUMBER);
                        }

                        state = SCE_CMAKE_DEFAULT;

                        if c_curr_char == b'"' {
                            state = SCE_CMAKE_STRINGDQ;
                            b_var_in_string = false;
                            b_classic_var_in_string = false;
                        } else if c_curr_char == b'`' {
                            state = SCE_CMAKE_STRINGLQ;
                            b_var_in_string = false;
                            b_classic_var_in_string = false;
                        } else if c_curr_char == b'\'' {
                            state = SCE_CMAKE_STRINGRQ;
                            b_var_in_string = false;
                            b_classic_var_in_string = false;
                        } else if c_curr_char == b'#' {
                            state = SCE_CMAKE_COMMENT;
                        }
                    }
                }
                _ => {}
            }

            if state == SCE_CMAKE_STRINGDQ
                || state == SCE_CMAKE_STRINGLQ
                || state == SCE_CMAKE_STRINGRQ
            {
                let mut b_ingore_next_dollar_sign = false;

                if b_var_in_string && c_curr_char == b'$' {
                    b_var_in_string = false;
                    b_ingore_next_dollar_sign = true;
                } else if b_var_in_string
                    && c_curr_char == b'\\'
                    && crate::AnyOf!(
                        i32::from(c_next_char),
                        i32::from(b'n'),
                        i32::from(b'r'),
                        i32::from(b't'),
                        i32::from(b'"'),
                        i32::from(b'`'),
                        i32::from(b'\'')
                    )
                {
                    styler.colour_to((i + 1) as usize, SCE_CMAKE_STRINGVAR);
                    b_var_in_string = false;
                    b_ingore_next_dollar_sign = false;
                } else if b_var_in_string && !is_cmake_char(i32::from(c_next_char)) {
                    let n_word_state = classify_word_cmake(
                        styler.get_start_segment() as SciPositionU,
                        i,
                        &keyword_lists,
                        &mut styler,
                    );
                    if n_word_state == SCE_CMAKE_VARIABLE {
                        styler.colour_to(i as usize, SCE_CMAKE_STRINGVAR);
                    }
                    b_var_in_string = false;
                }
                // Covers "${TEST}..."
                else if b_classic_var_in_string && c_next_char == b'}' {
                    styler.colour_to((i + 1) as usize, SCE_CMAKE_STRINGVAR);
                    b_classic_var_in_string = false;
                }

                // Start of var in string
                if !b_ingore_next_dollar_sign && c_curr_char == b'$' && c_next_char == b'{' {
                    styler.colour_to((i as SciPosition - 1) as usize, state);
                    b_classic_var_in_string = true;
                    b_var_in_string = false;
                } else if !b_ingore_next_dollar_sign && c_curr_char == b'$' {
                    styler.colour_to((i as SciPosition - 1) as usize, state);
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

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // No folding enabled, no reason to continue...
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let fold_at_else = self.props.get_int("fold.at.else", 0) == 1;

        let mut styler = LexAccessor::new(doc);

        let mut line_current = styler.get_line(start_pos as SciPosition);
        let safe_start_pos = styler.line_start(line_current);

        let mut b_arg1 = true;
        let mut n_word_start: SciPosition = -1;

        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_next = level_current;

        let mut i = safe_start_pos;
        while i < (start_pos as SciPosition) + length {
            let ch_curr = styler.safe_get_char_at(i, b' ');

            if b_arg1 {
                if n_word_start == -1 && is_cmake_letter(i32::from(ch_curr)) {
                    n_word_start = i;
                } else if !is_cmake_letter(i32::from(ch_curr)) && n_word_start > -1 {
                    let new_level = calculate_fold_cmake(
                        n_word_start as SciPositionU,
                        (i - 1) as SciPositionU,
                        level_next,
                        &mut styler,
                        fold_at_else,
                    );

                    if new_level == level_next {
                        if fold_at_else
                            && cmake_next_line_has_else(
                                i as SciPositionU,
                                (start_pos as SciPosition + length) as SciPositionU,
                                &mut styler,
                            )
                        {
                            level_next -= 1;
                        }
                    } else {
                        level_next = new_level;
                    }
                    b_arg1 = false;
                }
            }

            if ch_curr == b'\n' {
                if b_arg1
                    && fold_at_else
                    && cmake_next_line_has_else(
                        i as SciPositionU,
                        (start_pos as SciPosition + length) as SciPositionU,
                        &mut styler,
                    )
                {
                    level_next -= 1;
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
    }
}

impl Lexer5 for LexerCmake {
    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet; it reads raw properties.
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
        crate::option_set::join_word_list_descriptions(&CMAKE_WORD_LISTS)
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

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.colourise(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.fold(start_pos, length, init_style, doc);
    }

    fn named_styles(&mut self) -> i32 {
        0
    }

    fn get_name(&mut self) -> String {
        "cmake".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_CMAKE
    }
}

/// Module descriptor for the `cmake` lexer.
pub static LM_CMAKE: LexerModule = LexerModule {
    language: SCLEX_CMAKE,
    language_name: "cmake",
    word_list_descriptions: Some(&CMAKE_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerCmake::new()),
};
