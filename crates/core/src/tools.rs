//! Text-oriented utility tools: hashing, Base64, URL encoding, and
//! hex-ASCII conversion.
//!
//! These are the Tools commands an editor user expects within reach: message
//! digests of the text at hand, Base64 and percent (URL) transports, and the
//! hex view of the underlying bytes. Every function takes plain text and
//! returns plain text; nothing here touches the editor or the filesystem.
//!
//! Hashes operate on the UTF-8 bytes of the input, so the digest of a
//! document equals the digest of the same file's bytes when the file is
//! UTF-8 without a BOM. Base64 uses the standard alphabet with padding;
//! decoding is strict about both the alphabet and the resulting UTF-8.
//! URL encoding keeps the unreserved characters (`A-Z`, `a-z`, `0-9`,
//! `-`, `.`, `_`, `~`) and percent-encodes everything else as UTF-8.
//! Hex output is lowercase pairs separated by single spaces; hex input is
//! case-insensitive and accepts any whitespace between the pairs.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_ENGINE;
use md5::Digest;
use md5::Md5;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha1::Sha1;
use thiserror::Error;

/// Characters percent-encoding leaves untouched: the RFC 3986 unreserved
/// set. Everything else, including the reserved URL delimiters, is encoded.
const URL_UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Everything the tool functions can reject.
///
/// Decoding functions are strict: input that does not round-trip is an
/// error the caller can show, never a silent rewrite.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ToolError {
    /// The Base64 input is not valid standard-alphabet Base64.
    #[error("invalid Base64 input: {0}")]
    InvalidBase64(String),
    /// The decoded bytes are not valid UTF-8, so there is no text result.
    #[error("the decoded bytes are not valid UTF-8")]
    InvalidUtf8,
    /// The hex input contains a non-hex character or has an odd length.
    #[error("invalid hex input: {0}")]
    InvalidHex(String),
    /// The input is not a valid IPv4 address or its number form.
    #[error("invalid IPv4 input: {0}")]
    InvalidIpv4(String),
    /// The input is not a valid IPv6 address or its hex form.
    #[error("invalid IPv6 input: {0}")]
    InvalidIpv6(String),
    /// The input is not a color in a notation the color tools understand.
    #[error("invalid color input: {0}")]
    InvalidColor(String),
}

/// The lowercase hexadecimal digest of `text` under the MD5 algorithm.
pub fn md5_hex(text: &str) -> String {
    digest_hex(&Md5::digest(text.as_bytes()))
}

/// The lowercase hexadecimal digest of `text` under the SHA-1 algorithm.
pub fn sha1_hex(text: &str) -> String {
    digest_hex(&Sha1::digest(text.as_bytes()))
}

/// The lowercase hexadecimal digest of `text` under the SHA-256 algorithm.
pub fn sha256_hex(text: &str) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(text.as_bytes());
    digest_hex(&hasher.finalize())
}

/// The lowercase hexadecimal digest of `text` under the SHA-512 algorithm.
pub fn sha512_hex(text: &str) -> String {
    let mut hasher = sha2::Sha512::new();
    hasher.update(text.as_bytes());
    digest_hex(&hasher.finalize())
}

/// Formats raw digest bytes as lowercase hexadecimal pairs.
fn digest_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        hex.push(HEX_DIGITS[usize::from(byte >> 4)]);
        hex.push(HEX_DIGITS[usize::from(byte & 0x0F)]);
    }
    hex
}

/// Lowercase hex alphabet, indexed by nibble.
const HEX_DIGITS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];

/// Encodes `text` as standard Base64 (RFC 4648 alphabet, with padding).
pub fn base64_encode(text: &str) -> String {
    BASE64_ENGINE.encode(text.as_bytes())
}

/// Decodes standard Base64 back into text.
///
/// Rejects characters outside the standard alphabet (with padding), a
/// length that does not round to a byte boundary, and byte sequences that
/// are not valid UTF-8.
pub fn base64_decode(text: &str) -> Result<String, ToolError> {
    let decoded = BASE64_ENGINE
        .decode(text.trim())
        .map_err(|error| ToolError::InvalidBase64(error.to_string()))?;
    String::from_utf8(decoded).map_err(|_| ToolError::InvalidUtf8)
}

/// Percent-encodes `text` for safe use in a URL component.
///
/// The unreserved characters pass through unchanged; every other byte of
/// the UTF-8 representation becomes a `%XX` escape.
pub fn url_encode(text: &str) -> String {
    utf8_percent_encode(text, URL_UNRESERVED).to_string()
}

/// Reverses [`url_encode`], turning `%XX` escapes back into characters.
///
/// A `%` that does not introduce a valid two-digit hex escape is kept
/// literally, like browsers treat malformed links; a valid escape whose
/// bytes do not form UTF-8 is an error.
pub fn url_decode(text: &str) -> Result<String, ToolError> {
    let bytes = decode_percent_bytes(text.as_bytes());
    String::from_utf8(bytes).map_err(|_| ToolError::InvalidUtf8)
}

/// Byte-level percent decoding: valid `%XX` escapes become their byte,
/// everything else (including malformed escapes) is copied literally.
fn decode_percent_bytes(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%'
            && let (Some(high), Some(low)) =
                (input.get(index + 1).copied(), input.get(index + 2).copied())
            && let Some(high) = hex_value(high)
            && let Some(low) = hex_value(low)
        {
            output.push(high * 16 + low);
            index += 3;
        } else {
            output.push(input[index]);
            index += 1;
        }
    }
    output
}

/// The numeric value of one ASCII hex digit, or `None` for anything else.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Renders the bytes of `text` as lowercase hex pairs separated by spaces.
pub fn ascii_to_hex(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut hex = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            hex.push(' ');
        }
        hex.push(HEX_DIGITS[usize::from(byte >> 4)]);
        hex.push(HEX_DIGITS[usize::from(byte & 0x0F)]);
    }
    hex
}

/// Reverses [`ascii_to_hex`], building text from hex pairs.
///
/// Whitespace between pairs is optional and any amount is accepted; hex
/// digits may be upper or lower case. An odd number of digits, a non-hex
/// character, or bytes that do not form UTF-8 is an error.
pub fn hex_to_ascii(text: &str) -> Result<String, ToolError> {
    let mut bytes = Vec::with_capacity(text.len() / 2);
    let mut pending: Option<u8> = None;
    for character in text.chars() {
        if character.is_whitespace() {
            continue;
        }
        let Some(value) = hex_value(u32::from(character) as u8) else {
            return Err(ToolError::InvalidHex(format!(
                "'{character}' is not a hex digit"
            )));
        };
        match pending.take() {
            Some(high) => bytes.push(high * 16 + value),
            None => pending = Some(value),
        }
    }
    if pending.is_some() {
        return Err(ToolError::InvalidHex(
            "the hex input has an odd number of digits".to_string(),
        ));
    }
    String::from_utf8(bytes).map_err(|_| ToolError::InvalidUtf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_known_vectors() {
        assert_eq!(md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex("hello wörld"), "8c6e15df743a0380aaa26e5741794d7b");
    }

    #[test]
    fn sha1_matches_known_vectors() {
        assert_eq!(sha1_hex(""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha512_matches_known_vectors() {
        assert_eq!(
            sha512_hex("abc"),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
    }

    #[test]
    fn base64_round_trips_text() {
        assert_eq!(base64_encode("hello"), "aGVsbG8=");
        assert_eq!(base64_encode(""), "");
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), "hello");
        assert_eq!(base64_decode("").unwrap(), "");
        // Unicode text survives the round trip through UTF-8 bytes.
        let text = "grüße from 👋 the editor";
        assert_eq!(base64_decode(&base64_encode(text)).unwrap(), text);
    }

    #[test]
    fn base64_decode_rejects_bad_input() {
        assert!(matches!(
            base64_decode("not *valid* base64!"),
            Err(ToolError::InvalidBase64(_))
        ));
        // A lone '=' in the middle breaks the alphabet/padding rules.
        assert!(matches!(
            base64_decode("a=b"),
            Err(ToolError::InvalidBase64(_))
        ));
    }

    #[test]
    fn url_encoding_keeps_unreserved_characters() {
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
        assert_eq!(url_encode("-._~"), "-._~");
        assert_eq!(url_encode(""), "");
        assert_eq!(url_encode("ä"), "%C3%A4");
        assert_eq!(url_encode("100%"), "100%25");
    }

    #[test]
    fn url_decoding_reverses_encoding() {
        assert_eq!(url_decode("a%20b%26c").unwrap(), "a b&c");
        assert_eq!(url_decode("%C3%A4").unwrap(), "ä");
        // Malformed escapes stay literal instead of corrupting the text.
        assert_eq!(url_decode("100%").unwrap(), "100%");
        assert_eq!(url_decode("%zz").unwrap(), "%zz");
        // Valid escapes that do not form UTF-8 are an error, not a guess.
        assert!(matches!(url_decode("%C3"), Err(ToolError::InvalidUtf8)));
    }

    #[test]
    fn hex_conversion_round_trips_ascii() {
        assert_eq!(ascii_to_hex("AB"), "41 42");
        assert_eq!(ascii_to_hex(""), "");
        assert_eq!(hex_to_ascii("41 42").unwrap(), "AB");
        // Case-insensitive digits, optional whitespace.
        assert_eq!(hex_to_ascii("4142").unwrap(), "AB");
        assert_eq!(hex_to_ascii("  41  42  ").unwrap(), "AB");
        assert_eq!(hex_to_ascii("c3 a4").unwrap(), "ä");
    }

    #[test]
    fn hex_conversion_rejects_bad_input() {
        assert!(matches!(
            hex_to_ascii("41 4g"),
            Err(ToolError::InvalidHex(_))
        ));
        assert!(matches!(hex_to_ascii("414"), Err(ToolError::InvalidHex(_))));
    }

    #[test]
    fn utf8_bytes_hash_identically_to_text() {
        // The hash functions consume UTF-8 bytes, so a hash of the text is
        // the hash of the file's bytes when the file is UTF-8 without BOM.
        let text = "round trip";
        let digest = Md5::digest(text.as_bytes());
        assert_eq!(md5_hex(text), digest_hex(&digest));
    }
}
