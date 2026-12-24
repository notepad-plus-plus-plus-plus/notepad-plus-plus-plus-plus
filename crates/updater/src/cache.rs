//! The on-disk update cache: verified manifests, notes, and packages
//! kept across restarts.
//!
//! The cache lives in a per-user application-data directory — never
//! the installation directory — and holds at most one update: the
//! manifest with its signature, the release notes with theirs, and
//! the verified package. Everything is re-verified from disk when it
//! is loaded, so a tampered cache cannot become a source of truth.
//!
//! Notes of the currently installed version are kept after an update
//! so the What's New presentation and "see what's new" work without
//! the network; anything no longer eligible is removed safely.

use std::fs;
use std::path::{Path, PathBuf};

use crate::download::{
    Cancellation, DownloadError, installer_cache_name, package_cache_name, promote,
};
use crate::github::UpdateCandidate;
use crate::keys::{VerificationKeyset, decode_signature};
use crate::manifest::{PackageDescription, UpdateManifest};
use crate::platform::Edition;
use crate::verify::{VerifiedManifest, VerifiedNotes, verify_manifest, verify_notes};
use crate::version::SemVer;

/// The cached manifest's file name.
const MANIFEST_FILE: &str = "update-manifest.json";
/// The cached manifest signature's file name.
const MANIFEST_SIGNATURE_FILE: &str = "update-manifest.sig";
/// The cached package's file-name prefix; the full name embeds the
/// version and architecture.
const NOTES_FILE: &str = "release-notes.json";
const NOTES_SIGNATURE_FILE: &str = "release-notes.sig";

/// The verified metadata of a cached candidate, with or without its
/// package.
#[derive(Debug, Clone)]
pub struct CachedCandidate {
    /// The verified manifest.
    pub manifest: VerifiedManifest,
    /// The verified release notes of the range, newest first.
    pub notes: Vec<VerifiedNotes>,
}

/// The verified cache of one update, loaded from disk.
#[derive(Debug, Clone)]
pub struct CachedUpdate {
    /// The verified manifest.
    pub manifest: VerifiedManifest,
    /// The verified release notes of the range, newest first.
    pub notes: Vec<VerifiedNotes>,
    /// The verified package file on disk, matching the edition.
    pub package: PathBuf,
    /// Which package the file is.
    pub package_kind: PackageKind,
}

/// Which artifact a cached package file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// The portable zip; the updater process swaps it in.
    Zip,
    /// The Windows installer; the application launches it.
    Installer,
}

/// The update cache rooted at a directory.
#[derive(Debug, Clone)]
pub struct UpdateCache {
    dir: PathBuf,
    architecture: String,
}

impl UpdateCache {
    /// A cache rooted at `dir` for `architecture`.
    pub fn new(dir: impl Into<PathBuf>, architecture: &str) -> Self {
        UpdateCache {
            dir: dir.into(),
            architecture: architecture.to_string(),
        }
    }

    /// The cache directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The package's expected cache path for a version.
    pub fn package_path(&self, version: &str) -> PathBuf {
        self.dir
            .join(package_cache_name(version, &self.architecture))
    }

    /// The installer's expected cache path for a version.
    pub fn installer_path(&self, version: &str) -> PathBuf {
        self.dir
            .join(installer_cache_name(version, &self.architecture))
    }

    /// The cache path of `description`'s artifact: the installer for
    /// an `nsis` package, the zip otherwise.
    fn artifact_path(&self, description: &PackageDescription, version: &str) -> PathBuf {
        if description.package_type == crate::manifest::INSTALLER_PACKAGE_TYPE {
            self.installer_path(version)
        } else {
            self.package_path(version)
        }
    }

    /// Stores a verified candidate's manifest, signature, and notes.
    ///
    /// Any previous candidate's metadata is removed first: the
    /// cache holds one update at a time.
    pub fn store_candidate(&self, candidate: &UpdateCandidate) -> Result<(), String> {
        self.clear_candidate();
        fs::create_dir_all(&self.dir).map_err(|error| error.to_string())?;
        let write = |name: &str, bytes: &[u8]| {
            fs::write(self.dir.join(name), bytes).map_err(|error| error.to_string())
        };
        write(MANIFEST_FILE, &candidate.manifest.bytes)?;
        write(
            MANIFEST_SIGNATURE_FILE,
            crate::keys::encode_signature(&candidate.manifest.signature).as_bytes(),
        )?;
        for (index, notes) in candidate.notes.iter().enumerate() {
            let suffix = if index == 0 {
                String::new()
            } else {
                format!("-{}", notes.notes.version)
            };
            write(&format!("{NOTES_FILE}{suffix}"), &notes.bytes)?;
            write(
                &format!("{NOTES_SIGNATURE_FILE}{suffix}"),
                crate::keys::encode_signature(&notes.signature).as_bytes(),
            )?;
        }
        Ok(())
    }

    /// Loads and re-verifies the cached candidate's metadata,
    /// regardless of whether the package has been downloaded.
    ///
    /// A cache whose manifest fails verification is cleared: it
    /// cannot be trusted, and a fresh check will replace it.
    pub fn load_candidate(&self, keyset: &VerificationKeyset) -> Option<CachedCandidate> {
        let manifest_bytes = fs::read(self.dir.join(MANIFEST_FILE)).ok()?;
        let signature_text = fs::read_to_string(self.dir.join(MANIFEST_SIGNATURE_FILE)).ok()?;
        let signature = decode_signature(signature_text.trim()).ok()?;
        let manifest =
            match verify_manifest(&manifest_bytes, &signature, keyset, &self.architecture) {
                Ok(verified) => verified,
                Err(_) => {
                    self.clear_all();
                    return None;
                }
            };
        let notes = self.load_notes(keyset);
        Some(CachedCandidate { manifest, notes })
    }

    /// Loads and re-verifies the cached update, when it exists, its
    /// package for `edition` is on disk, and it is still newer than
    /// `installed`. The package path returned matches the edition:
    /// the installer for an installed edition when the manifest
    /// carries one, the zip otherwise.
    pub fn load_verified(
        &self,
        installed: &SemVer,
        keyset: &VerificationKeyset,
        edition: Edition,
    ) -> Option<CachedUpdate> {
        let candidate = self.load_candidate(keyset)?;
        if candidate.manifest.manifest.parsed_version() <= *installed {
            return None;
        }
        let manifest = &candidate.manifest.manifest;
        let description = match edition {
            Edition::Installed => manifest.installed_edition_package(),
            Edition::Portable => &manifest.package,
        };
        let is_installer = !UpdateManifest::is_portable_package(description);
        let package = self.verify_cached_artifact(description, &manifest.version)?;
        Some(CachedUpdate {
            manifest: candidate.manifest,
            notes: candidate.notes,
            package,
            package_kind: if is_installer {
                PackageKind::Installer
            } else {
                PackageKind::Zip
            },
        })
    }

    /// Loads the cached notes of the installed version, so What's New
    /// works without the network.
    pub fn load_installed_notes(
        &self,
        version: &str,
        keyset: &VerificationKeyset,
    ) -> Option<VerifiedNotes> {
        // The manifest cache names the update's target; after an
        // update the target equals the installed version, so its
        // leading notes file is the installed version's notes.
        let manifest_bytes = fs::read(self.dir.join(MANIFEST_FILE)).ok()?;
        let signature_text = fs::read_to_string(self.dir.join(MANIFEST_SIGNATURE_FILE)).ok()?;
        let signature = decode_signature(signature_text.trim()).ok()?;
        let manifest =
            verify_manifest(&manifest_bytes, &signature, keyset, &self.architecture).ok()?;
        if manifest.manifest.version != version {
            return None;
        }
        let notes = fs::read(self.dir.join(NOTES_FILE)).ok()?;
        let signature_text = fs::read_to_string(self.dir.join(NOTES_SIGNATURE_FILE)).ok()?;
        let notes_signature = decode_signature(signature_text.trim()).ok()?;
        let verified = verify_notes(&notes, &notes_signature, keyset).ok()?;
        if verified.notes.version != version {
            return None;
        }
        Some(verified)
    }

    /// Verifies a package file already in the cache against the
    /// cached manifest.
    pub fn verify_cached_package(&self, manifest: &UpdateManifest) -> Option<PathBuf> {
        let package = self.package_path(&manifest.version);
        let bytes = fs::read(&package).ok()?;
        if crate::verify::verify_package_hash(&bytes, manifest).is_ok() {
            Some(package)
        } else {
            None
        }
    }

    /// Verifies the cached artifact of `description` (the installer
    /// or the zip) against the manifest-bound hash.
    fn verify_cached_artifact(
        &self,
        description: &PackageDescription,
        version: &str,
    ) -> Option<PathBuf> {
        let path = self.artifact_path(description, version);
        let bytes = fs::read(&path).ok()?;
        if crate::verify::sha256_hex(&bytes) == description.sha256 {
            Some(path)
        } else {
            None
        }
    }

    /// Downloads and caches the package `edition` prefers, reporting
    /// progress: the installer for an installed edition when the
    /// manifest carries one, the portable zip otherwise.
    pub fn download_edition_package(
        &self,
        manifest: &UpdateManifest,
        edition: Edition,
        on_progress: &dyn Fn(u64, u64),
        cancellation: &Cancellation,
    ) -> Result<(PathBuf, PackageKind), DownloadError> {
        let description = match edition {
            Edition::Installed => manifest.installed_edition_package(),
            Edition::Portable => &manifest.package,
        };
        if let Some(existing) = self.verify_cached_artifact(description, &manifest.version) {
            let kind = if UpdateManifest::is_portable_package(description) {
                PackageKind::Zip
            } else {
                PackageKind::Installer
            };
            return Ok((existing, kind));
        }
        let temp = crate::download::download_to_cache(
            &description.url,
            description.size,
            &description.sha256,
            &self.dir,
            &|progress| on_progress(progress.received, progress.total),
            cancellation,
        )?;
        let final_path = self.artifact_path(description, &manifest.version);
        promote(&temp, &final_path)?;
        let kind = if UpdateManifest::is_portable_package(description) {
            PackageKind::Zip
        } else {
            PackageKind::Installer
        };
        Ok((final_path, kind))
    }

    /// Downloads and caches a candidate's package, reporting progress.
    pub fn download_package(
        &self,
        manifest: &UpdateManifest,
        on_progress: &dyn Fn(u64, u64),
        cancellation: &Cancellation,
    ) -> Result<PathBuf, DownloadError> {
        if let Some(existing) = self.verify_cached_package(manifest) {
            return Ok(existing);
        }
        let temp = crate::download::download_to_cache(
            &manifest.package.url,
            manifest.package.size,
            &manifest.package.sha256,
            &self.dir,
            &|progress| on_progress(progress.received, progress.total),
            cancellation,
        )?;
        let final_path = self.package_path(&manifest.version);
        promote(&temp, &final_path)?;
        Ok(final_path)
    }

    /// Removes the cached candidate's metadata and package, keeping
    /// nothing.
    pub fn clear_all(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }

    /// Removes every package whose version is not still-eligible;
    /// called after a check that found nothing newer. Both artifact
    /// shapes are considered (the zip and the installer).
    pub fn purge_ineligible(&self, installed: &SemVer) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let zip_suffix = format!("-{}.zip", self.architecture);
        let installer_suffix = format!("-{}-setup.exe", self.architecture);
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let version = package_version(&name, &zip_suffix)
                .or_else(|| package_version(&name, &installer_suffix));
            if let Some(version) = version
                && version <= *installed
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn load_notes(&self, keyset: &VerificationKeyset) -> Vec<VerifiedNotes> {
        let mut collected = Vec::new();
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return collected;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(NOTES_FILE) && name.ends_with(".json"))
            .collect();
        names.sort();
        // The leading file is the target's notes.
        for name in names {
            let base = name.strip_prefix(NOTES_FILE).unwrap_or("");
            let suffix = match base {
                "" => String::new(),
                rest => rest.to_string(),
            };
            let signature_name = format!("{NOTES_SIGNATURE_FILE}{suffix}");
            let (Ok(notes_bytes), Ok(signature_text)) = (
                fs::read(self.dir.join(&name)),
                fs::read_to_string(self.dir.join(signature_name)),
            ) else {
                continue;
            };
            let Ok(signature) = decode_signature(signature_text.trim()) else {
                continue;
            };
            if let Ok(verified) = verify_notes(&notes_bytes, &signature, keyset) {
                collected.push(verified);
            }
        }
        collected
    }

    /// Removes the metadata of the current candidate only (manifest,
    /// signatures, notes), keeping packages for `purge_ineligible`.
    fn clear_candidate(&self) {
        let _ = fs::remove_file(self.dir.join(MANIFEST_FILE));
        let _ = fs::remove_file(self.dir.join(MANIFEST_SIGNATURE_FILE));
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(NOTES_FILE) || name.starts_with(NOTES_SIGNATURE_FILE) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// The version inside a cached package file name, when the name is
/// one of ours. The architecture suffix arrives as
/// `-<architecture>.zip`, because the architecture itself contains
/// hyphens and cannot be split off from the left.
fn package_version(name: &str, architecture_suffix: &str) -> Option<SemVer> {
    let rest = name.strip_prefix("notepad-")?;
    let rest = rest.strip_suffix(architecture_suffix)?;
    SemVer::parse(rest).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ManifestChannel, NotesLocation, PackageDescription};
    use crate::notes::ReleaseNotes;
    use crate::version::SemVer;

    fn signing_key() -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[0x42; 32])
    }

    fn keyset() -> VerificationKeyset {
        VerificationKeyset::from_keys(vec![ed25519_dalek::VerifyingKey::from(&signing_key())])
    }

    fn sign(signing: &ed25519_dalek::SigningKey, message: &[u8]) -> [u8; 64] {
        use ed25519_dalek::Signer;
        signing.sign(message).to_bytes()
    }

    fn manifest(version: &str) -> UpdateManifest {
        UpdateManifest {
            schema: 1,
            product: "notepad".into(),
            channel: ManifestChannel::Stable,
            version: version.into(),
            date: "2026-12-23".into(),
            architectures: vec![crate::manifest::TARGET_ARCHITECTURE.into()],
            minimum_windows: "10".into(),
            package: PackageDescription {
                package_type: "zip".into(),
                name: "notepad.zip".into(),
                url: "https://github.com/notepadrust/notepadrust/releases/download/vX/notepad-x86_64-pc-windows-msvc.zip".into(),
                size: 10,
                sha256: crate::verify::sha256_hex(b"0123456789"),
            },
            installer: None,
            notes: NotesLocation {
                url: "https://github.com/notepadrust/notepadrust/releases/download/vX/release-notes.json".into(),
            },
            minimum_updater: None,
            mandatory: None,
        }
    }

    fn candidate(version: &str) -> UpdateCandidate {
        let manifest = manifest(version);
        let bytes = serde_json::to_vec_pretty(&manifest).expect("serializes");
        let signature = sign(&signing_key(), &bytes);
        let verified = verify_manifest(
            &bytes,
            &signature,
            &keyset(),
            crate::manifest::TARGET_ARCHITECTURE,
        )
        .expect("verifies");
        let notes = ReleaseNotes {
            schema: 1,
            version: version.to_string(),
            ..ReleaseNotes::default()
        };
        let notes_bytes = serde_json::to_vec_pretty(&notes).expect("serializes");
        let notes_signature = sign(&signing_key(), &notes_bytes);
        let verified_notes =
            verify_notes(&notes_bytes, &notes_signature, &keyset()).expect("verifies");
        UpdateCandidate {
            manifest: verified,
            notes: vec![verified_notes],
        }
    }

    #[test]
    fn package_file_names_round_trip_versions() {
        let name = package_cache_name("0.2.0-dev.3", "x86_64-pc-windows-msvc");
        assert_eq!(name, "notepad-0.2.0-dev.3-x86_64-pc-windows-msvc.zip");
        let suffix = "-x86_64-pc-windows-msvc.zip";
        assert_eq!(
            package_version(&name, suffix).map(|version| version.to_string()),
            Some("0.2.0-dev.3".to_string())
        );
        assert!(package_version("readme.txt", suffix).is_none());
    }

    #[test]
    fn purge_removes_only_ineligible_packages() {
        let dir = tempfile::tempdir().expect("temp");
        let cache = UpdateCache::new(dir.path(), crate::manifest::TARGET_ARCHITECTURE);
        fs::create_dir_all(dir.path()).expect("mkdir");
        let older = dir.path().join("notepad-0.2.0-x86_64-pc-windows-msvc.zip");
        let newer = dir.path().join("notepad-0.3.0-x86_64-pc-windows-msvc.zip");
        fs::write(&older, b"old").expect("write");
        fs::write(&newer, b"new").expect("write");
        cache.purge_ineligible(&SemVer::parse("0.2.5").expect("parses"));
        assert!(!older.exists(), "the older package is purged");
        assert!(newer.exists(), "the newer package stays");
    }

    /// The cache's full round trip: a stored candidate loads back
    /// verified, a package turns it into a ready update, and the
    /// installed version's notes stay readable after the update.
    #[test]
    fn stores_and_loads_a_verified_update() {
        let dir = tempfile::tempdir().expect("temp");
        let cache = UpdateCache::new(dir.path(), crate::manifest::TARGET_ARCHITECTURE);
        let candidate = candidate("0.3.0");
        cache.store_candidate(&candidate).expect("stores");

        // Without a package, the candidate loads but is not ready.
        let loaded = cache.load_candidate(&keyset()).expect("candidate loads");
        assert_eq!(loaded.manifest.manifest.version, "0.3.0");
        assert_eq!(loaded.notes.len(), 1);
        assert!(
            cache
                .load_verified(
                    &SemVer::parse("0.2.0").expect("parses"),
                    &keyset(),
                    crate::platform::Edition::Portable,
                )
                .is_none()
        );

        // With the verified package in place, the update is ready.
        let package = cache.package_path("0.3.0");
        std::fs::write(&package, b"0123456789").expect("write package");
        let verified = cache
            .load_verified(
                &SemVer::parse("0.2.0").expect("parses"),
                &keyset(),
                crate::platform::Edition::Portable,
            )
            .expect("verified update loads");
        assert_eq!(verified.manifest.manifest.version, "0.3.0");
        assert_eq!(verified.package, package);

        // The installed version's notes load for What's New.
        let notes = cache
            .load_installed_notes("0.3.0", &keyset())
            .expect("installed notes load");
        assert_eq!(notes.notes.version, "0.3.0");

        // A tampered manifest is rejected and clears the cache.
        let manifest_path = dir.path().join("update-manifest.json");
        let tampered = serde_json::to_vec_pretty(&manifest("9.9.9")).expect("serializes");
        std::fs::write(manifest_path, tampered).expect("write");
        assert!(cache.load_candidate(&keyset()).is_none());
    }
}
