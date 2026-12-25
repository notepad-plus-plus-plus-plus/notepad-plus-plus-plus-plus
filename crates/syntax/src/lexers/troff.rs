//! Lexer for the Troff typesetting language (Groff, Heirloom Troff,
//! Neatroff — and consequently man pages).
//!
//! Port of Lexilla's `lexers/LexTroff.cxx`: a line-oriented raw-Access
//! colouriser. Control lines start with `.`/`'` and their request word is
//! classified against the predefined-request, flow-control and ignore-block
//! word lists; `\`-escapes carry string registers, macro parameters, fonts,
//! numbers, sizes, colours, glyphs, drawing/movement commands and the
//! transparent `\!`/`\?…\?` forms with the reference's bracket/quote length
//! scanners. Ignore blocks (`.ig`) are detected by backtracking over the
//! pending styles to the block start's end-mac argument, flow-control
//! requests recurse into condition parsing (apostrophe string comparisons
//! and balanced-brace numeric expressions), and lines ending in `\` or `\#`
//! mark the next line as a continuation via the line state. The folder
//! tracks `\{`/`\}` code blocks, ignore blocks and end-macro
//! (`.de`/`.am`-style) blocks, with `fold.compact` lone-dot handling.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::word_list::WordList;

const TROFF_WORD_LISTS: &[&str] = &[
    "Predefined requests",
    "Flow control requests/commands with conditionals",
    "Flow control requests/commands without conditionals",
    "Requests and commands, initiating ignore blocks",
    "Requests and commands with end-macros",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// consults the first four and the folder the fifth (end-macros).
const NUM_TROFF_WORD_LISTS: usize = 9;

/// Line-state values of the `TroffState` enum: REQUEST/COMMAND mark a
/// continuation line of a request/command, FLOW_CONTROL a continuation of a
/// flow control request and IGNORE that the line sits inside an "ignore
/// input" block.
const TROFF_STATE_DEFAULT: i32 = 0;
const TROFF_STATE_REQUEST: i32 = 1;
const TROFF_STATE_COMMAND: i32 = 2;
const TROFF_STATE_FLOW_CONTROL: i32 = 3;
const TROFF_STATE_IGNORE: i32 = 4;

/// `TroffEscapeBracketSize`: length of an escape argument given as one
/// character (`\*x`), two characters (`\*(xy`) or bracketed (`\*[...]`).
fn troff_escape_bracket_size(
    styler: &mut LexAccessor<'_>,
    start_line: isize,
    end_pos: isize,
) -> isize {
    if start_line > end_pos {
        return 0;
    }

    if styler.char_at(start_line) == b'(' {
        // two character name
        return 3.min(end_pos - start_line + 1);
    }

    if styler.char_at(start_line) != b'[' {
        // one character name
        return 1;
    }
    // name with arbitrary size between [...]

    let mut i = start_line + 1;

    while i <= end_pos {
        if styler.char_at(i) == b']' {
            return i - start_line + 1;
        }

        if styler.char_at(i) != b'\\' {
            // not an escape
            i += 1;
            continue;
        }

        i += 1;
        if i > end_pos {
            break;
        }

        // NOTE: Other escapes are not interpreted within \x[...].
        match styler.char_at(i) {
            b'*' => {
                // string register
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
            b'$' => {
                // macro argument
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
            b'V' => {
                // environment variable
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
            b'n' => {
                // numeric register
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
            b'A' => {
                // Is there a string with this name?
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
            }
            b'B' => {
                // Is there a register with this name?
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
            }
            b'R' => {
                // register increase
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
            }
            _ => {
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
        }
    }

    end_pos - start_line + 1
}

/// `TroffEscapeQuoteSize`: length of an escape argument delimited by quotes
/// as in `\v'...'`. Actually works with any character as a delimiter.
fn troff_escape_quote_size(
    styler: &mut LexAccessor<'_>,
    start_line: isize,
    end_pos: isize,
) -> isize {
    if start_line > end_pos {
        return 0;
    }

    let delim = styler.char_at(start_line);

    let mut i = start_line + 1;

    while i <= end_pos {
        if styler.char_at(i) == delim {
            return i - start_line + 1;
        }

        if styler.char_at(i) != b'\\' {
            // not an escape
            i += 1;
            continue;
        }

        i += 1;
        if i > end_pos {
            break;
        }

        // NOTE: Other escapes are not interpreted within \x'...'.
        match styler.char_at(i) {
            b'*' | b'$' | b'V' | b'n' => {
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
            b'A' | b'B' | b'R' => {
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
            }
            _ => {
                i += troff_escape_bracket_size(styler, i, end_pos);
            }
        }
    }

    end_pos - start_line + 1
}

/// `i += core::cmp::min((Sci_PositionU)2, endPos-i)` with the reference's unsigned
/// wrap: when `i` already passed `endPos` the difference wraps and `2` wins.
fn add_min_two(end_pos: isize, i: isize) -> isize {
    (end_pos as usize).wrapping_sub(i as usize).min(2) as isize
}

/// `ColouriseTroffNumber`: a number plus optional fractional part and unit
/// character.
fn colourise_troff_number(
    styler: &mut LexAccessor<'_>,
    start_line: isize,
    end_pos: isize,
) -> isize {
    let mut i = start_line;

    if !is_a_digit(i32::from(styler.char_at(i))) {
        // not a digit
        return 0;
    }

    styler.colour_to((i - 1) as usize, SCE_TROFF_DEFAULT);

    i += 1;
    while i <= end_pos && is_a_digit(i32::from(styler.char_at(i))) {
        i += 1;
    }
    if i > end_pos {
        styler.colour_to((i - 1) as usize, SCE_TROFF_NUMBER);
        return i - start_line;
    }
    if styler.char_at(i) == b'.' {
        i += 1;
        while i <= end_pos && is_a_digit(i32::from(styler.char_at(i))) {
            i += 1;
        }
        if i > end_pos {
            styler.colour_to((i - 1) as usize, SCE_TROFF_NUMBER);
            return i - start_line;
        }
    }

    // Unit is part of number. `strchr` also matches the terminating NUL,
    // so a NUL byte counts as a unit character like in the reference.
    let ch = styler.char_at(i);
    if ch == 0 || b"ciPpmMnuvsf".contains(&ch) {
        i += 1;
    }

    styler.colour_to((i - 1) as usize, SCE_TROFF_NUMBER);
    i - start_line
}

pub struct LexerTroff {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerTroff {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTroff {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_TROFF_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseTroffEscape`: colourise the escape starting at `start_line`,
    /// returning the number of characters consumed.
    fn colourise_troff_escape(
        &self,
        start_line: isize,
        end_pos: isize,
        styler: &mut LexAccessor<'_>,
        state: i32,
    ) -> isize {
        let mut i = start_line;

        let cur_line = styler.get_line(start_line);

        if styler.char_at(i) != b'\\' {
            // not an escape - still consume one character
            return 1;
        }
        styler.colour_to((i - 1) as usize, SCE_TROFF_DEFAULT);
        i += 1;
        if i > end_pos {
            return i - start_line;
        }

        match styler.char_at(i) {
            b'"' => {
                // ordinary end of line comment
                styler.colour_to(end_pos as usize, SCE_TROFF_COMMENT);
                return end_pos - start_line + 1;
            }
            b'#' => {
                // \# comments will also "swallow" the EOL characters similar
                // to an escape at the end of line. They are usually used
                // only to comment entire lines, but we support them after
                // command lines anyway.
                styler.colour_to(end_pos as usize, SCE_TROFF_COMMENT);
                // Next line will be a continuation
                styler.set_line_state(cur_line, state);
                return end_pos - start_line + 1;
            }
            b'*' => {
                // String register
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_STRING);
            }
            b'$' => {
                // Macro parameter
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_MACRO);
            }
            b'V' => {
                // Environment variable
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_ENV);
            }
            b'f' | b'F' => {
                // Font change
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_FONT);
            }
            b'n' => {
                // Number register
                i += 1;
                if styler.char_at(i) == b'+' || styler.char_at(i) == b'-' {
                    i += 1;
                }
                if i > end_pos {
                    return i - start_line;
                }
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_NUMBER);
            }
            b'g' | b'k' => {
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_NUMBER);
            }
            b'R' => {
                // Number register increase
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_NUMBER);
            }
            b'm' | b'M' => {
                // Colour change
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_COLOUR);
            }
            b'O' => {
                // Nested suppressions
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_SUPPRESSION);
            }
            b's' => {
                // Type size. This is special in supporting both a +/- prefix
                // directly after \s and both the [...] and '...' syntax.
                i += 1;
                if i > end_pos {
                    return i - start_line;
                }
                if styler.char_at(i) == b'+' || styler.char_at(i) == b'-' {
                    i += 1;
                }
                if styler.char_at(i) == b'\'' {
                    i += troff_escape_quote_size(styler, i, end_pos);
                } else if styler.char_at(i) == b'(' {
                    // You can place a +/- even after the opening brace as in
                    // \s(+12. Otherwise this could be handled by
                    // TroffEscapeBracketSize().
                    i += 1;
                    if i > end_pos {
                        return i - start_line;
                    }
                    if styler.char_at(i) == b'+' || styler.char_at(i) == b'-' {
                        i += 1;
                    }
                    i += add_min_two(end_pos, i);
                } else {
                    i += troff_escape_bracket_size(styler, i, end_pos);
                }
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_SIZE);
            }
            b'{' => {
                // Opening code block
                i += 1;
                styler.colour_to((i - 1) as usize, SCE_TROFF_OPERATOR);
                // Groff actually supports commands immediately following
                // the opening brace as in `\{.tm`. That's only why \{\ will
                // actually treat the next line as an ordinary command again.
                self.colourise_troff_line(i, end_pos, styler, state);
                return end_pos - start_line + 1;
            }
            b'}' => {
                // Closing code block. This exists only for the rare case of
                // closing a block in the middle of a line.
                i += 1;
                styler.colour_to((i - 1) as usize, SCE_TROFF_OPERATOR);
            }
            b'\n' | b'\r' => {
                // Escape newline
                styler.colour_to(end_pos as usize, SCE_TROFF_ESCAPE_GLYPH);
                i += 1;
                // Next line will be a continuation
                styler.set_line_state(cur_line, state);
            }
            b'!' => {
                // transparent line
                styler.colour_to(end_pos as usize, SCE_TROFF_ESCAPE_TRANSPARENT);
                return end_pos - start_line + 1;
            }
            b'?' => {
                // Transparent embed until \?
                i += 1;
                while i <= end_pos {
                    if styler.matches(i, b"\\?") {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_TRANSPARENT);
            }
            b'b' => {
                // pile of chars
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_GLYPH);
            }
            b'A' | b'B' => {
                // Valid identifier or register?
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_ISVALID);
            }
            b'C' | b'N' => {
                // additional glyphs
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_GLYPH);
            }
            b'D' | b'l' | b'L' => {
                // drawing commands
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_DRAW);
            }
            b'h' | b'v' => {
                // horizontal/vertical movement
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_MOVE);
            }
            b'H' => {
                // font height
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_HEIGHT);
            }
            b'o' => {
                // overstrike
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_OVERSTRIKE);
            }
            b'S' => {
                // slant
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_SLANT);
            }
            b'w' => {
                // width of string
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_WIDTH);
            }
            b'x' => {
                // increase vertical spacing
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_VSPACING);
            }
            b'X' => {
                // device control commands
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_DEVICE);
            }
            b'Y' => {
                // device control commands
                i += 1;
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_DEVICE);
            }
            b'Z' => {
                // format string without moving
                i += 1;
                i += troff_escape_quote_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_NOMOVE);
            }
            b'z' => {
                // Zero-width format
                i += add_min_two(end_pos, i);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_NOMOVE);
            }
            _ => {
                i += troff_escape_bracket_size(styler, i, end_pos);
                styler.colour_to((i - 1) as usize, SCE_TROFF_ESCAPE_GLYPH);
            }
        }

        i - start_line
    }

    /// `ColouriseTroffLine`: colourise the single line
    /// `[start_line, end_pos]` in the given state.
    #[allow(clippy::too_many_lines)]
    fn colourise_troff_line(
        &self,
        start_line: isize,
        end_pos: isize,
        styler: &mut LexAccessor<'_>,
        state: i32,
    ) {
        let mut i = start_line;

        if start_line > end_pos {
            return;
        }

        let cur_line = styler.get_line(start_line);
        // If the line state was not DEFAULT (i.e. the line had a
        // continuation) and the corresponding escape is erased, we must make
        // sure that the line state becomes DEFAULT again.
        styler.set_line_state(cur_line, TROFF_STATE_DEFAULT);

        let mut state = state;

        if state == TROFF_STATE_IGNORE {
            // Inside "ignore input" blocks
            if styler.char_at(i) == b'.' {
                i += 1;

                let start_command = i;
                while i <= end_pos && !isspacechar(i32::from(styler.char_at(i))) {
                    i += 1;
                }

                // Check whether this is the end of the block by
                // backtracking. The alternative would be to maintain a
                // per-lexer data structure of ignore blocks along with
                // their "end-mac" parameters.
                if i > start_command {
                    let mut endmac = styler.get_range(start_command, i);
                    if endmac == b"." {
                        endmac.clear();
                    }
                    // We styled right up to the "end-mac" argument or EOL.
                    let mut start_endmac = start_line;
                    loop {
                        let style = styler.buffer_style_at(start_endmac - 1);
                        if style == SCE_TROFF_REQUEST || style == SCE_TROFF_COMMAND {
                            break;
                        }
                        start_endmac -= 1;
                    }
                    let mut end_endmac = start_endmac;
                    while !isspacechar(i32::from(styler.safe_get_char_at(end_endmac, b' '))) {
                        end_endmac += 1;
                    }

                    let buf = if end_endmac > start_endmac {
                        styler.get_range(start_endmac, end_endmac)
                    } else {
                        Vec::new()
                    };
                    if buf == endmac {
                        // Found the end of the ignore block. This line can
                        // be an ordinary request or macro, so we completely
                        // restyle it.
                        state = TROFF_STATE_DEFAULT;
                        self.colourise_troff_line(start_line, end_pos, styler, state);
                        return;
                    }
                }
            }

            styler.colour_to(end_pos as usize, SCE_TROFF_IGNORE);
            styler.set_line_state(cur_line, TROFF_STATE_IGNORE);
            return;
        }

        if state == TROFF_STATE_FLOW_CONTROL {
            // Allow leading spaces only in continuations of flow control
            // requests.
            while i <= end_pos && isspacechar(i32::from(styler.char_at(i))) {
                i += 1;
            }
        }

        // NOTE: The control characters can theoretically be changed via
        // `.cc` and `.c2`. This is seldom done and in principle it makes Roff
        // unparseable, so not supporting alternate control characters is
        // simply a necessary restriction of this lexer.
        if (state == TROFF_STATE_DEFAULT || state == TROFF_STATE_FLOW_CONTROL)
            && (styler.char_at(i) == b'.' || styler.char_at(i) == b'\'')
        {
            // Control line
            i += 1;

            while i <= end_pos && isspacechar(i32::from(styler.char_at(i))) {
                i += 1;
            }
            let start_command = i;
            while i <= end_pos && !isspacechar(i32::from(styler.char_at(i))) {
                i += 1;
                // FIXME: Highlight escapes in this position?
            }

            if start_command == i {
                // lone dot without anything following
                styler.colour_to(end_pos as usize, SCE_TROFF_REQUEST);
                return;
            }

            let buf = styler.get_range(start_command, i);

            if buf == b"\\\"" {
                // Handling .\" separately makes sure that the entire line
                // including the leading dot is highlighted as a comment
                styler.colour_to(end_pos as usize, SCE_TROFF_COMMENT);
                return;
            }

            if buf == b"\\}" {
                // Handling .\} separately makes sure it is styled like
                // the opening \{ braces.
                styler.colour_to(end_pos as usize, SCE_TROFF_OPERATOR);
                return;
            }

            // Ignore blocks
            if self.keywords[3].in_list(&buf) {
                // It's important to style right up to the optional
                // end-mac argument, since we use the SCE_TROFF_REQUEST/
                // COMMAND style to check for block ends (see above).
                while i <= end_pos
                    && isspacechar(i32::from(styler.char_at(i)))
                    && styler.char_at(i) != b'\n'
                    && styler.char_at(i) != b'\r'
                {
                    i += 1;
                }
                styler.colour_to(
                    (i - 1) as usize,
                    if self.keywords[0].in_list(&buf) {
                        SCE_TROFF_REQUEST
                    } else {
                        SCE_TROFF_COMMAND
                    },
                );
                styler.colour_to(end_pos as usize, SCE_TROFF_DEFAULT);
                // Next line will be an ignore block
                styler.set_line_state(cur_line, TROFF_STATE_IGNORE);
                return;
            }

            // Flow control without conditionals
            if self.keywords[2].in_list(&buf) {
                styler.colour_to(
                    (i - 1) as usize,
                    if self.keywords[0].in_list(&buf) {
                        SCE_TROFF_REQUEST
                    } else {
                        SCE_TROFF_COMMAND
                    },
                );

                state = TROFF_STATE_FLOW_CONTROL;
                styler.colour_to((i - 1) as usize, SCE_TROFF_DEFAULT);
                self.colourise_troff_line(i, end_pos, styler, state);
                return;
            }

            // It is tempting to treat flow control requests like ordinary
            // requests, but you cannot really predict the beginning of the
            // next command. Eg. .if 'FOO'.tm' .tm BAR
            // We therefore have to parse at least the apostrophe expressions
            // and keep track of escapes.
            if self.keywords[1].in_list(&buf) {
                styler.colour_to(
                    (i - 1) as usize,
                    if self.keywords[0].in_list(&buf) {
                        SCE_TROFF_REQUEST
                    } else {
                        SCE_TROFF_COMMAND
                    },
                );

                while i <= end_pos && isspacechar(i32::from(styler.char_at(i))) {
                    i += 1;
                }
                if i > end_pos {
                    return;
                }

                if styler.char_at(i) == b'!' {
                    i += 1;
                    styler.colour_to((i - 1) as usize, SCE_TROFF_OPERATOR);
                }
                if i > end_pos {
                    return;
                }

                if styler.char_at(i) == b'\'' {
                    // string comparison: 's1's2'
                    // FIXME: Should be highlighted? However, none of the
                    // conditionals are currently highlighted.
                    i += 1;
                    while i <= end_pos && styler.char_at(i) != b'\'' {
                        i += self.colourise_troff_escape(i, end_pos, styler, state);
                    }
                    if i > end_pos {
                        return;
                    }
                    i += 1;
                    while i <= end_pos && styler.char_at(i) != b'\'' {
                        i += self.colourise_troff_escape(i, end_pos, styler, state);
                    }
                    if i > end_pos {
                        return;
                    }
                    i += 1;
                } else {
                    // Everything else - including numeric expressions -
                    // can contain spaces only in escapes and inside balanced
                    // round braces.
                    let mut brace_level = 0i32;
                    while i <= end_pos
                        && (brace_level > 0 || !isspacechar(i32::from(styler.char_at(i))))
                    {
                        match styler.char_at(i) {
                            b'(' => {
                                brace_level += 1;
                                i += 1;
                            }
                            b')' => {
                                brace_level -= 1;
                                i += 1;
                            }
                            _ => {
                                let num_len = colourise_troff_number(styler, i, end_pos);
                                i += num_len;
                                if num_len > 0 {
                                    continue;
                                }

                                i += self.colourise_troff_escape(i, end_pos, styler, state);
                            }
                        }
                    }
                }

                state = TROFF_STATE_FLOW_CONTROL;
                styler.colour_to((i - 1) as usize, SCE_TROFF_DEFAULT);
                self.colourise_troff_line(i, end_pos, styler, state);
                return;
            }

            // remaining non-flow-control requests and commands
            state = if self.keywords[0].in_list(&buf) {
                TROFF_STATE_REQUEST
            } else {
                TROFF_STATE_COMMAND
            };
            styler.colour_to(
                (i - 1) as usize,
                if state == TROFF_STATE_REQUEST {
                    SCE_TROFF_REQUEST
                } else {
                    SCE_TROFF_COMMAND
                },
            );
        }

        // Text line, request/command parameters including continuations
        while i <= end_pos {
            if state == TROFF_STATE_COMMAND && styler.char_at(i) == b'"' {
                // Macro or misc command line arguments - assume that
                // double-quoted strings actually denote arguments.
                // FIXME: Allow escape linebreaks on the end of strings?
                // This would require another TroffState.
                styler.colour_to((i - 1) as usize, SCE_TROFF_DEFAULT);

                i += 1;
                while i <= end_pos && styler.char_at(i) != b'"' {
                    styler.colour_to((i - 1) as usize, SCE_TROFF_STRING);
                    i += self.colourise_troff_escape(i, end_pos, styler, state);
                }
                if styler.char_at(i) == b'"' {
                    i += 1;
                }
                styler.colour_to((i - 1) as usize, SCE_TROFF_STRING);
                continue;
            }

            if state == TROFF_STATE_COMMAND || state == TROFF_STATE_REQUEST {
                // Numbers are supposed to be highlighted on every command
                // line. FIXME: Not all requests actually treat numbers
                // specially. Theoretically, we have to parse on a
                // per-request basis.
                let num_len = colourise_troff_number(styler, i, end_pos);
                i += num_len;
                if num_len > 0 {
                    continue;
                }
            }

            i += self.colourise_troff_escape(i, end_pos, styler, state);
        }

        styler.colour_to(end_pos as usize, SCE_TROFF_DEFAULT);
    }

    /// `ColouriseTroffDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        let mut start_line = start_pos as isize;
        let mut cur_line = styler.get_line(start_pos as isize);

        styler.start_segment(start_pos);

        // NOTE: startPos will always be at the beginning of a line
        let end = start_pos as isize + length;
        let mut i = start_pos as isize;
        while i < end {
            // NOTE: The CR in CRLF counts into the current line.
            let ch = styler.char_at(i);
            let at_eol =
                (ch == b'\r' && styler.safe_get_char_at(i + 1, b' ') != b'\n') || ch == b'\n';

            if at_eol || i == end - 1 {
                // If the previous line had a continuation, the current line
                // is parsed like an argument to the command that had that
                // continuation.
                let state = if cur_line > 0 {
                    styler.get_line_state(cur_line - 1)
                } else {
                    TROFF_STATE_DEFAULT
                };

                // End of line (or of line buffer) met, colourise it
                self.colourise_troff_line(start_line, i, &mut styler, state);
                start_line = i + 1;
                cur_line += 1;
            }
            i += 1;
        }

        styler.flush();
    }

    /// `FoldTroffDoc`.
    #[allow(clippy::too_many_lines)]
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as isize + length;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.char_at(start_pos as isize);
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut request_name: Vec<u8> = Vec::new();

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if style == SCE_TROFF_OPERATOR && ch == b'\\' {
                if ch_next == b'{' {
                    level_current += 1;
                } else if ch_next == b'}' {
                    level_current -= 1;
                }
            } else if style != SCE_TROFF_IGNORE && style_next == SCE_TROFF_IGNORE {
                // Beginning of ignore block
                level_current += 1;
            } else if style == SCE_TROFF_IGNORE && style_next != SCE_TROFF_IGNORE {
                // End of ignore block. The end-mac line will not be folded,
                // which is probably okay since it could start the next
                // ignore block or could be any command that is executed.
                // This is not handled by the endmac block handling below
                // since the `.ig` syntax is different.
                // FIXME: Fold at least `..` lines.
                level_current -= 1;
            } else if (style == SCE_TROFF_REQUEST || style == SCE_TROFF_COMMAND)
                && !isspacechar(i32::from(ch))
            {
                request_name.push(ch);
            }

            if !at_eol {
                i += 1;
                continue;
            }

            let mut lev = level_prev;

            if request_name.len() > 1 {
                if self.keywords[4].in_list(&request_name[1..]) {
                    // beginning of block
                    level_current += 1;
                } else {
                    // potential end of block. This parsing could be avoided
                    // if we kept a list of line numbers and end-mac strings.
                    // The parsing here could also be simplified if we
                    // highlighted the end-mac strings in ColouriseTroffLine().
                    let mut endmac = request_name[1..].to_vec();
                    if endmac == b"." {
                        endmac.clear();
                    }

                    // find start of block
                    let mut start_line = line_current;
                    while start_line > 0 && styler.level_at(start_line - 1) >= level_current {
                        start_line -= 1;
                    }
                    if start_line != 0 {
                        let mut start_endmac = styler.line_start(start_line);
                        // skip the request/command name
                        loop {
                            let req_style = i32::from(styler.style_at(start_endmac));
                            if req_style != SCE_TROFF_REQUEST && req_style != SCE_TROFF_COMMAND {
                                break;
                            }
                            start_endmac += 1;
                        }
                        while isspacechar(i32::from(styler.safe_get_char_at(start_endmac, b' '))) {
                            start_endmac += 1;
                        }
                        // skip the macro name
                        while !isspacechar(i32::from(styler.safe_get_char_at(start_endmac, b' '))) {
                            start_endmac += 1;
                        }
                        while isspacechar(i32::from(styler.safe_get_char_at(start_endmac, b' ')))
                            && styler.char_at(start_endmac) != b'\n'
                            && styler.char_at(start_endmac) != b'\r'
                        {
                            start_endmac += 1;
                        }
                        let mut end_endmac = start_endmac;
                        while !isspacechar(i32::from(styler.safe_get_char_at(end_endmac, b' '))) {
                            end_endmac += 1;
                        }
                        let buf = if end_endmac > start_endmac {
                            styler.get_range(start_endmac, end_endmac)
                        } else {
                            Vec::new()
                        };
                        if buf == endmac {
                            // FIXME: Better fold the previous line unless it
                            // is `..`.
                            level_current -= 1;
                        }
                    }
                }
            } else if fold_compact && request_name == b"." {
                // lone dot on a line has no effect
                lev |= SC_FOLDLEVELWHITEFLAG;
            }
            if level_current > level_prev {
                lev |= SC_FOLDLEVELHEADERFLAG;
            }
            if lev != styler.level_at(line_current) {
                styler.set_level(line_current, lev);
            }
            line_current += 1;
            level_prev = level_current;
            request_name.clear();
            i += 1;
        }

        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerTroff {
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
        self.fold(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(TROFF_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_TROFF_WORD_LISTS {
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
        "troff".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TROFF
    }
}

/// Module descriptor for the `troff` lexer.
pub static LM_TROFF: LexerModule = LexerModule {
    language: SCLEX_TROFF,
    language_name: "troff",
    word_list_descriptions: Some(TROFF_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerTroff::new()),
};
