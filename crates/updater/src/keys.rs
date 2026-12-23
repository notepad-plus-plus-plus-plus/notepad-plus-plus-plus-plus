//! The embedded update-signing public keys.
//!
//! Update packages and their metadata are signed offline with the
//! project's Ed25519 release-signing key; only the public verification
//! half is embedded here. The private half lives with the release
//! pipeline (GitHub Actions secret `NOTEPAD_UPDATE_SIGNING_KEY`) and an
//! offline operator copy — never in any repository.
//!
//! Rotation: `KEYS` is a list, so a future release may append a new key
//! while older releases keep verifying against the key that signed
//! them. A key is removed only after every release signed with it is
//! older than every installed version the application still updates
//! from.

use ed25519_dalek::Verifier;

/// The raw Ed25519 verification keys this build trusts, as 32-byte
/// hex strings.
pub const KEYS: &[&str] = &[
    // Release key 1, generated 2026-12-23 for the first signed release.
    "4b72780e87eb7cca7efbe1a0370b25abc8ef0ec41d748d9e99e1ae09d8b08317",
];

/// The verification keyset: every embedded key, parsed.
#[derive(Debug, Clone)]
pub struct VerificationKeyset {
    keys: Vec<ed25519_dalek::VerifyingKey>,
}

impl VerificationKeyset {
    /// Parses every embedded key. Construction cannot fail at runtime:
    /// the embedded constants are covered by a test that parses them.
    pub fn embedded() -> Self {
        VerificationKeyset {
            keys: KEYS
                .iter()
                .map(|hex| decode_key(hex).expect("embedded keys parse"))
                .collect(),
        }
    }

    /// Builds a keyset from already-parsed keys. The release-sign
    /// tool and the crate's own tests use this to verify with
    /// locally generated keys.
    pub fn from_keys(keys: Vec<ed25519_dalek::VerifyingKey>) -> Self {
        VerificationKeyset { keys }
    }

    /// Verifies `message` against `signature` with any trusted key.
    pub fn verify(&self, message: &[u8], signature: &[u8; 64]) -> bool {
        let signature = ed25519_dalek::Signature::from_bytes(signature);
        self.keys
            .iter()
            .any(|key| key.verify(message, &signature).is_ok())
    }
}

fn decode_key(hex: &str) -> Result<ed25519_dalek::VerifyingKey, hex::DecodeError> {
    let mut bytes = [0u8; 32];
    hex::decode_to_slice(hex, &mut bytes)?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes).map_err(|_| hex::DecodeError::InvalidLength)
}

/// Minimal fixed-capacity hex decoding, so the crate needs no hex
/// dependency for its embedded keys and signature files.
mod hex {
    pub fn decode_to_slice(text: &str, out: &mut [u8]) -> Result<(), DecodeError> {
        let bytes = text.as_bytes();
        if bytes.len() != out.len() * 2 {
            return Err(DecodeError::InvalidLength);
        }
        for (index, chunk) in bytes.chunks(2).enumerate() {
            out[index] = decode_nibble(chunk[0])? << 4 | decode_nibble(chunk[1])?;
        }
        Ok(())
    }

    fn decode_nibble(byte: u8) -> Result<u8, DecodeError> {
        match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'a'..=b'f' => Ok(byte - b'a' + 10),
            b'A'..=b'F' => Ok(byte - b'A' + 10),
            _ => Err(DecodeError::InvalidHexDigit),
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DecodeError {
        InvalidHexDigit,
        InvalidLength,
    }
}

/// Encodes 64 signature bytes as the 128-character hex string the
/// release pipeline writes beside every signed artifact.
pub fn encode_signature(signature: &[u8; 64]) -> String {
    let mut text = String::with_capacity(128);
    for byte in signature {
        text.push(char::from_digit((byte >> 4) as u32, 16).expect("hex digit"));
        text.push(char::from_digit((byte & 0xf) as u32, 16).expect("hex digit"));
    }
    text
}

/// Decodes a 128-character hex signature into its 64 raw bytes.
pub fn decode_signature(text: &str) -> Result<[u8; 64], hex::DecodeError> {
    let mut bytes = [0u8; 64];
    hex::decode_to_slice(text, &mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_keys_parse() {
        let keyset = VerificationKeyset::embedded();
        assert!(!keyset.keys.is_empty());
    }

    #[test]
    fn signature_hex_round_trip() {
        let signature: [u8; 64] = std::array::from_fn(|index| (index * 7) as u8);
        let encoded = encode_signature(&signature);
        assert_eq!(encoded.len(), 128);
        assert_eq!(decode_signature(&encoded).expect("decodes"), signature);
    }

    #[test]
    fn rejects_wrong_length_signatures() {
        assert!(decode_signature("ab").is_err());
        assert!(decode_signature("").is_err());
        assert!(decode_signature(&"ab".repeat(65)).is_err());
    }

    #[test]
    fn rejects_bad_hex() {
        assert!(decode_signature(&"zz".repeat(64)).is_err());
    }
}
