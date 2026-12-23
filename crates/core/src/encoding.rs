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
//!
//! # Legacy single-byte and multi-byte encodings
//!
//! Beyond the four encodings detection can reason about, the crate decodes
//! and encodes an explicit set of legacy encodings for the Encoding menu:
//! Windows-1252 (ANSI), Windows-1250, Windows-1251, KOI8-R, Shift-JIS,
//! EUC-KR, GBK, and Big5. These are **selectable but never detected**: the
//! detection contract above is intentionally conservative, and guessing a
//! legacy code page silently would corrupt text. Decoding and encoding use
//! `encoding_rs` in strict mode; malformed input is refused with its byte
//! offset and unencodable characters are refused at their character index,
//! never replaced.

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
    /// Windows-1252, the reference's "ANSI" default for Western European
    /// text.
    Windows1252,
    /// Windows-1250, Central European.
    Windows1250,
    /// Windows-1251, Cyrillic.
    Windows1251,
    /// KOI8-R, Cyrillic.
    Koi8R,
    /// Shift-JIS, Japanese (Windows-31J code page 932 superset).
    ShiftJis,
    /// EUC-KR, Korean (the Windows-949 superset `encoding_rs` implements).
    EucKr,
    /// GBK, Simplified Chinese.
    Gbk,
    /// Big5, Traditional Chinese.
    Big5,
}

impl Encoding {
    /// Human-readable name, suitable for menus, status bars, and dialogs.
    /// Decodes one byte through this encoding the way the reference's
    /// Character Panel does: the panel's grid decodes each byte value
    /// through the document's code page (`MultiByteToWideChar`).
    ///
    /// UTF-8 and UTF-16 documents use the reference's ANSI default, which
    /// is Windows-1252 on Western systems. A byte that alone is not a
    /// valid character of its code page — the lead byte of a multi-byte
    /// sequence, or one of the positions the Windows code page leaves
    /// unmapped — yields `None`, exactly like the reference's failed
    /// conversion shows an empty column.
    pub fn decode_byte(self, byte: u8) -> Option<char> {
        // The Windows code pages leave a handful of bytes unmapped, which
        // fails the conversion; the WHATWG tables encoding_rs ships map
        // those positions to C1 controls instead, so they are rejected
        // here to match the reference.
        if self == Encoding::Windows1252 && matches!(byte, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
            return None;
        }
        if self == Encoding::Windows1250 && matches!(byte, 0x81 | 0x83 | 0x88 | 0x90 | 0x98) {
            return None;
        }
        if self == Encoding::Windows1251 && byte == 0x98 {
            return None;
        }
        // Strict Latin-1 is the identity mapping of every byte to the
        // matching U+00NN code point (encoding_rs folds the iso-8859-1
        // label into windows-1252, so it cannot express the C1 controls
        // the reference's code-page-28591 conversion produces).
        if self == Encoding::Latin1 {
            return Some(byte as char);
        }
        let encoding = match self {
            // The reference decodes through the ANSI code page for Unicode
            // documents; on Western systems that is Windows-1252.
            Encoding::Utf8 | Encoding::Utf16Le | Encoding::Utf16Be => &encoding_rs::WINDOWS_1252,
            Encoding::Windows1252 => &encoding_rs::WINDOWS_1252,
            Encoding::Windows1250 => &encoding_rs::WINDOWS_1250,
            Encoding::Windows1251 => &encoding_rs::WINDOWS_1251,
            Encoding::Koi8R => &encoding_rs::KOI8_R,
            Encoding::ShiftJis => &encoding_rs::SHIFT_JIS,
            Encoding::EucKr => &encoding_rs::EUC_KR,
            Encoding::Gbk => &encoding_rs::GBK,
            Encoding::Big5 => &encoding_rs::BIG5,
            Encoding::Latin1 => unreachable!("handled above"),
        };
        let bytes = [byte];
        let (decoded, _, _) = encoding.decode(&bytes);
        let mut characters = decoded.chars();
        let (first, rest) = (characters.next(), characters.next());
        match (first, rest) {
            (Some(character), None) if character != '\u{FFFD}' => Some(character),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Latin1 => "ISO-8859-1 (Latin-1)",
            Encoding::Windows1252 => "ANSI (Windows-1252)",
            Encoding::Windows1250 => "Central European (Windows-1250)",
            Encoding::Windows1251 => "Cyrillic (Windows-1251)",
            Encoding::Koi8R => "Cyrillic (KOI8-R)",
            Encoding::ShiftJis => "Japanese (Shift-JIS)",
            Encoding::EucKr => "Korean (EUC-KR)",
            Encoding::Gbk => "Chinese (GBK)",
            Encoding::Big5 => "Traditional Chinese (Big5)",
        }
    }

    /// Maps a typed candidate from the first-party EncodeDetect engine
    /// (`encode_detect::Candidate::encoding`) to this crate's supported
    /// encodings. Values outside the supported set — the Unicode formats
    /// this crate classifies itself, and the charsets it cannot decode —
    /// yield `None` and the caller keeps its own fallback.
    pub fn from_detect_encoding(encoding: encode_detect::Encoding) -> Option<Self> {
        use encode_detect::Encoding as Detected;
        match encoding {
            // The Unicode forms never reach this mapping: BOMs and strict
            // UTF-8 are answered before the engine is consulted, and the
            // registry's endianness-agnostic `Utf16` is special-cased by
            // the caller.
            Detected::Ascii | Detected::Utf8 | Detected::Utf16 | Detected::Utf32 => None,
            Detected::Iso8859_1 | Detected::Iso8859_2 => Some(Encoding::Latin1),
            Detected::Windows1252 => Some(Encoding::Windows1252),
            Detected::Windows1250 => Some(Encoding::Windows1250),
            Detected::Windows1251 => Some(Encoding::Windows1251),
            Detected::Koi8R => Some(Encoding::Koi8R),
            Detected::ShiftJis => Some(Encoding::ShiftJis),
            // The Korean prober reports the EUC-KR family extension; the
            // encoding this crate decodes covers that repertoire.
            Detected::Uhc => Some(Encoding::EucKr),
            Detected::Gb18030 => Some(Encoding::Gbk),
            Detected::Big5 => Some(Encoding::Big5),
            // The remaining registry values are charsets this crate does
            // not decode; a candidate for them is not actionable.
            _ => None,
        }
    }

    /// The byte-order mark this encoding uses, if any.
    pub fn bom(self) -> Option<&'static [u8]> {
        match self {
            Encoding::Utf8 => Some(&[0xEF, 0xBB, 0xBF]),
            Encoding::Utf16Le => Some(&[0xFF, 0xFE]),
            Encoding::Utf16Be => Some(&[0xFE, 0xFF]),
            Encoding::Latin1
            | Encoding::Windows1252
            | Encoding::Windows1250
            | Encoding::Windows1251
            | Encoding::Koi8R
            | Encoding::ShiftJis
            | Encoding::EucKr
            | Encoding::Gbk
            | Encoding::Big5 => None,
        }
    }

    /// The `encoding_rs` implementation for the legacy encodings, or `None`
    /// for the encodings handled directly (UTF-8, UTF-16, Latin-1).
    pub(crate) fn encoding_rs(self) -> Option<&'static encoding_rs::Encoding> {
        match self {
            Encoding::Utf8 | Encoding::Utf16Le | Encoding::Utf16Be | Encoding::Latin1 => None,
            Encoding::Windows1252 => Some(encoding_rs::WINDOWS_1252),
            Encoding::Windows1250 => Some(encoding_rs::WINDOWS_1250),
            Encoding::Windows1251 => Some(encoding_rs::WINDOWS_1251),
            Encoding::Koi8R => Some(encoding_rs::KOI8_R),
            Encoding::ShiftJis => Some(encoding_rs::SHIFT_JIS),
            Encoding::EucKr => Some(encoding_rs::EUC_KR),
            Encoding::Gbk => Some(encoding_rs::GBK),
            Encoding::Big5 => Some(encoding_rs::BIG5),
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

    // Not valid UTF-8 and no BOM. Ask the first-party EncodeDetect engine:
    // Modern mode arms the Unicode-stage correctness layers — the typed
    // registry, the byte-evidence tie-breaks for the single-byte pairs the
    // language models cannot separate — and, opt-in, the BOM-less
    // UTF-16/32 heuristic. The verdict is still a guess: only a BOM or
    // strict UTF-8 earn confidence above.
    let mut detector = encode_detect::Detector::modern();
    detector.set_bomless_utf16_32(true);
    detector.feed(bytes);
    detector.finish();
    for candidate in detector.candidates() {
        // The registry's BOM-less UTF-16 answer is endianness-agnostic by
        // design; the NUL parity the heuristic measured picks the concrete
        // codec this crate decodes with.
        if candidate.encoding == encode_detect::Encoding::Utf16 {
            let (nul_even, nul_odd) = count_nul_parities(bytes);
            let encoding = if nul_odd >= nul_even {
                Encoding::Utf16Le
            } else {
                Encoding::Utf16Be
            };
            return Detection {
                encoding,
                had_bom: false,
                confident: false,
            };
        }
        if let Some(encoding) = Encoding::from_detect_encoding(candidate.encoding) {
            return Detection {
                encoding,
                had_bom: false,
                confident: false,
            };
        }
    }

    Detection {
        encoding: Encoding::Latin1,
        had_bom: false,
        confident: false,
    }
}

/// The NUL bytes of `bytes` split by the parity of their offsets, the
/// endianness evidence for a BOM-less UTF-16 verdict.
///
/// The first-party engine decides *whether* the bytes are BOM-less UTF-16;
/// its registry answer is endianness-agnostic, so this count only selects
/// between the little- and big-endian codecs the verdict already chose.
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
        Encoding::Windows1252
        | Encoding::Windows1250
        | Encoding::Windows1251
        | Encoding::Koi8R
        | Encoding::ShiftJis
        | Encoding::EucKr
        | Encoding::Gbk
        | Encoding::Big5 => {
            let rs = encoding
                .encoding_rs()
                .expect("legacy encodings map to encoding_rs");
            decode_with_encoding_rs(payload, rs, encoding)
        }
    }
}

/// Strictly decode payload with an `encoding_rs` encoding.
///
/// Streams the input through a decoder that never replaces malformed input;
/// the first malformed sequence is reported with its exact byte offset.
fn decode_with_encoding_rs(
    payload: &[u8],
    rs: &'static encoding_rs::Encoding,
    encoding: Encoding,
) -> Result<String, DocumentError> {
    let mut decoder = rs.new_decoder_without_bom_handling();
    let mut text = String::with_capacity(payload.len());
    // A zero-filled buffer is valid UTF-8, so `str::from_utf8_mut` stays
    // valid across iterations; the decoder only overwrites prefixes.
    let mut buffer = vec![0u8; DECODE_CHUNK_SIZE];
    let mut consumed = 0usize;
    loop {
        let dst = std::str::from_utf8_mut(&mut buffer)
            .expect("the zero-filled decode buffer is valid UTF-8");
        let (result, read, written) =
            decoder.decode_to_str_without_replacement(&payload[consumed..], dst, true);
        text.push_str(&dst[..written]);
        match result {
            encoding_rs::DecoderResult::InputEmpty => return Ok(text),
            encoding_rs::DecoderResult::OutputFull => {
                consumed += read;
                if read == 0 {
                    // A 16 KiB buffer cannot get stuck on any sequence the
                    // decoder accepts; refuse to spin forever regardless.
                    return Err(DocumentError::InvalidEncoding {
                        encoding,
                        offset: consumed,
                        reason: "decoder made no progress",
                    });
                }
            }
            encoding_rs::DecoderResult::Malformed(bad_input_len, consumed_after) => {
                // `read` covers the malformed sequence plus up to three
                // bytes consumed after it; the malformed sequence starts at
                // the end of the successfully decoded region minus its
                // length.
                let offset =
                    consumed + read - usize::from(consumed_after) - usize::from(bad_input_len);
                return Err(DocumentError::InvalidEncoding {
                    encoding,
                    offset,
                    reason: "malformed sequence for this encoding",
                });
            }
        }
    }
}

/// Decode chunk size for the `encoding_rs` strict decoder.
const DECODE_CHUNK_SIZE: usize = 16 * 1024;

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
        // Ambiguous legacy bytes: never confident, never UTF-8 (strict
        // UTF-8 validation failed); the exact family may be any legacy
        // charset suggested by EncodeDetect's ranked candidates.
        assert!(!detection.confident);
        assert!(!detection.had_bom);
        assert_ne!(detection.encoding, Encoding::Utf8);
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
        assert!(!detection.confident);
        assert_ne!(detection.encoding, Encoding::Utf16Le);
        assert_ne!(detection.encoding, Encoding::Utf16Be);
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

    #[test]
    fn legacy_encodings_round_trip_through_encoding_rs() {
        let samples = [
            (
                Encoding::Windows1252,
                encoding_rs::WINDOWS_1252,
                "café naïve",
            ),
            (
                Encoding::Windows1250,
                encoding_rs::WINDOWS_1250,
                "čeština ěščřž",
            ),
            (
                Encoding::Windows1251,
                encoding_rs::WINDOWS_1251,
                "Привет мир",
            ),
            (Encoding::Koi8R, encoding_rs::KOI8_R, "Привет мир"),
            (
                Encoding::ShiftJis,
                encoding_rs::SHIFT_JIS,
                "日本語のテキスト",
            ),
            (Encoding::EucKr, encoding_rs::EUC_KR, "한국어 텍스트"),
            (Encoding::Gbk, encoding_rs::GBK, "简体中文文本"),
            (Encoding::Big5, encoding_rs::BIG5, "繁體中文文本"),
        ];
        for (encoding, rs, sample) in samples {
            let (bytes, _, had_errors) = rs.encode(sample);
            assert!(!had_errors, "{encoding:?} must encode its sample");
            assert_eq!(
                decode_strict(&bytes, encoding).unwrap(),
                sample,
                "{encoding:?} must decode its own encoding back"
            );
            assert_eq!(encoding.bom(), None, "{encoding:?} has no BOM");
        }
    }

    #[test]
    fn legacy_decode_rejects_malformed_input_with_offset() {
        // A Shift-JIS lead byte followed by an impossible trail byte.
        let err = decode_strict(b"ab\x81\xFFcd", Encoding::ShiftJis).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 2, .. }
        ));
        // Same strictness for EUC-KR: a valid lead byte with an invalid
        // trail byte. (WHATWG single-byte decoders map every byte value —
        // including the Windows-1252 slots that leave C1 controls — so
        // decode-side strictness shows up in the multi-byte encodings;
        // encode-side strictness is covered by the UnencodableChar tests.)
        let err = decode_strict(b"x\x81\xFFy", Encoding::EucKr).unwrap_err();
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding { offset: 1, .. }
        ));
    }

    #[test]
    fn detection_contract_is_unchanged_for_legacy_bytes() {
        // Legacy code pages are selectable, never confidently detected.
        let detection = detect_encoding(b"caf\xe9 na\xefve");
        assert!(!detection.confident);
        assert_ne!(detection.encoding, Encoding::Utf8);
    }

    #[test]
    fn decode_byte_matches_the_reference_ansi_grid() {
        // Windows-1252 high bytes: the reference's Western ANSI mapping.
        assert_eq!(Encoding::Windows1252.decode_byte(0x80), Some('\u{20AC}'));
        assert_eq!(Encoding::Windows1252.decode_byte(0xA9), Some('\u{00A9}'));
        assert_eq!(Encoding::Windows1252.decode_byte(b'A'), Some('A'));
        // Unicode documents take the reference's ANSI default.
        assert_eq!(Encoding::Utf8.decode_byte(0x80), Some('\u{20AC}'));
        assert_eq!(Encoding::Utf16Le.decode_byte(0x9A), Some('\u{0161}'));
    }

    #[test]
    fn decode_byte_uses_each_single_byte_code_page() {
        assert_eq!(Encoding::Latin1.decode_byte(0xE9), Some('\u{00E9}'));
        assert_eq!(Encoding::Windows1251.decode_byte(0xE9), Some('\u{0439}'));
        assert_eq!(Encoding::Koi8R.decode_byte(0xC4), Some('\u{0434}'));
        assert_eq!(Encoding::Koi8R.decode_byte(0xE4), Some('\u{0414}'));
    }

    #[test]
    fn decode_byte_rejects_invalid_lone_bytes() {
        assert_eq!(
            Encoding::ShiftJis.decode_byte(0x82),
            None,
            "a Shift-JIS lead byte alone is not a character"
        );
        assert_eq!(Encoding::Gbk.decode_byte(0x81), None);
        assert_eq!(
            Encoding::Windows1250.decode_byte(0x81),
            None,
            "unmapped byte"
        );
    }
}
