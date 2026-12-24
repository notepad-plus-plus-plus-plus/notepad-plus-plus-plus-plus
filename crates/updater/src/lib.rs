//! npp-updater: Notepad's update engine.
//!
//! The crate holds everything behind the application's update
//! system, with the editor untouched by any of it:
//!
//! - [`version`]: semantic versions, channels, and the build's own
//!   identity, stamped by the release pipeline.
//! - [`manifest`]: the versioned, signed update manifest published
//!   with every release.
//! - [`notes`]: structured release notes.
//! - [`keys`]: the embedded Ed25519 verification keys.
//! - [`verify`]: signature and hash verification, independent of any
//!   download path.
//! - [`download`]: streaming, cancellable, retrying downloads into a
//!   safe cache.
//! - [`github`]: discovering releases through GitHub's official API.
//! - [`cache`]: the persistent update cache.
//! - [`service`]: the state machine the application drives.
//! - [`install`]: the portable in-place replacement of the
//!   executables.
//! - [`platform`]: the parent wait and elevation.
//!
//! The `notepad-updater` binary is the separate process the
//! application spawns to replace its own files, and the `release-sign`
//! binary is the offline signing tool of the release pipeline.

pub mod cache;
pub mod download;
pub mod github;
pub mod install;
pub mod keys;
pub mod manifest;
pub mod notes;
pub mod platform;
pub mod service;
pub mod verify;
pub mod version;

pub use cache::{CachedUpdate, PackageKind, UpdateCache};
pub use download::{Cancellation, DownloadError, Progress};
pub use github::{GitHubSource, ReleaseSource, UpdateCandidate};
pub use install::{InstallError, InstallOutcome, InstallRequest};
pub use keys::VerificationKeyset;
pub use manifest::{ManifestChannel, UpdateManifest};
pub use notes::ReleaseNotes;
pub use platform::Edition;
pub use service::{AvailableUpdate, Phase, ReadyUpdate, ServiceConfig, UpdateCommand, UpdateEvent};
pub use verify::VerifiedNotes;
pub use version::{BuildIdentity, BuildKind, Channel, SemVer};

/// The identity of this build of the application: the workspace
/// version, the pipeline's pre-release stamp when present, and
/// whether the release pipeline produced it.
pub fn current_build_identity() -> BuildIdentity {
    BuildIdentity::current()
}

#[cfg(test)]
mod tests {
    /// The public re-exports stay coherent: every name the
    /// application consumes still resolves after refactors.
    #[test]
    fn public_surface_is_coherent() {
        let identity = crate::current_build_identity();
        assert_eq!(identity, crate::BuildIdentity::current());
        let _manifest =
            crate::UpdateManifest::parse(br#"{"schema":1}"#, crate::manifest::TARGET_ARCHITECTURE);
        let _ = crate::VerificationKeyset::embedded();
        let _ = crate::Channel::Stable;
    }
}
