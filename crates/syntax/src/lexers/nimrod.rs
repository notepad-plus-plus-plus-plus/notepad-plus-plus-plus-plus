//! Lexer for Nimrod (the older Nim lexer).
//!
//! Port of Lexilla's `lexers/LexNimrod.cxx` (by Andreas Rumpf, superseded
//! upstream by the `nim` lexer): raw `Accessor`-based colouriser using the
//! Python styles plus `SCE_C_COMMENTLINEDOC` for doc comments, case-insensitive
//! keyword scanning that lower-cases and drops underscores, `r"..."` raw
//! strings, `"""..."""` triple quotes, `'c'` character literals, binary /
//! octal / hexadecimal / decimal / exponent numbers with `'suffix` type
//! suffixes, backtick identifiers, and the Python-style indentation folder
//! with comment and triple-quote folding
//! (`fold.comment.nimrod`, `fold.quotes.nimrod`).
//!
//! Upstream registers this lexer through `LexerModule`'s function-pointer
//! constructor, so it runs wrapped in `LexerSimple`:
//! - the colouriser ends with `Flush()` from the wrapper (`styler.flush()`
//!   here), and
//! - the folder only runs when the `fold` property is set, after the generic
//!   wrapper moved the start back one line.
//!
//! Quirk kept from the reference: `IsAWordChar` reads bytes through signed
//! `char`, so its `ch >= 0x80` test can never fire on the reference
//! platforms and bytes >= 0x80 are not word characters.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_alpha_numeric, make_lower_case_byte};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

/// `IsAWordChar` — with the signed-`char` reading of the reference, the
/// `ch >= 0x80` test never fires, so non-ASCII bytes are not word chars.
fn is_a_word_char_nimrod(ch: u8) -> bool {
    is_alpha_numeric(i32::from(ch)) || ch == b'_'
}

const CR: u8 = 13; // use both because Scite allows changing the line ending
const LF: u8 = 10;

/// `isNewLine`.
fn is_new_line(ch: u8) -> bool {
    ch == CR || ch == LF
}

/// Operator characters (`strchr("()[]{}:=;-\\/&%$!+<>|^?,.*~@", ch)`).
fn is_nimrod_operator_char(ch: u8) -> bool {
    b"()[]{}:=;-\\/&%$!+<>|^?,.*~@".contains(&ch)
}

/// `tillEndOfTripleQuote` — search for `"""`, returning the position of its
/// last quote (or the position of the NUL / the `max` stop).
fn till_end_of_triple_quote(
    styler: &mut LexAccessor<'_>,
    mut pos: SciPosition,
    max: SciPosition,
) -> SciPosition {
    loop {
        if styler.safe_get_char_at(pos, b'\0') == b'\0' {
            return pos;
        }
        if pos >= max {
            return pos;
        }
        if styler.matches(pos, b"\"\"\"") {
            return pos + 2;
        }
        pos += 1;
    }
}

/// `scanString` — scan to the closing `"`, stopping at newlines and NULs.
fn scan_string(
    styler: &mut LexAccessor<'_>,
    mut pos: SciPosition,
    max: SciPosition,
    raw_mode: bool,
) -> SciPosition {
    loop {
        if pos >= max {
            return pos;
        }
        let ch = styler.safe_get_char_at(pos, b'\0');
        if ch == CR || ch == LF || ch == b'\0' {
            return pos;
        }
        if ch == b'"' {
            return pos;
        }
        if ch == b'\\' && !raw_mode {
            pos += 2;
        } else {
            pos += 1;
        }
    }
}

/// `scanChar` — scan to the closing `'` (when not followed by an
/// alphanumeric), stopping at newlines and NULs.
fn scan_char(styler: &mut LexAccessor<'_>, mut pos: SciPosition, max: SciPosition) -> SciPosition {
    loop {
        if pos >= max {
            return pos;
        }
        let ch = styler.safe_get_char_at(pos, b'\0');
        if ch == CR || ch == LF || ch == b'\0' {
            return pos;
        }
        if ch == b'\'' && !is_alpha_numeric(i32::from(styler.safe_get_char_at(pos + 1, b'\0'))) {
            return pos;
        }
        if ch == b'\\' {
            pos += 2;
        } else {
            pos += 1;
        }
    }
}

/// `scanIdent` — copy to lowercase and ignore underscores, then classify
/// against the keyword list.
fn scan_ident(
    styler: &mut LexAccessor<'_>,
    mut pos: SciPosition,
    keywords: &WordList,
) -> SciPosition {
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let ch = styler.safe_get_char_at(pos, b'\0');
        if !is_a_word_char_nimrod(ch) {
            break;
        }
        if ch != b'_' && buf.len() < 99 {
            buf.push(make_lower_case_byte(ch));
        }
        pos += 1;
    }
    // look for keyword
    if keywords.in_list(&buf) {
        styler.colour_to((pos - 1) as usize, SCE_P_WORD);
    } else {
        styler.colour_to((pos - 1) as usize, SCE_P_IDENTIFIER);
    }
    pos
}

/// `scanNumber` — binary, octal, hexadecimal and decimal (with fraction and
/// exponent) numbers plus `'suffix` type suffixes.
fn scan_number(styler: &mut LexAccessor<'_>, mut pos: SciPosition) -> SciPosition {
    let mut ch = styler.safe_get_char_at(pos, b'\0');
    let ch2 = styler.safe_get_char_at(pos + 1, b'\0');
    if ch == b'0' && (ch2 == b'b' || ch2 == b'B') {
        // binary number:
        pos += 2;
        loop {
            ch = styler.safe_get_char_at(pos, b'\0');
            if ch == b'_' || (b'0'..=b'1').contains(&ch) {
                pos += 1;
            } else {
                break;
            }
        }
    } else if ch == b'0' && (ch2 == b'o' || ch2 == b'O' || ch2 == b'c' || ch2 == b'C') {
        // octal number:
        pos += 2;
        loop {
            ch = styler.safe_get_char_at(pos, b'\0');
            if ch == b'_' || (b'0'..=b'7').contains(&ch) {
                pos += 1;
            } else {
                break;
            }
        }
    } else if ch == b'0' && (ch2 == b'x' || ch2 == b'X') {
        // hexadecimal number:
        pos += 2;
        loop {
            ch = styler.safe_get_char_at(pos, b'\0');
            if ch == b'_' || ch.is_ascii_digit() || ch.is_ascii_hexdigit() {
                pos += 1;
            } else {
                break;
            }
        }
    } else {
        // skip decimal part:
        loop {
            ch = styler.safe_get_char_at(pos, b'\0');
            if ch == b'_' || ch.is_ascii_digit() {
                pos += 1;
            } else {
                break;
            }
        }
        let ch2 = styler.safe_get_char_at(pos + 1, b'\0');
        if ch == b'.' && ch2.is_ascii_digit() {
            pos += 1; // skip '.'
            loop {
                ch = styler.safe_get_char_at(pos, b'\0');
                if ch == b'_' || ch.is_ascii_digit() {
                    pos += 1;
                } else {
                    break;
                }
            }
        }
        if ch == b'e' || ch == b'E' {
            pos += 1;
            ch = styler.safe_get_char_at(pos, b'\0');
            if ch == b'-' || ch == b'+' {
                pos += 1;
            }
            loop {
                ch = styler.safe_get_char_at(pos, b'\0');
                if ch == b'_' || ch.is_ascii_digit() {
                    pos += 1;
                } else {
                    break;
                }
            }
        }
    }
    if ch == b'\'' {
        // a type suffix:
        pos += 1;
        loop {
            ch = styler.safe_get_char_at(pos, b'\0');
            if ch.is_ascii_digit()
                || ch.is_ascii_uppercase()
                || ch.is_ascii_lowercase()
                || ch == b'_'
            {
                pos += 1;
            } else {
                break;
            }
        }
    }
    styler.colour_to((pos - 1) as usize, SCE_P_NUMBER);
    pos
}

/// `IsCommentLine`.
fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        if ch == b'#' {
            return true;
        } else if ch != b' ' && ch != b'\t' {
            return false;
        }
    }
    false
}

/// `IsQuoteLine`.
fn is_quote_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let style = styler.style_index_at(styler.line_start(line)) & 31;
    (style == SCE_P_TRIPLE) || (style == SCE_P_TRIPLEDOUBLE)
}

/// Word list descriptors (`nimrodWordListDesc`).
const NIMROD_WORD_LISTS: &[&str] = &["Keywords"];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots even though the
/// module declares a single description; only slot 0 is consulted.
const NUM_NIMROD_WORD_LISTS: usize = 9;

pub struct LexerNimrod {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerNimrod {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerNimrod {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_NIMROD_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseNimrodDoc` (plus the `Flush()` performed by the
    /// `LexerSimple` wrapper).
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut pos = start_pos as SciPosition;
        let max = start_pos as SciPosition + length;

        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        // check where we are:
        if init_style == SCE_P_TRIPLEDOUBLE {
            pos = till_end_of_triple_quote(&mut styler, pos, max);
            styler.colour_to(pos as usize, SCE_P_TRIPLEDOUBLE);
            pos += 1;
        }

        while pos < max {
            let ch = styler.safe_get_char_at(pos, b'\0');
            match ch {
                b'\0' => break, // the reference returns; the wrapper flushes
                b'#' => {
                    let doc_comment = styler.safe_get_char_at(pos + 1, b'\0') == b'#';
                    while pos < max && !is_new_line(styler.safe_get_char_at(pos, LF)) {
                        pos += 1;
                    }
                    if doc_comment {
                        styler.colour_to(pos as usize, SCE_C_COMMENTLINEDOC);
                    } else {
                        styler.colour_to(pos as usize, SCE_P_COMMENTLINE);
                    }
                }
                b'r' | b'R' => {
                    if styler.safe_get_char_at(pos + 1, b'\0') == b'"' {
                        pos = scan_string(&mut styler, pos + 2, max, true);
                        styler.colour_to(pos as usize, SCE_P_STRING);
                        pos += 1;
                    } else {
                        pos = scan_ident(&mut styler, pos, &self.keywords[0]);
                    }
                }
                b'"' => {
                    if styler.matches(pos + 1, b"\"\"") {
                        pos = till_end_of_triple_quote(&mut styler, pos + 3, max);
                        styler.colour_to(pos as usize, SCE_P_TRIPLEDOUBLE);
                    } else {
                        pos = scan_string(&mut styler, pos + 1, max, false);
                        styler.colour_to(pos as usize, SCE_P_STRING);
                    }
                    pos += 1;
                }
                b'\'' => {
                    pos = scan_char(&mut styler, pos + 1, max);
                    styler.colour_to(pos as usize, SCE_P_CHARACTER);
                    pos += 1;
                }
                _ => {
                    // identifiers, numbers, operators, whitespace
                    if ch.is_ascii_digit() {
                        pos = scan_number(&mut styler, pos);
                    } else if is_a_word_char_nimrod(ch) {
                        pos = scan_ident(&mut styler, pos, &self.keywords[0]);
                    } else if ch == b'`' {
                        pos += 1;
                        while pos < max {
                            let ch = styler.safe_get_char_at(pos, LF);
                            if ch == b'`' {
                                pos += 1;
                                break;
                            }
                            if ch == CR || ch == LF {
                                break;
                            }
                            pos += 1;
                        }
                        styler.colour_to(pos as usize, SCE_P_IDENTIFIER);
                    } else if is_nimrod_operator_char(ch) {
                        styler.colour_to(pos as usize, SCE_P_OPERATOR);
                        pos += 1;
                    } else {
                        styler.colour_to(pos as usize, SCE_P_DEFAULT);
                        pos += 1;
                    }
                }
            }
        }
        styler.flush();
    }

    /// `FoldNimrodDoc` (run through the `LexerSimple` wrapper, which gates on
    /// the `fold` property and moves the start back one line before calling
    /// the folder with the same accessor).
    fn fold_nimrod_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        styler: &mut LexAccessor<'_>,
    ) {
        let max_pos = start_pos as SciPosition + length;
        // Requested last line
        let max_lines = styler.get_line(max_pos - 1);
        // Available last line
        let doc_lines = styler.get_line(styler.length() - 1);
        let fold_comment = self.props.get_int("fold.comment.nimrod", 0) != 0;
        let fold_quotes = self.props.get_int("fold.quotes.nimrod", 0) != 0;

        // Backtrack to previous non-blank line so we can determine indent level
        // for any white space lines (needed esp. within triple quoted strings)
        // and so we can fix any preceding fold level (which is why we go back
        // at least one line in all cases)
        let mut space_flags = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut indent_current = styler.indent_amount(line_current, &mut space_flags, None);
        while line_current > 0 {
            line_current -= 1;
            indent_current = styler.indent_amount(line_current, &mut space_flags, None);
            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0
                && !is_comment_line(line_current, styler)
                && !is_quote_line(line_current, styler)
            {
                break;
            }
        }
        let mut indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;

        // Set up initial loop state
        let start_pos = styler.line_start(line_current);
        let mut prev_state = SCE_P_DEFAULT & 31;
        if line_current >= 1 {
            prev_state = styler.style_index_at(start_pos - 1) & 31;
        }
        let mut prev_quote =
            fold_quotes && ((prev_state == SCE_P_TRIPLE) || (prev_state == SCE_P_TRIPLEDOUBLE));
        let mut prev_comment = false;
        if line_current >= 1 {
            prev_comment = fold_comment && is_comment_line(line_current - 1, styler);
        }

        // Process all characters to end of requested range or end of any triple quote
        // or comment that hangs over the end of the range.  Cap processing in all cases
        // to end of document (in case of unclosed quote or comment at end).
        while (line_current <= doc_lines)
            && ((line_current <= max_lines) || prev_quote || prev_comment)
        {
            // Gather info
            let mut lev = indent_current;
            let mut line_next = line_current + 1;
            let mut indent_next = indent_current;
            let mut quote = false;
            if line_next <= doc_lines {
                // Information about next line is only available if not at end of document
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
                let style = styler.style_index_at(styler.line_start(line_next)) & 31;
                quote = fold_quotes && ((style == SCE_P_TRIPLE) || (style == SCE_P_TRIPLEDOUBLE));
            }
            let quote_start = quote && !prev_quote;
            let quote_continue = quote && prev_quote;
            let comment = fold_comment && is_comment_line(line_current, styler);
            let comment_start = comment
                && !prev_comment
                && (line_next <= doc_lines)
                && is_comment_line(line_next, styler)
                && (lev > SC_FOLDLEVELBASE);
            let comment_continue = comment && prev_comment;
            if (!quote || !prev_quote) && !comment {
                indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;
            }
            if quote {
                indent_next = indent_current_level;
            }
            if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                indent_next = SC_FOLDLEVELWHITEFLAG | indent_current_level;
            }

            if quote_start {
                // Place fold point at start of triple quoted string
                lev |= SC_FOLDLEVELHEADERFLAG;
            } else if quote_continue || prev_quote {
                // Add level to rest of lines in the string
                lev += 1;
            } else if comment_start {
                // Place fold point at start of a block of comments
                lev |= SC_FOLDLEVELHEADERFLAG;
            } else if comment_continue {
                // Add level to rest of lines in the block
                lev += 1;
            }

            // Skip past any blank lines for next indent level info; we skip also
            // comments (all comments, not just those starting in column 0)
            // which effectively folds them into surrounding code rather
            // than screwing up folding.

            // (lineNext < docLines) in the loop head makes the reference's
            // redundant (lineNext <= docLines) test always true here.
            while !quote
                && (line_next < doc_lines)
                && ((indent_next & SC_FOLDLEVELWHITEFLAG) != 0
                    || is_comment_line(line_next, styler))
            {
                line_next += 1;
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
            }

            let level_after_comments = indent_next & SC_FOLDLEVELNUMBERMASK;
            let level_before_comments = indent_current_level.max(level_after_comments);

            // Now set all the indent levels on the lines we skipped
            // Do this from end to start.  Once we encounter one line
            // which is indented more than the line after the end of
            // the comment-block, use the level of the block before

            let mut skip_line = line_next;
            let mut skip_level = level_after_comments;

            loop {
                skip_line -= 1;
                if skip_line <= line_current {
                    break;
                }
                let skip_line_indent = styler.indent_amount(skip_line, &mut space_flags, None);

                if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > level_after_comments {
                    skip_level = level_before_comments;
                }

                let white_flag = skip_line_indent & SC_FOLDLEVELWHITEFLAG;

                styler.set_level(skip_line, skip_level | white_flag);
            }

            // Set fold header on non-quote/non-comment line
            if !quote && !comment && (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                if (indent_current & SC_FOLDLEVELNUMBERMASK)
                    < (indent_next & SC_FOLDLEVELNUMBERMASK)
                {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
            }

            // Keep track of triple quote and block comment state of previous line
            prev_quote = quote;
            prev_comment = comment_start || comment_continue;

            // Set fold level for this line and move to next line
            styler.set_level(line_current, lev);
            indent_current = indent_next;
            line_current = line_next;
        }

        // NOTE: Cannot set level of last line here because indentCurrent doesn't have
        // header flag set; the loop above is crafted to take care of this case!
    }
}

impl Lexer5 for LexerNimrod {
    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet (LexerBase).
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
        // LexerSimple builds this from the module's word list descriptions.
        crate::option_set::join_word_list_descriptions(NIMROD_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < NUM_NIMROD_WORD_LISTS {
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
        // The LexerSimple wrapper only folds when the fold property is set.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        // LexerModule::Fold moves back one line in case deletion wrecked
        // current line fold state.
        let mut start_pos = start_pos as SciPosition;
        let mut length = length;
        let mut init_style = init_style;
        let mut line_current = styler.get_line(start_pos);
        if line_current > 0 {
            line_current -= 1;
            let new_start_pos = styler.line_start(line_current);
            length += start_pos - new_start_pos;
            start_pos = new_start_pos;
            init_style = 0;
            if start_pos > 0 {
                init_style = styler.style_index_at(start_pos - 1);
            }
        }

        self.fold_nimrod_doc(start_pos as usize, length, init_style, &mut styler);
        styler.flush();
    }

    fn get_name(&mut self) -> String {
        "nimrod".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_NIMROD
    }
}

/// Module descriptor for the `nimrod` lexer.
pub static LM_NIMROD: LexerModule = LexerModule {
    language: SCLEX_NIMROD,
    language_name: "nimrod",
    word_list_descriptions: Some(NIMROD_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerNimrod::new()),
};
