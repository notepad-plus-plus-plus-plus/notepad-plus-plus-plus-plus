//! Discovering updates from GitHub Releases.
//!
//! The release pipeline publishes a signed manifest as a release
//! asset; this module reads GitHub's official REST API — never
//! scraped HTML — to find releases and their assets, then fetches the
//! manifest, notes, and package from the release's own asset URLs.
//!
//! The repository is derived from the workspace manifest's
//! `repository`, which is the project's actual GitHub home, so the
//! application never guesses a repository name.
//!
//! Rate limits, HTTP errors, missing assets, malformed responses,
//! withdrawn releases, and network interruptions all surface as
//! structured [`SourceError`] values the caller can report or retry.

use std::io::Read;

use serde::Deserialize;

use crate::download::fetch_small;
use crate::keys::{VerificationKeyset, decode_signature};
use crate::verify::{VerifiedManifest, VerifiedNotes, verify_manifest, verify_notes};
use crate::version::{BuildIdentity, Channel};

/// The GitHub repository releases are published to, in `owner/repo`
/// form, derived from the workspace's recorded repository URL.
pub const REPOSITORY_SLUG: &str = "notepadrust/notepadrust";

/// The GitHub REST API base.
const API_BASE: &str = "https://api.github.com";

/// The user agent the GitHub API requires.
const USER_AGENT: &str = concat!("notepad-updater/", env!("CARGO_PKG_VERSION"));

/// The release asset names the pipeline publishes.
pub const MANIFEST_ASSET: &str = "update-manifest.json";
/// The manifest's detached signature asset.
pub const MANIFEST_SIGNATURE_ASSET: &str = "update-manifest.sig";
/// The schema-2 manifest asset (carries the Windows-installer entry).
pub const MANIFEST_V2_ASSET: &str = "update-manifest-v2.json";
/// The schema-2 manifest's detached signature asset.
pub const MANIFEST_V2_SIGNATURE_ASSET: &str = "update-manifest-v2.sig";
/// The structured release-notes asset.
pub const NOTES_ASSET: &str = "release-notes.json";
/// The notes' detached signature asset.
pub const NOTES_SIGNATURE_ASSET: &str = "release-notes.sig";

/// The largest API response accepted (a releases page is a few
/// hundred kilobytes at most).
const API_LIMIT: u64 = 4 * 1024 * 1024;

/// The largest accepted manifest or notes document.
const DOCUMENT_LIMIT: u64 = 1024 * 1024;

/// How many releases one discovery pass inspects.
pub const RELEASE_PAGE: usize = 30;

/// Why update discovery failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// The API call failed: rate limit, HTTP error, timeout, or no
    /// network.
    Api { status: u16, problem: String },
    /// The API answered with a body this code cannot parse.
    Malformed(String),
    /// The release exists but its manifest asset is missing.
    MissingAsset { tag: String, asset: &'static str },
    /// The manifest or its signature is invalid.
    Verification(crate::verify::VerificationError),
    /// The manifest names a minimum updater version this build does
    /// not satisfy.
    UpdaterTooOld { required: String },
}

impl std::fmt::Display for SourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SourceError::Api { status, problem } => {
                if *status == 403 || *status == 429 {
                    write!(
                        f,
                        "GitHub rate-limited the update check ({status}); trying again later"
                    )
                } else {
                    write!(f, "GitHub answered {status}: {problem}")
                }
            }
            SourceError::Malformed(problem) => {
                write!(f, "GitHub answered with a malformed response: {problem}")
            }
            SourceError::MissingAsset { tag, asset } => {
                write!(f, "release {tag} does not carry the {asset} asset")
            }
            SourceError::Verification(error) => write!(f, "{error}"),
            SourceError::UpdaterTooOld { required } => write!(
                f,
                "this build's updater is too old: the release requires {required}"
            ),
        }
    }
}

impl std::error::Error for SourceError {}

/// A release the API reported, reduced to what discovery needs.
#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseEntry {
    /// The release tag, like `v1.2.0`.
    pub tag_name: String,
    /// The release's assets.
    pub assets: Vec<AssetEntry>,
}

/// One asset of a release.
#[derive(Debug, Clone, Deserialize)]
pub struct AssetEntry {
    /// The asset's file name.
    pub name: String,
    /// The browser download URL, which works without authentication
    /// for public repositories.
    #[serde(rename = "browser_download_url")]
    pub browser_download_url: String,
}

/// A complete, verified update candidate: the manifest plus the
/// release notes of every release between the installed version and
/// the target, newest first.
#[derive(Debug, Clone)]
pub struct UpdateCandidate {
    /// The verified manifest of the target release.
    pub manifest: VerifiedManifest,
    /// The verified release notes of each release in the update
    /// range, newest first. Releases whose notes were missing or
    /// failed verification are simply absent: the dialog shows the
    /// GitHub link for those.
    pub notes: Vec<VerifiedNotes>,
}

/// Where release information comes from. The production
/// implementation reads GitHub; tests provide their own.
pub trait ReleaseSource {
    /// Lists releases the channel could consider, newest first, along
    /// with each release's asset URLs.
    fn list_releases(&mut self) -> Result<Vec<ReleaseEntry>, SourceError>;

    /// Fetches a release asset's bytes.
    fn fetch_asset(&mut self, entry: &ReleaseEntry, asset: &str) -> Result<Vec<u8>, SourceError>;
}

/// The production GitHub source.
pub struct GitHubSource {
    api_base: String,
    api_token: Option<String>,
}

impl GitHubSource {
    /// A source reading the public repository without authentication.
    pub fn public() -> Self {
        GitHubSource {
            api_base: API_BASE.to_string(),
            api_token: None,
        }
    }

    /// Sets an optional GitHub API token, for callers that have one.
    pub fn with_token(mut self, token: Option<String>) -> Self {
        self.api_token = token;
        self
    }

    fn api_get(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        let url = format!("{}{path}", self.api_base);
        let agent = ureq::AgentBuilder::new().build();
        let mut request = agent
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "application/vnd.github+json")
            .timeout(std::time::Duration::from_secs(60));
        if let Some(token) = &self.api_token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let response = request.call().map_err(|error| {
            // ureq folds HTTP statuses into Error::Status(code, _).
            if let ureq::Error::Status(status, _) = &error {
                SourceError::Api {
                    status: *status,
                    problem: error.to_string(),
                }
            } else {
                SourceError::Api {
                    status: 0,
                    problem: error.to_string(),
                }
            }
        })?;
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(API_LIMIT)
            .read_to_end(&mut bytes)
            .map_err(|problem| SourceError::Api {
                status: 0,
                problem: problem.to_string(),
            })?;
        Ok(bytes)
    }
}
impl Default for GitHubSource {
    fn default() -> Self {
        GitHubSource::public()
    }
}

impl ReleaseSource for GitHubSource {
    fn list_releases(&mut self) -> Result<Vec<ReleaseEntry>, SourceError> {
        let bytes = self.api_get(&format!(
            "/repos/{REPOSITORY_SLUG}/releases?per_page={RELEASE_PAGE}"
        ))?;
        let releases: Vec<ReleaseEntry> = serde_json::from_slice(&bytes)
            .map_err(|error| SourceError::Malformed(error.to_string()))?;
        Ok(releases)
    }

    fn fetch_asset(&mut self, entry: &ReleaseEntry, asset: &str) -> Result<Vec<u8>, SourceError> {
        let asset_url = entry
            .assets
            .iter()
            .find(|candidate| candidate.name == asset)
            .map(|candidate| candidate.browser_download_url.clone())
            .ok_or_else(|| SourceError::MissingAsset {
                tag: entry.tag_name.clone(),
                asset: match asset {
                    MANIFEST_ASSET | MANIFEST_V2_ASSET => "update-manifest",
                    MANIFEST_SIGNATURE_ASSET | MANIFEST_V2_SIGNATURE_ASSET => {
                        "update-manifest signature"
                    }
                    NOTES_ASSET => "release-notes",
                    NOTES_SIGNATURE_ASSET => "release-notes signature",
                    _ => "release",
                },
            })?;
        fetch_small(&asset_url, DOCUMENT_LIMIT).map_err(|error| SourceError::Api {
            status: 0,
            problem: error.to_string(),
        })
    }
}

/// Finds the best eligible update for `identity` on `channel`, or
/// `None` when the installed version is current.
///
/// Discovery walks the release list newest first, verifies each
/// candidate's manifest and signature, and stops at the first
/// eligible one. The returned candidate carries the notes of every
/// release between the installed version and the target, newest
/// first, so the dialog can show what changed across the whole
/// update.
pub fn find_update(
    source: &mut dyn ReleaseSource,
    identity: &BuildIdentity,
    channel: Channel,
    architecture: &str,
    keyset: &VerificationKeyset,
) -> Result<Option<UpdateCandidate>, SourceError> {
    let releases = source.list_releases()?;
    let mut target: Option<(ReleaseEntry, VerifiedManifest)> = None;
    for entry in &releases {
        let Some(manifest) = verify_release_manifest(source, entry, architecture, keyset)? else {
            continue;
        };
        if !channel.accepts(&manifest.manifest.parsed_version(), &identity.version) {
            // Older (or channel-ineligible) releases are skipped, not
            // errors: they simply do not apply to this installation.
            continue;
        }
        if let Some(required) = manifest.manifest.parsed_minimum_updater()
            && required
                > crate::version::SemVer::parse(env!("CARGO_PKG_VERSION"))
                    .expect("updater version parses")
        {
            return Err(SourceError::UpdaterTooOld {
                required: required.to_string(),
            });
        }
        target = Some((entry.clone(), manifest));
        break;
    }
    let Some((entry, manifest)) = target else {
        return Ok(None);
    };

    // Gather the notes of every release in the update range: all
    // releases with a parseable, channel-eligible version strictly
    // newer than the installed one, newest first.
    let mut notes = Vec::new();
    for release in &releases {
        let release_version = tag_version(&release.tag_name);
        let Some(version) = release_version else {
            continue;
        };
        if version <= identity.version || version > manifest.manifest.parsed_version() {
            continue;
        }
        if let Some(verified) = fetch_verified_notes(source, release, keyset) {
            notes.push(verified);
        }
    }
    // The target's own notes lead the list.
    if let Some(verified) = fetch_verified_notes(source, &entry, keyset)
        && !notes
            .iter()
            .any(|existing| existing.notes.version == verified.notes.version)
    {
        notes.insert(0, verified);
    }
    notes.sort_by(|left, right| {
        right
            .notes
            .parsed_version()
            .cmp(&left.notes.parsed_version())
    });
    notes.dedup_by(|left, right| left.notes.version == right.notes.version);

    Ok(Some(UpdateCandidate { manifest, notes }))
}

/// Verifies one release's manifest and signature, or `None` when the
/// release carries no usable update (no manifest asset, wrong
/// product, or a failed signature — the release is simply skipped).
fn verify_release_manifest(
    source: &mut dyn ReleaseSource,
    entry: &ReleaseEntry,
    architecture: &str,
    keyset: &VerificationKeyset,
) -> Result<Option<VerifiedManifest>, SourceError> {
    // The schema-2 manifest is preferred: installed editions read the
    // installer entry from it. A release without the v2 assets — or
    // one whose v2 pair fails verification — falls back to the
    // schema-1 manifest, which every client ever published reads.
    if let Some(verified) = fetch_verified_manifest(
        source,
        entry,
        MANIFEST_V2_ASSET,
        MANIFEST_V2_SIGNATURE_ASSET,
        architecture,
        keyset,
    )? {
        return Ok(Some(verified));
    }
    fetch_verified_manifest(
        source,
        entry,
        MANIFEST_ASSET,
        MANIFEST_SIGNATURE_ASSET,
        architecture,
        keyset,
    )
}

/// Fetches one manifest pair and verifies it; `Ok(None)` when the
/// assets are missing (a release that predates them) or the pair
/// fails verification.
fn fetch_verified_manifest(
    source: &mut dyn ReleaseSource,
    entry: &ReleaseEntry,
    manifest_asset: &str,
    signature_asset: &str,
    architecture: &str,
    keyset: &VerificationKeyset,
) -> Result<Option<VerifiedManifest>, SourceError> {
    let manifest_bytes = match source.fetch_asset(entry, manifest_asset) {
        Ok(bytes) => bytes,
        Err(SourceError::MissingAsset { .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    let signature_bytes = match source.fetch_asset(entry, signature_asset) {
        Ok(bytes) => bytes,
        Err(SourceError::MissingAsset { .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    let Ok(signature) = decode_signature(String::from_utf8_lossy(&signature_bytes).trim()) else {
        return Ok(None);
    };
    match verify_manifest(&manifest_bytes, &signature, keyset, architecture) {
        Ok(verified) => Ok(Some(verified)),
        Err(_) => Ok(None),
    }
}

/// Fetches and verifies one release's notes; `None` when they are
/// missing or fail verification, so the rest of the update can still
/// proceed.
fn fetch_verified_notes(
    source: &mut dyn ReleaseSource,
    entry: &ReleaseEntry,
    keyset: &VerificationKeyset,
) -> Option<VerifiedNotes> {
    let notes_bytes = source.fetch_asset(entry, NOTES_ASSET).ok()?;
    let signature_bytes = source.fetch_asset(entry, NOTES_SIGNATURE_ASSET).ok()?;
    let signature = decode_signature(String::from_utf8_lossy(&signature_bytes).trim()).ok()?;
    verify_notes(&notes_bytes, &signature, keyset).ok()
}

/// Parses the version out of a `v1.2.0` tag; `None` when the tag is
/// not a version tag.
pub fn tag_version(tag: &str) -> Option<crate::version::SemVer> {
    crate::version::SemVer::parse(tag.strip_prefix('v')?).ok()
}

/// Serves GitHub-shaped API responses for tests, so no test touches
/// the network.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::manifest::UpdateManifest;
    use std::collections::BTreeMap;

    /// A scripted source: releases with in-memory assets.
    pub struct ScriptedSource {
        /// The releases to report, newest first.
        pub releases: Vec<ReleaseEntry>,
        /// Assets by `tag/name`.
        pub assets: std::collections::BTreeMap<(String, String), Vec<u8>>,
    }

    impl ScriptedSource {
        /// An empty source: no releases at all.
        pub fn empty() -> Self {
            ScriptedSource {
                releases: Vec::new(),
                assets: BTreeMap::new(),
            }
        }

        /// Adds a release with the given asset bytes.
        pub fn release(
            mut self,
            tag: &str,
            manifest: &UpdateManifest,
            manifest_signature: [u8; 64],
        ) -> Self {
            let manifest_bytes = serde_json::to_vec_pretty(manifest).expect("serializes");
            let mut assets = Vec::new();
            for (name, bytes) in [
                (MANIFEST_ASSET.to_string(), manifest_bytes),
                (
                    MANIFEST_SIGNATURE_ASSET.to_string(),
                    signature_hex(&manifest_signature).into_bytes(),
                ),
            ] {
                self.assets
                    .insert((tag.to_string(), name.clone()), bytes.clone());
                assets.push(AssetEntry {
                    name: name.clone(),
                    browser_download_url: format!("https://example.test/{tag}/{name}"),
                });
            }
            self.releases.push(ReleaseEntry {
                tag_name: tag.to_string(),
                assets,
            });
            self
        }

        /// Adds an asset to the release with this tag.
        pub fn asset(mut self, tag: &str, name: &str, bytes: Vec<u8>) -> Self {
            self.releases
                .iter_mut()
                .find(|release| release.tag_name == tag)
                .expect("release exists")
                .assets
                .push(AssetEntry {
                    name: name.to_string(),
                    browser_download_url: format!("https://example.test/{tag}/{name}"),
                });
            self.assets
                .insert((tag.to_string(), name.to_string()), bytes);
            self
        }
    }

    fn signature_hex(signature: &[u8; 64]) -> String {
        crate::keys::encode_signature(signature)
    }

    impl ReleaseSource for ScriptedSource {
        fn list_releases(&mut self) -> Result<Vec<ReleaseEntry>, SourceError> {
            Ok(self.releases.clone())
        }

        fn fetch_asset(
            &mut self,
            entry: &ReleaseEntry,
            asset: &str,
        ) -> Result<Vec<u8>, SourceError> {
            self.assets
                .get(&(entry.tag_name.clone(), asset.to_string()))
                .cloned()
                .ok_or_else(|| SourceError::MissingAsset {
                    tag: entry.tag_name.clone(),
                    asset: "release",
                })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ManifestChannel, NotesLocation, PackageDescription, UpdateManifest};
    use crate::notes::ReleaseNotes;
    use crate::version::SemVer;
    use testing::ScriptedSource;

    fn signing_key() -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[0x42; 32])
    }

    fn keyset() -> VerificationKeyset {
        VerificationKeyset::from_keys(vec![ed25519_dalek::VerifyingKey::from(&signing_key())])
    }

    fn manifest_for(version: &str, channel: ManifestChannel) -> UpdateManifest {
        UpdateManifest {
            schema: 1,
            product: "notepad".to_string(),
            channel,
            version: version.to_string(),
            date: "2026-12-23".to_string(),
            architectures: vec![crate::manifest::TARGET_ARCHITECTURE.to_string()],
            minimum_windows: "10".to_string(),
            package: PackageDescription {
                package_type: "zip".to_string(),
                name: format!("notepad-{version}.zip"),
                url: format!(
                    "https://github.com/notepadrust/notepadrust/releases/download/v{version}/notepad-x86_64-pc-windows-msvc.zip"
                ),
                size: 10,
                sha256: crate::verify::sha256_hex(b"0123456789"),
            },
            installer: None,
            notes: NotesLocation {
                url: format!(
                    "https://github.com/notepadrust/notepadrust/releases/download/v{version}/release-notes.json"
                ),
            },
            minimum_updater: None,
            mandatory: None,
        }
    }

    fn sign(signing: &ed25519_dalek::SigningKey, message: &[u8]) -> [u8; 64] {
        use ed25519_dalek::Signer;
        signing.sign(message).to_bytes()
    }

    fn signed_source(
        manifests: &[(&str, ManifestChannel)],
        extra_notes: &[&str],
    ) -> ScriptedSource {
        let signing = signing_key();
        let mut source = ScriptedSource::empty();
        for (version, channel) in manifests {
            let manifest = manifest_for(version, *channel);
            let bytes = serde_json::to_vec_pretty(&manifest).expect("serializes");
            let signature = sign(&signing, &bytes);
            source = source.release(&format!("v{version}"), &manifest, signature);
        }
        for version in extra_notes {
            let notes = ReleaseNotes {
                schema: 1,
                version: version.to_string(),
                ..ReleaseNotes::default()
            };
            let bytes = serde_json::to_vec_pretty(&notes).expect("serializes");
            let signature = sign(&signing, &bytes);
            let tag = format!("v{version}");
            source = source.asset(&tag, NOTES_ASSET, bytes).asset(
                &tag,
                NOTES_SIGNATURE_ASSET,
                crate::keys::encode_signature(&signature).into_bytes(),
            );
        }
        source
    }

    fn identity(version: &str) -> BuildIdentity {
        BuildIdentity {
            version: SemVer::parse(version).expect("parses"),
            kind: crate::version::BuildKind::Official,
        }
    }

    #[test]
    fn no_releases_means_up_to_date() {
        let mut source = ScriptedSource::empty();
        let found = find_update(
            &mut source,
            &identity("0.1.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("no error");
        assert!(found.is_none());
    }

    #[test]
    fn stable_channel_finds_a_newer_stable_release() {
        let mut source = signed_source(&[("1.1.0", ManifestChannel::Stable)], &["1.1.0"]);
        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        let candidate = found.expect("an update");
        assert_eq!(candidate.manifest.manifest.version, "1.1.0");
        assert_eq!(candidate.notes.len(), 1);
        assert_eq!(candidate.notes[0].notes.version, "1.1.0");
    }

    #[test]
    fn stable_channel_ignores_pre_releases() {
        let mut source = signed_source(&[("1.1.0-beta.1", ManifestChannel::Beta)], &[]);
        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        assert!(found.is_none(), "the pre-release is not eligible");
    }

    #[test]
    fn beta_channel_finds_a_pre_release() {
        let mut source = signed_source(
            &[("1.1.0-beta.1", ManifestChannel::Beta)],
            &["1.1.0-beta.1"],
        );
        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Beta,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        let candidate = found.expect("an update");
        assert_eq!(candidate.manifest.manifest.version, "1.1.0-beta.1");
    }

    #[test]
    fn nothing_newer_means_up_to_date() {
        let mut source = signed_source(&[("1.0.0", ManifestChannel::Stable)], &[]);
        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        assert!(found.is_none(), "the same version is not an update");
    }

    /// A withdrawn release — one whose manifest was deleted, or whose
    /// signature no longer verifies — is skipped, and discovery keeps
    /// walking to older releases.
    #[test]
    fn skips_releases_whose_manifest_fails_verification() {
        let signing = signing_key();
        let manifest = manifest_for("1.1.0", ManifestChannel::Stable);
        let bytes = serde_json::to_vec_pretty(&manifest).expect("serializes");
        let tampered = String::from_utf8(bytes.clone())
            .expect("utf8")
            .replace("\"1.1.0\"", "\"1.2.0\"")
            .into_bytes();
        let signature = sign(&signing, &bytes);
        let mut source = ScriptedSource::empty();
        source = source.release("v1.1.0", &manifest, signature);
        // Swap the manifest bytes for the tampered ones.
        source
            .assets
            .insert(("v1.1.0".into(), MANIFEST_ASSET.into()), tampered);
        // An older good release still applies.
        let older = manifest_for("1.0.5", ManifestChannel::Stable);
        let older_bytes = serde_json::to_vec_pretty(&older).expect("serializes");
        let older_signature = sign(&signing, &older_bytes);
        source = source.release("v1.0.5", &older, older_signature);

        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        let candidate = found.expect("the older good release");
        assert_eq!(candidate.manifest.manifest.version, "1.0.5");
    }

    #[test]
    fn gathers_notes_across_every_intervening_release() {
        // Both releases exist, newest first, each with signed notes.
        let mut source = signed_source(
            &[
                ("1.2.0", ManifestChannel::Stable),
                ("1.1.0", ManifestChannel::Stable),
            ],
            &["1.1.0", "1.2.0"],
        );

        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        let candidate = found.expect("an update");
        let versions: Vec<&str> = candidate
            .notes
            .iter()
            .map(|notes| notes.notes.version.as_str())
            .collect();
        assert_eq!(versions, vec!["1.2.0", "1.1.0"], "newest first");
    }

    #[test]
    fn missing_notes_do_not_block_the_update() {
        let mut source = signed_source(&[("1.1.0", ManifestChannel::Stable)], &[]);
        let found = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect("finds");
        let candidate = found.expect("an update");
        assert!(candidate.notes.is_empty());
    }

    #[test]
    fn rejects_releases_requiring_a_newer_updater() {
        let signing = signing_key();
        let mut manifest = manifest_for("1.1.0", ManifestChannel::Stable);
        manifest.minimum_updater = Some("999.0.0".to_string());
        let bytes = serde_json::to_vec_pretty(&manifest).expect("serializes");
        let signature = sign(&signing, &bytes);
        let source = ScriptedSource::empty().release("v1.1.0", &manifest, signature);
        let mut source = source;
        let error = find_update(
            &mut source,
            &identity("1.0.0"),
            Channel::Stable,
            crate::manifest::TARGET_ARCHITECTURE,
            &keyset(),
        )
        .expect_err("the updater is too old");
        assert!(matches!(
            error,
            SourceError::UpdaterTooOld { required } if required == "999.0.0"
        ));
    }

    #[test]
    fn tag_versions_parse() {
        assert_eq!(
            tag_version("v1.2.3").map(|version| version.to_string()),
            Some("1.2.3".to_string())
        );
        assert_eq!(
            tag_version("v1.2.3-dev.4").map(|v| v.to_string()),
            Some("1.2.3-dev.4".into())
        );
        assert!(tag_version("release-1").is_none());
        assert!(tag_version("v").is_none());
    }
}
