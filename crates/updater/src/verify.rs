//! Cryptographic verification of manifests, notes, and packages.
//!
//! Every artifact the updater trusts passes through here: the
//! manifest's detached Ed25519 signature over its exact bytes, the
//! notes' own signature, and the downloaded package's SHA-256. The
//! checks are deliberately independent of the download
//! implementation, so any transport — the release pipeline's
//! acceptance run, the application, the updater process — verifies
//! the same way.
//!
//! A checksum published beside an executable on the same release page
//! is not enough by itself: whoever can replace the package can
//! replace the checksum. The Ed25519 signature is the root of trust;
//! the digest then binds the downloaded bytes to the signed manifest.

use sha2::{Digest, Sha256};

use crate::keys::VerificationKeyset;
use crate::manifest::{ManifestError, UpdateManifest};
use crate::notes::ReleaseNotes;

/// A manifest together with its verified exact bytes and signature.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedManifest {
    /// The parsed, validated manifest.
    pub manifest: UpdateManifest,
    /// The exact bytes the signature covers.
    pub bytes: Vec<u8>,
    /// The signature that verified the bytes, kept so the cache can
    /// persist the pair.
    pub signature: [u8; 64],
}

/// Release notes together with their verified exact bytes and
/// signature.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedNotes {
    /// The parsed, validated notes.
    pub notes: ReleaseNotes,
    /// The exact bytes the signature covers.
    pub bytes: Vec<u8>,
    /// The signature that verified the bytes.
    pub signature: [u8; 64],
}

/// Why verification failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationError {
    /// The manifest's Ed25519 signature is missing or malformed.
    BadManifestSignature,
    /// The manifest itself is unusable.
    Manifest(ManifestError),
    /// The manifest verifies, but the package digest does not match
    /// the manifest's digest.
    HashMismatch,
    /// The notes' Ed25519 signature is missing or malformed.
    BadNotesSignature,
    /// The notes are unusable.
    Notes(crate::notes::NotesError),
}

impl std::fmt::Display for VerificationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerificationError::BadManifestSignature => {
                write!(f, "the update manifest's signature is invalid")
            }
            VerificationError::Manifest(error) => write!(f, "{error}"),
            VerificationError::HashMismatch => write!(
                f,
                "the downloaded package's hash does not match the signed manifest"
            ),
            VerificationError::BadNotesSignature => {
                write!(f, "the release notes' signature is invalid")
            }
            VerificationError::Notes(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for VerificationError {}

/// Verifies and parses a signed manifest.
///
/// The signature is checked over the exact bytes before the content
/// is trusted, and the manifest is validated for this application
/// and architecture after parsing.
pub fn verify_manifest(
    bytes: &[u8],
    signature: &[u8; 64],
    keyset: &VerificationKeyset,
    architecture: &str,
) -> Result<VerifiedManifest, VerificationError> {
    if !keyset.verify(bytes, signature) {
        return Err(VerificationError::BadManifestSignature);
    }
    let manifest =
        UpdateManifest::parse(bytes, architecture).map_err(VerificationError::Manifest)?;
    Ok(VerifiedManifest {
        manifest,
        bytes: bytes.to_vec(),
        signature: *signature,
    })
}

/// Verifies and parses signed release notes.
pub fn verify_notes(
    bytes: &[u8],
    signature: &[u8; 64],
    keyset: &VerificationKeyset,
) -> Result<VerifiedNotes, VerificationError> {
    if !keyset.verify(bytes, signature) {
        return Err(VerificationError::BadNotesSignature);
    }
    let notes = ReleaseNotes::parse(bytes).map_err(VerificationError::Notes)?;
    Ok(VerifiedNotes {
        notes,
        bytes: bytes.to_vec(),
        signature: *signature,
    })
}

/// The SHA-256 digest of `bytes`, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in digest {
        text.push(char::from_digit((byte >> 4) as u32, 16).expect("hex digit"));
        text.push(char::from_digit((byte & 0xf) as u32, 16).expect("hex digit"));
    }
    text
}

/// Checks a package's digest against the signed manifest.
pub fn verify_package_hash(
    bytes: &[u8],
    manifest: &UpdateManifest,
) -> Result<(), VerificationError> {
    let digest = sha256_hex(bytes);
    if digest.eq_ignore_ascii_case(&manifest.package.sha256) {
        Ok(())
    } else {
        Err(VerificationError::HashMismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::VerificationKeyset;

    /// A fixed test keypair, so the tests are deterministic and never
    /// touch the embedded release key.
    fn test_keyset() -> (VerificationKeyset, ed25519_dalek::SigningKey) {
        let signing = ed25519_dalek::SigningKey::from_bytes(&TEST_SIGNING_KEY);
        let verifying = ed25519_dalek::VerifyingKey::from(&signing);
        (VerificationKeyset::from_keys(vec![verifying]), signing)
    }

    /// Deterministic test signing key bytes.
    const TEST_SIGNING_KEY: [u8; 32] = [0x42; 32];

    fn manifest_bytes() -> Vec<u8> {
        let manifest = UpdateManifest {
            schema: 1,
            product: "notepad".to_string(),
            channel: crate::manifest::ManifestChannel::Stable,
            version: "0.2.0".to_string(),
            date: "2026-12-23".to_string(),
            architectures: vec![crate::manifest::TARGET_ARCHITECTURE.to_string()],
            minimum_windows: "10".to_string(),
            package: crate::manifest::PackageDescription {
                package_type: "zip".to_string(),
                name: "notepad-x86_64-pc-windows-msvc.zip".to_string(),
                url: "https://github.com/notepadrust/notepadrust/releases/download/v0.2.0/notepad-x86_64-pc-windows-msvc.zip".to_string(),
                size: 4,
                sha256: sha256_hex(b"pkg!"),
            },
            installer: None,
            notes: crate::manifest::NotesLocation {
                url: "https://github.com/notepadrust/notepadrust/releases/download/v0.2.0/release-notes.json".to_string(),
            },
            minimum_updater: None,
            mandatory: None,
        };
        serde_json::to_vec_pretty(&manifest).expect("serializes")
    }

    fn notes_bytes() -> Vec<u8> {
        let notes = ReleaseNotes {
            schema: 1,
            version: "0.2.0".to_string(),
            date: "2026-12-23".to_string(),
            title: "Notepad 0.2.0".to_string(),
            summary: "The update system.".to_string(),
            categories: Vec::new(),
            breaking_changes: Vec::new(),
            upgrade_notes: Vec::new(),
            release_url: "https://github.com/notepadrust/notepadrust/releases/tag/v0.2.0"
                .to_string(),
        };
        serde_json::to_vec_pretty(&notes).expect("serializes")
    }

    fn sign(signing: &ed25519_dalek::SigningKey, message: &[u8]) -> [u8; 64] {
        use ed25519_dalek::Signer;
        signing.sign(message).to_bytes()
    }

    #[test]
    fn verifies_a_validly_signed_manifest() {
        let (keyset, signing) = test_keyset();
        let bytes = manifest_bytes();
        let signature = sign(&signing, &bytes);
        let verified = verify_manifest(
            &bytes,
            &signature,
            &keyset,
            crate::manifest::TARGET_ARCHITECTURE,
        )
        .expect("verifies");
        assert_eq!(verified.manifest.version, "0.2.0");
        assert_eq!(verified.bytes, bytes);
    }

    #[test]
    fn rejects_a_modified_manifest() {
        let (keyset, signing) = test_keyset();
        let mut bytes = manifest_bytes();
        let signature = sign(&signing, &bytes);
        // Raise the version without re-signing.
        bytes = splice(&bytes, "0.2.0", "9.9.9");
        assert_eq!(
            verify_manifest(
                &bytes,
                &signature,
                &keyset,
                crate::manifest::TARGET_ARCHITECTURE
            ),
            Err(VerificationError::BadManifestSignature)
        );
    }

    fn splice(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        text.replacen(from, to, 1).into_bytes()
    }

    #[test]
    fn rejects_a_signed_but_invalid_manifest() {
        let (keyset, signing) = test_keyset();
        // Signed, but the URL leaves the project's release assets.
        let bytes = splice(
            &manifest_bytes(),
            "https://github.com/",
            "https://example.com/",
        );
        let signature = sign(&signing, &bytes);
        assert!(matches!(
            verify_manifest(
                &bytes,
                &signature,
                &keyset,
                crate::manifest::TARGET_ARCHITECTURE
            ),
            Err(VerificationError::Manifest(_))
        ));
    }

    #[test]
    fn rejects_a_wrong_key() {
        let (keyset, _signing) = test_keyset();
        let other = ed25519_dalek::SigningKey::from_bytes(&[0x07; 32]);
        let bytes = manifest_bytes();
        let signature = sign(&other, &bytes);
        assert_eq!(
            verify_manifest(
                &bytes,
                &signature,
                &keyset,
                crate::manifest::TARGET_ARCHITECTURE
            ),
            Err(VerificationError::BadManifestSignature)
        );
    }

    /// Key rotation: a keyset with both keys verifies a signature from
    /// either.
    #[test]
    fn rotated_keys_both_verify() {
        let signing_old = ed25519_dalek::SigningKey::from_bytes(&[0x42; 32]);
        let signing_new = ed25519_dalek::SigningKey::from_bytes(&[0x43; 32]);
        let keyset = VerificationKeyset::from_keys(vec![
            ed25519_dalek::VerifyingKey::from(&signing_old),
            ed25519_dalek::VerifyingKey::from(&signing_new),
        ]);
        let bytes = manifest_bytes();
        for signing in [&signing_old, &signing_new] {
            assert!(
                verify_manifest(
                    &bytes,
                    &sign(signing, &bytes),
                    &keyset,
                    crate::manifest::TARGET_ARCHITECTURE
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn verifies_signed_notes_and_rejects_tampered_notes() {
        let (keyset, signing) = test_keyset();
        let bytes = notes_bytes();
        let signature = sign(&signing, &bytes);
        let verified = verify_notes(&bytes, &signature, &keyset).expect("verifies");
        assert_eq!(verified.notes.parsed_version().to_string(), "0.2.0");

        let tampered = splice(&bytes, "The update system.", "Totally different.");
        assert_eq!(
            verify_notes(&tampered, &signature, &keyset),
            Err(VerificationError::BadNotesSignature)
        );
    }

    #[test]
    fn package_hash_binds_to_the_signed_manifest() {
        let (keyset, signing) = test_keyset();
        let bytes = manifest_bytes();
        let signature = sign(&signing, &bytes);
        let verified = verify_manifest(
            &bytes,
            &signature,
            &keyset,
            crate::manifest::TARGET_ARCHITECTURE,
        )
        .expect("verifies");
        assert_eq!(verify_package_hash(b"pkg!", &verified.manifest), Ok(()));
        assert_eq!(
            verify_package_hash(b"evil", &verified.manifest),
            Err(VerificationError::HashMismatch)
        );
    }

    #[test]
    fn embedded_release_keyset_rejects_foreign_signatures() {
        // A signature from a key that is not embedded must fail; this
        // catches an accidentally-empty or permissive keyset.
        let keyset = VerificationKeyset::embedded();
        let bytes = manifest_bytes();
        let other = ed25519_dalek::SigningKey::from_bytes(&[0x07; 32]);
        let signature = sign(&other, &bytes);
        assert!(!keyset.verify(&bytes, &signature));
    }

    #[test]
    fn sha256_hex_is_stable() {
        // SHA-256 of the empty string, a well-known vector.
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(sha256_hex(b"abc").len(), 64);
    }
}
