//! Character-at-a-time lexer state machine context.
//!
//! Port of Lexilla's `StyleContext.h`/`StyleContext.cxx`. The context owns the
//! [`LexAccessor`](crate::lex_accessor::LexAccessor) and walks the requested
//! range one (multi-byte aware) character at a time.
//!
//! All languages handled so far can treat all characters >= 0x80 as one class
//! which just continues the current token or starts an identifier if in
//! default. DBCS is treated specially as the second character can be < 0x80
//! and hence syntactically significant. UTF-8 avoids this as all trail bytes
//! are >= 0x80.

use crate::alloc_compat::*;
use crate::document::{SciPosition, SciPositionU};
use crate::lex_accessor::{EncodingType, LexAccessor};

/// Current lexer character context.
pub struct StyleContext<'a> {
    /// The accessor owned by this context; lexers reach it through dedicated
    /// methods or `styler_mut()` when they need document access beyond the
    /// context window.
    pub styler: LexAccessor<'a>,
    /// Whether character access uses the multi-byte aware document methods.
    multi_byte_access: bool,
    length_document: SciPositionU,
    end_pos: SciPositionU,
    line_doc_end: SciPosition,

    // Used for optimizing get_relative_character.
    pos_relative: SciPositionU,
    current_pos_last_relative: SciPositionU,
    offset_relative: SciPosition,

    /// Byte position of the current character.
    pub current_pos: SciPositionU,
    /// Line containing the current character.
    pub current_line: SciPosition,
    /// Byte position of the end of the current line (before the terminator).
    pub line_end: SciPosition,
    /// Byte position where the next line starts.
    pub line_start_next: SciPosition,
    /// Whether the current character is the first of its line.
    pub at_line_start: bool,
    /// Whether the current character is the last of its line.
    pub at_line_end: bool,
    /// Current lexer state.
    pub state: i32,
    /// Previous character (code point, or byte for single byte encodings).
    pub ch_prev: i32,
    /// Current character (code point, or byte for single byte encodings).
    pub ch: i32,
    /// Byte width of the current character.
    pub width: SciPosition,
    /// Next character (code point, or byte for single byte encodings).
    pub ch_next: i32,
    /// Byte width of the next character.
    pub width_next: SciPosition,
}

/// Transformation applied by [`StyleContext::get_current_string`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    /// Keep the text as it is.
    None,
    /// Fold ASCII letters to lower case.
    Lower,
}

impl<'a> StyleContext<'a> {
    /// Start a context over `[start_pos, start_pos + length)` with the
    /// default style mask of all bits (`chMask == '\377'`).
    pub fn new(
        start_pos: SciPositionU,
        length: SciPosition,
        init_style: i32,
        styler_: LexAccessor<'a>,
    ) -> Self {
        Self::new_masked(start_pos, length, init_style, styler_, 0xff)
    }

    /// Start a context with an explicit style mask; `init_style` is masked
    /// with `ch_mask` first, as in the reference constructor.
    pub fn new_masked(
        start_pos: SciPositionU,
        length: SciPosition,
        init_style: i32,
        styler_: LexAccessor<'a>,
        ch_mask: i32,
    ) -> Self {
        let multi_byte_access = styler_.encoding() != EncodingType::EightBit;
        let length_document = styler_.length() as SciPositionU;
        let end_pos = if start_pos.saturating_add(length as SciPositionU) < length_document {
            start_pos + length as SciPositionU
        } else {
            length_document + 1
        };
        let line_doc_end = styler_.get_line(length_document as SciPosition);
        let current_line = styler_.get_line(start_pos as SciPosition);
        let line_end = styler_.line_end(current_line);
        let line_start_next = styler_.line_start(current_line + 1);
        let at_line_start = styler_.line_start(current_line) == start_pos as SciPosition;

        let mut ctx = Self {
            styler: styler_,
            multi_byte_access,
            length_document,
            end_pos,
            line_doc_end,
            pos_relative: 0,
            current_pos_last_relative: usize::MAX,
            offset_relative: 0,
            current_pos: start_pos,
            current_line,
            line_end,
            line_start_next,
            at_line_start,
            at_line_end: false,
            // Mask off all bits which aren't in the chMask.
            state: init_style & ch_mask,
            ch_prev: 0,
            ch: 0,
            width: 0,
            ch_next: 0,
            width_next: 1,
        };

        ctx.styler.start_at(start_pos);
        ctx.styler.start_segment(start_pos);

        ctx.ch_prev = ctx.get_relative_character(-1);

        // Variable width is now 0 so get_next_char gets the char at
        // current_pos into ch_next/width_next.
        ctx.get_next_char();
        ctx.ch = ctx.ch_next;
        ctx.width = ctx.width_next;

        ctx.get_next_char();
        ctx
    }

    #[inline]
    fn get_next_char(&mut self) {
        if self.multi_byte_access {
            let position = self.current_pos as SciPosition + self.width;
            // ASCII fast path: the reference harness documents UTF-8
            // documents, and every ASCII byte is one byte wide with the
            // same value the multi-byte query would return - so only
            // non-ASCII lead bytes pay the dyn call.
            let next = self.styler.safe_get_char_at(position, 0);
            if next < 0x80 {
                self.ch_next = i32::from(next);
                self.width_next = 1;
            } else {
                let mut width_next = 1;
                self.ch_next = self
                    .styler
                    .character_and_width_at(position, Some(&mut width_next));
                self.width_next = width_next;
            }
        } else {
            let char_next = self
                .styler
                .safe_get_char_at(self.current_pos as SciPosition + self.width, 0);
            self.ch_next = i32::from(char_next);
        }
        // End of line determined from line end position, allowing CR, LF,
        // CRLF and Unicode line ends as set by document.
        let current_pos_signed = self.current_pos as SciPosition;
        if self.current_line < self.line_doc_end {
            self.at_line_end = current_pos_signed >= (self.line_start_next - 1);
        } else {
            // Last line
            self.at_line_end = current_pos_signed >= self.line_start_next;
        }
    }

    /// Apply the current state to everything from the segment start up to
    /// `current_pos`, then flush (`Complete`).
    pub fn complete(&mut self) {
        let end = self.style_end_position();
        self.styler.colour_to(end, self.state);
        self.styler.flush();
    }

    /// Position passed to `ColourTo` for the current position: one before the
    /// current character, or two before when walking past the document end.
    fn style_end_position(&self) -> SciPositionU {
        let tail = if self.current_pos > self.length_document {
            2
        } else {
            1
        };
        self.current_pos.wrapping_sub(tail)
    }

    /// Whether more characters remain in the range.
    #[must_use]
    pub fn more(&self) -> bool {
        self.current_pos < self.end_pos
    }

    /// Advance one character (`Forward`).
    #[inline]
    pub fn forward(&mut self) {
        if self.current_pos < self.end_pos {
            self.at_line_start = self.at_line_end;
            if self.at_line_start {
                self.current_line += 1;
                self.line_end = self.styler.line_end(self.current_line);
                self.line_start_next = self.styler.line_start(self.current_line + 1);
            }
            self.ch_prev = self.ch;
            self.current_pos += self.width as SciPositionU;
            self.ch = self.ch_next;
            self.width = self.width_next;
            self.get_next_char();
        } else {
            self.at_line_start = false;
            self.ch_prev = i32::from(b' ');
            self.ch = i32::from(b' ');
            self.ch_next = i32::from(b' ');
            self.at_line_end = true;
        }
    }

    /// Advance `nb` characters (`Forward`).
    #[inline]
    pub fn forward_by(&mut self, nb: SciPosition) {
        for _ in 0..nb {
            self.forward();
        }
    }

    /// Advance `nb` bytes, stopping at the end (`ForwardBytes`).
    #[inline]
    pub fn forward_bytes(&mut self, nb: SciPosition) {
        let forward_pos = self.current_pos as SciPosition + nb;
        while forward_pos > self.current_pos as SciPosition {
            let current_pos_start = self.current_pos;
            self.forward();
            if self.current_pos == current_pos_start {
                // Reached end
                return;
            }
        }
    }

    /// Change the state without emitting a style boundary (`ChangeState`).
    pub fn change_state(&mut self, state_: i32) {
        self.state = state_;
    }

    /// Finish the current segment with the current state and switch to
    /// `state_` (`SetState`).
    pub fn set_state(&mut self, state_: i32) {
        let end = self.style_end_position();
        self.styler.colour_to(end, self.state);
        self.state = state_;
    }

    /// [`StyleContext::forward`] followed by [`StyleContext::set_state`]
    /// (`ForwardSetState`).
    #[inline]
    pub fn forward_set_state(&mut self, state_: i32) {
        self.forward();
        let end = self.style_end_position();
        self.styler.colour_to(end, self.state);
        self.state = state_;
    }

    /// Bytes consumed by the current segment (`LengthCurrent`).
    #[must_use]
    pub fn length_current(&self) -> SciPosition {
        self.current_pos as SciPosition - self.styler.get_start_segment() as SciPosition
    }

    /// Byte at `n` relative to the current position (`GetRelativeChar`).
    #[must_use]
    pub fn get_relative_char(&mut self, n: SciPosition, ch_default: u8) -> u8 {
        self.styler
            .safe_get_char_at(self.current_pos as SciPosition + n, ch_default)
    }

    /// Byte value at `n` relative to the current position (`GetRelative`).
    #[must_use]
    pub fn get_relative(&mut self, n: SciPosition, ch_default: u8) -> i32 {
        i32::from(self.get_relative_char(n, ch_default))
    }

    /// Code point `n` characters away from the current position
    /// (`GetRelativeCharacter`, multi-byte aware when the encoding is
    /// multi-byte).
    #[must_use]
    pub fn get_relative_character(&mut self, n: SciPosition) -> i32 {
        if n == 0 {
            return self.ch;
        }
        if self.multi_byte_access {
            if (self.current_pos_last_relative != self.current_pos)
                || ((n > 0) && ((self.offset_relative < 0) || (n < self.offset_relative)))
                || ((n < 0) && ((self.offset_relative > 0) || (n > self.offset_relative)))
            {
                self.pos_relative = self.current_pos;
                self.offset_relative = 0;
            }
            let diff_relative = n - self.offset_relative;
            let pos_new = self
                .styler
                .relative_position(self.pos_relative as SciPosition, diff_relative);
            let ch_return = self.styler.character_and_width_at(pos_new, None);
            self.pos_relative = pos_new as SciPositionU;
            self.current_pos_last_relative = self.current_pos;
            self.offset_relative = n;
            ch_return
        } else {
            // fast version for single byte encodings
            let ch_relative = self
                .styler
                .safe_get_char_at(self.current_pos as SciPosition + n, 0);
            i32::from(ch_relative)
        }
    }

    /// Whether the current position is the end of the line (`MatchLineEnd`).
    #[must_use]
    pub fn match_line_end(&self) -> bool {
        self.current_pos as SciPosition == self.line_end
    }

    /// Whether the current character is `ch0` (`Match`).
    #[must_use]
    pub fn matches_char(&self, ch0: u8) -> bool {
        self.ch == i32::from(ch0)
    }

    /// Whether the next two characters are `ch0`, `ch1` (`Match`).
    #[must_use]
    pub fn matches2(&self, ch0: u8, ch1: u8) -> bool {
        (self.ch == i32::from(ch0)) && (self.ch_next == i32::from(ch1))
    }

    /// Whether the text from the current position starts with `s`
    /// (`Match` string variant). The first two characters come from the
    /// cached `ch`/`chNext`, the rest from the document. An empty `s` matches
    /// only the end-of-document NUL, as the C++ pointer algorithm does.
    #[must_use]
    pub fn matches(&mut self, s: &[u8]) -> bool {
        if s.is_empty() {
            return self.ch == 0;
        }
        if self.ch != i32::from(s[0]) {
            return false;
        }
        if s.len() == 1 {
            return true;
        }
        if self.ch_next != i32::from(s[1]) {
            return false;
        }
        for (n, expected) in s.iter().enumerate().skip(2) {
            if *expected
                != self
                    .styler
                    .safe_get_char_at(self.current_pos as SciPosition + n as SciPosition, 0)
            {
                return false;
            }
        }
        true
    }

    /// Case-insensitive variant of [`StyleContext::matches`]
    /// (`MatchIgnoreCase`, ASCII folding).
    #[must_use]
    pub fn matches_ignore_case(&mut self, s: &[u8]) -> bool {
        if s.is_empty() {
            return false;
        }
        if crate::character_set::make_lower_case(self.ch) != i32::from(s[0]) {
            return false;
        }
        if s.len() == 1 {
            return true;
        }
        if crate::character_set::make_lower_case(self.ch_next) != i32::from(s[1]) {
            return false;
        }
        for (n, expected) in s.iter().enumerate().skip(2) {
            let got = self
                .styler
                .safe_get_char_at(self.current_pos as SciPosition + n as SciPosition, 0);
            if *expected != crate::character_set::make_lower_case_byte(got) {
                return false;
            }
        }
        true
    }

    /// The current segment into `s`, truncated to `s.len() - 1` bytes like
    /// the reference (`GetCurrent`); `s` is zero filled.
    pub fn get_current(&self, s: &mut [u8]) {
        let start = self.styler.get_start_segment() as SciPosition;
        self.styler
            .get_range_into(start, self.current_pos as SciPosition, s);
    }

    /// The current segment into `s`, NUL-terminated, returning its
    /// length (`GetCurrent` without the full zero fill).
    pub fn get_current_len(&self, s: &mut [u8]) -> usize {
        let start = self.styler.get_start_segment() as SciPosition;
        self.styler
            .get_range_into_len(start, self.current_pos as SciPosition, s)
    }

    /// Lower-cased current segment, NUL-terminated, returning its length
    /// (`GetCurrentLowered` without the full zero fill).
    pub fn get_current_lowered_len(&self, s: &mut [u8]) -> usize {
        let start = self.styler.get_start_segment() as SciPosition;
        self.styler
            .get_range_into_lowered_len(start, self.current_pos as SciPosition, s)
    }

    /// Lower-cased current segment (`GetCurrentLowered`).
    pub fn get_current_lowered(&self, s: &mut [u8]) {
        let start = self.styler.get_start_segment() as SciPosition;
        self.styler
            .get_range_into_lowered(start, self.current_pos as SciPosition, s);
    }

    /// `GetCurrent`/`GetCurrentLowered` selected by a [`Transform`].
    pub fn get_current_typed(&self, s: &mut [u8], transform: Transform) {
        match transform {
            Transform::None => self.get_current(s),
            Transform::Lower => self.get_current_lowered(s),
        }
    }

    /// The current segment as an owned byte vector, optionally lower cased
    /// (`GetCurrentString`).
    #[must_use]
    pub fn get_current_string(&self, transform: Transform) -> Vec<u8> {
        let start = self.styler.get_start_segment() as SciPosition;
        let end = self.current_pos as SciPosition;
        if transform == Transform::Lower {
            self.styler.get_range_lowered(start, end)
        } else {
            self.styler.get_range(start, end)
        }
    }

    /// The current segment as bytes (`CurrentView`), truncated to the
    /// accessor buffer capacity like the reference.
    #[must_use]
    pub fn current_view(&mut self) -> &[u8] {
        let start = self.styler.get_start_segment() as SciPosition;
        let end = self.current_pos as SciPosition;
        self.styler.range_view(start, end)
    }
}
