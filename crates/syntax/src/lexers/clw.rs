//! Lexers for Clarion, case sensitive and case insensitive.
//!
//! Port of Lexilla's `lexers/LexCLW.cxx` (updated lexer by Ron Schofield):
//! column 1 labels (with the dot-syntax restart), nine keyword lists
//! (keywords, compiler directives, built-in procedures/functions, runtime
//! expressions, structures and data types, attributes, standard equates,
//! reserved words for labels and for procedure labels), `!` and `|`
//! comments, `@` picture strings with parenthesis counting, integer/real
//! constants (hex `A-F` and base `B`/`O`/`H` suffix characters) and the
//! `:`-terminated standard equates. The case insensitive variant
//! (`clarionnocase`) upper-cases identifiers before the word list lookups,
//! so it classifies keywords written in any case; both share the same
//! colouriser and the same keyword folder (structure/keyword openers versus
//! `END`/`UNTIL`/`WHILE`). Like the `eiffel` module this file registers two
//! catalogue entries from one implementation.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_upper_or_lower_case, isspacechar, iswordchar,
    make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const CLW_WORD_LISTS: &[&str] = &[
    "Clarion Keywords",
    "Compiler Directives",
    "Built-in Procedures and Functions",
    "Runtime Expressions",
    "Structure and Data Types",
    "Attributes",
    "Standard Equates",
    "Reserved Words (Labels)",
    "Reserved Words (Procedure Labels)",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads all nine.
const NUM_CLW_WORD_LISTS: usize = 9;

/// `IsEOL` — an end of line character.
fn is_eol(ch: i32) -> bool {
    ch == i32::from(b'\n')
}

/// `CharacterUpper`.
fn character_upper(ch_char: u8) -> u8 {
    if ch_char < b'a' || ch_char > b'z' {
        ch_char
    } else {
        ch_char - b'a' + b'A'
    }
}

/// `StringUpper` — upper case a NUL-terminated buffer in place.
fn string_upper(sz_string: &mut [u8]) {
    for ch in sz_string.iter_mut() {
        if *ch == 0 {
            break;
        }
        *ch = character_upper(*ch);
    }
}

/// `IsALabelStart`.
fn is_a_label_start(i_char: i32) -> bool {
    is_upper_or_lower_case(i_char) || i_char == i32::from(b'_')
}

/// `IsALabelCharacter`.
fn is_a_label_character(i_char: i32) -> bool {
    is_alpha_numeric(i_char) || i_char == i32::from(b'_') || i_char == i32::from(b':')
}

/// `IsACommentStart` — the character is a `!` (and the next one is not, per
/// the reference comment; only `!` is tested).
fn is_a_comment_start(i_char: i32) -> bool {
    i_char == i32::from(b'!')
}

/// `IsAHexCharacter` — a Clarion hex character (ABCDEF). Mirrors the
/// reference `strchr` calls, which also match the terminating NUL.
fn is_a_hex_character(i_char: i32, b_case_sensitive: bool) -> bool {
    let ch = i_char as u8;
    if !b_case_sensitive {
        // Case insensitive.
        ch == 0 || b"ABCDEFabcdef".contains(&ch)
    } else {
        // Case sensitive.
        ch == 0 || b"ABCDEF".contains(&ch)
    }
}

/// `IsANumericBaseCharacter` — B=binary, O=octal, H=hex. Mirrors the
/// reference `strchr` calls, which also match the terminating NUL.
fn is_a_numeric_base_character(i_char: i32, b_case_sensitive: bool) -> bool {
    let ch = i_char as u8;
    if !b_case_sensitive {
        // Case insensitive. If character is a numeric base character.
        ch == 0 || b"BOHboh".contains(&ch)
    } else {
        // Case sensitive. If character is a numeric base character.
        ch == 0 || b"BOH".contains(&ch)
    }
}

/// `SetNumericConstantState` — whether the buffered numeric constant
/// contains a point.
///
/// The reference buffers the constant into a 512-byte stack array
/// (`cNumericString[512]`); a decimal point past byte 511 of a longer
/// constant is cut off, so the reference styles a real constant as an
/// integer (pinned by `clarion_numeric_buffer_boundary`). Refined mode
/// sizes the buffer to the whole token and sees the late point.
fn set_numeric_constant_state(sc_doc: &StyleContext<'_>, refined: bool) -> bool {
    let mut c_numeric_string = [0u8; 512];
    let mut c_numeric_vec: Vec<u8> = Vec::new();
    let buf: &mut [u8] = if refined {
        c_numeric_vec.resize(sc_doc.length_current().max(1) as usize, 0);
        &mut c_numeric_vec
    } else {
        &mut c_numeric_string
    };
    sc_doc.get_current(buf);

    // Loop through the string until end of string (NULL termination)
    buf.iter()
        .take_while(|&&b| b != 0)
        .filter(|&&b| b == b'.')
        .count()
        > 0
}

/// `GetNextWordUpper` — get the next word in uppercase from the current
/// position (keyword lookahead). The reference writes into an unbounded
/// caller buffer; this port collects into a growable buffer instead.
fn get_next_word_upper(
    styler: &mut LexAccessor<'_>,
    ui_start_pos: SciPosition,
    i_length: SciPosition,
) -> Option<Vec<u8>> {
    let mut c_word = Vec::new();

    // Loop through the remaining string from the current position
    for i_offset in ui_start_pos..i_length {
        // Get the character from the buffer using the offset
        let c_character = styler.char_at(i_offset);
        if is_eol(i32::from(c_character)) {
            break;
        }
        // If the character is alphabet character
        if is_upper_or_lower_case(i32::from(c_character)) {
            // Add UPPERCASE character to the word buffer
            c_word.push(character_upper(c_character));
        }
    }
    // If no word was found return failure, else return success
    if c_word.is_empty() {
        None
    } else {
        Some(c_word)
    }
}

/// `FillBuffer` — upper-cased range, truncated like the reference buffer.
fn fill_buffer(
    styler: &mut LexAccessor<'_>,
    ui_start: SciPosition,
    ui_end: SciPosition,
) -> Vec<u8> {
    let mut sz_buffer = Vec::new();
    let mut ui_pos = 0;
    while ui_pos < ui_end - ui_start + 1 && ui_pos < 99 {
        sz_buffer.push(make_upper_case(i32::from(styler.char_at(ui_start + ui_pos))) as u8);
        ui_pos += 1;
    }
    sz_buffer
}

/// `ClassifyClarionFoldPoint`.
fn classify_clarion_fold_point(i_level: i32, sz_string: &[u8]) -> i32 {
    let first = sz_string.first().copied().unwrap_or(0);
    let s = sz_string;
    if is_a_digit(i32::from(first)) || first == b'.' {
        return i_level;
    }
    if s == b"PROCEDURE" {
        // iLevel = SC_FOLDLEVELBASE + 1; (disabled in the reference)
        i_level
    } else if s == b"MAP"
        || s == b"ACCEPT"
        || s == b"BEGIN"
        || s == b"CASE"
        || s == b"EXECUTE"
        || s == b"IF"
        || s == b"ITEMIZE"
        || s == b"INTERFACE"
        || s == b"JOIN"
        || s == b"LOOP"
        || s == b"MODULE"
        || s == b"RECORD"
    {
        i_level + 1
    } else if s == b"APPLICATION"
        || s == b"CLASS"
        || s == b"DETAIL"
        || s == b"FILE"
        || s == b"FOOTER"
        || s == b"FORM"
        || s == b"GROUP"
        || s == b"HEADER"
        || s == b"INTERFACE"
        || s == b"MENU"
        || s == b"MENUBAR"
        || s == b"OLE"
        || s == b"OPTION"
        || s == b"QUEUE"
        || s == b"REPORT"
        || s == b"SHEET"
        || s == b"TAB"
        || s == b"TOOLBAR"
        || s == b"VIEW"
        || s == b"WINDOW"
    {
        i_level + 1
    } else if s == b"END" || s == b"UNTIL" || s == b"WHILE" {
        i_level - 1
    } else {
        i_level
    }
}

pub struct LexerClw {
    keywords: Vec<WordList>,
    props: PropSet,
    case_sensitive: bool,
    name: &'static str,
    identifier: i32,
    /// Behavioural mode (roadmap Phase 3); see `docs/compatibility.md`.
    /// Refined mode grows the numeric-constant buffer instead of
    /// truncating at 512 bytes.
    mode: crate::lexer_module::Mode,
}

impl LexerClw {
    fn new(case_sensitive: bool, name: &'static str, identifier: i32) -> Self {
        Self {
            keywords: (0..NUM_CLW_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
            case_sensitive,
            name,
            identifier,
            mode: crate::lexer_module::Mode::Classic,
        }
    }

    /// `ColouriseClarionDoc`.
    #[allow(clippy::too_many_lines)]
    fn colourise_clarion_doc(
        &mut self,
        ui_start_pos: usize,
        i_length: isize,
        i_init_style: i32,
        doc: &mut dyn Document,
    ) {
        let b_case_sensitive = self.case_sensitive;
        let mut acc_styler = LexAccessor::new(doc);
        acc_styler.start_at(ui_start_pos);

        let mut i_parentheses_level = 0; // Parenthese Level
        let mut i_column1_label = false; // Label starts in Column 1

        let wl_proc_reserved_keyword_list: &str = "PROCEDURE FUNCTION";
        let mut wl_proc_reserved_keywords = WordList::new(false);
        wl_proc_reserved_keywords.set_str(wl_proc_reserved_keyword_list, false);

        let wl_compiler_keyword_list: &str = "COMPILE OMIT";
        let mut wl_compiler_keywords = WordList::new(false);
        wl_compiler_keywords.set_str(wl_compiler_keyword_list, false);

        let wl_legacy_statements_list: &str = "BOF EOF FUNCTION POINTER SHARE";
        let mut wl_legacy_statements = WordList::new(false);
        wl_legacy_statements.set_str(wl_legacy_statements_list, false);

        let mut sc_doc = StyleContext::new(ui_start_pos, i_length, i_init_style, acc_styler);

        // lex source code
        while sc_doc.more() {
            //
            // Determine if the current state should terminate.
            //

            // Label State Handling
            if sc_doc.state == SCE_CLW_LABEL {
                // If the character is not a valid label
                if !is_a_label_character(sc_doc.ch) {
                    // If the character is a . (dot syntax)
                    if sc_doc.ch == i32::from(b'.') {
                        // Turn off column 1 label flag as label now cannot
                        // be reserved work
                        i_column1_label = false;
                        // Uncolour the . (dot) to default state, move
                        // forward one character, and change back to the
                        // label state.
                        sc_doc.set_state(SCE_CLW_DEFAULT);
                        sc_doc.forward();
                        sc_doc.set_state(SCE_CLW_LABEL);
                    }
                    // Else check label
                    else {
                        // Label buffer
                        let mut c_label = [0u8; 512];
                        // Buffer the current label string
                        sc_doc.get_current(&mut c_label);
                        // If case insensitive, convert string to UPPERCASE
                        // to match passed keywords.
                        if !b_case_sensitive {
                            string_upper(&mut c_label);
                        }
                        let label_len = c_label
                            .iter()
                            .position(|&b| b == 0)
                            .unwrap_or(c_label.len());
                        let label = &c_label[..label_len];
                        // Else if UPPERCASE label string is in the Clarion
                        // compiler keyword list
                        if wl_compiler_keywords.in_list(label) && i_column1_label {
                            // change the label to error state
                            sc_doc.change_state(SCE_CLW_COMPILER_DIRECTIVE);
                        }
                        // Else if UPPERCASE label string is in the Clarion
                        // reserved keyword list
                        else if self.keywords[7].in_list(label) && i_column1_label {
                            // change the label to error state
                            sc_doc.change_state(SCE_CLW_ERROR);
                        }
                        // Else if UPPERCASE label string is
                        else if self.keywords[8].in_list(label) && i_column1_label {
                            // Get the next word from the current position
                            if let Some(c_word) = get_next_word_upper(
                                &mut sc_doc.styler,
                                sc_doc.current_pos as SciPosition,
                                ui_start_pos as SciPosition + i_length,
                            ) {
                                // If the next word is a procedure reserved word
                                if wl_proc_reserved_keywords.in_list(&c_word) {
                                    // Change the label to error state
                                    sc_doc.change_state(SCE_CLW_ERROR);
                                }
                            }
                        }
                        // Else if label string is in the compiler directive
                        // keyword list
                        else if self.keywords[1].in_list(label) {
                            // change the state to compiler directive state
                            sc_doc.change_state(SCE_CLW_COMPILER_DIRECTIVE);
                        }
                        // Terminate the label state and set to default state
                        sc_doc.set_state(SCE_CLW_DEFAULT);
                    }
                }
            }
            // Keyword State Handling
            else if sc_doc.state == SCE_CLW_KEYWORD {
                // If character is : (colon)
                if sc_doc.ch == i32::from(b':') {
                    // Equate buffer
                    let mut c_equate = [0u8; 512];
                    // Move forward to include : (colon) in buffer
                    sc_doc.forward();
                    // Buffer the equate string
                    sc_doc.get_current(&mut c_equate);
                    // If case insensitive, convert string to UPPERCASE to
                    // match passed keywords.
                    if !b_case_sensitive {
                        string_upper(&mut c_equate);
                    }
                    let equate_len = c_equate
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(c_equate.len());
                    // If statement string is in the equate list
                    if self.keywords[6].in_list(&c_equate[..equate_len]) {
                        // Change to equate state
                        sc_doc.change_state(SCE_CLW_STANDARD_EQUATE);
                    }
                }
                // If the character is not a valid label character
                else if !is_a_label_character(sc_doc.ch) {
                    // Statement buffer
                    let mut c_statement = [0u8; 512];
                    // Buffer the statement string
                    sc_doc.get_current(&mut c_statement);
                    // If case insensitive, convert string to UPPERCASE to
                    // match passed keywords.
                    if !b_case_sensitive {
                        string_upper(&mut c_statement);
                    }
                    let statement_len = c_statement
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(c_statement.len());
                    let statement = &c_statement[..statement_len];
                    // If statement string is in the Clarion keyword list
                    if self.keywords[0].in_list(statement) {
                        // Change the statement string to the Clarion
                        // keyword state
                        sc_doc.change_state(SCE_CLW_KEYWORD);
                    }
                    // Else if statement string is in the compiler directive
                    // keyword list
                    else if self.keywords[1].in_list(statement) {
                        // Change the statement string to the compiler
                        // directive state
                        sc_doc.change_state(SCE_CLW_COMPILER_DIRECTIVE);
                    }
                    // Else if statement string is in the runtime expressions
                    // keyword list
                    else if self.keywords[2].in_list(statement) {
                        // Change the statement string to the runtime
                        // expressions state
                        sc_doc.change_state(SCE_CLW_RUNTIME_EXPRESSIONS);
                    }
                    // Else if statement string is in the builtin procedures
                    // and functions keyword list
                    else if self.keywords[3].in_list(statement) {
                        // Change the statement string to the builtin
                        // procedures and functions state
                        sc_doc.change_state(SCE_CLW_BUILTIN_PROCEDURES_FUNCTION);
                    }
                    // Else if statement string is in the tructures and data
                    // types keyword list
                    else if self.keywords[4].in_list(statement) {
                        // Change the statement string to the structures and
                        // data types state
                        sc_doc.change_state(SCE_CLW_STRUCTURE_DATA_TYPE);
                    }
                    // Else if statement string is in the procedure attribute
                    // keyword list
                    else if self.keywords[5].in_list(statement) {
                        // Change the statement string to the procedure
                        // attribute state
                        sc_doc.change_state(SCE_CLW_ATTRIBUTE);
                    }
                    // Else if statement string is in the standard equate
                    // keyword list
                    else if self.keywords[6].in_list(statement) {
                        // Change the statement string to the standard
                        // equate state
                        sc_doc.change_state(SCE_CLW_STANDARD_EQUATE);
                    }
                    // Else if statement string is in the deprecated or
                    // legacy keyword list
                    else if wl_legacy_statements.in_list(statement) {
                        // Change the statement string to the standard equate
                        // state
                        sc_doc.change_state(SCE_CLW_DEPRECATED);
                    }
                    // Else the statement string doesn't match any work list
                    else {
                        // Change the statement string to the default state
                        sc_doc.change_state(SCE_CLW_DEFAULT);
                    }
                    // Terminate the keyword state and set to default state
                    sc_doc.set_state(SCE_CLW_DEFAULT);
                }
            }
            // String State Handling
            else if sc_doc.state == SCE_CLW_STRING {
                // If the character is an ' (single quote)
                if sc_doc.ch == i32::from(b'\'') {
                    // Set the state to default and move forward colouring
                    // the ' (single quote) as default state
                    // terminating the string state
                    sc_doc.set_state(SCE_CLW_DEFAULT);
                    sc_doc.forward();
                }
                // If the next character is an ' (single quote)
                if sc_doc.ch_next == i32::from(b'\'') {
                    // Move forward one character and set to default state
                    // colouring the next ' (single quote) as default state
                    // terminating the string state
                    sc_doc.forward_set_state(SCE_CLW_DEFAULT);
                    sc_doc.forward();
                }
            }
            // Picture String State Handling
            else if sc_doc.state == SCE_CLW_PICTURE_STRING {
                // If the character is an ( (open parenthese)
                if sc_doc.ch == i32::from(b'(') {
                    // Increment the parenthese level
                    i_parentheses_level += 1;
                }
                // Else if the character is a ) (close parenthese)
                else if sc_doc.ch == i32::from(b')') {
                    // If the parenthese level is set to zero
                    // parentheses matched
                    if i_parentheses_level == 0 {
                        sc_doc.set_state(SCE_CLW_DEFAULT);
                    }
                    // Else parenthese level is greater than zero
                    // still looking for matching parentheses
                    else {
                        // Decrement the parenthese level
                        i_parentheses_level -= 1;
                    }
                }
            }
            // Standard Equate State Handling
            else if sc_doc.state == SCE_CLW_STANDARD_EQUATE {
                if !is_alpha_numeric(sc_doc.ch) {
                    sc_doc.set_state(SCE_CLW_DEFAULT);
                }
            }
            // Integer Constant State Handling
            else if sc_doc.state == SCE_CLW_INTEGER_CONSTANT {
                // If the character is not a digit (0-9)
                // or character is not a hexidecimal character (A-F)
                // or character is not a . (point)
                // or character is not a numberic base character (B,O,H)
                if !(is_a_digit(sc_doc.ch)
                    || is_a_hex_character(sc_doc.ch, b_case_sensitive)
                    || sc_doc.ch == i32::from(b'.')
                    || is_a_numeric_base_character(sc_doc.ch, b_case_sensitive))
                {
                    // If the number was a real
                    if set_numeric_constant_state(
                        &sc_doc,
                        self.mode == crate::lexer_module::Mode::Refined,
                    ) {
                        // Colour the matched string to the real constant
                        // state
                        sc_doc.change_state(SCE_CLW_REAL_CONSTANT);
                    }
                    // Else the number was an integer
                    else {
                        // Colour the matched string to an integer constant
                        // state
                        sc_doc.change_state(SCE_CLW_INTEGER_CONSTANT);
                    }
                    // Terminate the integer constant state and set to
                    // default state
                    sc_doc.set_state(SCE_CLW_DEFAULT);
                }
            }

            //
            // Determine if a new state should be entered.
            //

            // Beginning of Line Handling
            if sc_doc.at_line_start {
                // Reset the column 1 label flag
                i_column1_label = false;
                // If column 1 character is a label start character
                if is_a_label_start(sc_doc.ch) {
                    // Label character is found in column 1
                    // so set column 1 label flag and clear last column 1
                    // label
                    i_column1_label = true;
                    // Set the state to label
                    sc_doc.set_state(SCE_CLW_LABEL);
                }
                // else if character is a space or tab
                else if is_a_space(sc_doc.ch) {
                    // Set to default state
                    sc_doc.set_state(SCE_CLW_DEFAULT);
                }
                // else if comment start (!) or is an * (asterisk)
                else if is_a_comment_start(sc_doc.ch) || sc_doc.ch == i32::from(b'*') {
                    // then set the state to comment.
                    sc_doc.set_state(SCE_CLW_COMMENT);
                }
                // else the character is a ? (question mark)
                else if sc_doc.ch == i32::from(b'?') {
                    // Change to the compiler directive state, move forward,
                    // colouring the ? (question mark), change back to default
                    // state.
                    sc_doc.change_state(SCE_CLW_COMPILER_DIRECTIVE);
                    sc_doc.forward();
                    sc_doc.set_state(SCE_CLW_DEFAULT);
                }
                // else an invalid character in column 1
                else {
                    // Set to error state
                    sc_doc.set_state(SCE_CLW_ERROR);
                }
            }
            // End of Line Handling
            else if sc_doc.at_line_end {
                // Reset to the default state at the end of each line.
                sc_doc.set_state(SCE_CLW_DEFAULT);
            }
            // Default Handling
            else {
                // If in default state
                if sc_doc.state == SCE_CLW_DEFAULT {
                    // If is a letter could be a possible statement
                    if is_upper_or_lower_case(sc_doc.ch) {
                        // Set the state to Clarion Keyword and verify later
                        sc_doc.set_state(SCE_CLW_KEYWORD);
                    }
                    // else is a number
                    else if is_a_digit(sc_doc.ch) {
                        // Set the state to Integer Constant and verify later
                        sc_doc.set_state(SCE_CLW_INTEGER_CONSTANT);
                    }
                    // else if the start of a comment or a | (line
                    // continuation)
                    else if is_a_comment_start(sc_doc.ch) || sc_doc.ch == i32::from(b'|') {
                        // then set the state to comment.
                        sc_doc.set_state(SCE_CLW_COMMENT);
                    }
                    // else if the character is a ' (single quote)
                    else if sc_doc.ch == i32::from(b'\'') {
                        // If the character is also a ' (single quote)
                        // Embedded Apostrophe
                        if sc_doc.ch_next == i32::from(b'\'') {
                            // Move forward colouring it as default state
                            sc_doc.forward_set_state(SCE_CLW_DEFAULT);
                        } else {
                            // move to the next character and then set the
                            // state to comment.
                            sc_doc.forward_set_state(SCE_CLW_STRING);
                        }
                    }
                    // else the character is an @ (ampersand)
                    else if sc_doc.ch == i32::from(b'@') {
                        // Case insensitive.
                        if !b_case_sensitive {
                            // If character is a valid picture token character
                            // (the reference strchr also matches the
                            // terminating NUL, so an `@` at end of document
                            // still enters the picture state)
                            if picture_token_ci(sc_doc.ch_next) {
                                // Set to the picture string state
                                sc_doc.set_state(SCE_CLW_PICTURE_STRING);
                            }
                        }
                        // Case sensitive
                        else if picture_token_cs(sc_doc.ch_next) {
                            // Set the picture string state
                            sc_doc.set_state(SCE_CLW_PICTURE_STRING);
                        }
                    }
                }
            }

            sc_doc.forward();
        }
        // lexing complete
        sc_doc.complete();
    }

    /// `FoldClarionDoc`.
    fn fold_clarion_doc(
        &mut self,
        ui_start_pos: usize,
        i_length: isize,
        i_init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut acc_styler = LexAccessor::new(doc);
        let ui_end_pos = ui_start_pos as SciPosition + i_length;
        let mut i_line_current = acc_styler.get_line(ui_start_pos as SciPosition);
        let mut i_level_prev = acc_styler.level_at(i_line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut i_level_current = i_level_prev;
        let mut ch_next = acc_styler.char_at(ui_start_pos as SciPosition);
        let mut i_style = i_init_style;
        let mut i_style_next = i32::from(acc_styler.style_at(ui_start_pos as SciPosition));
        let mut i_visible_chars = 0;
        let mut i_last_start: SciPosition = 0;

        let mut ui_pos = ui_start_pos as SciPosition;
        while ui_pos < ui_end_pos {
            let ch_char = ch_next;
            ch_next = acc_styler.safe_get_char_at(ui_pos + 1, b' ');
            let i_style_prev = i_style;
            i_style = i_style_next;
            i_style_next = i32::from(acc_styler.style_at(ui_pos + 1));
            let b_eol = (ch_char == b'\r' && ch_next != b'\n') || (ch_char == b'\n');

            if i_style_prev == SCE_CLW_DEFAULT
                && (i_style == SCE_CLW_KEYWORD || i_style == SCE_CLW_STRUCTURE_DATA_TYPE)
            {
                // Store last word start point.
                i_last_start = ui_pos;
            }

            if i_style_prev == SCE_CLW_KEYWORD || i_style_prev == SCE_CLW_STRUCTURE_DATA_TYPE {
                if iswordchar(i32::from(ch_char)) && !iswordchar(i32::from(ch_next)) {
                    let ch_buffer = fill_buffer(&mut acc_styler, i_last_start, ui_pos);
                    i_level_current = classify_clarion_fold_point(i_level_current, &ch_buffer);
                }
            }

            if b_eol {
                let mut i_level = i_level_prev;
                if (i_level_current > i_level_prev) && (i_visible_chars > 0) {
                    i_level |= SC_FOLDLEVELHEADERFLAG;
                }
                if i_level != acc_styler.level_at(i_line_current) {
                    acc_styler.set_level(i_line_current, i_level);
                }
                i_line_current += 1;
                i_level_prev = i_level_current;
                i_visible_chars = 0;
            }

            if !isspacechar(i32::from(ch_char)) {
                i_visible_chars += 1;
            }
            ui_pos += 1;
        }

        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later.
        let i_flags_next = acc_styler.level_at(i_line_current) & !SC_FOLDLEVELNUMBERMASK;
        acc_styler.set_level(i_line_current, i_level_prev | i_flags_next);
        acc_styler.flush();
    }
}

/// Case-insensitive picture token test (`strchr("DEKNPSTdeknpst", ...)`; the
/// reference `strchr` also matches the terminating NUL).
fn picture_token_ci(ch_next: i32) -> bool {
    let ch = ch_next as u8;
    ch == 0 || b"DEKNPSTdeknpst".contains(&ch)
}

/// Case-sensitive picture token test (`strchr("DEKNPST", ...)`; the reference
/// `strchr` also matches the terminating NUL).
fn picture_token_cs(ch_next: i32) -> bool {
    let ch = ch_next as u8;
    ch == 0 || b"DEKNPST".contains(&ch)
}

impl Lexer5 for LexerClw {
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

        self.fold_clarion_doc(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(CLW_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_CLW_WORD_LISTS {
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
        self.colourise_clarion_doc(start_pos, length_doc, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        self.name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }

    fn set_mode(&mut self, mode: crate::lexer_module::Mode) {
        self.mode = mode;
    }
}

/// Module descriptor for the `clarion` lexer (case sensitive).
pub static LM_CLW: LexerModule = LexerModule {
    language: SCLEX_CLW,
    language_name: "clarion",
    word_list_descriptions: Some(CLW_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerClw::new(true, "clarion", SCLEX_CLW)),
};

/// Module descriptor for the `clarionnocase` lexer (case insensitive).
pub static LM_CLW_NOCASE: LexerModule = LexerModule {
    language: SCLEX_CLWNOCASE,
    language_name: "clarionnocase",
    word_list_descriptions: Some(CLW_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerClw::new(false, "clarionnocase", SCLEX_CLWNOCASE)),
};
