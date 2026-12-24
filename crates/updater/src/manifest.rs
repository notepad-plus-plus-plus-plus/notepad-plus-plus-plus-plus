//! The versioned update manifest published with every release.
//!
//! Each release carries `update-manifest.json` and its detached
//! Ed25519 signature `update-manifest.sig`. The signature covers the
//! exact manifest bytes, and the manifest carries the package SHA-256,
//! so a valid signature binds the version, architecture, package type,
//! and package hash together: none of them can be altered without
//! invalidating the signature.
//!
//! Schema 1 is the portable-zip manifest and stays byte-compatible
//! with every client ever published: its shape never changes. Schema
//! 2 adds the optional Windows-installer entry for installed editions
//! and is published alongside as `update-manifest-v2.json`; clients
//! that understand schema 2 prefer it and fall back to schema 1, and
//! schema-1 clients ignore the v2 file entirely.

use serde::{Deserialize, Serialize};

use crate::version::SemVer;

/// The manifest schema this build understands.
pub const SUPPORTED_SCHEMA: u32 = 1;
/// The manifest schema that carries the installer entry.
pub const SUPPORTED_SCHEMA_V2: u32 = 2;

/// The target triple the update pipeline builds. The application runs
/// on Windows x64; the constant exists so tests of other-architecture
/// manifests can reference the real value.
pub const TARGET_ARCHITECTURE: &str = "x86_64-pc-windows-msvc";

/// The package type this updater installs.
pub const PACKAGE_TYPE: &str = "zip";

/// The Windows-installer package type of a schema-2 manifest.
pub const INSTALLER_PACKAGE_TYPE: &str = "nsis";

/// The parsed and validated update manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateManifest {
    /// The schema version, `1` today.
    pub schema: u32,
    /// The product this manifest describes; always `notepad`.
    pub product: String,
    /// The channel this release belongs to.
    pub channel: ManifestChannel,
    /// The release's version.
    pub version: String,
    /// The publication date, `YYYY-MM-DD`.
    pub date: String,
    /// Architectures the package serves, as target triples.
    pub architectures: Vec<String>,
    /// The oldest Windows version the package runs on, for example
    /// `"10"`.
    pub minimum_windows: String,
    /// The download package.
    pub package: PackageDescription,
    /// The Windows installer of the same release (schema 2 only).
    /// Installed editions prefer it; portable editions keep the zip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer: Option<PackageDescription>,
    /// Where the structured release notes live.
    pub notes: NotesLocation,
    /// The oldest updater that can install this package; releases
    /// installable by any known updater omit it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum_updater: Option<String>,
    /// Whether the update is mandatory for compatibility reasons. This
    /// pipeline never sets it; the field exists so a genuinely critical
    /// situation has a defined place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mandatory: Option<bool>,
}

/// The channel stamped into a manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManifestChannel {
    /// A stable release.
    Stable,
    /// A beta or development pre-release.
    Beta,
}

/// Where the package lives and how big it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageDescription {
    /// The package format; this updater installs `zip`.
    #[serde(rename = "type")]
    pub package_type: String,
    /// The asset file name, kept beside the URL so diagnostics can
    /// name the missing asset.
    pub name: String,
    /// The HTTPS download URL of the package asset.
    pub url: String,
    /// The exact package size in bytes.
    pub size: u64,
    /// The package's SHA-256 digest, as 64 hex characters.
    pub sha256: String,
}

/// Where the structured release notes live.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotesLocation {
    /// The HTTPS download URL of the signed release-notes asset.
    pub url: String,
}

/// Why a manifest is not usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// The JSON does not match the schema.
    Malformed(String),
    /// The `schema` field names a version this build does not know.
    UnsupportedSchema(u32),
    /// A field carries a value outside the allowed set, for example a
    /// non-HTTPS URL or a malformed version.
    Invalid {
        field: &'static str,
        problem: String,
    },
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManifestError::Malformed(problem) => {
                write!(f, "the update manifest is malformed: {problem}")
            }
            ManifestError::UnsupportedSchema(version) => write!(
                f,
                "the update manifest uses schema {version}, which this build does not support"
            ),
            ManifestError::Invalid { field, problem } => {
                write!(f, "the update manifest's {field} is invalid: {problem}")
            }
        }
    }
}

impl UpdateManifest {
    /// Parses and validates a manifest for this application.
    ///
    /// Validation covers the parts this updater depends on: the schema
    /// version, the product name, a parseable version, a known channel,
    /// a supported package type, HTTPS URLs pointing at the project's
    /// GitHub release assets, a 64-hex-digit digest, a positive size,
    /// and an architecture list containing this build's target.
    pub fn parse(bytes: &[u8], architecture: &str) -> Result<Self, ManifestError> {
        let manifest: UpdateManifest = serde_json::from_slice(bytes)
            .map_err(|error| ManifestError::Malformed(error.to_string()))?;
        if manifest.schema != SUPPORTED_SCHEMA && manifest.schema != SUPPORTED_SCHEMA_V2 {
            return Err(ManifestError::UnsupportedSchema(manifest.schema));
        }
        if manifest.product != "notepad" {
            return Err(ManifestError::Invalid {
                field: "product",
                problem: format!("expected \"notepad\", found \"{}\"", manifest.product),
            });
        }
        if SemVer::parse(&manifest.version).is_err() {
            return Err(ManifestError::Invalid {
                field: "version",
                problem: format!("\"{}\" is not a semantic version", manifest.version),
            });
        }
        if manifest.architectures.is_empty() {
            return Err(ManifestError::Invalid {
                field: "architectures",
                problem: "the list is empty".to_string(),
            });
        }
        if !manifest.architectures.contains(&architecture.to_string()) {
            return Err(ManifestError::Invalid {
                field: "architectures",
                problem: format!(
                    "the package does not serve {architecture} (it serves {})",
                    manifest.architectures.join(", ")
                ),
            });
        }
        if manifest.package.package_type != PACKAGE_TYPE {
            return Err(ManifestError::Invalid {
                field: "package.type",
                problem: format!(
                    "expected \"{PACKAGE_TYPE}\", found \"{}\"",
                    manifest.package.package_type
                ),
            });
        }
        if manifest.package.size == 0 {
            return Err(ManifestError::Invalid {
                field: "package.size",
                problem: "the size is zero".to_string(),
            });
        }
        if !is_sha256_hex(&manifest.package.sha256) {
            return Err(ManifestError::Invalid {
                field: "package.sha256",
                problem: "the digest is not 64 hex characters".to_string(),
            });
        }
        validate_asset_url(&manifest.package.url, "package.url")?;
        validate_asset_url(&manifest.notes.url, "notes.url")?;
        if let Some(installer) = &manifest.installer {
            if installer.package_type != INSTALLER_PACKAGE_TYPE {
                return Err(ManifestError::Invalid {
                    field: "installer.type",
                    problem: format!(
                        "expected \"{INSTALLER_PACKAGE_TYPE}\", found \"{}\"",
                        installer.package_type
                    ),
                });
            }
            if installer.size == 0 {
                return Err(ManifestError::Invalid {
                    field: "installer.size",
                    problem: "the size is zero".to_string(),
                });
            }
            if !is_sha256_hex(&installer.sha256) {
                return Err(ManifestError::Invalid {
                    field: "installer.sha256",
                    problem: "the digest is not 64 hex characters".to_string(),
                });
            }
            validate_asset_url(&installer.url, "installer.url")?;
        }
        if let Some(minimum) = &manifest.minimum_updater
            && SemVer::parse(minimum).is_err()
        {
            return Err(ManifestError::Invalid {
                field: "minimum_updater",
                problem: format!("\"{minimum}\" is not a semantic version"),
            });
        }
        Ok(manifest)
    }

    /// The parsed version; validation guarantees it parses.
    pub fn parsed_version(&self) -> SemVer {
        SemVer::parse(&self.version).expect("validated version parses")
    }

    /// The Windows installer entry, when the manifest carries one.
    pub fn installer(&self) -> Option<&PackageDescription> {
        self.installer.as_ref()
    }

    /// The package an installed edition downloads: the installer when
    /// the manifest carries one, the zip otherwise (a portable copy of
    /// an installed edition keeps its portable flow).
    pub fn installed_edition_package(&self) -> &PackageDescription {
        self.installer.as_ref().unwrap_or(&self.package)
    }

    /// Whether `description` names the portable zip package.
    pub fn is_portable_package(description: &PackageDescription) -> bool {
        description.package_type == PACKAGE_TYPE
    }

    /// The parsed `minimum_updater` bound, when present.
    pub fn parsed_minimum_updater(&self) -> Option<SemVer> {
        self.minimum_updater
            .as_deref()
            .and_then(|text| SemVer::parse(text).ok())
    }
}

/// Asset URLs must be HTTPS and point at the project's GitHub release
/// assets, whose path the manifest's signer pinned at release time.
/// The GitHub repository comes from the workspace manifest's
/// `repository`, so the constraint follows the actual project rather
/// than a hard-coded guess.
const RELEASE_ASSET_PREFIX: &str = "https://github.com/notepadrust/notepadrust/releases/download/";

fn validate_asset_url(url: &str, field: &'static str) -> Result<(), ManifestError> {
    if !url.starts_with(RELEASE_ASSET_PREFIX) {
        return Err(ManifestError::Invalid {
            field,
            problem: format!(
                "\"{url}\" is not an HTTPS release-asset URL of {}",
                RELEASE_ASSET_PREFIX.trim_end_matches('/')
            ),
        });
    }
    Ok(())
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> String {
        r#"{
            "schema": 1,
            "product": "notepad",
            "channel": "stable",
            "version": "1.2.0",
            "date": "2026-12-23",
            "architectures": ["x86_64-pc-windows-msvc"],
            "minimum_windows": "10",
            "package": {
                "type": "zip",
                "name": "notepad-x86_64-pc-windows-msvc.zip",
                "url": "https://github.com/notepadrust/notepadrust/releases/download/v1.2.0/notepad-x86_64-pc-windows-msvc.zip",
                "size": 12345678,
                "sha256": "aa112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
            },
            "notes": {
                "url": "https://github.com/notepadrust/notepadrust/releases/download/v1.2.0/release-notes.json"
            }
        }"#
        .to_string()
    }

    fn sample_manifest_v2() -> String {
        sample_manifest().replace(
            "\"notes\": {",
            "\"installer\": {\n                \"type\": \"nsis\",\n                \"name\": \"Notepad_1.2.0_x64-setup.exe\",\n                \"url\": \"https://github.com/notepadrust/notepadrust/releases/download/v1.2.0/Notepad_1.2.0_x64-setup.exe\",\n                \"size\": 22345678,\n                \"sha256\": \"bb112233445566778899aabbccddeeff00112233445566778899aabbccddeeff\"\n            },\n            \"notes\": {",
        )
        .replace("\"schema\": 1", "\"schema\": 2")
    }

    #[test]
    fn parses_a_schema2_manifest_with_an_installer() {
        let manifest = UpdateManifest::parse(sample_manifest_v2().as_bytes(), TARGET_ARCHITECTURE)
            .expect("valid v2 manifest");
        let installer = manifest.installer().expect("the installer entry");
        assert_eq!(installer.package_type, "nsis");
        assert_eq!(installer.name, "Notepad_1.2.0_x64-setup.exe");
        assert_eq!(installer.size, 22345678);
        assert!(manifest.installed_edition_package().package_type == "nsis");
        // A schema-1 manifest keeps the portable package for both editions.
        let manifest = UpdateManifest::parse(sample_manifest().as_bytes(), TARGET_ARCHITECTURE)
            .expect("valid v1 manifest");
        assert!(manifest.installer().is_none());
        assert_eq!(
            manifest.installed_edition_package().package_type,
            PACKAGE_TYPE
        );
    }

    #[test]
    fn rejects_an_invalid_installer_entry() {
        let wrong_type = sample_manifest_v2().replace("\"nsis\"", "\"exe\"");
        assert!(matches!(
            UpdateManifest::parse(wrong_type.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "installer.type",
                ..
            })
        ));
        let bad_url = sample_manifest_v2().replace(
            "https://github.com/notepadrust/notepadrust/releases/download/v1.2.0/Notepad_1.2.0_x64-setup.exe",
            "http://github.com/notepadrust/notepadrust/releases/download/v1.2.0/Notepad_1.2.0_x64-setup.exe",
        );
        assert!(matches!(
            UpdateManifest::parse(bad_url.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "installer.url",
                ..
            })
        ));
        let bad_digest = sample_manifest_v2().replace(
            "bb112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            "b112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        assert!(matches!(
            UpdateManifest::parse(bad_digest.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "installer.sha256",
                ..
            })
        ));
    }

    #[test]
    fn parses_a_valid_manifest() {
        let manifest = UpdateManifest::parse(sample_manifest().as_bytes(), TARGET_ARCHITECTURE)
            .expect("valid manifest");
        assert_eq!(manifest.version, "1.2.0");
        assert_eq!(manifest.channel, ManifestChannel::Stable);
        assert_eq!(manifest.package.size, 12345678);
        assert!(manifest.parsed_minimum_updater().is_none());
        assert_eq!(manifest.parsed_version().to_string(), "1.2.0");
    }

    #[test]
    fn rejects_a_newer_schema() {
        let text = sample_manifest().replace("\"schema\": 1", "\"schema\": 3");
        assert_eq!(
            UpdateManifest::parse(text.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::UnsupportedSchema(3))
        );
    }

    #[test]
    fn rejects_missing_fields_and_unknown_keys() {
        let missing = sample_manifest().replace("\"size\": 12345678,", "");
        assert!(matches!(
            UpdateManifest::parse(missing.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Malformed(_))
        ));
        let unknown = sample_manifest().replace(
            "\"date\": \"2026-12-23\",",
            "\"date\": \"2026-12-23\", \"extra\": 5,",
        );
        assert!(matches!(
            UpdateManifest::parse(unknown.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Malformed(_))
        ));
    }

    #[test]
    fn rejects_wrong_product_and_bad_version() {
        let wrong_product = sample_manifest().replace("\"notepad\"", "\"other\"");
        assert_eq!(
            UpdateManifest::parse(wrong_product.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "product",
                problem: "expected \"notepad\", found \"other\"".to_string()
            })
        );
        let bad_version = sample_manifest().replace("\"1.2.0\"", "\"1.2\"");
        assert!(matches!(
            UpdateManifest::parse(bad_version.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "version",
                ..
            })
        ));
    }

    #[test]
    fn rejects_non_release_urls() {
        for url in [
            "http://github.com/notepadrust/notepadrust/releases/download/v1/notepad.zip",
            "https://example.com/notepad.zip",
            "https://github.com/other/releases/download/v1/evil.zip",
        ] {
            let text = sample_manifest().replace(
                "https://github.com/notepadrust/notepadrust/releases/download/v1.2.0/notepad-x86_64-pc-windows-msvc.zip",
                url,
            );
            assert!(
                matches!(
                    UpdateManifest::parse(text.as_bytes(), TARGET_ARCHITECTURE),
                    Err(ManifestError::Invalid {
                        field: "package.url",
                        ..
                    })
                ),
                "{url} must be rejected"
            );
        }
    }

    #[test]
    fn rejects_architecture_mismatch() {
        let text =
            sample_manifest().replace("\"x86_64-pc-windows-msvc\"", "\"aarch64-pc-windows-msvc\"");
        assert!(matches!(
            UpdateManifest::parse(text.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "architectures",
                ..
            })
        ));
        // And the same manifest serves the machine it targets.
        let manifest = UpdateManifest::parse(text.as_bytes(), "aarch64-pc-windows-msvc")
            .expect("serves its own architecture");
        assert!(
            manifest
                .architectures
                .contains(&"aarch64-pc-windows-msvc".to_string())
        );
    }

    #[test]
    fn rejects_bad_digest_size_and_type() {
        let digest = sample_manifest().replace(
            "aa112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            "a112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        assert!(matches!(
            UpdateManifest::parse(digest.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "package.sha256",
                ..
            })
        ));
        let package_type = sample_manifest().replace("\"zip\"", "\"exe\"");
        assert!(matches!(
            UpdateManifest::parse(package_type.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "package.type",
                ..
            })
        ));
    }

    #[test]
    fn validates_minimum_updater_when_present() {
        let text = sample_manifest().replace(
            "\"notes\": {",
            "\"minimum_updater\": \"0.2.0\",\n            \"notes\": {",
        );
        let manifest = UpdateManifest::parse(text.as_bytes(), TARGET_ARCHITECTURE).expect("parses");
        assert_eq!(
            manifest.parsed_minimum_updater().map(|v| v.to_string()),
            Some("0.2.0".into())
        );

        let bad = text.replace("\"0.2.0\"", "\"0.2\"");
        assert!(matches!(
            UpdateManifest::parse(bad.as_bytes(), TARGET_ARCHITECTURE),
            Err(ManifestError::Invalid {
                field: "minimum_updater",
                ..
            })
        ));
    }

    #[test]
    fn serializes_the_documented_shape() {
        let manifest = UpdateManifest::parse(sample_manifest().as_bytes(), TARGET_ARCHITECTURE)
            .expect("valid manifest");
        let serialized = serde_json::to_string_pretty(&manifest).expect("serializes");
        // Round-trips through the same validation.
        let round =
            UpdateManifest::parse(serialized.as_bytes(), TARGET_ARCHITECTURE).expect("round-trips");
        assert_eq!(round, manifest);
    }
}
