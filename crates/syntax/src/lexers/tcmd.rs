//! Lexer for Take Command / TCC batch scripts (.bat, .btm, .cmd).
//!
//! Port of Lexilla's `lexers/LexTCMD.cxx` (written by Rex Conn, based on the
//! CMD lexer): line-buffer colourising with the CMD-style word scanner —
//! special keywords that accept "illegal" syntax (`cd\`, `echo.`, `path=`),
//! `%n` arguments, `%~`/`%%~` modified variables, `%x...%` environment
//! variables, `!var!` delayed expansion, `::` fake labels, `:label` text
//! labels, drive-change lines and `@` hide commands. Folding tracks command
//! groups `(...)` plus the DO/IFF/SWITCH/TEXT block keywords.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_ascii_char, is_upper_or_lower_case, isspacechar, iswordchar,
    make_lower_case, make_lower_case_byte, make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const TCMD_WORD_LISTS: &[&str] = &["Internal Commands", "Aliases"];

/// LexerSimple accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// only consults the first (Internal Commands).
const NUM_TCMD_WORD_LISTS: usize = 9;

/// Size of the per-line buffer (`char lineBuffer[16384]`).
const LINE_BUFFER_SIZE: usize = 16384;
/// Size of the word buffer (`char wordBuffer[260]`).
const WORD_BUFFER_SIZE: usize = 260;

/// `IsAlphabetic`.
fn is_alphabetic(ch: i32) -> bool {
    is_ascii_char(ch) && is_upper_or_lower_case(ch)
}

// Tests for BATCH Operators
/// `IsBOperator`.
fn is_b_operator(ch: u8) -> bool {
    crate::AnyOf!(
        ch, b'=', b'+', b'>', b'<', b'|', b'&', b'!', b'?', b'*', b'(', b')'
    )
}

// Tests for BATCH Separators
/// `IsBSeparator`.
fn is_b_separator(ch: u8) -> bool {
    crate::AnyOf!(
        ch, b'\\', b'.', b';', b' ', b'\t', b'[', b']', b'"', b'\'', b'/'
    )
}

/// Read `line_buffer` at `i` with C array semantics (0 outside the buffer,
/// standing in for the reference NUL terminator). The bound is the
/// buffer's own length: the classic array is always
/// `LINE_BUFFER_SIZE` long, the refined `Vec` grows with the line.
fn lb(line_buffer: &[u8], i: usize) -> u8 {
    if i < line_buffer.len() {
        line_buffer[i]
    } else {
        0
    }
}

/// Read `word_buffer` at `i` with C string semantics (the buffer always has
/// a NUL at `wbl` and reads stop there in the reference).
fn wb(word_buffer: &[u8; WORD_BUFFER_SIZE], i: usize) -> u8 {
    if i < WORD_BUFFER_SIZE {
        word_buffer[i]
    } else {
        0
    }
}

/// Find length of CMD FOR variable with modifier (%~...) or return 0
/// (`GetBatchVarLen`).
fn get_batch_var_len(word_buffer: &[u8; WORD_BUFFER_SIZE]) -> usize {
    let mut n_length = 0usize;
    if word_buffer[0] == b'%' {
        if word_buffer[1] == b'~' {
            n_length = 2;
        } else if (word_buffer[1] == b'%') && (word_buffer[2] == b'~') {
            n_length += 1;
        } else {
            return 0;
        }

        while wb(word_buffer, n_length) != 0 {
            match make_upper_case(i32::from(wb(word_buffer, n_length))) {
                x if crate::AnyOf!(
                    x,
                    i32::from(b'A'),
                    i32::from(b'D'),
                    i32::from(b'F'),
                    i32::from(b'N'),
                    i32::from(b'P'),
                    i32::from(b'S'),
                    i32::from(b'T'),
                    i32::from(b'X'),
                    i32::from(b'Z')
                ) =>
                {
                    // file attributes / drive letter / full path / name /
                    // path / short name / date-time / extension / size
                }
                _ => return n_length,
            }
            n_length += 1;
        }
    }

    n_length
}

/// `sscanf(wordBuffer, "%[^.<>|&=\\/]", sKeywordBuffer)` — copy up to the
/// first of `.<>|&=\/` or NUL. On an immediate matching failure (the word
/// starts with a stop character) the destination is left untouched.
fn sscanf_special_keyword(
    word_buffer: &[u8; WORD_BUFFER_SIZE],
    s_keyword_buffer: &mut [u8; WORD_BUFFER_SIZE],
) {
    let is_stop = |ch: u8| crate::AnyOf!(ch, b'.', b'<', b'>', b'|', b'&', b'=', b'\\', b'/');
    if is_stop(wb(word_buffer, 0)) {
        // Matching failure: nothing is assigned.
        return;
    }
    let mut i = 0usize;
    while i < WORD_BUFFER_SIZE - 1 {
        let ch = word_buffer[i];
        if ch == 0 || is_stop(ch) {
            break;
        }
        s_keyword_buffer[i] = ch;
        i += 1;
    }
    s_keyword_buffer[i] = 0;
}

/// NUL-terminated contents of a fixed-size C buffer.
fn cstr(buffer: &[u8]) -> &[u8] {
    let len = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    &buffer[..len]
}

/// `ColouriseTCMDLine` — colourise one buffered line.
#[allow(clippy::too_many_lines)]
fn colourise_tcmd_line(
    line_buffer: &[u8],
    length_line: usize,
    start_line: usize,
    end_pos: usize,
    keywords: &WordList,
    styler: &mut LexAccessor<'_>,
) {
    let mut offset = 0usize; // Line Buffer Offset
    let mut word_buffer = [0u8; WORD_BUFFER_SIZE]; // Word Buffer - large to catch long paths
    let mut wbl; // Word Buffer Length
    let mut wbo; // Word Buffer Offset - also Special Keyword Buffer Length
    let is_delayed_expansion = true; // !var!

    let mut continue_processing = true; // Used to toggle Regular Keyword Checking
    // Special Keywords are those that allow certain characters without whitespace after the command
    // Examples are: cd. cd\ echo: echo. path=
    let mut in_string = false; // Used for processing while ""
    let mut s_keyword_buffer = [0u8; WORD_BUFFER_SIZE]; // Special Keyword Buffer

    // Skip leading whitespace
    while (offset < length_line) && isspacechar(i32::from(lb(line_buffer, offset))) {
        offset += 1;
    }
    // Colorize Default Text
    styler.colour_to(
        start_line.wrapping_add(offset).wrapping_sub(1),
        SCE_TCMD_DEFAULT,
    );

    if offset >= length_line {
        return;
    }

    // Check for Fake Label (Comment) or Real Label - return if found
    if lb(line_buffer, offset) == b':' {
        if lb(line_buffer, offset + 1) == b':' {
            // Colorize Fake Label (Comment) - :: is the same as REM
            styler.colour_to(end_pos, SCE_TCMD_COMMENT);
        } else {
            // Colorize Real Label
            styler.colour_to(end_pos, SCE_TCMD_LABEL);
        }
        return;

    // Check for Comment - return if found
    } else if line_starts_with_rem(line_buffer, offset)
        && (lb(line_buffer, offset + 3) == 0 || is_a_space(i32::from(lb(line_buffer, offset + 3))))
    {
        styler.colour_to(end_pos, SCE_TCMD_COMMENT);
        return;

    // Check for Drive Change (Drive Change is internal command) - return if found
    } else if is_alphabetic(i32::from(lb(line_buffer, offset)))
        && (lb(line_buffer, offset + 1) == b':')
        && ((isspacechar(i32::from(lb(line_buffer, offset + 2))))
            || ((lb(line_buffer, offset + 2) == b'\\')
                && (isspacechar(i32::from(lb(line_buffer, offset + 3))))))
    {
        // Colorize Regular Keyword
        styler.colour_to(end_pos, SCE_TCMD_WORD);
        return;
    }

    // Check for Hide Command (@ECHO OFF/ON)
    if lb(line_buffer, offset) == b'@' {
        styler.colour_to(start_line + offset, SCE_TCMD_HIDE);
        offset += 1;
    }
    // Skip whitespace
    while (offset < length_line) && isspacechar(i32::from(lb(line_buffer, offset))) {
        offset += 1;
    }

    // Read remainder of line word-at-a-time or remainder-of-word-at-a-time
    while offset < length_line {
        if offset > start_line {
            // Colorize Default Text
            styler.colour_to(
                start_line.wrapping_add(offset).wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );
        }
        // Copy word from Line Buffer into Word Buffer
        wbl = 0;
        while offset < length_line && (wbl < 259) {
            // Read each byte once (the loop bound keeps the index in
            // range; `lb` would re-check it per read).
            let ch = line_buffer[offset];
            if isspacechar(i32::from(ch)) {
                break;
            }
            word_buffer[wbl] = make_lower_case_byte(ch);
            wbl += 1;
            offset += 1;
        }
        word_buffer[wbl] = 0;
        wbo = 0;

        // Check for Separator
        if is_b_separator(word_buffer[0]) {
            // Reset Offset to re-process remainder of word
            offset -= wbl - 1;
            // Colorize Default Text
            styler.colour_to(
                start_line.wrapping_add(offset).wrapping_sub(1),
                SCE_BAT_DEFAULT,
            );

            if word_buffer[0] == b'"' {
                in_string = !in_string;
            }

        // Check for Regular expression
        } else if (word_buffer[0] == b':') && (wb(&word_buffer, 1) == b':') && continue_processing {
            // Colorize Regular exoressuin
            styler.colour_to(
                start_line.wrapping_add(offset).wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );
            // No need to Reset Offset

            // Check for Labels in text (... :label)
        } else if (word_buffer[0] == b':')
            && isspacechar(i32::from(lb(
                line_buffer,
                offset.wrapping_sub(wbl).wrapping_sub(1),
            )))
        {
            // Colorize Default Text
            styler.colour_to(
                start_line
                    .wrapping_add(offset)
                    .wrapping_sub(wbl)
                    .wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );
            // Colorize Label
            styler.colour_to(
                start_line.wrapping_add(offset).wrapping_sub(1),
                SCE_TCMD_CLABEL,
            );
            // No need to Reset Offset
            // Check for delayed expansion Variable (!x...!)
        } else if is_delayed_expansion && (word_buffer[0] == b'!') {
            // Colorize Default Text
            styler.colour_to(
                start_line
                    .wrapping_add(offset)
                    .wrapping_sub(wbl)
                    .wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );
            wbo += 1;
            // Search to end of word for second !
            while (wbo < wbl)
                && (wb(&word_buffer, wbo) != b'!')
                && (!is_b_operator(wb(&word_buffer, wbo)))
                && (!is_b_separator(wb(&word_buffer, wbo)))
            {
                wbo += 1;
            }
            if wb(&word_buffer, wbo) == b'!' {
                wbo += 1;
                // Colorize Environment Variable
                styler.colour_to(
                    start_line
                        .wrapping_add(offset)
                        .wrapping_sub(wbl)
                        .wrapping_add(wbo)
                        .wrapping_sub(1),
                    SCE_TCMD_EXPANSION,
                );
            } else {
                wbo = 1;
                // Colorize Symbol
                styler.colour_to(
                    start_line
                        .wrapping_add(offset)
                        .wrapping_sub(wbl)
                        .wrapping_add(1)
                        .wrapping_sub(1),
                    SCE_TCMD_DEFAULT,
                );
            }

            // Reset Offset to re-process remainder of word
            offset -= wbl - wbo;

        // Check for Regular Keyword in list
        } else if (keywords.in_list(&word_buffer[..wbl])) && (!in_string) && continue_processing {
            // ECHO, PATH, and PROMPT require no further Regular Keyword Checking
            let word = &word_buffer[..wbl];
            let s_kw = cstr(&s_keyword_buffer);
            if (word == b"echo")
                || (s_kw == b"echos")
                || (s_kw == b"echoerr")
                || (s_kw == b"echoserr")
                || (word == b"path")
                || (word == b"prompt")
            {
                continue_processing = false;
            }

            // Colorize Regular keyword
            styler.colour_to(
                start_line.wrapping_add(offset).wrapping_sub(1),
                SCE_TCMD_WORD,
            );
            // No need to Reset Offset
        } else if (word_buffer[0] != b'%')
            && (word_buffer[0] != b'!')
            && (!is_b_operator(word_buffer[0]))
            && (!in_string)
            && continue_processing
        {
            // a few commands accept "illegal" syntax -- cd\, echo., etc.
            sscanf_special_keyword(&word_buffer, &mut s_keyword_buffer);
            let mut s_keyword_found = false;

            let s_kw = cstr(&s_keyword_buffer);
            if (s_kw == b"echo")
                || (s_kw == b"echos")
                || (s_kw == b"echoerr")
                || (s_kw == b"echoserr")
                || (s_kw == b"cd")
                || (s_kw == b"path")
                || (s_kw == b"prompt")
            {
                // no further Regular Keyword Checking
                continue_processing = false;
                s_keyword_found = true;
                wbo = s_kw.len();

                // Colorize Special Keyword as Regular Keyword
                styler.colour_to(
                    start_line
                        .wrapping_add(offset)
                        .wrapping_sub(wbl)
                        .wrapping_add(wbo)
                        .wrapping_sub(1),
                    SCE_TCMD_WORD,
                );
                // Reset Offset to re-process remainder of word
                offset -= wbl - wbo;
            }

            // Check for Default Text
            if !s_keyword_found {
                wbo = 0;
                // Read up to %, Operator or Separator
                while (wbo < wbl)
                    && (wb(&word_buffer, wbo) != b'%')
                    && (!is_delayed_expansion || wb(&word_buffer, wbo) != b'!')
                    && (!is_b_operator(wb(&word_buffer, wbo)))
                    && (!is_b_separator(wb(&word_buffer, wbo)))
                {
                    wbo += 1;
                }
                // Colorize Default Text
                styler.colour_to(
                    start_line
                        .wrapping_add(offset)
                        .wrapping_sub(wbl)
                        .wrapping_add(wbo)
                        .wrapping_sub(1),
                    SCE_TCMD_DEFAULT,
                );
                // Reset Offset to re-process remainder of word
                offset -= wbl - wbo;
            }

        // Check for Argument  (%n), Environment Variable (%x...%) or Local Variable (%%a)
        } else if word_buffer[0] == b'%' {
            let mut n = 1usize;
            // Colorize Default Text
            styler.colour_to(
                start_line
                    .wrapping_add(offset)
                    .wrapping_sub(wbl)
                    .wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );
            wbo += 1;

            // check for %[nn] syntax
            if wb(&word_buffer, 1) == b'[' {
                n += 1;
                while (n < wbl) && (wb(&word_buffer, n) != b']') {
                    n += 1;
                }
                if wb(&word_buffer, n) == b']' {
                    n += 1;
                }
                // Colorize Argument (goto ColorizeArg)
                styler.colour_to(
                    start_line
                        .wrapping_add(offset)
                        .wrapping_sub(wbl)
                        .wrapping_add(n)
                        .wrapping_sub(1),
                    SCE_TCMD_IDENTIFIER,
                );
                // Reset Offset to re-process remainder of word
                offset -= wbl - n;
            } else {
                let varlen = get_batch_var_len(&word_buffer);
                // Search to end of word for second % or to the first terminator (can be a long path)
                while (wbo < wbl)
                    && (wb(&word_buffer, wbo) != b'%')
                    && (!is_b_operator(wb(&word_buffer, wbo)))
                    && (!is_b_separator(wb(&word_buffer, wbo)))
                {
                    wbo += 1;
                }

                // Check for Argument (%n) or (%*)
                if ((is_a_digit(i32::from(wb(&word_buffer, 1)))) || (wb(&word_buffer, 1) == b'*'))
                    && (wb(&word_buffer, wbo) != b'%')
                {
                    while (wb(&word_buffer, n) != 0)
                        && b"%0123456789*#$".contains(&wb(&word_buffer, n))
                    {
                        n += 1;
                    }
                    // Colorize Argument (ColorizeArg)
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(n)
                            .wrapping_sub(1),
                        SCE_TCMD_IDENTIFIER,
                    );
                    // Reset Offset to re-process remainder of word
                    offset -= wbl - n;

                // Check for Variable with modifiers (%~...)
                } else if varlen != 0 {
                    // Colorize Variable
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(varlen)
                            .wrapping_sub(1),
                        SCE_TCMD_IDENTIFIER,
                    );
                    // Reset Offset to re-process remainder of word
                    offset -= wbl - varlen;

                // Check for Environment Variable (%x...%)
                } else if (wb(&word_buffer, 1) != 0) && (wb(&word_buffer, 1) != b'%') {
                    if wb(&word_buffer, wbo) == b'%' {
                        wbo += 1;
                    }

                    // Colorize Environment Variable
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(wbo)
                            .wrapping_sub(1),
                        SCE_TCMD_ENVIRONMENT,
                    );
                    // Reset Offset to re-process remainder of word
                    offset -= wbl - wbo;

                // Check for Local Variable (%%a)
                } else if (wbl > 2)
                    && (wb(&word_buffer, 1) == b'%')
                    && (wb(&word_buffer, 2) != b'%')
                    && (!is_b_operator(wb(&word_buffer, 2)))
                    && (!is_b_separator(wb(&word_buffer, 2)))
                {
                    n = 2;
                    while (wb(&word_buffer, n) != 0)
                        && (!is_b_operator(wb(&word_buffer, n)))
                        && (!is_b_separator(wb(&word_buffer, n)))
                    {
                        n += 1;
                    }

                    // Colorize Local Variable
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(n)
                            .wrapping_sub(1),
                        SCE_TCMD_IDENTIFIER,
                    );
                    // Reset Offset to re-process remainder of word
                    offset -= wbl - n;

                // Check for %%
                } else if (wbl > 1) && (wb(&word_buffer, 1) == b'%') {
                    // Colorize Symbols
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(2)
                            .wrapping_sub(1),
                        SCE_TCMD_DEFAULT,
                    );
                    // Reset Offset to re-process remainder of word
                    offset -= wbl - 2;
                } else {
                    // Colorize Symbol
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(1)
                            .wrapping_sub(1),
                        SCE_TCMD_DEFAULT,
                    );
                    // Reset Offset to re-process remainder of word
                    offset -= wbl - 1;
                }
            }

        // Check for Operator
        } else if is_b_operator(word_buffer[0]) {
            // Colorize Default Text
            styler.colour_to(
                start_line
                    .wrapping_add(offset)
                    .wrapping_sub(wbl)
                    .wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );

            // Check for Pipe, compound, or conditional Operator
            if (word_buffer[0] == b'|') || (word_buffer[0] == b'&') {
                // Colorize Pipe Operator
                styler.colour_to(
                    start_line
                        .wrapping_add(offset)
                        .wrapping_sub(wbl)
                        .wrapping_add(1)
                        .wrapping_sub(1),
                    SCE_TCMD_OPERATOR,
                );
                // Reset Offset to re-process remainder of word
                offset -= wbl - 1;
                continue_processing = true;

            // Check for Other Operator
            } else {
                // Check for > Operator
                if (word_buffer[0] == b'>') || (word_buffer[0] == b'<') {
                    // Turn Keyword and External Command / Program checking back on
                    continue_processing = true;
                }
                // Colorize Other Operator
                if !in_string || !(word_buffer[0] == b'(' || word_buffer[0] == b')') {
                    styler.colour_to(
                        start_line
                            .wrapping_add(offset)
                            .wrapping_sub(wbl)
                            .wrapping_add(1)
                            .wrapping_sub(1),
                        SCE_TCMD_OPERATOR,
                    );
                }
                // Reset Offset to re-process remainder of word
                offset -= wbl - 1;
            }

        // Check for Default Text
        } else {
            // Read up to %, Operator or Separator
            while (wbo < wbl)
                && (wb(&word_buffer, wbo) != b'%')
                && (!is_delayed_expansion || wb(&word_buffer, wbo) != b'!')
                && (!is_b_operator(wb(&word_buffer, wbo)))
                && (!is_b_separator(wb(&word_buffer, wbo)))
            {
                wbo += 1;
            }
            // Colorize Default Text
            styler.colour_to(
                start_line
                    .wrapping_add(offset)
                    .wrapping_sub(wbl)
                    .wrapping_add(wbo)
                    .wrapping_sub(1),
                SCE_TCMD_DEFAULT,
            );
            // Reset Offset to re-process remainder of word
            offset -= wbl - wbo;
        }

        // Skip whitespace - nothing happens if Offset was Reset
        while (offset < length_line) && isspacechar(i32::from(lb(line_buffer, offset))) {
            offset += 1;
        }
    }
    // Colorize Default Text for remainder of line - currently not lexed
    styler.colour_to(end_pos, SCE_TCMD_DEFAULT);
}

/// `CompareNCaseInsensitive(lineBuffer + offset, "rem", 3) == 0`.
fn line_starts_with_rem(line_buffer: &[u8], offset: usize) -> bool {
    const REM: [u8; 3] = *b"rem";
    for (i, expected) in REM.iter().enumerate() {
        let got = make_lower_case(i32::from(lb(line_buffer, offset + i)));
        if got != i32::from(*expected) {
            return false;
        }
    }
    true
}

/// `StrUpr`.
fn str_upr(s: &mut [u8]) {
    for ch in s.iter_mut() {
        if *ch == 0 {
            break;
        }
        *ch = make_upper_case(i32::from(*ch)) as u8;
    }
}

pub struct LexerTcmd {
    keywords: Vec<WordList>,
    props: PropSet,
    /// Behavioural mode (roadmap Phase 3); see `docs/compatibility.md`.
    /// Refined mode grows the line buffer instead of cutting lines at
    /// 16,384 bytes.
    mode: crate::lexer_module::Mode,
}

impl Default for LexerTcmd {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTcmd {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_TCMD_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
            mode: crate::lexer_module::Mode::Classic,
        }
    }

    /// `ColouriseTCMDDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        styler.start_at(start_pos);
        styler.start_segment(start_pos);
        let mut line_buffer = [0u8; LINE_BUFFER_SIZE];
        // Refined mode grows the line buffer instead of cutting: the
        // reference's 16,384-byte stack buffer stops styling mid-line
        // (visible as DEFAULT-styled line tails past the clamp, pinned
        // by the `tcmd_longline` fixture); refined colours the whole
        // line.
        let mut line_vec: Vec<u8> = Vec::new();
        let refined = self.mode == crate::lexer_module::Mode::Refined;
        let mut line_pos = 0usize;
        let mut start_line = start_pos;
        let end = start_pos.wrapping_add(length as usize);
        let mut i = start_pos;
        while i < end {
            let ch = styler.char_at(i as isize);
            if refined {
                line_vec.push(ch);
                // Inline `AtEOL` on the already-read byte (single read per
                // byte; the \r case alone needs the lookahead).
                let eol = ch == b'\n'
                    || (ch == b'\r' && styler.safe_get_char_at(i as isize + 1, b' ') != b'\n');
                if eol {
                    // End of line met, colourise it
                    line_vec.push(0);
                    colourise_tcmd_line(
                        &line_vec,
                        line_vec.len() - 1,
                        start_line,
                        i,
                        &self.keywords[0],
                        &mut styler,
                    );
                    line_vec.clear();
                    start_line = i + 1;
                }
            } else {
                line_buffer[line_pos] = ch;
                line_pos += 1;
                // Inline `AtEOL` on the already-read byte (single read
                // per byte; the \r case alone needs the lookahead).
                let eol = ch == b'\n'
                    || (ch == b'\r' && styler.safe_get_char_at(i as isize + 1, b' ') != b'\n');
                if eol || (line_pos >= LINE_BUFFER_SIZE - 1) {
                    // End of line (or of line buffer) met, colourise it
                    line_buffer[line_pos] = 0;
                    colourise_tcmd_line(
                        &line_buffer,
                        line_pos,
                        start_line,
                        i,
                        &self.keywords[0],
                        &mut styler,
                    );
                    line_pos = 0;
                    start_line = i + 1;
                }
            }
            i += 1;
        }
        if line_pos > 0 || (refined && !line_vec.is_empty()) {
            // Last line does not have ending characters
            if refined {
                line_vec.push(0);
                colourise_tcmd_line(
                    &line_vec,
                    line_vec.len() - 1,
                    start_line,
                    end.wrapping_sub(1),
                    &self.keywords[0],
                    &mut styler,
                );
            } else {
                line_buffer[line_pos] = 0;
                colourise_tcmd_line(
                    &line_buffer,
                    line_pos,
                    start_line,
                    end.wrapping_sub(1),
                    &self.keywords[0],
                    &mut styler,
                );
            }
        }
        // The C++ LexAccessor flushes in its destructor.
        styler.flush();
    }

    /// `FoldTCMDDoc` — folding support (for DO, IFF, SWITCH, TEXT, and
    /// command groups).
    fn fold_tcmd(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut line = styler.get_line(start_pos as isize);
        let mut level = styler.level_at(line);
        let mut level_indent = 0i32;
        let end_pos = start_pos.wrapping_add(length as usize);
        let mut s = [0u8; 16];

        let mut ch_prev = styler.safe_get_char_at(start_pos as isize - 1, b' ');

        // Scan for ( and )
        let mut i = start_pos;
        while i < end_pos {
            let c = styler.safe_get_char_at(i as isize, b'\n');
            let style = i32::from(styler.style_at(i as isize));
            let b_line_start = ((ch_prev == b'\r') || (ch_prev == b'\n')) || i == 0;

            if style == SCE_TCMD_OPERATOR {
                // CheckFoldPoint
                if c == b'(' {
                    level_indent += 1;
                } else if c == b')' {
                    level_indent -= 1;
                }
            }

            if b_line_start && (style == SCE_TCMD_WORD) {
                for j in 0..10 {
                    if !iswordchar(i32::from(styler.char_at((i + j) as isize))) {
                        break;
                    }
                    s[j] = styler.char_at((i + j) as isize);
                    s[j + 1] = 0;
                }

                str_upr(&mut s);
                let word = cstr(&s);
                if (word == b"DO") || (word == b"IFF") || (word == b"SWITCH") || (word == b"TEXT") {
                    level_indent += 1;
                } else if (word == b"ENDDO")
                    || (word == b"ENDIFF")
                    || (word == b"ENDSWITCH")
                    || (word == b"ENDTEXT")
                {
                    level_indent -= 1;
                }
            }

            if c == b'\n' {
                // line end
                if level_indent > 0 {
                    level |= SC_FOLDLEVELHEADERFLAG;
                }
                if level != styler.level_at(line) {
                    styler.set_level(line, level);
                }
                level += level_indent;
                if (level & SC_FOLDLEVELNUMBERMASK) < SC_FOLDLEVELBASE {
                    level = SC_FOLDLEVELBASE;
                }
                line += 1;
                // reset state
                level_indent = 0;
                level &= !SC_FOLDLEVELHEADERFLAG;
                level &= !SC_FOLDLEVELWHITEFLAG;
            }

            ch_prev = c;
            i += 1;
        }
    }
}

impl Lexer5 for LexerTcmd {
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

        self.fold_tcmd(start_pos, length_doc, init_style, doc);
    }

    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(TCMD_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_TCMD_WORD_LISTS {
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
        "tcmd".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TCMD
    }

    fn set_mode(&mut self, mode: crate::lexer_module::Mode) {
        self.mode = mode;
    }
}

/// Module descriptor for the `tcmd` lexer.
pub static LM_TCMD: LexerModule = LexerModule {
    language: SCLEX_TCMD,
    language_name: "tcmd",
    word_list_descriptions: Some(TCMD_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerTcmd::new()),
};
