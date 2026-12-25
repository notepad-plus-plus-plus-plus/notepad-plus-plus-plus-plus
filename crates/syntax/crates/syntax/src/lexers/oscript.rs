//! Lexer for OScript sources; ocx files and/or OSpace dumps.
//!
//! OScript is a programming language used to develop applications for the
//! Livelink server platform. Port of Lexilla's `lexers/LexOScript.cxx`
//! (written by Ferdinand Prantl, inspired by LexVB.cxx and LexPascal.cxx):
//! `//` and `/* */` comments with the `#ifdef DOC` documentation-comment
//! preprocessor block quirk, `$global` variables, doubled-quote strings
//! that may not span lines, number runs accepting `e`/`E`/`.`/`+`/`-`,
//! six-way identifier classification (keywords, constants, operators,
//! types, functions, static objects) with `(`-followed method calls and
//! `.`-member property access, `label:` recognition, and fold levels from
//! block/line comments, `#ifdef`/`#endif` and the
//! `if`/`for`/`switch`/`function`/`while`/`repeat` vs `end`/`until`
//! keywords.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric, make_lower_case_byte,
    make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const OSCRIPT_WORD_LISTS: &[&str] = &[
    "Keywords and reserved words",
    "Literal constants",
    "Literal operators",
    "Built-in value and reference types",
    "Built-in global functions",
    "Built-in static objects",
];

/// The C string held in a fixed buffer (up to the first NUL).
fn cstr(s: &[u8]) -> &[u8] {
    &s[..s.iter().position(|&b| b == 0).unwrap_or(s.len())]
}

/// `IsAlpha` — this function is generic and should be probably moved to
/// CharSet.h where IsAlphaNumeric the others reside.
fn is_alpha(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
}

/// `IsIdentifierChar` — identifiers cannot contain non-ASCII letters; a
/// word with non-English language-specific characters cannot be an
/// identifier.
fn is_identifier_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

/// `IsIdentifierStart`.
fn is_identifier_start(ch: i32) -> bool {
    is_alpha(ch) || ch == i32::from(b'_')
}

/// `IsNumberChar` — numeric constructs are not checked for lexical
/// correctness. They are expected to look like +1.23-E9 but actually any
/// bunch of the following characters will be styled as number.
fn is_number_char(ch: i32, ch_next: i32) -> bool {
    is_a_digit(ch)
        || make_upper_case(ch) == i32::from(b'E')
        || ch == i32::from(b'.')
        || ((ch == i32::from(b'-') || ch == i32::from(b'+'))
            && make_upper_case(ch_next) == i32::from(b'E'))
}

/// `IsNaturalNumberStart` — checks for the start of a natural number
/// without any symbols or operators as a prefix.
fn is_natural_number_start(ch: i32) -> bool {
    is_a_digit(ch)
}

/// `IsPrefixedNumberStart`.
fn is_prefixed_number_start(ch: i32, ch_next: i32) -> bool {
    crate::AnyOf!(ch, i32::from(b'.'), i32::from(b'-'), i32::from(b'+')) && is_a_digit(ch_next)
}

/// `IsOperator` — the reference uses `strchr(set, ch) != NULL` which also
/// matches the NUL terminator, so 0 counts as an operator (relevant for the
/// virtual end-of-document position).
fn is_oscript_operator(ch: i32) -> bool {
    const OPERATORS: &[u8] = b"%^&*()-+={}[]:;<>,/?!.~|\\";
    ch == 0 || OPERATORS.contains(&(ch as u8))
}

/// `IsDocCommentStart` — checks if the current line starts with the
/// preprocessor directive used usually to introduce documentation
/// comments: `#ifdef DOC`.
fn is_doc_comment_start(sc: &StyleContext<'_>) -> bool {
    // Check the line back to its start only if the end looks promising.
    if sc.length_current() == 10 && !is_alpha_numeric(sc.ch) {
        let mut s = [0u8; 11];
        sc.get_current_lowered(&mut s);
        cstr(&s) == b"#ifdef doc"
    } else {
        false
    }
}

/// `IsDocCommentEnd` — checks if the current line starts with the
/// preprocessor directive that is complementary to the `#ifdef DOC`
/// start: `#endif` (only the starting `#e` is checked upstream).
fn is_doc_comment_end(sc: &StyleContext<'_>) -> bool {
    sc.ch == i32::from(b'#') && sc.ch_next == i32::from(b'e')
}

/// `GetRangeLowered` — up to `s.len() - 1` lower-cased characters of the
/// range `[start, end]` inclusive.
fn get_range_lowered(
    styler: &mut LexAccessor<'_>,
    start: SciPosition,
    end: SciPosition,
    s: &mut [u8],
) {
    let mut i = 0usize;
    while (i as SciPosition) < end - start + 1 && i < s.len() - 1 {
        s[i] = make_lower_case_byte(styler.char_at(start + i as SciPosition));
        i += 1;
    }
    s[i] = 0;
}

/// `GetForwardWordLowered` — the lower-cased run of letters at `start`.
fn get_forward_word_lowered(styler: &mut LexAccessor<'_>, start: SciPosition, s: &mut [u8]) {
    let mut i = 0usize;
    while i < s.len() - 1
        && is_alpha(i32::from(
            styler.safe_get_char_at(start + i as SciPosition, b' '),
        ))
    {
        s[i] = make_lower_case_byte(styler.safe_get_char_at(start + i as SciPosition, b' '));
        i += 1;
    }
    s[i] = 0;
}

/// `UpdatePreprocessorFoldLevel`.
fn update_preprocessor_fold_level(
    level_current: &mut i32,
    start_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) {
    let mut s = [0u8; 7]; // Size of the longest possible keyword + null.
    get_forward_word_lowered(styler, start_pos, &mut s);
    let word = cstr(&s);

    if word == b"ifdef" || word == b"ifndef" {
        *level_current += 1;
    } else if word == b"endif" {
        *level_current -= 1;
        if *level_current < SC_FOLDLEVELBASE {
            *level_current = SC_FOLDLEVELBASE;
        }
    }
}

/// `UpdateKeywordFoldLevel`.
fn update_keyword_fold_level(
    level_current: &mut i32,
    last_start: SciPosition,
    current_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) {
    let mut s = [0u8; 9];
    get_range_lowered(styler, last_start, current_pos, &mut s);
    let word = cstr(&s);

    if word == b"if"
        || word == b"for"
        || word == b"switch"
        || word == b"function"
        || word == b"while"
        || word == b"repeat"
    {
        *level_current += 1;
    } else if word == b"end" || word == b"until" {
        *level_current -= 1;
        if *level_current < SC_FOLDLEVELBASE {
            *level_current = SC_FOLDLEVELBASE;
        }
    }
}

/// `IsBlockComment`.
fn is_block_comment(style: i32) -> bool {
    style == SCE_OSCRIPT_BLOCK_COMMENT
}

/// `IsLineComment`.
fn is_line_comment(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    let mut i = pos;
    while i < eol_pos {
        let ch = styler.char_at(i);
        let ch_next = styler.safe_get_char_at(i + 1, b' ');
        let style = i32::from(styler.style_at(i));
        if ch == b'/' && ch_next == b'/' && style == SCE_OSCRIPT_LINE_COMMENT {
            return true;
        } else if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
        i += 1;
    }
    false
}

/// `IsPreprocessor`.
fn is_preprocessor(style: i32) -> bool {
    style == SCE_OSCRIPT_PREPROCESSOR || style == SCE_OSCRIPT_DOC_COMMENT
}

pub struct LexerOscript {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerOscript {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerOscript {
    pub fn new() -> Self {
        Self {
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `IdentifierClassifier::ClassifyIdentifier`.
    fn classify_identifier(&self, sc: &mut StyleContext<'_>) {
        // Opening parenthesis following an identifier makes it a possible
        // function call.
        if sc.matches_char(b'(') {
            let mut s = [0u8; 100];
            sc.get_current_lowered(&mut s);
            let word = cstr(&s);
            // Before an opening brace can be control statements and
            // operators too; function call is the last option.
            if self.keywords[0].in_list(word) {
                sc.change_state(SCE_OSCRIPT_KEYWORD);
            } else if self.keywords[2].in_list(word) {
                sc.change_state(SCE_OSCRIPT_OPERATOR);
            } else if self.keywords[4].in_list(word) {
                sc.change_state(SCE_OSCRIPT_FUNCTION);
            } else {
                sc.change_state(SCE_OSCRIPT_METHOD);
            }
            sc.set_state(SCE_OSCRIPT_OPERATOR);
        } else {
            let mut s = [0u8; 100];
            sc.get_current_lowered(&mut s);
            let word = cstr(&s);
            // A dot following an identifier means an access to an object
            // member. The related object identifier can be special.
            if sc.matches_char(b'.') && self.keywords[5].in_list(word) {
                sc.change_state(SCE_OSCRIPT_OBJECT);
                sc.set_state(SCE_OSCRIPT_OPERATOR);
            } else {
                if self.keywords[0].in_list(word) {
                    sc.change_state(SCE_OSCRIPT_KEYWORD);
                } else if self.keywords[1].in_list(word) {
                    sc.change_state(SCE_OSCRIPT_CONSTANT);
                } else if self.keywords[2].in_list(word) {
                    sc.change_state(SCE_OSCRIPT_OPERATOR);
                } else if self.keywords[3].in_list(word) {
                    sc.change_state(SCE_OSCRIPT_TYPE);
                } else if self.keywords[4].in_list(word) {
                    sc.change_state(SCE_OSCRIPT_FUNCTION);
                }
                sc.set_state(SCE_OSCRIPT_DEFAULT);
            }
        }
    }

    /// `ColouriseOScriptDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // I wonder how whole-line styles ended by EOLN can escape the
        // resetting code in the loop below and overflow to the next line.
        // Let us make sure that a new line does not start with them carried
        // from the previous one.
        // NOTE: An overflowing string is intentionally not checked; it
        // reminds the developer that the string must be ended on the same
        // line.
        let mut init_style = init_style;
        if init_style == SCE_OSCRIPT_LINE_COMMENT || init_style == SCE_OSCRIPT_PREPROCESSOR {
            init_style = SCE_OSCRIPT_DEFAULT;
        }

        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        // It starts with true at the beginning of a line and changes to
        // false as soon as the first non-whitespace character has been
        // processed.
        let mut is_first_token = true;
        // It starts with true at the beginning of a line and changes to
        // false as soon as the first identifier on the line is passed by.
        let mut is_first_identifier = true;
        // It becomes false when #ifdef DOC (the preprocessor directive
        // often used to start a documentation comment) is encountered and
        // remains false until the end of the documentation block is
        // detected, by checking for the complementary #endif preprocessor
        // directive.
        let mut end_doc_comment = false;

        while sc.more() {
            if sc.at_line_start {
                is_first_token = true;
                is_first_identifier = true;
                // Detect the current state is neither whitespace nor
                // identifier. It means that no next identifier can be the
                // first token on the line.
            } else if is_first_identifier
                && sc.state != SCE_OSCRIPT_DEFAULT
                && sc.state != SCE_OSCRIPT_IDENTIFIER
            {
                is_first_identifier = false;
            }

            // Check if the current state should be changed.
            if sc.state == SCE_OSCRIPT_OPERATOR {
                // Multiple-symbol operators are marked by single characters.
                sc.set_state(SCE_OSCRIPT_DEFAULT);
            } else if sc.state == SCE_OSCRIPT_IDENTIFIER {
                if !is_identifier_char(sc.ch) {
                    // Colon after an identifier makes it a label if it is
                    // the first token on the line.
                    if sc.matches_char(b':') && is_first_identifier {
                        sc.change_state(SCE_OSCRIPT_LABEL);
                        sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                    } else {
                        self.classify_identifier(&mut sc);
                    }
                    // Avoid a sequence of two words be mistaken for a
                    // label. A switch case would be an example.
                    is_first_identifier = false;
                }
            } else if sc.state == SCE_OSCRIPT_GLOBAL {
                if !is_identifier_char(sc.ch) {
                    sc.set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_PROPERTY {
                if !is_identifier_char(sc.ch) {
                    // Any member access introduced by the dot operator is
                    // initially marked as a property access. If an opening
                    // parenthesis is detected later it is changed to method
                    // call.
                    if sc.matches_char(b'(') {
                        sc.change_state(SCE_OSCRIPT_METHOD);
                    }
                    sc.set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_NUMBER {
                if !is_number_char(sc.ch, sc.ch_next) {
                    sc.set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_SINGLEQUOTE_STRING {
                if sc.ch == i32::from(b'\'') {
                    // Two consequential apostrophes convert to a single one.
                    if sc.ch_next == i32::from(b'\'') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                    }
                } else if sc.at_line_end {
                    sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_DOUBLEQUOTE_STRING {
                if sc.ch == i32::from(b'"') {
                    // Two consequential quotation marks convert to a single
                    // one.
                    if sc.ch_next == i32::from(b'"') {
                        sc.forward();
                    } else {
                        sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                    }
                } else if sc.at_line_end {
                    sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_BLOCK_COMMENT {
                if sc.matches2(b'*', b'/') {
                    sc.forward();
                    sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_LINE_COMMENT {
                if sc.at_line_end {
                    sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_PREPROCESSOR {
                if is_doc_comment_start(&sc) {
                    sc.change_state(SCE_OSCRIPT_DOC_COMMENT);
                    end_doc_comment = false;
                } else if sc.at_line_end {
                    sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                }
            } else if sc.state == SCE_OSCRIPT_DOC_COMMENT {
                // The first line detected that would close a conditional
                // preprocessor block (#endif) ends the documentation
                // comment block. (Nested #if-#endif blocks are not
                // supported.)
                if is_first_token && is_doc_comment_end(&sc) {
                    end_doc_comment = true;
                } else if sc.at_line_end && end_doc_comment {
                    sc.forward_set_state(SCE_OSCRIPT_DEFAULT);
                }
            }

            // Check what state starts with the current character.
            if sc.state == SCE_OSCRIPT_DEFAULT {
                if sc.matches_char(b'\'') {
                    sc.set_state(SCE_OSCRIPT_SINGLEQUOTE_STRING);
                } else if sc.matches_char(b'"') {
                    sc.set_state(SCE_OSCRIPT_DOUBLEQUOTE_STRING);
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_OSCRIPT_LINE_COMMENT);
                    sc.forward();
                } else if sc.matches2(b'/', b'*') {
                    sc.set_state(SCE_OSCRIPT_BLOCK_COMMENT);
                    sc.forward();
                } else if is_first_token && sc.matches_char(b'#') {
                    sc.set_state(SCE_OSCRIPT_PREPROCESSOR);
                } else if sc.matches_char(b'$') {
                    // Both process-global ($xxx) and thread-global ($$xxx)
                    // variables are handled as one global.
                    sc.set_state(SCE_OSCRIPT_GLOBAL);
                } else if is_natural_number_start(sc.ch) {
                    sc.set_state(SCE_OSCRIPT_NUMBER);
                } else if is_prefixed_number_start(sc.ch, sc.ch_next) {
                    sc.set_state(SCE_OSCRIPT_NUMBER);
                    sc.forward();
                } else if sc.matches_char(b'.') && is_identifier_start(sc.ch_next) {
                    // Every object member access is marked as a property
                    // access initially. The decision between property and
                    // method is made after parsing the identifier and
                    // looking what comes then.
                    sc.set_state(SCE_OSCRIPT_OPERATOR);
                    sc.forward();
                    sc.set_state(SCE_OSCRIPT_PROPERTY);
                } else if is_identifier_start(sc.ch) {
                    sc.set_state(SCE_OSCRIPT_IDENTIFIER);
                } else if is_oscript_operator(sc.ch) {
                    sc.set_state(SCE_OSCRIPT_OPERATOR);
                }
            }

            if is_first_token && !is_a_space_or_tab(sc.ch) {
                is_first_token = false;
            }

            sc.forward();
        }

        sc.complete();
    }

    /// `FoldOScriptDoc`.
    fn fold_oscript(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_preprocessor = self.props.get_int("fold.preprocessor", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as SciPosition + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_next = i32::from(styler.style_at(start_pos as SciPosition));
        let mut style = init_style;
        let mut last_start: SciPosition = 0;

        let mut i = start_pos as SciPosition;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_line_end = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if fold_comment && is_block_comment(style) {
                if !is_block_comment(style_prev) {
                    level_current += 1;
                } else if !is_block_comment(style_next) && !at_line_end {
                    // Comments do not end at end of line and the next
                    // character may not be styled.
                    level_current -= 1;
                }
            }
            if fold_comment && at_line_end && is_line_comment(line_current, &mut styler) {
                if !is_line_comment(line_current - 1, &mut styler)
                    && is_line_comment(line_current + 1, &mut styler)
                {
                    level_current += 1;
                } else if is_line_comment(line_current - 1, &mut styler)
                    && !is_line_comment(line_current + 1, &mut styler)
                {
                    level_current -= 1;
                }
            }
            if fold_preprocessor && ch == b'#' && is_preprocessor(style) {
                update_preprocessor_fold_level(&mut level_current, i + 1, &mut styler);
            }

            if style_prev != SCE_OSCRIPT_KEYWORD && style == SCE_OSCRIPT_KEYWORD {
                last_start = i;
            }
            if style_prev == SCE_OSCRIPT_KEYWORD
                && is_identifier_char(i32::from(ch))
                && !is_identifier_char(i32::from(ch_next))
            {
                update_keyword_fold_level(&mut level_current, last_start, i, &mut styler);
            }

            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }

            if at_line_end {
                let mut level = level_prev;
                if visible_chars == 0 && fold_compact {
                    level |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev) && (visible_chars > 0) {
                    level |= SC_FOLDLEVELHEADERFLAG;
                }
                if level != styler.level_at(line_current) {
                    styler.set_level(line_current, level);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }

            i += 1;
        }

        // If we did not reach EOLN in the previous loop, store the line level
        // and whitespace information. The rest will be filled in later.
        let mut lev = level_prev;
        if visible_chars == 0 && fold_compact {
            lev |= SC_FOLDLEVELWHITEFLAG;
        }
        styler.set_level(line_current, lev);
    }
}

impl Lexer5 for LexerOscript {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc, start_pos, length_doc, init_style,
        );

        self.fold_oscript(start_pos, length_doc, init_style, doc);
    }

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
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(OSCRIPT_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < self.keywords.len() {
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

    fn get_name(&mut self) -> String {
        "oscript".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_OSCRIPT
    }
}

/// Module descriptor for the `oscript` lexer.
pub static LM_OSCRIPT: LexerModule = LexerModule {
    language: SCLEX_OSCRIPT,
    language_name: "oscript",
    word_list_descriptions: Some(OSCRIPT_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerOscript::new()),
};
