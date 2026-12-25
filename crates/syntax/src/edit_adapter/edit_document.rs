//! `IDocument` view over an Edit document.
//!
//! The Syntax lexers operate on the [`Document`](crate::document::Document)
//! trait (the Rust `IDocument`): signed byte positions, line queries with
//! the reference's out-of-range conventions, and style writes through a
//! styling cursor. Edit's engine document is UTF-8 with byte positions and
//! usize line indices; this adapter translates the two views without
//! copying text (`get_char_range` fills the caller's buffer exactly as
//! the C++ interface does).
//!
//! Semantics notes (matching the reference `TestDocument`/`Document.cxx`
//! behaviour the lexers were verified against):
//!
//! - `line_from_position` for positions at or past the end returns the
//!   last line, and position 0 maps to line 0 — upstream
//!   `PartitionFromPosition` clamps the same way.
//! - `line_start(line)` for a line past the end returns the document
//!   length; `line_end` for the last line returns the length as well.
//! - `get_level`/`set_level` outside the document clamp to the base
//!   level `0x400` (the harness convention; COBOL's folder writes the
//!   level of `lineCurrent - 1` on the first line).
//! - `start_styling`/`set_style_for`/`set_styles` write through Edit's
//!   styling cursor, the same forward-write model the C++ interface
//!   has.

use crate::constants::{DV_RELEASE_4, SC_FOLDLEVELBASE};
use crate::document::{Document, SciPosition};

/// Wrapper implementing Syntax's document trait over Edit's document.
pub struct EditDocument<'a> {
    doc: &'a mut EditEngine,
    tab_size: usize,
}

use notepadrust_edit::Document as EditEngine;

impl<'a> EditDocument<'a> {
    /// Wrap `doc` for lexing.
    ///
    /// `tab_size` is the tab width used for `get_line_indentation`
    /// (upstream `Document::GetLineIndentation` uses the editor's
    /// `tabInChars`); lexers normally use `Accessor::indent_amount`,
    /// but the method exists on the interface and must answer
    /// consistently. The default is 8, the editor default.
    pub fn new(doc: &'a mut EditEngine) -> Self {
        Self { doc, tab_size: 8 }
    }

    /// Wrap with an explicit tab width for `get_line_indentation`.
    #[must_use]
    pub fn with_tab_size(doc: &'a mut EditEngine, tab_size: usize) -> Self {
        Self { doc, tab_size }
    }

    /// The tab width this adapter reports through indentation queries.
    #[must_use]
    pub fn tab_size(&self) -> usize {
        self.tab_size
    }
}

impl Document for EditDocument<'_> {
    fn version(&self) -> i32 {
        DV_RELEASE_4
    }

    fn set_error_status(&mut self, _status: i32) {
        // Upstream records the error on the document; Edit's engine has
        // no error slot on this path, so the report is observed and
        // dropped, as the reference test document does.
    }

    fn length(&self) -> SciPosition {
        self.doc.len() as SciPosition
    }

    fn get_char_range(&self, buffer: &mut [u8], position: SciPosition) {
        if position < 0 {
            return;
        }
        let position = position as usize;
        let take = buffer.len().min(self.doc.len().saturating_sub(position));
        let bytes = self.doc.bytes_range(position, take);
        buffer[..take].copy_from_slice(&bytes);
    }

    fn style_at(&self, position: SciPosition) -> u8 {
        if position < 0 {
            return 0;
        }
        let position = position as usize;
        if position >= self.doc.len() {
            return 0;
        }
        self.doc.style_at(position)
    }

    fn line_from_position(&self, position: SciPosition) -> SciPosition {
        self.doc.line_from_position(position.max(0) as usize) as SciPosition
    }

    fn line_start(&self, line: SciPosition) -> SciPosition {
        if line < 0 {
            return 0;
        }
        match self.doc.line_start(line as usize) {
            Ok(start) => start as SciPosition,
            Err(_) => self.doc.len() as SciPosition,
        }
    }

    fn line_end(&self, line: SciPosition) -> SciPosition {
        if line < 0 {
            return 0;
        }
        // The reference returns the document end for the last line and
        // one past it; Edit's line_end_position covers the last line,
        // and out-of-range queries clamp to the end the same way.
        match self.doc.line_end_position(line as usize) {
            Ok(end) => end as SciPosition,
            Err(_) => self.doc.len() as SciPosition,
        }
    }

    fn get_level(&self, line: SciPosition) -> i32 {
        if line < 0 {
            return SC_FOLDLEVELBASE;
        }
        self.doc.get_fold_level(line as usize)
    }

    fn set_level(&mut self, line: SciPosition, level: i32) -> i32 {
        if line < 0 {
            // Upstream TestDocument would throw; the harness convention
            // (COBOL's first-line write) is to clamp to the base level.
            return SC_FOLDLEVELBASE;
        }
        self.doc.set_fold_level(line as usize, level)
    }

    fn get_line_state(&self, line: SciPosition) -> i32 {
        if line < 0 {
            return 0;
        }
        self.doc.get_line_state(line as usize)
    }

    fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32 {
        if line < 0 {
            return 0;
        }
        self.doc.set_line_state(line as usize, state)
    }

    fn start_styling(&mut self, position: SciPosition) {
        self.doc.start_styling(position.max(0) as usize);
    }

    fn set_style_for(&mut self, length: SciPosition, style: u8) -> bool {
        if length < 0 {
            return false;
        }
        self.doc.set_styling(length as usize, style);
        true
    }

    fn set_styles(&mut self, length: SciPosition, styles: &[u8]) -> bool {
        if length < 0 {
            return false;
        }
        let length = (length as usize).min(styles.len());
        self.doc.set_styling_ex(&styles[..length]);
        true
    }

    fn decoration_set_current_indicator(&mut self, indicator: i32) {
        if indicator >= 0 {
            self.doc.set_indicator_current(indicator as usize);
        }
    }

    fn decoration_fill_range(
        &mut self,
        position: SciPosition,
        value: i32,
        fill_length: SciPosition,
    ) {
        if position < 0 || fill_length < 0 {
            return;
        }
        self.doc
            .decoration_fill_range(position as usize, value, fill_length as usize);
    }

    fn change_lexer_state(&mut self, start: SciPosition, end: SciPosition) {
        // Upstream fires the container's lexer-state change; Edit's
        // engine restyles on demand (SCI_COLOURISE) so the notification
        // is a no-op here, as it is for the reference test document.
        let _ = (start, end);
    }

    fn code_page(&self) -> i32 {
        self.doc.code_page()
    }

    fn is_dbcs_lead_byte(&self, ch: u8) -> bool {
        notepadrust_edit::dbcs::is_lead_pub(ch)
    }

    fn get_line_indentation(&mut self, line: SciPosition) -> i32 {
        if line < 0 {
            return 0;
        }
        self.doc.line_indentation(line as usize, self.tab_size) as i32
    }

    fn get_relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition {
        // Mirror of the reference TestDocument walk, on Edit's
        // character-boundary helpers. Before the document start: -1.
        let mut pos = position_start;
        if character_offset < 0 {
            let mut offset = character_offset;
            while offset < 0 {
                if pos <= 0 {
                    return -1;
                }
                pos = self.doc.position_before(pos as usize) as SciPosition;
                if pos < 0 {
                    return -1;
                }
                offset += 1;
            }
            return pos;
        }
        debug_assert!(character_offset >= 0);
        let mut offset = character_offset;
        while offset > 0 {
            pos = self.doc.position_after(pos.max(0) as usize) as SciPosition;
            offset -= 1;
        }
        pos
    }

    fn get_character_and_width(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32 {
        if position < 0 || position >= self.length() {
            // NULs before document start and after document end, the
            // reference convention.
            if let Some(w) = width {
                *w = 1;
            }
            return 0;
        }
        let position = position as usize;
        let lead_byte = self.doc.byte_at(position);
        if lead_byte < 0x80 {
            if let Some(w) = width {
                *w = 1;
            }
            return i32::from(lead_byte);
        }
        let width_char_bytes = utf8_bytes_of_lead(lead_byte) as usize;
        let mut char_bytes = [lead_byte, 0, 0, 0];
        for (b, slot) in char_bytes
            .iter_mut()
            .enumerate()
            .take(width_char_bytes)
            .skip(1)
        {
            *slot = self.doc.byte_at(position + b);
        }
        if let Some(w) = width {
            *w = width_char_bytes as SciPosition;
        }
        unicode_from_utf8(&char_bytes)
    }
}

/// UTF-8 lead-byte sequence width, the reference table: 2 for
/// `c2..=df`, 3 for `e0..=ef`, 4 for `f0..=f4`, 1 otherwise.
fn utf8_bytes_of_lead(lead: u8) -> u8 {
    match lead {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 1,
    }
}

/// Decode one UTF-8 sequence the way the reference does (no validation
/// of continuation bytes).
fn unicode_from_utf8(us: &[u8]) -> i32 {
    match utf8_bytes_of_lead(us[0]) {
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
