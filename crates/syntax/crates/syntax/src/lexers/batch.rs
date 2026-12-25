//! Lexer for batch files.
//!
//! Port of Lexilla's `lexers/LexBatch.cxx`: labels and fake-label comments,
//! `@` hidden commands, internal/external command keywords, `%` argument and
//! environment-variable expansion, delayed expansion with `!`, operators and
//! separators, quoted/escaped handling and `^` line continuation for `SET`
//! and `ECHO`.
//!
//! The line buffer is lowercased before processing (batch is case
//! insensitive), matching the reference.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{is_upper_or_lower_case, isspacechar, make_lower_case_byte};
use crate::constants::*;
use crate::document::Document;
use crate::in_list::in_list;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, join_word_list_descriptions};
use crate::word_list::WordList;

const BATCH_WORD_LIST_DESCRIPTION: [&str; 2] = ["Internal Commands", "External Commands"];

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer batch SCLEX_BATCH SCE_BAT_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_BAT_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_BAT_COMMENT",
        tags: "comment",
        description: "Line comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_BAT_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_BAT_LABEL",
        tags: "label",
        description: "Label",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_BAT_HIDE",
        tags: "preprocessor",
        description: "Hide line @",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_BAT_COMMAND",
        tags: "identifier",
        description: "Command",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_BAT_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_BAT_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_BAT_AFTER_LABEL",
        tags: "comment",
        description: "After label",
    },
];

/// Byte at `index` of `line`, 0 past the end (the reference reads the NUL
/// terminator of `std::string` here, and indexes past it are the practical
/// equivalent on the reference platforms).
fn at(line: &[u8], index: usize) -> u8 {
    line.get(index).copied().unwrap_or(0)
}

fn is_0_to_9(ch: u8) -> bool {
    ch.is_ascii_digit()
}

/// `IsAlphabetic`: upper or lower case ASCII letter.
fn is_alphabetic(ch: u8) -> bool {
    is_upper_or_lower_case(i32::from(ch))
}

fn is_b_operator(ch: u8) -> bool {
    crate::AnyOf!(
        i32::from(ch),
        i32::from(b'='),
        i32::from(b'+'),
        i32::from(b'>'),
        i32::from(b'<'),
        i32::from(b'|'),
        i32::from(b'?'),
        i32::from(b'*'),
        i32::from(b'&'),
        i32::from(b'('),
        i32::from(b')')
    )
}

fn is_b_separator(ch: u8) -> bool {
    crate::AnyOf!(
        i32::from(ch),
        i32::from(b'\\'),
        i32::from(b'.'),
        i32::from(b';'),
        i32::from(b'"'),
        i32::from(b'\''),
        i32::from(b'/')
    )
}

/// Both operators and separators -- words often ended with these characters.
fn is_b_punctuation(ch: u8) -> bool {
    is_b_operator(ch) || is_b_separator(ch)
}

/// These characters end words.
fn is_b_end_word(ch: u8) -> bool {
    is_b_punctuation(ch) || crate::AnyOf!(i32::from(ch), i32::from(b'%'), i32::from(b'!'))
}

/// `IsEscaped`: test whether the character at `pos` is preceded (counting
/// backwards) by an odd number of `^` characters.
fn is_escaped(word_str: &[u8], pos: usize) -> bool {
    let mut is_quoted = false;
    let mut pos = pos;
    while pos > 0 {
        pos -= 1;
        if word_str[pos] == b'^' {
            is_quoted = !is_quoted;
        } else {
            break;
        }
    }
    is_quoted
}

fn is_quoted_by(sv_buffer: &[u8], quote: u8) -> bool {
    let mut current_status = false;
    let mut index = 0;
    while let Some(offset) = sv_buffer[index..].iter().position(|&ch| ch == quote) {
        let p_quote = index + offset;
        if !is_escaped(sv_buffer, p_quote) {
            current_status = !current_status;
        }
        index = p_quote + 1;
    }
    current_status
}

/// Tests for quote character: is the prefix `[0, end_pos)` inside a quote.
fn text_quoted(line_buffer: &[u8], end_pos: usize) -> bool {
    let sv_buffer = &line_buffer[..end_pos.min(line_buffer.len())];
    is_quoted_by(sv_buffer, b'"') || is_quoted_by(sv_buffer, b'\'')
}

fn is_continuation(line_buffer: &[u8]) -> bool {
    if line_buffer.len() <= 1 || line_buffer == b"\r\n" {
        // empty line on Unix and Mac or on Windows
        return false;
    }
    let mut line_continuation_pos = line_buffer.len() - 2; // Unix or Mac EOL
    if line_buffer.len() > 2 && line_buffer[line_buffer.len() - 2] == b'\r' {
        // Windows EOL
        line_continuation_pos = line_buffer.len() - 3;
    }
    // Reset continueProcessing if line continuation was not found
    !(line_buffer[line_continuation_pos] != b'^'
        || is_escaped(line_buffer, line_continuation_pos)
        || text_quoted(line_buffer, line_continuation_pos))
}

fn skip_space(offset: &mut usize, sv: &[u8]) {
    while *offset < sv.len() && isspacechar(i32::from(sv[*offset])) {
        *offset += 1;
    }
}

fn skip_non_space(offset: &mut usize, sv: &[u8]) {
    while *offset < sv.len() && !isspacechar(i32::from(sv[*offset])) {
        *offset += 1;
    }
}

fn word_length(word: &[u8]) -> usize {
    let mut i = 0usize;
    while i < word.len() && !is_b_end_word(word[i]) {
        i += 1;
    }
    i
}

/// `find_first_not_of` over a byte set: index of the first byte at or after
/// `from` that is not in `set`, or `None` (like `std::string_view::npos`).
fn find_first_not_of(line: &[u8], from: usize, set: &[u8]) -> Option<usize> {
    if from >= line.len() {
        return None;
    }
    line[from..]
        .iter()
        .position(|ch| !set.contains(ch))
        .map(|p| p + from)
}

/// `find_first_of` over a byte set: index of the first byte at or after
/// `from` that is in `set`, or `None`.
fn find_first_of(line: &[u8], from: usize, set: &[u8]) -> Option<usize> {
    if from >= line.len() {
        return None;
    }
    line[from..]
        .iter()
        .position(|ch| set.contains(ch))
        .map(|p| p + from)
}

/// The batch lexer (`LexerBatch`).
pub struct LexerBatch {
    keywords: WordList,
    keywords2: WordList,
    word_lists: String,
    option_set: OptionSet<OptionsBatch>,
    options: OptionsBatch,
}

#[derive(Default)]
struct OptionsBatch {}

fn make_option_set() -> OptionSet<OptionsBatch> {
    let mut os = OptionSet::new();
    os.define_word_list_sets(&BATCH_WORD_LIST_DESCRIPTION);
    os
}

impl Default for LexerBatch {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerBatch {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            word_lists: join_word_list_descriptions(&BATCH_WORD_LIST_DESCRIPTION),
            option_set: make_option_set(),
            options: OptionsBatch::default(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn colourise_batch_line(
        &mut self,
        line_buffer: &[u8],
        start_line: usize,
        end_pos: usize,
        styler: &mut LexAccessor<'_>,
        continue_processing: &mut bool,
        is_not_assigned: &mut bool,
    ) {
        let length_line = line_buffer.len();

        // CHOICE, ECHO, GOTO, PROMPT and SET have Default Text that may contain Regular Keywords
        //   Toggling Regular Keyword Checking off improves readability
        // Other Regular Keywords and External Commands / Programs might also benefit from toggling
        //   Need a more robust algorithm to properly toggle Regular Keyword Checking
        let mut stop_line_processing = false; // Used to stop line processing if Comment or Drive Change found
        let mut cmd_loc; // External Command / Program Location

        let mut offset = 0usize; // Line Buffer Offset
        // Skip initial spaces
        skip_space(&mut offset, line_buffer);
        // Colorize Default Text
        styler.colour_to(
            start_line.wrapping_add(offset).wrapping_sub(1),
            SCE_BAT_DEFAULT,
        );
        // Set External Command / Program Location
        cmd_loc = offset;

        // Check for Fake Label (Comment) or Real Label - return if found
        if at(line_buffer, offset) == b':' {
            if at(line_buffer, offset + 1) == b':' {
                // Colorize Fake Label (Comment) - :: is similar to REM
                styler.colour_to(end_pos, SCE_BAT_COMMENT);
            } else {
                // Colorize Real Label
                // :[\t ]*[^\t &+:<>|]+
                let whitespace_end = find_first_not_of(line_buffer, offset + 1, b"\t ");
                let whitespace_length = whitespace_end.unwrap_or(0);
                // Set of label-terminating characters determined experimentally
                let label_end = find_first_of(line_buffer, whitespace_length, b"\t &+:<>|");
                if let Some(label_end) = label_end {
                    styler.colour_to(
                        start_line.wrapping_add(label_end).wrapping_sub(1),
                        SCE_BAT_LABEL,
                    );
                    styler.colour_to(end_pos, SCE_BAT_AFTER_LABEL);
                } else {
                    styler.colour_to(end_pos, SCE_BAT_LABEL);
                }
            }
            stop_line_processing = true;
        // Check for Drive Change (Drive Change is internal command) - return if found
        } else if is_alphabetic(at(line_buffer, offset))
            && at(line_buffer, offset + 1) == b':'
            && (isspacechar(i32::from(at(line_buffer, offset + 2)))
                || (at(line_buffer, offset + 2) == b'\\'
                    && isspacechar(i32::from(at(line_buffer, offset + 3)))))
        {
            // Colorize Regular Keyword
            styler.colour_to(end_pos, SCE_BAT_WORD);
            stop_line_processing = true;
        }

        // Check for Hide Command (@ECHO OFF/ON)
        if at(line_buffer, offset) == b'@' {
            styler.colour_to(start_line + offset, SCE_BAT_HIDE);
            offset += 1;
        }
        // Skip next spaces
        skip_space(&mut offset, line_buffer);

        // Read remainder of line word-at-a-time or remainder-of-word-at-a-time
        while offset < length_line && !stop_line_processing {
            if offset > start_line {
                // Colorize Default Text
                styler.colour_to(
                    start_line.wrapping_add(offset).wrapping_sub(1),
                    SCE_BAT_DEFAULT,
                );
            }
            // Copy word from Line Buffer
            let word_start = offset;
            skip_non_space(&mut offset, line_buffer);
            let wbl = offset - word_start; // Word Buffer Length
            let word = &line_buffer[word_start..offset];
            let first = word[0];
            let mut wbo = 0usize; // Word Buffer Offset - also Special Keyword Buffer Length

            // Check for Comment - return if found
            if *continue_processing {
                if word == b"rem" || word.starts_with(b"::") {
                    if offset == wbl || !text_quoted(line_buffer, word_start) {
                        styler.colour_to(
                            start_line.wrapping_add(word_start).wrapping_sub(1),
                            SCE_BAT_DEFAULT,
                        );
                        styler.colour_to(end_pos, SCE_BAT_COMMENT);
                        break;
                    }
                }
            }
            // Check for Separator
            if is_b_separator(first) {
                // Check for External Command / Program
                let mut style = SCE_BAT_DEFAULT;
                if cmd_loc == word_start
                    && crate::AnyOf!(
                        i32::from(first),
                        i32::from(b':'),
                        i32::from(b'\\'),
                        i32::from(b'.')
                    )
                {
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 1;
                    // Colorize External Command / Program
                    if self.keywords2.is_empty() || self.keywords2.in_list(word) {
                        style = SCE_BAT_COMMAND;
                    }
                    // Reset External Command / Program Location
                    cmd_loc = offset;
                } else {
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 1;
                }
                // Colorize Text
                styler.colour_to(start_line.wrapping_add(offset).wrapping_sub(1), style);
            // Check for Regular Keyword in list
            } else if self.keywords.in_list(word) && *continue_processing {
                // ECHO, GOTO, PROMPT and SET require no further Regular Keyword Checking
                if in_list(
                    std::str::from_utf8(word).unwrap_or(""),
                    &["echo", "goto", "prompt"],
                ) {
                    *continue_processing = false;
                }
                // SET requires additional processing for the assignment operator
                if word == b"set" {
                    *continue_processing = false;
                    *is_not_assigned = true;
                }
                // Identify External Command / Program Location for ERRORLEVEL, and EXIST
                if in_list(
                    std::str::from_utf8(word).unwrap_or(""),
                    &["errorlevel", "exist"],
                ) {
                    // Reset External Command / Program Location
                    cmd_loc = offset;
                    // Skip next spaces
                    skip_space(&mut cmd_loc, line_buffer);
                    // Skip comparison
                    skip_non_space(&mut cmd_loc, line_buffer);
                    // Skip next spaces
                    skip_space(&mut cmd_loc, line_buffer);
                // Identify External Command / Program Location for CALL, DO, LOADHIGH and LH
                } else if in_list(
                    std::str::from_utf8(word).unwrap_or(""),
                    &["call", "do", "loadhigh", "lh"],
                ) {
                    // Reset External Command / Program Location
                    cmd_loc = offset;
                    // Skip next spaces
                    skip_space(&mut cmd_loc, line_buffer);
                    // Check if call is followed by a label
                    if at(line_buffer, cmd_loc) == b':' && word == b"call" {
                        *continue_processing = false;
                    }
                }
                // Colorize Regular keyword
                styler.colour_to(
                    start_line.wrapping_add(offset).wrapping_sub(1),
                    SCE_BAT_WORD,
                );
                // No need to Reset Offset
                // Check for Special Keyword in list, External Command / Program, or Default Text
            } else if !(is_b_operator(first)
                || crate::AnyOf!(i32::from(first), i32::from(b'%'), i32::from(b'!')))
                && *continue_processing
            {
                // Check for Special Keyword
                //     Affected Commands are in Length range 2-6
                //     Good that ERRORLEVEL, EXIST, CALL, DO, LOADHIGH, and LH are unaffected
                let mut s_keyword_found = false; // Exit Special Keyword for-loop if found
                let mut keyword_length = 2usize;
                while keyword_length < wbl && keyword_length < 7 && !s_keyword_found {
                    // Special Keywords are those that allow certain characters without whitespace after the command
                    // Examples are: cd. cd\ md. rd. dir| dir> echo: echo. path=
                    // Special Keyword used to determine if the first n characters is a Keyword
                    wbo = keyword_length;
                    let s_keyword = &word[..keyword_length];
                    // Check for Special Keyword in list
                    if self.keywords.in_list(s_keyword)
                        && (is_b_punctuation(at(word, wbo))
                            || (at(word, wbo) == b':'
                                && in_list(
                                    std::str::from_utf8(s_keyword).unwrap_or(""),
                                    &["call", "echo", "goto"],
                                )))
                    {
                        s_keyword_found = true;
                        // ECHO requires no further Regular Keyword Checking
                        if s_keyword == b"echo" {
                            *continue_processing = false;
                        }
                        // Colorize Special Keyword as Regular Keyword
                        styler.colour_to(start_line + word_start + wbo - 1, SCE_BAT_WORD);
                        // Reset Offset to re-process remainder of word
                        offset = word_start + wbo;
                    }
                    keyword_length += 1;
                }
                // Check for External Command / Program or Default Text
                if !s_keyword_found {
                    let mut style = SCE_BAT_DEFAULT;
                    // Read up to %, !, Operator or Separator
                    let length_word = word_length(word);
                    // Check for External Command / Program
                    if cmd_loc == word_start {
                        // Reset External Command / Program Location
                        cmd_loc = word_start + length_word;
                        // CHOICE requires no further Regular Keyword Checking
                        if word == b"choice" {
                            *continue_processing = false;
                        }
                        // Check for START (and its switches) - What follows is External Command \ Program
                        if word == b"start" {
                            // Skip next spaces
                            skip_space(&mut cmd_loc, line_buffer);
                            // Reset External Command / Program Location if command switch detected
                            if at(line_buffer, cmd_loc) == b'/' {
                                // Skip command switch
                                skip_non_space(&mut cmd_loc, line_buffer);
                                // Skip next spaces
                                skip_space(&mut cmd_loc, line_buffer);
                            }
                        }
                        // Colorize External Command / Program
                        if self.keywords2.is_empty() || self.keywords2.in_list(word) {
                            style = SCE_BAT_COMMAND;
                        }
                    }
                    styler.colour_to(start_line + word_start + length_word - 1, style);
                    // Reset Offset to re-process remainder of word
                    offset = word_start + length_word;
                }
            // Check for Argument  (%n), Environment Variable (%x...%) or Local Variable (%%a)
            } else if first == b'%' {
                // Colorize Default Text
                styler.colour_to(
                    start_line.wrapping_add(word_start).wrapping_sub(1),
                    SCE_BAT_DEFAULT,
                );
                wbo += 1;
                // Search to end of word for second % (can be a long path)
                while wbo < wbl && word[wbo] != b'%' {
                    wbo += 1;
                }
                // Check for Argument (%n) or (%*)
                if (is_0_to_9(at(word, 1)) || at(word, 1) == b'*') && at(word, wbo) != b'%' {
                    // Check for External Command / Program
                    if cmd_loc == word_start {
                        cmd_loc = word_start + 2;
                    }
                    // Colorize Argument
                    styler.colour_to(start_line + word_start + 1, SCE_BAT_IDENTIFIER);
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 2;
                // Check for Expanded Argument (%~...) / Variable (%%~...)
                // Expanded Argument: %~[<path-operators>]<single digit>
                // Expanded Variable: %%~[<path-operators>]<single identifier character>
                // Path operators are exclusively alphabetic.
                // Expanded arguments have a single digit at the end.
                // Expanded variables have a single identifier character as variable name.
                } else if (wbl > 1 && at(word, 1) == b'~')
                    || (wbl > 2 && at(word, 1) == b'%' && at(word, 2) == b'~')
                {
                    // Check for External Command / Program
                    if cmd_loc == word_start {
                        cmd_loc = word_start + wbo;
                    }
                    let is_argument = at(word, 1) == b'~';
                    if is_argument {
                        let mut expansion_stop_offset = 2usize;
                        let mut is_valid = false;
                        while expansion_stop_offset < wbl {
                            if is_0_to_9(word[expansion_stop_offset]) {
                                expansion_stop_offset += 1;
                                is_valid = true;
                                wbo = expansion_stop_offset;
                                // Colorize Expanded Argument
                                styler.colour_to(
                                    start_line + word_start + wbo - 1,
                                    SCE_BAT_IDENTIFIER,
                                );
                                break;
                            }
                            expansion_stop_offset += 1;
                        }
                        if !is_valid {
                            // not a valid expanded argument or variable
                            styler.colour_to(start_line + word_start + wbo - 1, SCE_BAT_DEFAULT);
                        }
                    // Expanded Variable
                    } else {
                        // start after ~
                        wbo = 3;
                        // Search to end of word for another % (can be a long path)
                        while wbo < wbl && !(is_b_punctuation(word[wbo]) || word[wbo] == b'%') {
                            wbo += 1;
                        }
                        if wbo > 3 {
                            // Colorize Expanded Variable
                            styler.colour_to(start_line + word_start + wbo - 1, SCE_BAT_IDENTIFIER);
                        } else {
                            // not a valid expanded argument or variable
                            styler.colour_to(start_line + word_start + wbo - 1, SCE_BAT_DEFAULT);
                        }
                    }
                    // Reset Offset to re-process remainder of word
                    offset = word_start + wbo;
                // Check for Environment Variable (%x...%)
                } else if at(word, 1) != b'%' && at(word, wbo) == b'%' {
                    wbo += 1;
                    // Check for External Command / Program
                    if cmd_loc == word_start {
                        cmd_loc = word_start + wbo;
                    }
                    // Colorize Environment Variable
                    styler.colour_to(start_line + word_start + wbo - 1, SCE_BAT_IDENTIFIER);
                    // Reset Offset to re-process remainder of word
                    offset = word_start + wbo;
                // Check for Local Variable (%%a)
                } else if wbl > 2
                    && at(word, 1) == b'%'
                    && at(word, 2) != b'%'
                    && !is_b_punctuation(at(word, 2))
                {
                    // Check for External Command / Program
                    if cmd_loc == word_start {
                        cmd_loc = word_start + 3;
                    }
                    // Colorize Local Variable
                    styler.colour_to(start_line + word_start + 2, SCE_BAT_IDENTIFIER);
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 3;
                // escaped %
                } else if wbl > 1 && at(word, 1) == b'%' {
                    // Reset Offset to re-process remainder of word
                    styler.colour_to(start_line + word_start + 1, SCE_BAT_DEFAULT);
                    offset = word_start + 2;
                }
            // Check for Environment Variable (!x...!)
            } else if first == b'!' {
                // Colorize Default Text
                styler.colour_to(
                    start_line.wrapping_add(word_start).wrapping_sub(1),
                    SCE_BAT_DEFAULT,
                );
                if let Some(next_exclamation) = word[1..].iter().position(|&ch| ch == b'!') {
                    let next_exclamation = next_exclamation + 1;
                    // Check for External Command / Program
                    if cmd_loc == word_start {
                        cmd_loc = word_start + next_exclamation + 1;
                    }
                    // Colorize Environment Variable
                    styler.colour_to(
                        start_line + word_start + next_exclamation,
                        SCE_BAT_IDENTIFIER,
                    );
                    // Reset Offset to re-process remainder of word
                    offset = word_start + next_exclamation + 1;
                }
            // Check for Operator
            } else if is_b_operator(first) {
                // Colorize Default Text
                styler.colour_to(
                    start_line.wrapping_add(word_start).wrapping_sub(1),
                    SCE_BAT_DEFAULT,
                );
                // Check for Comparison Operator
                if first == b'=' && at(word, 1) == b'=' {
                    // Identify External Command / Program Location for IF
                    cmd_loc = offset;
                    // Skip next spaces
                    skip_space(&mut cmd_loc, line_buffer);
                    // Colorize Comparison Operator
                    if *continue_processing {
                        styler.colour_to(start_line + word_start + 1, SCE_BAT_OPERATOR);
                    } else {
                        styler.colour_to(start_line + word_start + 1, SCE_BAT_DEFAULT);
                    }
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 2;
                // Check for Pipe Operator
                } else if first == b'|'
                    && !(is_escaped(line_buffer, word_start + wbo)
                        || text_quoted(line_buffer, word_start))
                {
                    // Reset External Command / Program Location
                    cmd_loc = word_start + 1;
                    // Skip next spaces
                    skip_space(&mut cmd_loc, line_buffer);
                    // Colorize Pipe Operator
                    styler.colour_to(start_line + word_start, SCE_BAT_OPERATOR);
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 1;
                    *continue_processing = true;
                // Check for Other Operator
                } else {
                    // Check for Operators: >, |, &
                    if crate::AnyOf!(
                        i32::from(first),
                        i32::from(b'>'),
                        i32::from(b')'),
                        i32::from(b'('),
                        i32::from(b'&')
                    ) && !(!*continue_processing
                        && (is_escaped(line_buffer, word_start + wbo)
                            || text_quoted(line_buffer, word_start)))
                    {
                        // Turn Keyword and External Command / Program checking back on
                        *continue_processing = true;
                        *is_not_assigned = false;
                    }
                    // Colorize Other Operators
                    // Do not Colorize Parenthesis, quoted text and escaped operators
                    if !crate::AnyOf!(i32::from(first), i32::from(b')'), i32::from(b'('))
                        && !text_quoted(line_buffer, word_start)
                        && !is_escaped(line_buffer, word_start + wbo)
                        && !(first == b'=' && !*is_not_assigned)
                    {
                        styler.colour_to(start_line + word_start, SCE_BAT_OPERATOR);
                    } else {
                        styler.colour_to(start_line + word_start, SCE_BAT_DEFAULT);
                    }
                    // Reset Offset to re-process remainder of word
                    offset = word_start + 1;

                    if first == b'=' && *is_not_assigned {
                        *is_not_assigned = false;
                    }
                }
            // Check for Default Text
            } else {
                // Read up to %, !, Operator or Separator
                let length_word = word_length(word);
                // Colorize Default Text
                styler.colour_to(
                    start_line
                        .wrapping_add(word_start)
                        .wrapping_add(length_word)
                        .wrapping_sub(1),
                    SCE_BAT_DEFAULT,
                );
                // Reset Offset to re-process remainder of word
                offset = word_start + length_word;
            }
            // Skip next spaces - nothing happens if Offset was Reset
            skip_space(&mut offset, line_buffer);
        }
        // Colorize Default Text for remainder of line - currently not lexed
        styler.colour_to(end_pos, SCE_BAT_DEFAULT);
    }
}

impl Lexer5 for LexerBatch {
    // The reference LexerBatch has no folder: DefaultLexer::Fold is a no-op.
    fn fold(
        &mut self,
        _start_pos: usize,
        _length: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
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
        self.word_lists.clone()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let word_list_n = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.keywords2),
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

    fn lex(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);

        // Always backtracks to the start of a line that is not a continuation
        // of the previous line
        let mut start_pos = start_pos;
        let mut length = length;
        if start_pos > 0 {
            let mut ln = styler.get_line(start_pos as SciPosition); // Current line number
            while start_pos > 0 {
                ln -= 1;
                if (styler.safe_get_char_at(start_pos as SciPosition - 3, b' ') == b'^'
                    && styler.safe_get_char_at(start_pos as SciPosition - 2, b' ') == b'\r'
                    && styler.safe_get_char_at(start_pos as SciPosition - 1, b' ') == b'\n')
                    || styler.safe_get_char_at(start_pos as SciPosition - 2, b' ') == b'^'
                {
                    // handle '^' line continuation
                    // When the line continuation is found,
                    // set the Start Position to the Start of the previous line
                    length += start_pos as SciPosition - styler.line_start(ln);
                    start_pos = styler.line_start(ln) as usize;
                } else {
                    break;
                }
            }
        }

        let mut line_buffer: Vec<u8> = Vec::new();
        styler.start_at(start_pos);
        styler.start_segment(start_pos);
        let mut start_line = start_pos;
        let mut continue_processing = true; // Used to toggle Regular Keyword Checking
        let mut is_not_assigned = false; // Used to flag Assignment in Set operation

        let mut i = start_pos;
        let end = start_pos as SciPosition + length;
        while i < end as usize {
            // All testing is performed on a lower case version of the line since batch is case-insensitive
            let ch = make_lower_case_byte(styler.char_at(i as SciPosition));
            line_buffer.push(ch);
            // Inline `AtEOL` on the already-read byte (single read
            // per byte; the \r case alone needs the lookahead).
            let eol = ch == b'\n'
                || (ch == b'\r' && styler.safe_get_char_at(i as SciPosition + 1, b' ') != b'\n');
            if eol || i == end as usize - 1 {
                // End of line (or of line buffer) (or End of Last Line) met, colourise it
                let end_pos = i;
                self.colourise_batch_line(
                    &line_buffer,
                    start_line,
                    end_pos,
                    &mut styler,
                    &mut continue_processing,
                    &mut is_not_assigned,
                );

                // handle line continuation for SET and ECHO commands except the last line
                if !continue_processing && i < end as usize - 1 {
                    // Reset continueProcessing if line continuation was not found
                    continue_processing = !is_continuation(&line_buffer);
                }

                line_buffer.clear();
                start_line = i + 1;
            }
            i += 1;
        }
        styler.flush();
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
        "batch".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_BATCH
    }
}

/// Module descriptor for the `batch` lexer.
pub static LM_BATCH: LexerModule = LexerModule {
    language: SCLEX_BATCH,
    language_name: "batch",
    word_list_descriptions: Some(&BATCH_WORD_LIST_DESCRIPTION),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerBatch::new()),
};
