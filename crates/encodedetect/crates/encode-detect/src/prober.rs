//! Shared prober infrastructure: probing states, the candidate type, and
//! the two input filters inherited from the Mozilla detector.

use crate::modern::Method;
use alloc::vec::Vec;

/// Outcome of a prober after seeing data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbingState {
    /// Still detecting; the caller may ask for confidence.
    Detecting,
    /// Positive answer.
    FoundIt,
    /// Negative answer; the prober removed itself.
    NotMe,
}

/// One `(encoding, language, confidence)` candidate with the provenance
/// of how the answer was reached. The prober pipeline fills
/// [`Method::Statistical`]; the Unicode-stage shortcuts
/// (BOM/validation/heuristic) fill their own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Candidate {
    pub encoding: &'static str,
    pub language: Option<&'static str>,
    pub confidence: f32,
    pub method: Method,
}

/// `FilterWithoutEnglishLetters`: keep only segments that contain a high
/// byte, dropping English words and lone symbols. A space is appended to
/// each kept segment; the segment delimiter itself is dropped.
///
/// Exact port of `nsCharSetProber::FilterWithoutEnglishLetters`.
/// Allocating form used by the unit tests; the group prober uses the
/// `_into` variant below.
#[cfg(test)]
pub(crate) fn filter_without_english_letters(buf: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(buf.len());
    filter_without_english_letters_into(buf, &mut out);
    out
}

/// The same filter writing into a reusable scratch buffer (the SBCS
/// group calls it once per fed buffer; reusing the allocation keeps
/// incremental feeding allocation-free).
pub(crate) fn filter_without_english_letters_into(buf: &[u8], out: &mut Vec<u8>) {
    out.clear();
    let mut meet_msb = false;
    let mut prev = 0usize; // start of the current segment
    for cur in 0..buf.len() {
        let b = buf[cur];
        if b & 0x80 != 0 {
            meet_msb = true;
        } else if !(b.is_ascii_alphabetic()) {
            // Symbol (most likely punctuation): a segment delimiter.
            if meet_msb && cur > prev {
                out.extend_from_slice(&buf[prev..cur]);
                out.push(b' ');
                meet_msb = false;
                prev = cur + 1;
            } else {
                // Ignore the current segment (a lone symbol or an English
                // word).
                prev = cur + 1;
            }
        }
    }
    if meet_msb && buf.len() > prev {
        out.extend_from_slice(&buf[prev..]);
    }
}

/// `FilterWithEnglishLetters`: keep segments that contain more than a lone
/// symbol and are not inside `<...>` tags. Used only by the Latin-1 prober
/// (which upstream keeps disabled).
///
/// Exact port of `nsCharSetProber::FilterWithEnglishLetters`.
#[allow(dead_code)]
pub(crate) fn filter_with_english_letters(buf: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(buf.len());
    let mut in_tag = false;
    let mut prev = 0usize;
    for cur in 0..buf.len() {
        let b = buf[cur];
        if b == b'>' {
            in_tag = false;
        } else if b == b'<' {
            in_tag = true;
        }
        if b & 0x80 == 0 && !b.is_ascii_alphabetic() {
            if cur > prev && !in_tag {
                out.extend_from_slice(&buf[prev..cur]);
                out.push(b' ');
                prev = cur + 1;
            } else {
                prev = cur + 1;
            }
        }
    }
    if !in_tag && buf.len() > prev {
        out.extend_from_slice(&buf[prev..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_english_letters_keeps_high_byte_segments() {
        // English words are dropped; the accented segment is kept with a
        // trailing space; the trailing English word is dropped.
        assert_eq!(
            filter_without_english_letters(b"abc d\xC3\xA9f ghi jkl"),
            b"d\xC3\xA9f ".to_vec()
        );
    }

    #[test]
    fn without_english_letters_examples() {
        assert_eq!(filter_without_english_letters(b"hello world"), b"");
        // A high-byte segment followed by a delimiter gets a space.
        assert_eq!(filter_without_english_letters(b"\xC3\xA9!"), b"\xC3\xA9 ");
        // A trailing segment without a delimiter gets no space.
        assert_eq!(filter_without_english_letters(b"a \xC3\xA9"), b"\xC3\xA9");
        // Lone high bytes are kept.
        assert_eq!(filter_without_english_letters(b"\xE9"), b"\xE9");
    }

    #[test]
    fn with_english_letters_matches_upstream_quirks() {
        // Tag markers act as delimiters themselves and `in_tag` flips
        // before the delimiter decision, so the "b" inside <b>...</b>
        // survives while the tagged content boundaries do not.
        assert_eq!(
            filter_with_english_letters(b"<b>caf\xE9</b> next"),
            b"b b next".to_vec()
        );
    }
}
