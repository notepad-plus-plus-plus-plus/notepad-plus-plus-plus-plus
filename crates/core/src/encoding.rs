//! Text encoding detection and strict decoding.
//!
//! # Detected versus selected encodings
//!
//! [`detect_encoding`] only reports a *confident* result in two cases:
//!
//! 1. The input starts with a byte-order mark that names the encoding.
//! 2. The input (with no BOM) is valid UTF-8, including empty input.
//!
//! Everything else is a *guess* reported with `confident: false`. In
//! particular, non-UTF-8 input is **never** confidently classified as
//! Latin-1: bytes that look like legacy single-byte text are reported as a
//! `Latin1` guess without confidence, and bytes that look like BOM-less
//! UTF-16 (many NUL bytes concentrated on one parity) are reported as a
//! `Utf16Le`/`Utf16Be` guess without confidence.
//!
//! [`Document::from_bytes`](crate::Document::from_bytes) refuses ambiguous
//! input with
//! [`DocumentError::AmbiguousEncoding`](crate::DocumentError::AmbiguousEncoding)
//! instead of silently decoding it. Callers must resolve the ambiguity —
//! typically by asking the user — and then use
//! [`Document::from_bytes_with_encoding`](crate::Document::from_bytes_with_encoding).
//! A document created that way reports the user's choice through
//! [`Document::selected_encoding`](crate::Document::selected_encoding), while
//! `detection` reflects what was actually found in the bytes.
//!
//! Known limitation: pure-ASCII text stored as UTF-16 without a BOM is also
//! valid UTF-8 (with NUL characters in it) and is therefore reported as UTF-8
//! with confidence. UTF-16 heuristics only run on input that failed strict
//! UTF-8 validation.

use std::fmt;

use crate::error::DocumentError;

/// The text encodings this crate understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// UTF-8, with or without a BOM depending on the document.
    Utf8,
    /// UTF-16, little-endian code units.
    Utf16Le,
    /// UTF-16, big-endian code units.
    Utf16Be,
    /// ISO-8859-1 (Latin-1): one byte per code point, `0x00..=0xFF`.
    Latin1,
}

impl Encoding {
    /// Human-readable name, suitable for menus, status bars, and dialogs.
    pub fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Latin1 => "ISO-8859-1 (Latin-1)",
        }
    }

    /// The byte-order mark this encoding uses, if any.
    pub fn bom(self) -> Option<&'static [u8]> {
        match self {
            Encoding::Utf8 => Some(&[0xEF, 0xBB, 0xBF]),
            Encoding::Utf16Le => Some(&[0xFF, 0xFE]),
            Encoding::Utf16Be => Some(&[0xFE, 0xFF]),
            Encoding::Latin1 => None,
        }
    }
}

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The outcome of encoding detection.
///
/// See the crate-level documentation for the confidence contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detection {
    /// The encoding the input was classified as.
    pub encoding: Encoding,
    /// Whether the input started with the BOM that names this encoding.
    pub had_bom: bool,
    /// Whether the classification is certain. Ambiguous results are always
    /// reported with `false` so callers can surface the ambiguity.
    pub confident: bool,
}

/// Detect the text encoding of raw bytes.
///
/// BOM check first (`EF BB BF`, `FF FE`, `FE FF`), then strict UTF-8
/// validation, then a heuristic for BOM-less legacy content. Ambiguous
/// results carry `confident: false`; decoding never silently substitutes a
/// replacement character.
pub fn detect_encoding(bytes: &[u8]) -> Detection {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Detection {
            encoding: Encoding::Utf8,
            had_bom: true,
            confident: true,
        };
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Detection {
            encoding: Encoding::Utf16Le,
            had_bom: true,
            confident: true,
        };
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return Detection {
            encoding: Encoding::Utf16Be,
            had_bom: true,
            confident: true,
        };
    }
    if std::str::from_utf8(bytes).is_ok() {
        return Detection {
            encoding: Encoding::Utf8,
            had_bom: false,
            confident: true,
        };
    }

    // Not valid UTF-8 and no BOM. Decide between a BOM-less UTF-16 pattern
    // and a legacy single-byte guess. In UTF-16-encoded text the low byte of
    // most code units in the ASCII and Latin ranges is NUL, so the NUL bytes
    // pile up on one parity of the byte offsets (odd for little-endian, even
    // for big-endian). A confident UTF-16 verdict without a BOM is still not
    // possible, so any such guess stays `confident: false`.
    let (nul_even, nul_odd) = count_nul_parities(bytes);
    let nul_total = nul_even.saturating_add(nul_odd);
    let odd_dominates = nul_odd >= nul_even.saturating_mul(4);
    let even_dominates = nul_even >= nul_odd.saturating_mul(4);
    if nul_total >= 4 && odd_dominates {
        return Detection {
            encoding: Encoding::Utf16Le,
            had_bom: false,
            confident: false,
        };
    }
    if nul_total >= 4 && even_dominates {
        return Detection {
            encoding: Encoding::Utf16Be,
            had_bom: false,
            confident: false,
        };
    }

    Detection {
        encoding: Encoding::Latin1,
        had_bom: false,
        confident: false,
    }
}

fn count_nul_parities(bytes: &[u8]) -> (usize, usize) {
    let mut even = 0usize;
    let mut odd = 0usize;
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == 0 {
            if index % 2 == 0 {
                even += 1;
            } else {
                odd += 1;
            }
        }
    }
    (even, odd)
}

/// Split off a leading BOM that matches `encoding`, if present.
///
/// Returns whether a BOM was found and the remaining payload.
pub(crate) fn strip_bom(bytes: &[u8], encoding: Encoding) -> (bool, &[u8]) {
    match encoding.bom() {
        Some(bom) if bytes.starts_with(bom) => (true, &bytes[bom.len()..]),
        _ => (false, bytes),
    }
}

/// Strictly decode the payload into text.
///
/// Malformed input is an error, never a replacement-character rewrite.
pub(crate) fn decode_strict(payload: &[u8], encoding: Encoding) -> Result<String, DocumentError> {
    match encoding {
        Encoding::Utf8 => match std::str::from_utf8(payload) {
            Ok(text) => Ok(text.to_owned()),
            Err(err) => Err(DocumentError::InvalidEncoding {
                encoding,
                offset: err.valid_up_to(),
                reason: "malformed UTF-8 sequence",
            }),
        },
        Encoding::Latin1 => Ok(payload.iter().map(|&byte| byte as char).collect()),
        Encoding::Utf16Le => decode_utf16_strict(payload, false),
        Encoding::Utf16Be => decode_utf16_strict(payload, true),
    }
}

fn decode_utf16_strict(bytes: &[u8], big_endian: bool) -> Result<String, DocumentError> {
    let encoding = if big_endian {
        Encoding::Utf16Be
    } else {
        Encoding::Utf16Le
    };
    let invalid = |offset: usize, reason: &'static str| DocumentError::InvalidEncoding {
        encoding,
        offset,
        reason,
    };
    if !bytes.len().is_multiple_of(2) {
        return Err(invalid(
            bytes.len() - 1,
            "truncated code unit (odd number of bytes)",
        ));
    }

    let mut text = String::with_capacity(bytes.len() / 2);
    let mut index = 0usize;
    while index < bytes.len() {
        let unit = read_unit(bytes, index, big_endian);
        index += 2;
        let ch = if (0xD800..0xDC00).contains(&unit) {
            // High surrogate: must be followed by a low surrogate.
            if index == bytes.len() {
                return Err(invalid(
                    index - 2,
                    "unpaired high surrogate at end of input",
                ));
            }
            let low = read_unit(bytes, index, big_endian);
            if !(0xDC00..0xE000).contains(&low) {
                return Err(invalid(index, "unpaired high surrogate"));
            }
            index += 2;
            let combined = 0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
            // The arithmetic above is bounded to 0x10000..=0x10FFFF, so this
            // cannot fail; treat the impossible case defensively.
            char::from_u32(combined).ok_or_else(|| invalid(index - 4, "invalid surrogate pair"))?
        } else if (0xDC00..0xE000).contains(&unit) {
            return Err(invalid(index - 2, "unexpected low surrogate"));
        } else {
            // BMP scalars outside the surrogate range are always valid chars;
            // treat the impossible failure case defensively.
            char::from_u32(u32::from(unit))
                .ok_or_else(|| invalid(index - 2, "invalid code unit"))?
        };
        text.push(ch);
    }
    Ok(text)
}

fn read_unit(bytes: &[u8], index: usize, big_endian: bool) -> u16 {
    let pair = [bytes[index], bytes[index + 1]];
    if big_endian {
        u16::from_be_bytes(pair)
    } else {
        u16::from_le_bytes(pair)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16_bytes(text: &str, big_endian: bool) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(text.len() * 2);
        for ch in text.chars() {
            let code = u32::from(ch);
            let mut push = |unit: u16| {
                if big_endian {
                    bytes.extend_from_slice(&unit.to_be_bytes());
                } else {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
            };
            if code < 0x10000 {
                push(code as u16);
            } else {
                let rest = code - 0x10000;
                push((0xD800 + (rest >> 10)) as u16);
                push((0xDC00 + (rest & 0x3FF)) as u16);
            }
        }
        bytes
    }

    #[test]
    fn detects_boms_confidently() {
        assert_eq!(
            detect_encoding(&[0xEF, 0xBB, 0xBF, b'a']),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: true,
                confident: true
            }
        );
        assert_eq!(
            detect_encoding(&[0xFF, 0xFE, 0x61, 0x00]),
            Detection {
                encoding: Encoding::Utf16Le,
                had_bom: true,
                confident: true
            }
        );
        assert_eq!(
            detect_encoding(&[0xFE, 0xFF, 0x00, 0x61]),
            Detection {
                encoding: Encoding::Utf16Be,
                had_bom: true,
                confident: true
            }
        );
    }

    #[test]
    fn detects_plain_utf8_confidently() {
        assert_eq!(
            detect_encoding(b"hello\nworld\r\n"),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: false,
                confident: true
            }
        );
        assert_eq!(
            detect_encoding(b"caf\xc3\xa9 \xf0\x9f\x8e\x89"),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: false,
                confident: true
            }
        );
        assert_eq!(
            detect_encoding(b""),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: false,
                confident: true
            }
        );
    }

    #[test]
    fn latin1_like_bytes_are_ambiguous() {
        let detection = detect_encoding(b"caf\xe9 na\xefve");
        assert_eq!(detection.encoding, Encoding::Latin1);
        assert!(!detection.confident);
        assert!(!detection.had_bom);
    }

    #[test]
    fn bomless_utf16_patterns_are_ambiguous_guesses() {
        let le = utf16_bytes("h\u{e9}llo w\u{f6}rld", false);
        let detection = detect_encoding(&le);
        assert_eq!(detection.encoding, Encoding::Utf16Le);
        assert!(!detection.confident);

        let be = utf16_bytes("h\u{e9}llo w\u{f6}rld", true);
        let detection = detect_encoding(&be);
        assert_eq!(detection.encoding, Encoding::Utf16Be);
        assert!(!detection.confident);
    }

    #[test]
    fn sparse_nuls_do_not_trigger_the_utf16_guess() {
        let detection = detect_encoding(b"ab\x00cd\xe9\xff");
        assert_eq!(detection.encoding, Encoding::Latin1);
        assert!(!detection.confident);
    }

    #[test]
    fn bom_helpers_respect_encoding() {
        assert_eq!(Encoding::Latin1.bom(), None);
        assert_eq!(Encoding::Utf16Le.bom(), Some(&[0xFF_u8, 0xFE_u8] as &[u8]));
    }

    #[test]
    fn strict_decoders_round_trip() {
        assert_eq!(decode_strict(b"plain", Encoding::Utf8).unwrap(), "plain");
        assert_eq!(
            decode_strict(b"caf\xe9 \xff", Encoding::Latin1).unwrap(),
            "caf\u{e9} \u{ff}"
        );
        let text = "a\u{e9}\u{1f389}b\r\nc";
        assert_eq!(
            decode_strict(&utf16_bytes(text, false), Encoding::Utf16Le).unwrap(),
            text
        );
        assert_eq!(
            decode_strict(&utf16_bytes(text, true), Encoding::Utf16Be).unwrap(),
            text
        );
    }

    #[test]
    fn strict_utf16_decode_rejects_malformed_input() {
        let err = decode_strict(&[0x00, 0xD8, 0x41, 0x00], Encoding::Utf16Le).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 2, .. }
        ));

        let err = decode_strict(&[0x41, 0x00, 0x00, 0xDC], Encoding::Utf16Le).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 2, .. }
        ));

        let err = decode_strict(&[0x00, 0xD8], Encoding::Utf16Le).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 0, .. }
        ));

        let err = decode_strict(&[0x41, 0x00, 0x42], Encoding::Utf16Le).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 2, .. }
        ));

        let err = decode_strict(&[0xD8, 0x00, 0x41, 0x00], Encoding::Utf16Be).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 2, .. }
        ));
    }

    #[test]
    fn strict_utf8_decode_reports_offset() {
        // Truncated three-byte sequence at the end.
        let err = decode_strict(b"abc\xe4\xb8", Encoding::Utf8).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 3, .. }
        ));
    }
}
