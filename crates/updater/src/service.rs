//! The update service: the state machine behind every check,
//! download, and ready update.
//!
//! The service owns no timers and no UI: the application schedules
//! when to ask it to act (one minute after start, then daily, six
//! hours after a failure), and the service does the blocking work on
//! its own thread and reports every transition through an event
//! channel. Editor features never depend on it, and a dead service
//! never takes the editor down.
//!
//! Cancellation is observed through the shared flag the download
//! reads at every chunk boundary, and a `Cancel` command arriving
//! during a download is picked up by the progress hook, so stopping
//! is prompt without a second thread.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

use crate::cache::{CachedUpdate, PackageKind, UpdateCache};
use crate::download::{Cancellation, DownloadError};
use crate::github::{ReleaseSource, UpdateCandidate, find_update};
use crate::keys::VerificationKeyset;
use crate::manifest::UpdateManifest;
use crate::notes::ReleaseNotes;
use crate::platform::Edition;
use crate::verify::VerifiedNotes;
use crate::version::{BuildIdentity, Channel};

/// The commands the application sends the service.
#[derive(Debug)]
pub enum UpdateCommand {
    /// Look for a newer release. `manual` distinguishes the user's
    /// explicit request, whose failures are surfaced, from scheduled
    /// checks, which stay quiet.
    Check {
        /// Whether the user asked directly.
        manual: bool,
        /// The channel to consider.
        channel: Channel,
        /// Versions the user dismissed; they are not offered again
        /// but never disable checking.
        dismissed: Vec<String>,
    },
    /// Download (and verify) the current candidate's package.
    Download,
    /// Cancel the active download and return to the last candidate.
    Cancel,
    /// Stop the service.
    Shutdown,
}

/// The states the update system moves through.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Nothing is happening.
    Idle,
    /// A check is in flight.
    Checking,
    /// The last check found nothing newer.
    UpToDate,
    /// A newer release was found and verified.
    Available(AvailableUpdate),
    /// The package is downloading; bytes received of the total.
    Downloading {
        /// The target version.
        version: String,
        /// Bytes received so far.
        received: u64,
        /// The manifest's promised size.
        total: u64,
    },
    /// The downloaded package is being verified.
    Verifying {
        /// The target version.
        version: String,
    },
    /// A verified package is on disk, ready to install. Boxed: the
    /// ready update carries the manifest and notes of the whole
    /// range, and the other variants are tiny.
    Ready(Box<ReadyUpdate>),
    /// The last action failed. `manual` tells whether the failure
    /// should be surfaced to the user or retried silently later.
    Failed {
        /// What went wrong.
        error: String,
        /// Whether a manual action caused it.
        manual: bool,
    },
}

/// A verified update that is not downloaded yet.
#[derive(Debug, Clone, PartialEq)]
pub struct AvailableUpdate {
    /// The target version.
    pub version: String,
    /// The release date.
    pub date: String,
    /// The package size in bytes.
    pub size: u64,
    /// The structured release notes, newest first.
    pub notes: Vec<ReleaseNotes>,
    /// The GitHub release page.
    pub release_url: String,
}

/// A verified, downloaded update ready to install.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadyUpdate {
    /// Everything the dialog shows about the update.
    pub detail: AvailableUpdate,
    /// The verified package on disk.
    pub package: PathBuf,
    /// Which artifact the package file is: the portable zip the
    /// updater process swaps in, or the Windows installer the
    /// application launches.
    pub package_kind: PackageKind,
    /// The manifest, for the installer to re-verify.
    pub manifest: UpdateManifest,
    /// The manifest's exact bytes.
    pub manifest_bytes: Vec<u8>,
    /// The manifest's signature.
    pub manifest_signature: [u8; 64],
    /// The verified notes with their exact bytes and signatures, for
    /// the What's New flow after installation.
    pub verified_notes: Vec<VerifiedNotes>,
}

/// One service event: the current phase, plus the marker for the
/// transition the application reacts to.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateEvent {
    /// The phase after the transition.
    pub phase: Phase,
    /// Whether a new update just became ready to install; the
    /// application notifies once per version.
    pub became_ready: bool,
}

impl UpdateEvent {
    fn quiet(phase: Phase) -> Self {
        UpdateEvent {
            phase,
            became_ready: false,
        }
    }

    fn ready(update: ReadyUpdate) -> Self {
        UpdateEvent {
            phase: Phase::Ready(Box::new(update)),
            became_ready: true,
        }
    }
}

/// How the service fetches a package. The production implementation
/// is the update cache; tests install their own.
pub trait PackageDownloader {
    /// Fetches the package `edition` prefers, reporting `(received,
    /// total)` progress, and returns its verified path and kind. An
    /// existing verified package must be returned instead of
    /// re-downloaded.
    fn fetch(
        &mut self,
        manifest: &UpdateManifest,
        edition: Edition,
        on_progress: &dyn Fn(u64, u64),
        cancellation: &Cancellation,
    ) -> Result<(PathBuf, PackageKind), DownloadError>;
}

/// The cache-backed downloader the application installs.
#[derive(Debug, Clone)]
pub struct CacheDownloader {
    cache: UpdateCache,
}

impl CacheDownloader {
    /// Wraps an update cache.
    pub fn new(cache: UpdateCache) -> Self {
        CacheDownloader { cache }
    }
}

impl PackageDownloader for CacheDownloader {
    fn fetch(
        &mut self,
        manifest: &UpdateManifest,
        edition: Edition,
        on_progress: &dyn Fn(u64, u64),
        cancellation: &Cancellation,
    ) -> Result<(PathBuf, PackageKind), DownloadError> {
        self.cache
            .download_edition_package(manifest, edition, on_progress, cancellation)
    }
}

/// The service's configuration.
#[derive(Debug, Clone)]
pub struct ServiceConfig {
    /// This build's identity.
    pub identity: BuildIdentity,
    /// The target architecture the package must serve.
    pub architecture: String,
    /// The trusted verification keys.
    pub keyset: VerificationKeyset,
    /// The update cache directory.
    pub cache_dir: PathBuf,
    /// The edition this build belongs to; it decides whether an
    /// update downloads the installer or the portable zip.
    pub edition: Edition,
}

/// Drives the service until `Shutdown`.
///
/// One command runs at a time; during a download, the progress hook
/// observes `Cancel` and `Shutdown` commands so stopping stays
/// prompt.
pub fn run_service(
    config: ServiceConfig,
    mut source: Box<dyn ReleaseSource + Send>,
    mut downloader: Box<dyn PackageDownloader + Send>,
    commands: Receiver<UpdateCommand>,
    events: Sender<UpdateEvent>,
) {
    let cache = UpdateCache::new(config.cache_dir.clone(), &config.architecture);
    let cancellation = Cancellation::new();

    // A cached, still-eligible update resumes as ready without the
    // network, so a verified update survives a restart.
    if let Some(cached) =
        cache.load_verified(&config.identity.version, &config.keyset, config.edition)
        && let Some(update) = ready_update(&cached)
    {
        let _ = events.send(UpdateEvent::ready(update));
    }

    loop {
        let command = match commands.recv() {
            Ok(command) => command,
            Err(_) => return,
        };
        match command {
            UpdateCommand::Shutdown => return,
            UpdateCommand::Check {
                manual,
                channel,
                dismissed,
            } => {
                let _ = events.send(UpdateEvent::quiet(Phase::Checking));
                match find_update(
                    source.as_mut(),
                    &config.identity,
                    channel,
                    &config.architecture,
                    &config.keyset,
                ) {
                    Ok(Some(candidate)) => {
                        let version = candidate.manifest.manifest.version.clone();
                        if dismissed.contains(&version) {
                            // The user dismissed this exact version: it
                            // is not offered, and the cached copy of it
                            // goes away, but checking stays enabled.
                            cache.clear_all();
                            let _ = events.send(UpdateEvent::quiet(Phase::UpToDate));
                            continue;
                        }
                        match cache.store_candidate(&candidate) {
                            Ok(()) => {
                                let _ = events.send(UpdateEvent::quiet(Phase::Available(
                                    detail_of(&candidate),
                                )));
                            }
                            Err(problem) => {
                                let _ = events.send(UpdateEvent::quiet(Phase::Failed {
                                    error: format!("the update could not be cached: {problem}"),
                                    manual,
                                }));
                            }
                        }
                    }
                    Ok(None) => {
                        // Nothing newer exists. The installed
                        // version's package is no longer needed, and a
                        // cached candidate claiming a newer version
                        // than a fresh successful check can find was
                        // withdrawn: both are removed safely.
                        cache.purge_ineligible(&config.identity.version);
                        if cache
                            .load_verified(&config.identity.version, &config.keyset, config.edition)
                            .is_some()
                        {
                            cache.clear_all();
                        }
                        let _ = events.send(UpdateEvent::quiet(Phase::UpToDate));
                    }
                    Err(error) => {
                        let _ = events.send(UpdateEvent::quiet(Phase::Failed {
                            error: error.to_string(),
                            manual,
                        }));
                    }
                }
            }
            UpdateCommand::Download => {
                let Some(candidate) = cache.load_candidate(&config.keyset) else {
                    let _ = events.send(UpdateEvent::quiet(Phase::Failed {
                        error: "no verified update is available to download".to_string(),
                        manual: true,
                    }));
                    continue;
                };
                let version = candidate.manifest.manifest.version.clone();
                cancellation.reset();
                let manifest = candidate.manifest.manifest.clone();
                let sink = events.clone();
                let flag = cancellation.clone();
                let command_drain = &commands;
                let shutdown = std::cell::Cell::new(false);
                let result = downloader.fetch(
                    &manifest,
                    config.edition,
                    &|received, total| {
                        let _ = sink.send(UpdateEvent::quiet(Phase::Downloading {
                            version: version.clone(),
                            received,
                            total,
                        }));
                        // A Cancel or Shutdown that arrived mid-stream
                        // is acted on here, where the download reads it.
                        while let Ok(next) = command_drain.try_recv() {
                            match next {
                                UpdateCommand::Cancel => flag.cancel(),
                                UpdateCommand::Shutdown => {
                                    flag.cancel();
                                    shutdown.set(true);
                                }
                                // The check in flight belongs to this
                                // download; anything else waits.
                                _ => {}
                            }
                        }
                    },
                    &cancellation,
                );
                if shutdown.get() {
                    return;
                }
                match result {
                    Ok((package, package_kind)) => {
                        let _ = events.send(UpdateEvent::quiet(Phase::Verifying {
                            version: candidate.manifest.manifest.version.clone(),
                        }));
                        let cached = CachedUpdate {
                            manifest: candidate.manifest,
                            notes: candidate.notes,
                            package,
                            package_kind,
                        };
                        if let Some(update) = ready_update(&cached) {
                            let _ = events.send(UpdateEvent::ready(update));
                        } else {
                            let _ = events.send(UpdateEvent::quiet(Phase::Failed {
                                error: "the downloaded package failed verification".to_string(),
                                manual: true,
                            }));
                        }
                    }
                    Err(DownloadError::Cancelled) => {
                        // Back to the found candidate, not a failure.
                        let _ = events.send(UpdateEvent::quiet(Phase::Available(
                            detail_from_parts(&manifest, &candidate.notes, manifest.package.size),
                        )));
                    }
                    Err(error) => {
                        let _ = events.send(UpdateEvent::quiet(Phase::Failed {
                            error: error.to_string(),
                            manual: true,
                        }));
                    }
                }
            }
            UpdateCommand::Cancel => {
                // No download is running (one would have consumed the
                // command itself); stop anything left over anyway.
                cancellation.cancel();
            }
        }
    }
}

/// Re-verifies a downloaded package against its signed manifest and
/// builds the ready update. Called right after a download and again
/// by the installer immediately before installation.
fn ready_update(cached: &CachedUpdate) -> Option<ReadyUpdate> {
    let package_bytes = std::fs::read(&cached.package).ok()?;
    // The hash check binds the exact file on disk to the signed
    // manifest: the zip against the package digest, the installer
    // against the installer digest.
    let expected_sha256 = match cached.package_kind {
        PackageKind::Zip => cached.manifest.manifest.package.sha256.clone(),
        PackageKind::Installer => cached
            .manifest
            .manifest
            .installer
            .as_ref()
            .expect("an installer kind requires the manifest's installer entry")
            .sha256
            .clone(),
    };
    if crate::verify::sha256_hex(&package_bytes) != expected_sha256 {
        return None;
    }
    let size = match cached.package_kind {
        PackageKind::Zip => cached.manifest.manifest.package.size,
        PackageKind::Installer => cached
            .manifest
            .manifest
            .installer
            .as_ref()
            .map(|description| description.size)
            .unwrap_or(cached.manifest.manifest.package.size),
    };
    Some(ReadyUpdate {
        detail: detail_from_parts(&cached.manifest.manifest, &cached.notes, size),
        package: cached.package.clone(),
        package_kind: cached.package_kind,
        manifest: cached.manifest.manifest.clone(),
        manifest_bytes: cached.manifest.bytes.clone(),
        manifest_signature: cached.manifest.signature,
        verified_notes: cached.notes.clone(),
    })
}

fn detail_of(candidate: &UpdateCandidate) -> AvailableUpdate {
    detail_from_parts(
        &candidate.manifest.manifest,
        &candidate.notes,
        candidate.manifest.manifest.package.size,
    )
}

fn detail_from_parts(
    manifest: &UpdateManifest,
    notes: &[VerifiedNotes],
    size: u64,
) -> AvailableUpdate {
    AvailableUpdate {
        version: manifest.version.clone(),
        date: manifest.date.clone(),
        size,
        notes: notes.iter().map(|each| each.notes.clone()).collect(),
        release_url: notes
            .first()
            .map(|each| each.notes.release_url.clone())
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| {
                format!(
                    "https://github.com/{}/releases",
                    crate::github::REPOSITORY_SLUG
                )
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::testing::ScriptedSource;
    use crate::manifest::{ManifestChannel, NotesLocation, PackageDescription};
    use crate::notes::ReleaseNotes;
    use crate::version::SemVer;
    use std::time::Duration;

    fn signing_key() -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[0x42; 32])
    }

    fn keyset() -> VerificationKeyset {
        VerificationKeyset::from_keys(vec![ed25519_dalek::VerifyingKey::from(&signing_key())])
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
            notes: NotesLocation {
                url: "https://github.com/notepadrust/notepadrust/releases/download/vX/release-notes.json".into(),
            },
            installer: None,
            minimum_updater: None,
            mandatory: None,
        }
    }

    fn source_with(version: &str) -> ScriptedSource {
        let signing = signing_key();
        let manifest = manifest(version);
        let bytes = serde_json::to_vec_pretty(&manifest).expect("serializes");
        let signature = {
            use ed25519_dalek::Signer;
            signing.sign(&bytes).to_bytes()
        };
        let notes = ReleaseNotes {
            schema: 1,
            version: version.to_string(),
            release_url: format!(
                "https://github.com/notepadrust/notepadrust/releases/tag/v{version}"
            ),
            ..ReleaseNotes::default()
        };
        let notes_bytes = serde_json::to_vec_pretty(&notes).expect("serializes");
        let notes_signature = {
            use ed25519_dalek::Signer;
            signing.sign(&notes_bytes).to_bytes()
        };
        let tag = format!("v{version}");
        ScriptedSource::empty()
            .release(&tag, &manifest, signature)
            .asset(&tag, crate::github::NOTES_ASSET, notes_bytes)
            .asset(
                &tag,
                crate::github::NOTES_SIGNATURE_ASSET,
                crate::keys::encode_signature(&notes_signature).into_bytes(),
            )
    }

    /// A scripted downloader: succeeds after a few progress reports,
    /// or fails; no network.
    struct FakeDownloader {
        fail: bool,
    }

    impl PackageDownloader for FakeDownloader {
        fn fetch(
            &mut self,
            manifest: &UpdateManifest,
            _edition: Edition,
            on_progress: &dyn Fn(u64, u64),
            _cancellation: &Cancellation,
        ) -> Result<(PathBuf, PackageKind), DownloadError> {
            if self.fail {
                return Err(DownloadError::Transport("offline".to_string()));
            }
            for step in 1..=4 {
                on_progress(step * 2, manifest.package.size);
            }
            Ok((PathBuf::from("/cache/notepad.zip"), PackageKind::Zip))
        }
    }

    fn config(dir: &std::path::Path) -> ServiceConfig {
        ServiceConfig {
            identity: BuildIdentity {
                version: SemVer::parse("1.0.0").expect("parses"),
                kind: crate::version::BuildKind::Official,
            },
            architecture: crate::manifest::TARGET_ARCHITECTURE.to_string(),
            keyset: keyset(),
            cache_dir: dir.join("updates"),
            edition: Edition::Portable,
        }
    }

    fn run(
        config: ServiceConfig,
        source: ScriptedSource,
        downloader: Box<dyn PackageDownloader + Send>,
        commands: Vec<UpdateCommand>,
    ) -> Vec<UpdateEvent> {
        let (command_tx, command_rx) = std::sync::mpsc::channel();
        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            run_service(config, Box::new(source), downloader, command_rx, event_tx);
        });
        for command in commands {
            command_tx.send(command).expect("service alive");
            // A download's progress callback drains queued commands,
            // and Shutdown must not race the download it follows.
            std::thread::sleep(Duration::from_millis(150));
        }
        std::thread::sleep(Duration::from_millis(150));
        command_tx
            .send(UpdateCommand::Shutdown)
            .expect("service alive");
        worker.join().expect("service stops");
        event_rx.try_iter().collect()
    }

    fn check(manual: bool, channel: Channel, dismissed: Vec<String>) -> UpdateCommand {
        UpdateCommand::Check {
            manual,
            channel,
            dismissed,
        }
    }

    #[test]
    fn up_to_date_when_nothing_is_newer() {
        let dir = tempfile::tempdir().expect("temp");
        let events = run(
            config(dir.path()),
            source_with("1.0.0"),
            Box::new(FakeDownloader { fail: false }),
            vec![check(false, Channel::Stable, Vec::new())],
        );
        assert!(events.iter().any(|event| event.phase == Phase::Checking));
        assert!(events.iter().any(|event| event.phase == Phase::UpToDate));
    }

    #[test]
    fn finds_and_reports_an_update() {
        let dir = tempfile::tempdir().expect("temp");
        let events = run(
            config(dir.path()),
            source_with("1.1.0"),
            Box::new(FakeDownloader { fail: false }),
            vec![check(true, Channel::Stable, Vec::new())],
        );
        let detail = events
            .iter()
            .find_map(|event| match &event.phase {
                Phase::Available(detail) => Some(detail.clone()),
                _ => None,
            })
            .expect("an update was found");
        assert_eq!(detail.version, "1.1.0");
        assert_eq!(detail.size, 10);
        assert_eq!(
            detail.release_url,
            "https://github.com/notepadrust/notepadrust/releases/tag/v1.1.0"
        );
    }

    #[test]
    fn dismissed_versions_are_not_offered() {
        let dir = tempfile::tempdir().expect("temp");
        let events = run(
            config(dir.path()),
            source_with("1.1.0"),
            Box::new(FakeDownloader { fail: false }),
            vec![check(true, Channel::Stable, vec!["1.1.0".to_string()])],
        );
        assert!(events.iter().any(|event| event.phase == Phase::UpToDate));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event.phase, Phase::Available(_)))
        );
    }

    #[test]
    fn a_failing_manual_check_reports_the_manual_flag() {
        struct DeadSource;
        impl crate::github::ReleaseSource for DeadSource {
            fn list_releases(
                &mut self,
            ) -> Result<Vec<crate::github::ReleaseEntry>, crate::github::SourceError> {
                Err(crate::github::SourceError::Api {
                    status: 0,
                    problem: "offline".to_string(),
                })
            }
            fn fetch_asset(
                &mut self,
                _entry: &crate::github::ReleaseEntry,
                _asset: &str,
            ) -> Result<Vec<u8>, crate::github::SourceError> {
                Err(crate::github::SourceError::Api {
                    status: 0,
                    problem: "offline".to_string(),
                })
            }
        }
        let dir = tempfile::tempdir().expect("temp");
        let (command_tx, command_rx) = std::sync::mpsc::channel();
        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            run_service(
                config(dir.path()),
                Box::new(DeadSource),
                Box::new(FakeDownloader { fail: false }) as Box<dyn PackageDownloader + Send>,
                command_rx,
                event_tx,
            );
        });
        command_tx
            .send(check(true, Channel::Stable, Vec::new()))
            .expect("alive");
        command_tx.send(UpdateCommand::Shutdown).expect("alive");
        worker.join().expect("stops");
        let failures: Vec<Phase> = event_rx
            .try_iter()
            .filter(|event| matches!(event.phase, Phase::Failed { .. }))
            .map(|event| event.phase)
            .collect();
        assert_eq!(failures.len(), 1);
        assert!(matches!(failures[0], Phase::Failed { manual: true, .. }));
    }

    #[test]
    fn download_progresses_and_becomes_ready() {
        let dir = tempfile::tempdir().expect("temp");
        // The downloader writes a real package the ready path can
        // verify against the manifest.
        let package = dir.path().join("package.zip");
        std::fs::write(&package, b"0123456789").expect("write");
        struct RealFileDownloader(PathBuf);
        impl PackageDownloader for RealFileDownloader {
            fn fetch(
                &mut self,
                manifest: &UpdateManifest,
                _edition: Edition,
                on_progress: &dyn Fn(u64, u64),
                _cancellation: &Cancellation,
            ) -> Result<(PathBuf, PackageKind), DownloadError> {
                on_progress(5, manifest.package.size);
                on_progress(10, manifest.package.size);
                Ok((self.0.clone(), PackageKind::Zip))
            }
        }
        let events = run(
            config(dir.path()),
            source_with("1.1.0"),
            Box::new(RealFileDownloader(package)),
            vec![
                check(true, Channel::Stable, Vec::new()),
                UpdateCommand::Download,
            ],
        );
        // Progress flowed...
        assert!(events
            .iter()
            .any(|event| matches!(event.phase, Phase::Downloading { received, total, .. } if received == 10 && total == 10)));
        assert!(
            events
                .iter()
                .any(|event| matches!(event.phase, Phase::Verifying { .. }))
        );
        // ...and the update became ready exactly once.
        let ready = events
            .iter()
            .find(|event| event.became_ready)
            .expect("became ready");
        match &ready.phase {
            Phase::Ready(update) => {
                assert_eq!(update.detail.version, "1.1.0");
                assert_eq!(update.manifest.version, "1.1.0");
            }
            other => panic!("expected ready, found {other:?}"),
        }
    }

    #[test]
    fn cancelled_downloads_return_to_the_candidate() {
        let dir = tempfile::tempdir().expect("temp");
        struct CancellingDownloader;
        impl PackageDownloader for CancellingDownloader {
            fn fetch(
                &mut self,
                _manifest: &UpdateManifest,
                _edition: Edition,
                _on_progress: &dyn Fn(u64, u64),
                _cancellation: &Cancellation,
            ) -> Result<(PathBuf, PackageKind), DownloadError> {
                Err(DownloadError::Cancelled)
            }
        }
        let events = run(
            config(dir.path()),
            source_with("1.1.0"),
            Box::new(CancellingDownloader),
            vec![
                check(true, Channel::Stable, Vec::new()),
                UpdateCommand::Download,
            ],
        );
        assert!(events.iter().any(|event| matches!(
            event.phase,
            Phase::Available(ref detail) if detail.version == "1.1.0"
        )));
        assert!(!events.iter().any(|event| event.became_ready));
    }

    #[test]
    fn failed_downloads_report_the_reason() {
        let dir = tempfile::tempdir().expect("temp");
        let events = run(
            config(dir.path()),
            source_with("1.1.0"),
            Box::new(FakeDownloader { fail: true }),
            vec![
                check(true, Channel::Stable, Vec::new()),
                UpdateCommand::Download,
            ],
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event.phase, Phase::Failed { manual: true, .. }))
        );
    }
}
