//! Buffered access to the host document for lexers.
//!
//! Port of Lexilla's `LexAccessor.cxx`. The accessor keeps a sliding window
//! over the document text and buffers style assignments, flushing them in
//! batches to the host document.
//!
//! Methods that mirror `const` C++ methods never refill the read buffer:
//! they either read the buffered window or go straight to the document.
//! Methods that mirror non-const C++ methods (byte reads, `RangeView`,
//! styling output) take `&mut self`.

use crate::document::Document;
pub use crate::document::SciPosition;

/// Comment-leader predicate used by `indent_amount` (`PFNIsCommentLeader`).
pub type IsCommentLeader<'a> = &'a dyn Fn(&mut LexAccessor<'_>, SciPosition, SciPosition) -> bool;

/// Code page classification for character access.
///
/// Mirrors `LexAccessor::EncodingType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodingType {
    /// Single byte encoding.
    EightBit,
    /// UTF-8.
    Unicode,
    /// Double byte character set (East Asian code pages).
    Dbcs,
}

/// Interface between the lexer and the host document.
///
/// Buffer size is a trade off between copy time and retrieval overhead; the
/// slop positions the buffer before the desired position in case of
/// backtracking. Values match the reference implementation.
const BUFFER_SIZE: SciPosition = 4000;
const SLOP_SIZE: SciPosition = BUFFER_SIZE / 8;

/// Buffered document accessor with styling output.
pub struct LexAccessor<'a> {
    pub(crate) p_access: &'a mut dyn Document,
    pub(crate) buf: Vec<u8>,
    pub(crate) start_pos: SciPosition,
    pub(crate) end_pos: SciPosition,
    code_page: i32,
    encoding_type: EncodingType,
    len_doc: SciPosition,
    style_buf: Vec<u8>,
    valid_len: SciPosition,
    start_seg: usize,
    start_pos_styling: SciPosition,
}

impl<'a> LexAccessor<'a> {
    /// Create an accessor over a host document.
    pub fn new(p_access: &'a mut dyn Document) -> Self {
        let code_page = p_access.code_page();
        let encoding_type = match code_page {
            65001 => EncodingType::Unicode,
            932 | 936 | 949 | 950 | 1361 => EncodingType::Dbcs,
            _ => EncodingType::EightBit,
        };
        let len_doc = p_access.length();
        Self {
            // Both buffers are lazy and right-sized: the reference's
            // accessor keeps them on the C++ stack, and pre-zeroing
            // 8 KiB of heap per lex() call dominated small documents.
            // Both buffers are right-sized to the document in this cold
            // path: the reference's accessor keeps them on the C++ stack,
            // and pre-zeroing 8 KiB of heap per lex() call dominated small
            // documents. `fill` and `colour_to` keep their exact reference
            // shapes so the hot paths stay inlinable.
            buf: vec![0; (len_doc.min(BUFFER_SIZE) + 1) as usize],
            start_pos: 0,
            end_pos: 0,
            code_page,
            encoding_type,
            len_doc,
            style_buf: vec![0; len_doc.min(BUFFER_SIZE) as usize],
            valid_len: 0,
            start_seg: 0,
            start_pos_styling: 0,
            p_access,
        }
    }

    /// Whether character access should use the document's multi-byte methods
    /// (`MultiByteAccess` returning non-null).
    #[must_use]
    pub fn multi_byte_access(&self) -> bool {
        self.encoding_type != EncodingType::EightBit
    }

    /// Code point and width at `position` through the document
    /// (`GetCharacterAndWidth`).
    #[must_use]
    pub fn character_and_width_at(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32 {
        self.p_access.get_character_and_width(position, width)
    }

    /// Position moved by characters through the document
    /// (`GetRelativePosition`).
    #[must_use]
    pub fn relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition {
        self.p_access
            .get_relative_position(position_start, character_offset)
    }

    fn fill(&mut self, position: SciPosition) {
        self.start_pos = position - SLOP_SIZE;
        if self.start_pos + BUFFER_SIZE > self.len_doc {
            self.start_pos = self.len_doc - BUFFER_SIZE;
        }
        if self.start_pos < 0 {
            self.start_pos = 0;
        }
        self.end_pos = self.start_pos + BUFFER_SIZE;
        if self.end_pos > self.len_doc {
            self.end_pos = self.len_doc;
        }
        let (start, end) = (self.start_pos, self.end_pos);
        let range_len = (end - start) as usize;
        // Fill only the used part; the reference NUL terminates after it.
        self.p_access
            .get_char_range(&mut self.buf[..range_len], start);
        self.buf[range_len] = 0;
    }

    /// Byte at `position`, or 0 outside the document (`operator[]`).
    ///
    /// The hot path is two compares and one index; the refill lives in a
    /// `#[cold]` never-inlined tail so the inliner can fold this into
    /// per-byte read loops exactly like the reference's header-inline
    /// `operator[]`.
    #[must_use]
    #[inline]
    pub fn char_at(&mut self, position: SciPosition) -> u8 {
        if position < self.start_pos || position >= self.end_pos {
            return self.char_at_slow(position, 0);
        }
        self.buf[(position - self.start_pos) as usize]
    }

    /// Byte at `position`, or `ch_default` outside the document
    /// (`SafeGetCharAt`).
    #[must_use]
    #[inline]
    pub fn safe_get_char_at(&mut self, position: SciPosition, ch_default: u8) -> u8 {
        if position < self.start_pos || position >= self.end_pos {
            return self.char_at_slow(position, ch_default);
        }
        self.buf[(position - self.start_pos) as usize]
    }

    /// Refill-and-read tail shared by the byte readers (never inlined;
    /// keeps the hot readers small enough to fold into read loops).
    #[cold]
    #[inline(never)]
    fn char_at_slow(&mut self, position: SciPosition, ch_default: u8) -> u8 {
        self.fill(position);
        if position < self.start_pos || position >= self.end_pos {
            // Position is outside range of document
            return ch_default;
        }
        self.buf[(position - self.start_pos) as usize]
    }

    /// Whether `ch` is the lead byte of a DBCS character.
    #[must_use]
    pub fn is_lead_byte(&self, ch: u8) -> bool {
        (ch >= 0x80)
            && (self.encoding_type == EncodingType::Dbcs)
            && self.p_access.is_dbcs_lead_byte(ch)
    }

    /// Encoding classification of the document.
    #[must_use]
    pub fn encoding(&self) -> EncodingType {
        self.encoding_type
    }

    /// Whether the text at `pos` starts with `s` (`LexAccessor::Match`).
    #[must_use]
    pub fn matches(&mut self, pos: SciPosition, s: &[u8]) -> bool {
        for (i, expected) in s.iter().enumerate() {
            if *expected != self.safe_get_char_at(pos + i as SciPosition, 0) {
                return false;
            }
        }
        true
    }

    /// Case-insensitive prefix test (`MatchIgnoreCase`, ASCII folding).
    #[must_use]
    pub fn match_ignore_case(&mut self, pos: SciPosition, s: &[u8]) -> bool {
        for (i, expected) in s.iter().enumerate() {
            let got = self.safe_get_char_at(pos + i as SciPosition, 0);
            if *expected != crate::character_set::make_lower_case_byte(got) {
                return false;
            }
        }
        true
    }

    /// Get first `s.len() - 1` characters in range `[start_pos_, end_pos_)`
    /// into `s` (`GetRange` with a destination buffer; the destination is
    /// zero filled and the reference NUL terminates it).
    /// `GetRange` without the full zero fill: copies the range (clamped
    /// like `get_range_into`), NUL-terminates it and returns the length.
    /// The bytes past the NUL are stale; the returned length is
    /// authoritative. The reference `memset`s the whole destination -
    /// callers that stop at the NUL see identical behaviour.
    /// `GetRangeLowered` without the full zero fill: copies the range
    /// (clamped like `get_range_into`), ASCII-lowercases it in place,
    /// NUL-terminates it and returns the length. Callers must not read
    /// past the returned length: the bytes there are stale, where the
    /// reference's zero-filled destination reads NUL.
    pub fn get_range_into_lowered_len(
        &self,
        start_pos_: SciPosition,
        end_pos_: SciPosition,
        s: &mut [u8],
    ) -> usize {
        let len = self.get_range_into_len(start_pos_, end_pos_, s);
        for b in s[..len].iter_mut() {
            *b = (*b).to_ascii_lowercase();
        }
        len
    }

    pub fn get_range_into_len(
        &self,
        start_pos_: SciPosition,
        end_pos_: SciPosition,
        s: &mut [u8],
    ) -> usize {
        assert!(!s.is_empty(), "GetRange requires a non-empty destination");
        assert!(start_pos_ <= end_pos_);
        let mut end = end_pos_.min(start_pos_ + s.len() as SciPosition - 1);
        end = end.min(self.len_doc);
        let len = (end - start_pos_) as usize;
        if len > 0 {
            if start_pos_ >= self.start_pos && end <= self.end_pos {
                let source_start = (start_pos_ - self.start_pos) as usize;
                s[..len].copy_from_slice(&self.buf[source_start..source_start + len]);
            } else {
                self.p_access.get_char_range(&mut s[..len], start_pos_);
            }
        }
        s[len] = 0;
        len
    }

    pub fn get_range_into(&self, start_pos_: SciPosition, end_pos_: SciPosition, s: &mut [u8]) {
        assert!(!s.is_empty(), "GetRange requires a non-empty destination");
        assert!(start_pos_ <= end_pos_);
        for b in s.iter_mut() {
            *b = 0;
        }
        let mut end = end_pos_.min(start_pos_ + s.len() as SciPosition - 1);
        end = end.min(self.len_doc);
        let len = (end - start_pos_) as usize;
        if start_pos_ >= self.start_pos && end <= self.end_pos {
            let source_start = (start_pos_ - self.start_pos) as usize;
            s[..len].copy_from_slice(&self.buf[source_start..source_start + len]);
        } else {
            self.p_access.get_char_range(&mut s[..len], start_pos_);
        }
    }

    /// Lower-cased variant of [`LexAccessor::get_range_into`]
    /// (`GetRangeLowered`, ASCII folding).
    pub fn get_range_into_lowered(
        &self,
        start_pos_: SciPosition,
        end_pos_: SciPosition,
        s: &mut [u8],
    ) {
        self.get_range_into(start_pos_, end_pos_, s);
        for b in s.iter_mut() {
            // The reference lowers until the first NUL.
            if *b == 0 {
                break;
            }
            if b.is_ascii_uppercase() {
                *b = b.to_ascii_lowercase();
            }
        }
    }

    /// All bytes in range `[start_pos_, end_pos_)` (`GetRange` string variant).
    #[must_use]
    pub fn get_range(&self, start_pos_: SciPosition, end_pos_: SciPosition) -> Vec<u8> {
        assert!(start_pos_ <= end_pos_);
        let end = end_pos_.min(self.len_doc);
        let len = (end - start_pos_) as usize;
        let mut s = vec![0u8; len];
        if len > 0 {
            if start_pos_ >= self.start_pos && end <= self.end_pos {
                let source_start = (start_pos_ - self.start_pos) as usize;
                s.copy_from_slice(&self.buf[source_start..source_start + len]);
            } else {
                self.p_access.get_char_range(&mut s, start_pos_);
            }
        }
        s
    }

    /// [`LexAccessor::get_range`] into a caller-owned `Vec` that is
    /// reused across lines instead of a fresh allocation per line (the
    /// reference callers reuse one fixed stack array). Same bytes as
    /// `get_range`.
    pub fn get_range_into_vec(
        &self,
        s: &mut Vec<u8>,
        start_pos_: SciPosition,
        end_pos_: SciPosition,
    ) {
        let end = end_pos_.min(self.len_doc);
        let len = end.saturating_sub(start_pos_).max(0) as usize;
        s.clear();
        s.resize(len, 0);
        if len > 0 {
            if start_pos_ >= self.start_pos && end <= self.end_pos {
                let source_start = (start_pos_ - self.start_pos) as usize;
                s.copy_from_slice(&self.buf[source_start..source_start + len]);
            } else {
                self.p_access.get_char_range(s, start_pos_);
            }
        }
    }

    /// Lower-cased variant of [`LexAccessor::get_range`] (`GetRangeLowered`).
    #[must_use]
    pub fn get_range_lowered(&self, start_pos_: SciPosition, end_pos_: SciPosition) -> Vec<u8> {
        let mut s = self.get_range(start_pos_, end_pos_);
        for b in &mut s {
            if b.is_ascii_uppercase() {
                *b = b.to_ascii_lowercase();
            }
        }
        s
    }

    /// Create a view over a range in the internal buffer, truncated when too
    /// long (`RangeView`). The returned slice borrows the accessor buffer, so
    /// it must be consumed before further mutation.
    #[must_use]
    pub fn range_view(&mut self, start_pos_: SciPosition, end_pos_: SciPosition) -> &[u8] {
        const MAX_VIEW_LENGTH: SciPosition = BUFFER_SIZE - SLOP_SIZE;
        if start_pos_ > self.len_doc || end_pos_ < start_pos_ {
            // Return empty view with valid start
            return &self.buf[..0];
        }
        let end = end_pos_.min(self.len_doc);
        let len = (end - start_pos_).min(MAX_VIEW_LENGTH) as usize;
        if start_pos_ < self.start_pos || (start_pos_ + len as SciPosition) >= self.end_pos {
            self.fill(start_pos_);
        }
        let start = (start_pos_ - self.start_pos) as usize;
        &self.buf[start..start + len]
    }

    /// Style byte at `position` from the document (`StyleAt`, unsigned).
    #[must_use]
    pub fn style_at(&self, position: SciPosition) -> u8 {
        self.p_access.style_at(position)
    }

    /// Style byte at `position` as an unsigned index (`StyleIndexAt`).
    #[must_use]
    pub fn style_index_at(&self, position: SciPosition) -> i32 {
        i32::from(self.p_access.style_at(position))
    }

    /// Style byte at `position` from the pending style buffer when in it,
    /// else from the document (`BufferStyleAt`).
    #[must_use]
    pub fn buffer_style_at(&self, position: SciPosition) -> i32 {
        let index = position - self.start_pos_styling;
        if index >= 0 && index < self.valid_len {
            return i32::from(self.style_buf[index as usize]);
        }
        i32::from(self.p_access.style_at(position))
    }

    /// Line containing byte `position`.
    #[must_use]
    pub fn get_line(&self, position: SciPosition) -> SciPosition {
        self.p_access.line_from_position(position)
    }

    /// Byte position where `line` starts.
    #[must_use]
    pub fn line_start(&self, line: SciPosition) -> SciPosition {
        self.p_access.line_start(line)
    }

    /// Byte position where `line` ends.
    #[must_use]
    pub fn line_end(&self, line: SciPosition) -> SciPosition {
        self.p_access.line_end(line)
    }

    /// Fold level of `line`.
    #[must_use]
    pub fn level_at(&self, line: SciPosition) -> i32 {
        self.p_access.get_level(line)
    }

    /// Document length in bytes.
    #[must_use]
    pub fn length(&self) -> SciPosition {
        self.len_doc
    }

    /// Code page of the document.
    #[must_use]
    pub fn code_page(&self) -> i32 {
        self.code_page
    }

    /// Send any buffered styles to the document (`Flush`).
    pub fn flush(&mut self) {
        if self.valid_len > 0 {
            // Borrow the stack buffer directly like the reference's
            // `pAccess->SetStyles(validLen, styleBuf)`; a temporary copy
            // here would allocate (up to BUFFER_SIZE bytes) on every
            // flush of every lexer.
            let len = self.valid_len;
            self.p_access
                .set_styles(len, &self.style_buf[..len as usize]);
            self.start_pos_styling += self.valid_len;
            self.valid_len = 0;
        }
    }

    /// Per-line lexer state of `line`.
    #[must_use]
    pub fn get_line_state(&self, line: SciPosition) -> i32 {
        self.p_access.get_line_state(line)
    }

    /// Set the per-line lexer state of `line`.
    pub fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32 {
        self.p_access.set_line_state(line, state)
    }

    /// Begin styling from `start` (`StartAt`).
    pub fn start_at(&mut self, start: usize) {
        self.p_access.start_styling(start as SciPosition);
        self.start_pos_styling = start as SciPosition;
    }

    /// Position where the current styling segment started (`GetStartSegment`).
    #[must_use]
    pub fn get_start_segment(&self) -> usize {
        self.start_seg
    }

    /// Mark the start of a styling segment at `pos` (`StartSegment`).
    pub fn start_segment(&mut self, pos: usize) {
        self.start_seg = pos;
    }

    /// Apply style `ch_attr` to the segment `[start_segment, pos]`
    /// (`ColourTo`; `pos` is the last styled byte).
    pub fn colour_to(&mut self, pos: usize, ch_attr: i32) {
        // Only perform styling for non empty range [startSeg, pos + 1)
        let pos = pos.wrapping_add(1); // pos could be -1 in callers
        // The reference asserts `pos >= startSeg && pos <= Length()` here,
        // but ships with asserts compiled out, and lexers (edifact on
        // truncated documents, the virtual-end styling) exercise exactly
        // the assert-off paths — NDEBUG behaviour is the observable
        // contract, so the assert is deliberately not reproduced. The
        // buffer logic below is bounds-guarded either way (the
        // out-of-order case takes the `pos > start_seg == false` no-op,
        // the over-length case takes the capacity-checked branch below
        // and the direct write, whose bytes the host clamps at the
        // document end exactly like the reference's growable
        // `std::string` styles backing).
        if pos > self.start_seg {
            let len = pos - self.start_seg;
            if self.valid_len + (len as SciPosition) >= BUFFER_SIZE {
                self.flush();
            }
            let attr = (ch_attr & 0xff) as u8;
            self.start_seg += len;
            // The reference's style buffer is a fixed 4000-byte stack
            // array, so any run below `BUFFER_SIZE` fits it — including
            // runs that run past the end of a short document (edifact
            // colours its 9-byte UNA segment even when a truncation
            // left fewer bytes; valid NDEBUG reference behaviour, the
            // assert that would reject it ships compiled out). Ours is
            // right-sized to the document (Phase 6 step 2), so such a
            // run takes the direct-write path here. Both paths write
            // the same single-style bytes at the same positions and
            // the host clamps at the document end, so they are
            // observably identical — and for documents of 4000+ bytes
            // the condition reduces to the reference's exactly.
            if (self.valid_len + (len as SciPosition)) as usize <= self.style_buf.len() {
                // Same bytes as the reference's per-byte write loop,
                // vectorised.
                let valid = self.valid_len as usize;
                self.style_buf[valid..valid + len].fill(attr);
                self.valid_len += len as SciPosition;
            } else {
                // Too big for the right-sized buffer so send directly.
                // The reference's fixed 4000-byte buffer guarantees its
                // direct-write path only runs right after the
                // `BUFFER_SIZE` flush emptied the buffer, so its
                // `SetStyleFor` lands exactly at the document's
                // `endStyled`. The right-sized buffer can overflow on a
                // short document before the `BUFFER_SIZE` check fires,
                // so the pending bytes MUST be flushed here first —
                // without this the direct write lands at a stale
                // `endStyled` (the buffer contents were never written)
                // and repaints the document from the last flush
                // position with the run's single style.
                self.flush();
                self.p_access.set_style_for(len as SciPosition, attr);
            }
        }
    }

    /// Set the fold level of `line`.
    pub fn set_level(&mut self, line: SciPosition, level: i32) {
        self.p_access.set_level(line, level);
    }

    /// Set the fold level of `line` only when it differs
    /// (`SetLevelIfDifferent`).
    pub fn set_level_if_different(&mut self, line: SciPosition, level: i32) {
        if level != self.p_access.get_level(line) {
            self.p_access.set_level(line, level);
        }
    }

    /// Fill an indicator range (`IndicatorFill`).
    pub fn indicator_fill(
        &mut self,
        start: SciPosition,
        end: SciPosition,
        indicator: i32,
        value: i32,
    ) {
        self.p_access.decoration_set_current_indicator(indicator);
        self.p_access
            .decoration_fill_range(start, value, end - start);
    }

    /// Notify the document that lexer state changed in a range.
    pub fn change_lexer_state(&mut self, start: SciPosition, end: SciPosition) {
        self.p_access.change_lexer_state(start, end);
    }

    /// Determine the indentation level of `line` and whitespace
    /// consistency flags relative to the previous line
    /// (`Accessor::IndentAmount`).
    ///
    /// Indentation is judged consistent when the indentation whitespace of
    /// each line is the same or the indentation of one line is a prefix of
    /// the other. `is_comment_leader` treats matching lines as whitespace.
    #[must_use]
    pub fn indent_amount(
        &mut self,
        line: SciPosition,
        flags: &mut i32,
        is_comment_leader: Option<IsCommentLeader<'_>>,
    ) -> i32 {
        let end = self.length();
        let mut space_flags = 0i32;

        let mut pos = self.line_start(line);
        let mut ch = self.char_at(pos);
        let mut indent = 0i32;
        let mut in_prev_prefix = line > 0;
        let mut pos_prev = if in_prev_prefix {
            self.line_start(line - 1)
        } else {
            0
        };
        while (ch == b' ' || ch == b'\t') && pos < end {
            if in_prev_prefix {
                let ch_prev = self.char_at(pos_prev);
                pos_prev += 1;
                if ch_prev == b' ' || ch_prev == b'\t' {
                    if ch_prev != ch {
                        space_flags |= ws::INCONSISTENT;
                    }
                } else {
                    in_prev_prefix = false;
                }
            }
            if ch == b' ' {
                space_flags |= ws::SPACE;
                indent += 1;
            } else {
                // Tab
                space_flags |= ws::TAB;
                if (space_flags & ws::SPACE) != 0 {
                    space_flags |= ws::SPACE_TAB;
                }
                const DEFAULT_TAB_SPACES: i32 = 8;
                indent = (indent / DEFAULT_TAB_SPACES + 1) * DEFAULT_TAB_SPACES;
            }
            pos += 1;
            ch = self.char_at(pos);
        }

        *flags = space_flags;
        indent += crate::constants::SC_FOLDLEVELBASE;
        // if completely empty line or the start of a comment...
        if self.line_start(line) == end
            || ch == b' '
            || ch == b'\t'
            || ch == b'\n'
            || ch == b'\r'
            || is_comment_leader.is_some_and(|leader| leader(self, pos, end - pos))
        {
            return indent | crate::constants::SC_FOLDLEVELWHITEFLAG;
        }
        indent
    }
}

/// Indentation whitespace flags (`ws*` constants of Accessor.h).
pub mod ws {
    /// Line uses spaces.
    pub const SPACE: i32 = 1;
    /// Line uses tabs.
    pub const TAB: i32 = 2;
    /// Line uses a mix of spaces and tabs.
    pub const SPACE_TAB: i32 = 4;
    /// Line indentation is inconsistent with the previous line.
    pub const INCONSISTENT: i32 = 8;
}

/// Shift applied to the "next level" part of a combined fold level value.
pub const FOLD_LEVEL_SHIFT: i32 = 16;

/// Previous level out of a combined value (`FoldLevelStart`).
#[must_use]
pub fn fold_level_start(level_previous: i32) -> i32 {
    level_previous >> FOLD_LEVEL_SHIFT
}

/// Combined current/next fold level value (`FoldLevelForCurrentNext`).
#[must_use]
pub fn fold_level_for_current_next(level_current: i32, level_next: i32) -> i32 {
    level_current | (level_next << FOLD_LEVEL_SHIFT)
}

/// Combined fold level when only one level is known (`FoldLevelForCurrent`).
#[must_use]
pub fn fold_level_for_current(level_current: i32) -> i32 {
    fold_level_for_current_next(level_current, level_current)
}

/// Fold level flags from whitespace state and header permission
/// (`FoldLevelFlags`).
#[must_use]
pub fn fold_level_flags(
    level_line: i32,
    level_next: i32,
    white: bool,
    header_permitted: bool,
) -> i32 {
    let mut flags = 0;
    if white {
        flags |= crate::constants::SC_FOLDLEVELWHITEFLAG;
    }
    if (level_line < level_next) && header_permitted {
        flags |= crate::constants::SC_FOLDLEVELHEADERFLAG;
    }
    flags
}
