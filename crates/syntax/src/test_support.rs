//! Testing support: a [`Document`] implementation for lexer tests.
//!
//! Port of Lexilla's `test/TestDocument.cxx`. It stores text and a parallel
//! style byte array, computes line starts from `\n` characters, and always
//! reports UTF-8. Hosts of the real editor implement the document trait
//! differently, but the observed lexing behaviour is defined by this model,
//! matching the reference lexer test suite.

use crate::alloc_compat::*;
use crate::document::{Document, SciPosition};

const UTF8_BYTES_OF_LEAD: [u8; 256] = {
    let mut table = [1u8; 256];
    let mut b = 0xc2usize;
    while b < 0xe0 {
        table[b] = 2;
        b += 1;
    }
    let mut b = 0xe0usize;
    while b < 0xf0 {
        table[b] = 3;
        b += 1;
    }
    let mut b = 0xf0usize;
    while b < 0xf5 {
        table[b] = 4;
        b += 1;
    }
    table
};

/// Decode one UTF-8 sequence starting at `us[0]` the way the reference does
/// (no validation of continuation bytes).
#[must_use]
pub fn unicode_from_utf8(us: &[u8]) -> i32 {
    match UTF8_BYTES_OF_LEAD[us[0] as usize] {
        1 => i32::from(us[0]),
        2 => ((i32::from(us[0]) & 0x1F) << 6) + (i32::from(us[1]) & 0x3F),
        3 => {
            ((i32::from(us[0]) & 0xF) << 12)
                + ((i32::from(us[1]) & 0x3F) << 6)
                + (i32::from(us[2]) & 0x3F)
        }
        _ => {
            ((i32::from(us[0]) & 0x7) << 18)
                + ((i32::from(us[1]) & 0x3F) << 12)
                + ((i32::from(us[2]) & 0x3F) << 6)
                + (i32::from(us[3]) & 0x3F)
        }
    }
}

/// Whether `ch` is a UTF-8 trail byte.
#[must_use]
pub fn utf8_is_trail_byte(ch: u8) -> bool {
    (0x80..0xc0).contains(&ch)
}

/// Trail byte value (low 6 bits).
#[must_use]
pub fn trail_byte_value(c: u8) -> u8 {
    c & 0b0011_1111
}

/// Decode UTF-8 to code points, mirroring `UTF32FromUTF8` including its
/// lenient handling of truncated sequences.
#[must_use]
pub fn utf32_from_utf8(svu8: &[u8]) -> Vec<u32> {
    let mut ret = Vec::new();
    let mut i = 0usize;
    while i < svu8.len() {
        let mut ch = svu8[i];
        let byte_count = u32::from(UTF8_BYTES_OF_LEAD[ch as usize]);

        if i + byte_count as usize > svu8.len() {
            // Trying to read past end
            ret.push(u32::from(ch));
            break;
        }

        i += 1;
        let value: u32 = match byte_count {
            1 => u32::from(ch),
            2 => {
                let mut v = u32::from(ch & 0x1F) << 6;
                ch = svu8[i];
                i += 1;
                v += u32::from(trail_byte_value(ch));
                v
            }
            3 => {
                let mut v = u32::from(ch & 0xF) << 12;
                ch = svu8[i];
                i += 1;
                v += u32::from(trail_byte_value(ch)) << 6;
                ch = svu8[i];
                i += 1;
                v += u32::from(trail_byte_value(ch));
                v
            }
            _ => {
                let mut v = u32::from(ch & 0x7) << 18;
                ch = svu8[i];
                i += 1;
                v += u32::from(trail_byte_value(ch)) << 12;
                ch = svu8[i];
                i += 1;
                v += u32::from(trail_byte_value(ch)) << 6;
                ch = svu8[i];
                i += 1;
                v += u32::from(trail_byte_value(ch));
                v
            }
        };
        ret.push(value);
    }
    ret
}

/// Simple in-memory document for lexer tests.
#[derive(Default)]
pub struct TestDocument {
    text: Vec<u8>,
    text_styles: Vec<u8>,
    line_starts: Vec<SciPosition>,
    line_states: Vec<i32>,
    line_levels: Vec<i32>,
    end_styled: SciPosition,
}

impl TestDocument {
    /// Create an empty document.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the document text, resetting styling.
    pub fn set(&mut self, sv: &[u8]) {
        self.text = sv.to_vec();
        self.text_styles = vec![0; self.text.len() + 1];
        self.line_starts.clear();
        self.end_styled = 0;
        self.line_starts.push(0);
        for (pos, b) in self.text.iter().enumerate() {
            if *b == b'\n' {
                self.line_starts.push(pos as SciPosition + 1);
            }
        }
        if *self.line_starts.last().expect("at least one entry") != self.length() {
            self.line_starts.push(self.length());
        }
        self.line_states = vec![0; self.line_starts.len() + 1];
        self.line_levels = vec![0x400; self.line_starts.len()];
    }

    /// The last line index (`MaxLine`).
    #[must_use]
    pub fn max_line(&self) -> SciPosition {
        self.line_starts.len() as SciPosition - 1
    }

    /// The raw text bytes.
    #[must_use]
    pub fn text(&self) -> &[u8] {
        &self.text
    }

    /// The style bytes for the document text (length == text length).
    #[must_use]
    pub fn styles_text(&self) -> &[u8] {
        &self.text_styles[..self.text.len()]
    }
}

impl Document for TestDocument {
    fn version(&self) -> i32 {
        crate::constants::DV_RELEASE_4
    }

    fn set_error_status(&mut self, _status: i32) {}

    fn length(&self) -> SciPosition {
        self.text.len() as SciPosition
    }

    fn get_char_range(&self, buffer: &mut [u8], position: SciPosition) {
        let position = position.max(0) as usize;
        let take = buffer.len().min(self.text.len().saturating_sub(position));
        buffer[..take].copy_from_slice(&self.text[position..position + take]);
    }

    fn style_at(&self, position: SciPosition) -> u8 {
        if position < 0 {
            return 0;
        }
        self.text_styles[position as usize]
    }

    fn line_from_position(&self, position: SciPosition) -> SciPosition {
        if position >= self.length() {
            return self.max_line();
        }
        // lower_bound then back off when not exact
        let index = self.line_starts.partition_point(|start| *start < position);
        let mut line = index as SciPosition;
        if self.line_starts[index] > position {
            line -= 1;
        }
        line
    }

    fn line_start(&self, line: SciPosition) -> SciPosition {
        if line < 0 {
            return 0;
        }
        if line >= self.line_starts.len() as SciPosition {
            return self.length();
        }
        self.line_starts[line as usize]
    }

    fn get_level(&self, line: SciPosition) -> i32 {
        // The differential harness clamps out-of-range fold-level reads to
        // the base level: Lexilla 5.6.0's BibTeX colouriser walks one line
        // past the document end and asks `GetLevel` for it, where the
        // reference `TestDocument` would throw `std::out_of_range` and
        // abort. The clamped value matches what `SetLevel` returns for the
        // matching out-of-range write.
        self.line_levels
            .get(line as usize)
            .copied()
            .unwrap_or(0x400)
    }

    fn set_level(&mut self, line: SciPosition, level: i32) -> i32 {
        // Out-of-range writes are dropped with the base level, mirroring the
        // reference harness clamp: upstream lexers like the COBOL folder
        // write the level of `lineCurrent - 1` at the first line, where the
        // reference `TestDocument` would throw `std::out_of_range`.
        match self.line_levels.get_mut(line as usize) {
            Some(slot) => {
                *slot = level;
                level
            }
            None => 0x400,
        }
    }

    fn get_line_state(&self, line: SciPosition) -> i32 {
        // Clamped like the fold levels: a lexer that walks one line past
        // the '\n'-derived line array (e.g. the COBOL family treating a
        // lone `\r` as a Mac-style line end) reads the base state
        // instead of panicking — the reference `TestDocument` indexes
        // out of bounds here (undefined behaviour in C++, panic in
        // Rust); defined behaviour is the never-reproduce rule.
        self.line_states.get(line as usize).copied().unwrap_or(0)
    }

    fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32 {
        // Out-of-range writes are dropped, returning the state — the
        // write-side twin of the clamped read above (same never-reproduce
        // treatment as the fold-level clamp).
        match self.line_states.get_mut(line as usize) {
            Some(slot) => {
                *slot = state;
                state
            }
            None => state,
        }
    }

    fn start_styling(&mut self, position: SciPosition) {
        self.end_styled = position;
    }

    fn set_style_for(&mut self, length: SciPosition, style: u8) -> bool {
        // The reference `TestDocument` backs styles with a `std::string`
        // whose `replace` both grows past the document end (NDEBUG
        // `ColourTo` runs: edifact colours its 9-byte UNA segment over
        // a truncated document, `end_styled` moves past `Length()`) and
        // THROWS on a negative length — x12's `pos_finish - t.pos`
        // goes negative when a per-line re-lex window ends before the
        // scanned ISA header position, and the compiled reference
        // aborts there (`std::length_error`, measured with
        // `tools/probe_per_line.cxx`, exit SIGABRT). The ready-made
        // host keeps the no-panic promise instead: bytes beyond the
        // text are never observable (every accessor pins to the text
        // length), so positive lengths clamp the write but keep the
        // full `end_styled` advance exactly like the reference's
        // string growth; negative lengths write nothing and leave
        // `end_styled` where it is (the reference's own observable
        // behaviour there is process death, so nothing is broken).
        if length <= 0 {
            return true;
        }
        let start = self.end_styled.max(0) as usize;
        let clamped_end = start
            .saturating_add(length as usize)
            .min(self.text_styles.len());
        if start < clamped_end {
            self.text_styles[start..clamped_end].fill(style);
        }
        self.end_styled += length;
        true
    }

    fn set_styles(&mut self, length: SciPosition, styles: &[u8]) -> bool {
        // Same past-the-end discipline as `set_style_for` (the
        // reference's `std::string` grows, the extra bytes never
        // become observable, and a negative length aborts it — see
        // there): clamp the write, advance `end_styled` by the full
        // positive length, never panic.
        if length <= 0 {
            return true;
        }
        let start = self.end_styled.max(0) as usize;
        let clamped_end = start
            .saturating_add(length as usize)
            .min(self.text_styles.len());
        if start < clamped_end {
            let take = clamped_end - start;
            self.text_styles[start..clamped_end].copy_from_slice(&styles[..take]);
        }
        self.end_styled += length;
        true
    }

    fn decoration_set_current_indicator(&mut self, _indicator: i32) {
        // Not implemented as no way to read decorations
    }

    fn decoration_fill_range(
        &mut self,
        _position: SciPosition,
        _value: i32,
        _fill_length: SciPosition,
    ) {
        // Not implemented as no way to read decorations
    }

    fn change_lexer_state(&mut self, _start: SciPosition, _end: SciPosition) {
        // Not implemented as no watcher to trigger
    }

    fn code_page(&self) -> i32 {
        // Always UTF-8 for now
        65001
    }

    fn is_dbcs_lead_byte(&self, _ch: u8) -> bool {
        // Always UTF-8 for now
        false
    }

    fn get_line_indentation(&mut self, _line: SciPosition) -> i32 {
        // Never actually called - lexers use Accessor::indent_amount
        0
    }

    fn line_end(&self, line: SciPosition) -> SciPosition {
        let max_line = self.max_line();
        if line == max_line || line == max_line + 1 {
            return self.text.len() as SciPosition;
        }
        debug_assert!(line < max_line);
        let mut position = self.line_start(line + 1);
        position -= 1; // Back over CR or LF
        // When line terminator is CR+LF, may need to go back one more
        if position > self.line_start(line) && self.text[(position - 1) as usize] == b'\r' {
            position -= 1;
        }
        position
    }

    fn get_relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition {
        let mut pos = position_start;
        if character_offset < 0 {
            let mut offset = character_offset;
            while offset < 0 {
                if pos <= 0 {
                    return -1;
                }
                let mut previous_byte = self.text[(pos - 1) as usize];
                if previous_byte < 0x80 {
                    pos -= 1;
                    offset += 1;
                } else {
                    while pos > 1 && utf8_is_trail_byte(previous_byte) {
                        pos -= 1;
                        previous_byte = self.text[(pos - 1) as usize];
                    }
                    pos -= 1;
                    // text[pos] is now a character start
                    offset += 1;
                }
            }
            return pos;
        }
        debug_assert!(character_offset >= 0);
        // TODO: invalid UTF-8 (as in the reference)
        let mut offset = character_offset;
        while offset > 0 {
            let mut width = 0;
            let _ = self.get_character_and_width(pos, Some(&mut width));
            pos += width;
            offset -= 1;
        }
        pos
    }

    fn get_character_and_width(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32 {
        // TODO: invalid UTF-8 (as in the reference)
        if position < 0 || position >= self.length() {
            // Return NULs before document start and after document end
            if let Some(w) = width {
                *w = 1;
            }
            return 0;
        }
        let lead_byte = self.text[position as usize];
        if lead_byte < 0x80 {
            if let Some(w) = width {
                *w = 1;
            }
            return i32::from(lead_byte);
        }
        let width_char_bytes = UTF8_BYTES_OF_LEAD[lead_byte as usize] as usize;
        let mut char_bytes = [lead_byte, 0, 0, 0];
        for (b, slot) in char_bytes
            .iter_mut()
            .enumerate()
            .take(width_char_bytes)
            .skip(1)
        {
            // A document ending in a partial multi-byte sequence reads
            // its missing continuation bytes as NUL instead of running
            // off the buffer: the reference `TestDocument` has the same
            // unguarded read as undefined behaviour (its own
            // `TODO: invalid UTF-8`); defined behaviour is the
            // never-reproduce rule.
            *slot = self.text.get(position as usize + b).copied().unwrap_or(0);
        }
        if let Some(w) = width {
            *w = width_char_bytes as SciPosition;
        }
        unicode_from_utf8(&char_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_decode_matches_reference() {
        // k, ä (2 bytes), сы (3 bytes)
        let text = "k\u{e4}\u{441}\u{44b}".as_bytes();
        let codepoints = utf32_from_utf8(text);
        assert_eq!(codepoints, vec![u32::from(b'k'), 0xe4, 0x441, 0x44b,]);
    }

    #[test]
    fn line_endings_and_lines() {
        let mut doc = TestDocument::new();
        doc.set(b"first\nsecond\n\nlast");
        // MaxLine is lineStarts.size() - 1, which counts the sentinel entry
        // appended for the position after the final line, as upstream does.
        assert_eq!(doc.max_line(), 4);
        assert_eq!(doc.length(), 18);
        assert_eq!(doc.line_start(0), 0);
        assert_eq!(doc.line_start(1), 6);
        assert_eq!(doc.line_start(2), 13);
        assert_eq!(doc.line_start(3), 14);
        assert_eq!(doc.line_start(4), 18);
        assert_eq!(doc.line_end(0), 5);
        assert_eq!(doc.line_end(2), 13);
        assert_eq!(doc.line_from_position(6), 1);
        assert_eq!(doc.line_from_position(99), 4);
    }
}
