//! Document access interface used by lexers.
//!
//! This is the Rust equivalent of Scintilla's `IDocument` interface: lexers
//! never touch document storage directly, they only use the operations in
//! this trait. Hosts (the Notepad++++ editor core, the test harness, or the
//! C ABI adapter over a C++ `IDocument`) implement it.

/// Positions are byte offsets and use the signed `Sci_Position` convention of
/// the C++ interface; negative positions occur in the interface for
/// "before start" queries and must be handled defensively by hosts.
pub type SciPosition = isize;
/// Unsigned variant used for the `Lex`/`Fold` entry points (`Sci_PositionU`).
pub type SciPositionU = usize;

/// Character retrieval and styling operations exposed by the host document.
///
/// The method set mirrors `Scintilla::IDocument` (ILexer.h, Scintilla 5.x) in
/// the order used by the C++ interface so the C ABI adapter can call through
/// a host vtable without reshuffling.
pub trait Document {
    /// Interface version: hosts return [`crate::constants::DV_RELEASE_4`].
    fn version(&self) -> i32;
    /// Report an error condition to the document (used for buffer overflows).
    fn set_error_status(&mut self, status: i32);
    /// Number of bytes in the document.
    fn length(&self) -> SciPosition;
    /// Copy `buffer.len()` bytes starting at `position` into `buffer`.
    fn get_char_range(&self, buffer: &mut [u8], position: SciPosition);
    /// Style byte previously stored at `position` (0 for invalid positions).
    fn style_at(&self, position: SciPosition) -> u8;
    /// Line containing byte `position`.
    fn line_from_position(&self, position: SciPosition) -> SciPosition;
    /// Byte position where `line` starts.
    fn line_start(&self, line: SciPosition) -> SciPosition;
    /// Byte position where `line` ends (excluding the line terminator).
    fn line_end(&self, line: SciPosition) -> SciPosition;
    /// Fold level of `line`.
    fn get_level(&self, line: SciPosition) -> i32;
    /// Set the fold level of `line`, returning the previous value.
    fn set_level(&mut self, line: SciPosition, level: i32) -> i32;
    /// Per-line lexer state of `line`.
    fn get_line_state(&self, line: SciPosition) -> i32;
    /// Set the per-line lexer state of `line`, returning the previous value.
    fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32;
    /// Position from which subsequent style writes are applied.
    fn start_styling(&mut self, position: SciPosition);
    /// Fill `length` positions with `style`, returning whether the range was valid.
    fn set_style_for(&mut self, length: SciPosition, style: u8) -> bool;
    /// Fill `length` positions from `styles`, returning whether the range was valid.
    fn set_styles(&mut self, length: SciPosition, styles: &[u8]) -> bool;
    /// Select the indicator used by subsequent [`Document::decoration_fill_range`]
    /// calls.
    fn decoration_set_current_indicator(&mut self, indicator: i32);
    /// Fill `fill_length` positions at `position` with `value` for the current indicator.
    fn decoration_fill_range(
        &mut self,
        position: SciPosition,
        value: i32,
        fill_length: SciPosition,
    );
    /// Notify the document that lexer state changed in the range, so it can
    /// invalidate dependent caches.
    fn change_lexer_state(&mut self, start: SciPosition, end: SciPosition);
    /// Code page of the document: 65001 for UTF-8, 932/936/949/950/1361 for DBCS
    /// code pages, anything else for single byte.
    fn code_page(&self) -> i32;
    /// Whether `ch` starts a DBCS character (only meaningful for DBCS code pages).
    fn is_dbcs_lead_byte(&self, ch: u8) -> bool;
    /// Indentation (in space columns) of `line`. May be implemented by hosts;
    /// lexers normally use [`crate::accessor::Accessor::indent_amount`] instead.
    fn get_line_indentation(&mut self, line: SciPosition) -> i32;
    /// Byte position that is `character_offset` characters away from
    /// `position_start` (multi-byte aware). Returns -1 when moving before the
    /// document start.
    fn get_relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition;
    /// Decoded character at `position` and its byte width.
    /// Characters before the document start and after the end are NUL with width 1.
    fn get_character_and_width(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32;
}
