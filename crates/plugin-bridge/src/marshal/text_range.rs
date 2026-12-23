//! `SCI_*` struct IO: the wire helpers for `Sci_TextRange` and
//! `Sci_TextToFind` (design §5.1: the marshal layer owns these).
//!
//! Upstream passes these structs through pointers: `lParam` points
//! at a `Sci_TextRange` for `SCI_GETTEXTRANGE`(/`…FULL`) and at a
//! `Sci_TextToFind` for `SCI_FINDTEXT`(/`…FULL`). The engine speaks
//! the same wire layouts through its `MessageIO` buffers (the
//! character range in the input buffer, text into the output
//! buffer), so the bridge's job is pointer transcoding: read the
//! struct from plugin memory, split it into the engine's input
//! buffer and an output-capacity decision, then merge the engine's
//! output back into the plugin's struct. Layouts (x64, little-endian,
//! matching the engine's locked `structs` module):
//!
//! - `Sci_TextRange`:
//!   `[cpMin: i32][cpMax: i32][lpstrText: *]` — 16 bytes
//!   (`SCI_GETTEXTRANGE` = 2162).
//! - `Sci_TextRangeFull`:
//!   `[cpMin: i64][cpMax: i64][lpstrText: *]` — 24 bytes
//!   (`SCI_GETTEXTRANGEFULL` = 2039).
//! - `Sci_TextToFind`:
//!   `[chrg: 8][lpstrText: *][chrgText: 8]` — 24 bytes
//!   (`SCI_FINDTEXT` = 2150).
//! - `Sci_TextToFindFull`:
//!   `[chrg: 16][lpstrText: *][chrgText: 16]` — 40 bytes
//!   (`SCI_FINDTEXTFULL` = 2196).
//!
//! Positions in the classic structs are 32-bit (upstream
//! `Sci_PositionCR`); in the `…Full` variants they are `intptr_t`.

/// The engine's `Sci_TextRange` split: the range for the input
/// buffer plus the plugin's text buffer pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextRangeParts {
    /// Range start (clamped at 0; negative reads as 0, the safe
    /// reading of the "to the document end" sentinel).
    pub start: usize,
    /// Range end (`-1` means "to the document end" and stays
    /// negative here so the engine's clamping applies).
    pub end: isize,
    /// The plugin's `lpstrText` buffer address.
    pub text_ptr: isize,
}

/// `Sci_TextRange` field sizes on x64: classic positions are 32-bit.
pub const TEXT_RANGE_STRUCT_SIZE: usize = 16;
/// `Sci_TextRangeFull` field sizes on x64.
pub const TEXT_RANGE_FULL_STRUCT_SIZE: usize = 24;

/// Splits the wire bytes of a `Sci_TextRange` (classic, 32-bit
/// positions) into the engine input prefix plus the buffer pointer.
///
/// Returns `None` when the bytes are short — the caller fails the
/// message with its documented failure value rather than guessing.
pub fn parse_text_range(bytes: &[u8]) -> Option<TextRangeParts> {
    if bytes.len() < TEXT_RANGE_STRUCT_SIZE {
        return None;
    }
    let cp_min = i32::from_le_bytes(bytes[0..4].try_into().ok()?) as isize;
    let cp_max = i32::from_le_bytes(bytes[4..8].try_into().ok()?) as isize;
    let text_ptr = isize::from_le_bytes(bytes[8..16].try_into().ok()?);
    Some(TextRangeParts {
        start: cp_min.max(0) as usize,
        end: cp_max,
        text_ptr,
    })
}

/// Splits the wire bytes of a `Sci_TextRangeFull` (64-bit positions).
pub fn parse_text_range_full(bytes: &[u8]) -> Option<TextRangeParts> {
    if bytes.len() < TEXT_RANGE_FULL_STRUCT_SIZE {
        return None;
    }
    let cp_min = i64::from_le_bytes(bytes[0..8].try_into().ok()?) as isize;
    let cp_max = i64::from_le_bytes(bytes[8..16].try_into().ok()?) as isize;
    let text_ptr = isize::from_le_bytes(bytes[16..24].try_into().ok()?);
    Some(TextRangeParts {
        start: cp_min.max(0) as usize,
        end: cp_max,
        text_ptr,
    })
}

/// Builds the engine input prefix (the character range) for
/// `SCI_GETTEXTRANGE` — the engine parses exactly this shape.
pub fn build_range_input(full: bool, start: usize, end: isize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(if full { 16 } else { 8 });
    if full {
        bytes.extend_from_slice(&(start as i64).to_le_bytes());
        bytes.extend_from_slice(&(end as i64).to_le_bytes());
    } else {
        bytes.extend_from_slice(&(start as i32).to_le_bytes());
        bytes.extend_from_slice(&(end as i32).to_le_bytes());
    }
    bytes
}

/// The engine's `Sci_TextToFind` split: the search range, the
/// pattern, and where the match range goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextToFindParts {
    /// Range start (clamped at 0).
    pub start: usize,
    /// Range end (`-1` = document end).
    pub end: isize,
    /// The pattern address (the NUL-terminated search text).
    pub text_ptr: isize,
    /// The byte offset of `chrgText` inside the plugin's struct —
    /// where the match range is written back.
    pub match_offset: usize,
    /// The size of the match range to write back (8 or 16 bytes).
    pub match_size: usize,
}

/// `Sci_TextToFind` on x64 (classic, 32-bit positions).
pub const TEXT_TO_FIND_STRUCT_SIZE: usize = 24;
/// `Sci_TextToFindFull` on x64.
pub const TEXT_TO_FIND_FULL_STRUCT_SIZE: usize = 40;

/// Splits the wire bytes of a `Sci_TextToFind` (classic).
pub fn parse_text_to_find(bytes: &[u8]) -> Option<TextToFindParts> {
    if bytes.len() < TEXT_TO_FIND_STRUCT_SIZE {
        return None;
    }
    let cp_min = i32::from_le_bytes(bytes[0..4].try_into().ok()?) as isize;
    let cp_max = i32::from_le_bytes(bytes[4..8].try_into().ok()?) as isize;
    let text_ptr = isize::from_le_bytes(bytes[8..16].try_into().ok()?);
    Some(TextToFindParts {
        start: cp_min.max(0) as usize,
        end: cp_max,
        text_ptr,
        match_offset: 16,
        match_size: 8,
    })
}

/// Splits the wire bytes of a `Sci_TextToFindFull`.
pub fn parse_text_to_find_full(bytes: &[u8]) -> Option<TextToFindParts> {
    if bytes.len() < TEXT_TO_FIND_FULL_STRUCT_SIZE {
        return None;
    }
    let cp_min = i64::from_le_bytes(bytes[0..8].try_into().ok()?) as isize;
    let cp_max = i64::from_le_bytes(bytes[8..16].try_into().ok()?) as isize;
    let text_ptr = isize::from_le_bytes(bytes[16..24].try_into().ok()?);
    Some(TextToFindParts {
        start: cp_min.max(0) as usize,
        end: cp_max,
        text_ptr,
        match_offset: 24,
        match_size: 16,
    })
}

/// Builds the engine input buffer for `SCI_FINDTEXT`: the character
/// range prefix followed by the NUL-terminated pattern. The engine
/// parses the range from the prefix and the pattern after it,
/// trimming one trailing NUL.
pub fn build_find_input(full: bool, start: usize, end: isize, pattern: &[u8]) -> Vec<u8> {
    let mut bytes = build_range_input(full, start, end);
    bytes.extend_from_slice(pattern);
    bytes.push(0);
    bytes
}

/// Builds the match-range write-back for `SCI_FINDTEXT`: exactly the
/// `chrgText` bytes (8 or 16) with the found positions.
pub fn build_match_range(full: bool, start: usize, end: usize) -> Vec<u8> {
    build_range_input(full, start, end as isize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_range_round_trip() {
        let mut bytes = vec![0u8; TEXT_RANGE_STRUCT_SIZE];
        bytes[0..4].copy_from_slice(&5i32.to_le_bytes());
        bytes[4..8].copy_from_slice(&9i32.to_le_bytes());
        bytes[8..16].copy_from_slice(&0x1234isize.to_le_bytes());
        let parts = parse_text_range(&bytes).expect("parses");
        assert_eq!(parts.start, 5);
        assert_eq!(parts.end, 9);
        assert_eq!(parts.text_ptr, 0x1234);

        // The engine input prefix and the struct's chrg agree.
        let input = build_range_input(false, parts.start, parts.end);
        assert_eq!(input, bytes[0..8].to_vec());
    }

    #[test]
    fn text_range_full_round_trip_and_sentinel() {
        let mut bytes = vec![0u8; TEXT_RANGE_FULL_STRUCT_SIZE];
        bytes[0..8].copy_from_slice(&0i64.to_le_bytes());
        bytes[8..16].copy_from_slice(&(-1i64).to_le_bytes());
        bytes[16..24].copy_from_slice(&0x2000isize.to_le_bytes());
        let parts = parse_text_range_full(&bytes).expect("parses");
        assert_eq!(parts.start, 0);
        assert_eq!(parts.end, -1);
        assert_eq!(parts.text_ptr, 0x2000);
    }

    #[test]
    fn negative_start_clamps_to_zero() {
        let mut bytes = vec![0u8; TEXT_RANGE_STRUCT_SIZE];
        bytes[0..4].copy_from_slice(&(-2i32).to_le_bytes());
        bytes[4..8].copy_from_slice(&4i32.to_le_bytes());
        let parts = parse_text_range(&bytes).expect("parses");
        assert_eq!(parts.start, 0);
        assert_eq!(parts.end, 4);
    }

    #[test]
    fn short_buffers_are_rejected() {
        assert!(parse_text_range(&[0; 15]).is_none());
        assert!(parse_text_range_full(&[0; 23]).is_none());
        assert!(parse_text_to_find(&[0; 23]).is_none());
        assert!(parse_text_to_find_full(&[0; 39]).is_none());
    }

    #[test]
    fn text_to_find_offsets() {
        let mut bytes = vec![0u8; TEXT_TO_FIND_STRUCT_SIZE];
        bytes[0..4].copy_from_slice(&1i32.to_le_bytes());
        bytes[4..8].copy_from_slice(&10i32.to_le_bytes());
        bytes[8..16].copy_from_slice(&0x3000isize.to_le_bytes());
        let parts = parse_text_to_find(&bytes).expect("parses");
        assert_eq!(parts.start, 1);
        assert_eq!(parts.end, 10);
        assert_eq!(parts.text_ptr, 0x3000);
        // chrgText lives after the 8-byte range + 8-byte pointer.
        assert_eq!(parts.match_offset, 16);
        assert_eq!(parts.match_size, 8);

        let full = parse_text_to_find_full(&[0u8; TEXT_TO_FIND_FULL_STRUCT_SIZE]).expect("parses");
        assert_eq!(full.match_offset, 24);
        assert_eq!(full.match_size, 16);
    }

    #[test]
    fn find_input_carries_pattern_after_range() {
        let input = build_find_input(false, 2, 8, b"needle");
        assert_eq!(&input[0..8], &build_range_input(false, 2, 8));
        assert_eq!(&input[8..], b"needle\0");
    }

    #[test]
    fn match_range_bytes_match_struct_layout() {
        let classic = build_match_range(false, 3, 7);
        assert_eq!(classic.len(), 8);
        assert_eq!(i32::from_le_bytes(classic[0..4].try_into().unwrap()), 3);
        assert_eq!(i32::from_le_bytes(classic[4..8].try_into().unwrap()), 7);

        let full = build_match_range(true, 3, 7);
        assert_eq!(full.len(), 16);
        assert_eq!(i64::from_le_bytes(full[0..8].try_into().unwrap()), 3);
        assert_eq!(i64::from_le_bytes(full[8..16].try_into().unwrap()), 7);
    }
}
