//! The application side of the update system: the host that owns the
//! service thread, the phase mirror the UI renders, and the schedule
//! that drives automatic checks.
//!
//! Everything blocking lives on the service thread inside
//! `npp_updater`; this module only feeds it commands and mirrors its
//! events back into the shell. Editor features never touch any of
//! it, and the host failing to start leaves the editor fully
//! functional — the channels are simply absent.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use npp_settings::UpdateChannelPreference;
use npp_updater::cache::UpdateCache;
use npp_updater::manifest::TARGET_ARCHITECTURE;
use npp_updater::service::{
    self, AvailableUpdate, CacheDownloader, Phase, ReadyUpdate, ServiceConfig, UpdateCommand,
    UpdateEvent,
};
use npp_updater::{BuildIdentity, Channel, GitHubSource, ReleaseSource};

/// The delay before the first scheduled check after startup.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
/// The interval between scheduled checks.
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// The retry interval after a failed scheduled check.
const RETRY_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// How often the schedule timer wakes to look at the clock.
const SCHEDULE_TICK: Duration = Duration::from_secs(10 * 60);
/// The delay before the post-update What's New presentation, so it
/// appears after the window is ready instead of racing
/// initialization.
const WHATS_NEW_DELAY: Duration = Duration::from_millis(1500);

/// The update phases the UI renders, mirroring the service's
/// [`Phase`] without the service's raw types where the UI does not
/// need them.
#[derive(Debug, Clone, PartialEq)]
pub enum HostPhase {
    /// Nothing has happened yet.
    Idle,
    /// A check is in flight.
    Checking,
    /// The last check found nothing newer.
    UpToDate,
    /// A newer release was found.
    Available(AvailableUpdate),
    /// The package is downloading; the percentage is 0-100.
    Downloading {
        /// The target version.
        version: String,
        /// The whole percent received.
        percent: u8,
    },
    /// The downloaded package is being verified.
    Verifying {
        /// The target version.
        version: String,
    },
    /// A verified update is on disk, ready to install.
    Ready(Box<ReadyUpdate>),
    /// The last action failed; only manual failures are surfaced.
    Failed {
        /// The problem, in user-facing words.
        error: String,
        /// Whether a manual action caused it.
        manual: bool,
    },
}

impl From<&Phase> for HostPhase {
    fn from(phase: &Phase) -> Self {
        match phase {
            Phase::Idle => HostPhase::Idle,
            Phase::Checking => HostPhase::Checking,
            Phase::UpToDate => HostPhase::UpToDate,
            Phase::Available(detail) => HostPhase::Available(detail.clone()),
            Phase::Downloading {
                version,
                received,
                total,
            } => HostPhase::Downloading {
                version: version.clone(),
                percent: percent_of(*received, *total),
            },
            Phase::Verifying { version } => HostPhase::Verifying {
                version: version.clone(),
            },
            Phase::Ready(update) => HostPhase::Ready(update.clone()),
            Phase::Failed { error, manual } => HostPhase::Failed {
                error: error.clone(),
                manual: *manual,
            },
        }
    }
}

fn percent_of(received: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    // Clamp explicitly: the multiplication saturates and the division
    // can still exceed 100 when more arrived than was promised.
    (received.saturating_mul(100) / total).min(100) as u8
}

/// The shell-owned handle on the update service.
#[derive(Debug)]
pub struct UpdateHost {
    /// Commands for the service; `None` when the service never
    /// started (no cache directory) or has stopped.
    command: Option<Sender<UpdateCommand>>,
    /// The mirrored phase the UI renders.
    pub phase: HostPhase,
    /// When the last scheduled check started.
    last_scheduled_check: Option<Instant>,
    /// When a scheduled check last succeeded, failed checks included
    /// in `last_scheduled_check`.
    last_successful_check: Option<Instant>,
}

impl Default for UpdateHost {
    fn default() -> Self {
        UpdateHost {
            command: None,
            phase: HostPhase::Idle,
            last_scheduled_check: None,
            last_successful_check: None,
        }
    }
}

impl UpdateHost {
    /// Starts the service on its own thread and returns the host
    /// together with the receiver its events arrive on, for the
    /// shell's bridge task.
    ///
    /// Returns a host without channels when the cache directory is
    /// unknown: the editor stays fully functional and manual checks
    /// explain what is missing.
    pub fn start(
        identity: BuildIdentity,
        cache_dir: Option<PathBuf>,
    ) -> (Self, Option<Receiver<UpdateEvent>>) {
        let Some(cache_dir) = cache_dir else {
            return (UpdateHost::default(), None);
        };
        let (command_tx, command_rx) = std::sync::mpsc::channel::<UpdateCommand>();
        let (event_tx, event_rx) = std::sync::mpsc::channel::<UpdateEvent>();
        let config = ServiceConfig {
            identity,
            architecture: TARGET_ARCHITECTURE.to_string(),
            keyset: npp_updater::VerificationKeyset::embedded(),
            cache_dir: cache_dir.clone(),
            // An installed edition downloads the signed Windows
            // installer; a portable copy keeps the zip swap.
            edition: npp_updater::platform::detect_edition(),
        };
        let cache = UpdateCache::new(cache_dir, TARGET_ARCHITECTURE);
        let source: Box<dyn ReleaseSource + Send> = Box::new(GitHubSource::public());
        let downloader = CacheDownloader::new(cache);
        std::thread::Builder::new()
            .name("update-service".to_string())
            .spawn(move || {
                service::run_service(config, source, Box::new(downloader), command_rx, event_tx);
            })
            .expect("the update service thread starts");
        (
            UpdateHost {
                command: Some(command_tx),
                phase: HostPhase::Idle,
                last_scheduled_check: None,
                last_successful_check: None,
            },
            Some(event_rx),
        )
    }

    /// Whether the service is reachable.
    pub fn is_running(&self) -> bool {
        self.command.is_some()
    }

    /// Sends a check command; returns `false` when the service is
    /// not running.
    pub fn send_check(
        &mut self,
        manual: bool,
        preferences: &npp_settings::UpdatePreferences,
    ) -> bool {
        let sent = self.send(UpdateCommand::Check {
            manual,
            channel: channel_of(preferences.channel),
            dismissed: preferences.dismissed_versions.clone(),
        });
        if sent && !manual {
            self.last_scheduled_check = Some(Instant::now());
        }
        sent
    }

    /// Sends the download command for the found update.
    pub fn send_download(&self) -> bool {
        self.send(UpdateCommand::Download)
    }

    /// Sends the cancel command.
    pub fn send_cancel(&self) -> bool {
        self.send(UpdateCommand::Cancel)
    }

    /// Sends the shutdown command.
    pub fn send_shutdown(&self) {
        let _ = self.send(UpdateCommand::Shutdown);
    }

    fn send(&self, command: UpdateCommand) -> bool {
        self.command
            .as_ref()
            .map(|sender| sender.send(command).is_ok())
            .unwrap_or(false)
    }

    /// Applies a service event, updating the phase mirror; returns
    /// the event for the caller's reactions.
    pub fn apply_event(&mut self, event: UpdateEvent) -> UpdateEvent {
        if let Phase::UpToDate | Phase::Available(_) = event.phase {
            self.last_successful_check = Some(Instant::now());
        }
        self.phase = HostPhase::from(&event.phase);
        event
    }

    /// Whether a scheduled check is due: the first after
    /// [`FIRST_CHECK_DELAY`], later ones every [`CHECK_INTERVAL`],
    /// and every [`RETRY_INTERVAL`] after a failed one.
    pub fn scheduled_check_due(&self) -> bool {
        match (self.last_scheduled_check, self.last_successful_check) {
            (None, _) => true,
            (Some(last), Some(success)) if success >= last => success.elapsed() >= CHECK_INTERVAL,
            // A scheduled check ran and failed: retry sooner.
            (Some(last), _) => last.elapsed() >= RETRY_INTERVAL,
        }
    }

    /// The ready update, when one is on disk.
    pub fn ready(&self) -> Option<&ReadyUpdate> {
        match &self.phase {
            HostPhase::Ready(update) => Some(update),
            _ => None,
        }
    }

    /// The found-but-not-downloaded update, when one is known.
    pub fn available(&self) -> Option<&AvailableUpdate> {
        match &self.phase {
            HostPhase::Available(detail) => Some(detail),
            _ => None,
        }
    }

    /// The first scheduled check's delay.
    pub fn first_check_delay() -> Duration {
        FIRST_CHECK_DELAY
    }

    /// The schedule tick.
    pub fn schedule_tick() -> Duration {
        SCHEDULE_TICK
    }

    /// The What's New presentation delay.
    pub fn whats_new_delay() -> Duration {
        WHATS_NEW_DELAY
    }
}

/// The installed version line for the Preferences dialog, like
/// "0.2.0 · official build".
pub fn installed_version_description() -> String {
    let identity = npp_updater::current_build_identity();
    let kind = match identity.kind {
        npp_updater::BuildKind::Official => "official",
        npp_updater::BuildKind::Development => "development",
    };
    format!("{} · {} build", identity.version, kind)
}

/// Maps the persisted channel preference onto the updater channel.
pub fn channel_of(channel: UpdateChannelPreference) -> Channel {
    match channel {
        UpdateChannelPreference::Stable => Channel::Stable,
        UpdateChannelPreference::Beta => Channel::Beta,
    }
}

/// The status-bar label for the current phase and version.
///
/// - No update: the current version, like "Notepad 0.2.0".
/// - Available but not downloading: "New version {v}".
/// - Downloading: the percent.
/// - Verifying: the word.
/// - Ready: "Install {v}".
/// - A failed automatic check keeps the current version.
pub fn indicator_label(phase: &HostPhase, current_version: &str) -> String {
    match phase {
        HostPhase::Idle
        | HostPhase::Checking
        | HostPhase::UpToDate
        | HostPhase::Failed { manual: false, .. } => format!("Notepad {current_version}"),
        HostPhase::Available(detail) => format!("New version {}", detail.version),
        HostPhase::Downloading { version, percent } => {
            format!("Downloading {version} · {percent}%")
        }
        HostPhase::Verifying { version } => format!("Verifying {version}…"),
        HostPhase::Ready(update) => format!("Install {}", update.detail.version),
        HostPhase::Failed { manual: true, .. } => format!("Notepad {current_version}"),
    }
}

/// Whether the indicator should draw attention for this phase.
pub fn indicator_accented(phase: &HostPhase) -> bool {
    matches!(
        phase,
        HostPhase::Available(_)
            | HostPhase::Downloading { .. }
            | HostPhase::Verifying { .. }
            | HostPhase::Ready(_)
    )
}

/// Whether the What's New presentation is due for the current
/// version: the persisted last-presented version is older than the
/// running one.
pub fn whats_new_due(identity: &BuildIdentity, last_presented: Option<&str>) -> bool {
    if !identity.is_released() {
        return false;
    }
    match last_presented {
        None => true,
        Some(last) => match npp_updater::SemVer::parse(last) {
            Ok(last) => identity.version > last,
            Err(_) => true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(version: &str) -> BuildIdentity {
        BuildIdentity {
            version: npp_updater::SemVer::parse(version).expect("parses"),
            kind: npp_updater::BuildKind::Official,
        }
    }

    #[test]
    fn percent_never_divides_by_zero() {
        assert_eq!(percent_of(0, 0), 0);
        assert_eq!(percent_of(1, 0), 0);
        assert_eq!(percent_of(0, 100), 0);
        assert_eq!(percent_of(50, 100), 50);
        assert_eq!(percent_of(99, 100), 99);
        assert_eq!(percent_of(200, 100), 100);
    }

    #[test]
    fn indicator_labels_follow_the_phase() {
        assert_eq!(indicator_label(&HostPhase::Idle, "0.2.0"), "Notepad 0.2.0");
        let detail = AvailableUpdate {
            version: "1.2.0".to_string(),
            date: "2026-12-23".to_string(),
            size: 10,
            notes: Vec::new(),
            release_url: String::new(),
        };
        assert_eq!(
            indicator_label(&HostPhase::Available(detail.clone()), "0.2.0"),
            "New version 1.2.0"
        );
        assert_eq!(
            indicator_label(
                &HostPhase::Downloading {
                    version: "1.2.0".to_string(),
                    percent: 45
                },
                "0.2.0"
            ),
            "Downloading 1.2.0 · 45%"
        );
        assert_eq!(
            indicator_label(
                &HostPhase::Verifying {
                    version: "1.2.0".to_string()
                },
                "0.2.0"
            ),
            "Verifying 1.2.0…"
        );
        let ready = ReadyUpdate {
            detail: detail.clone(),
            package: PathBuf::from("/cache/notepad.zip"),
            package_kind: npp_updater::PackageKind::Zip,
            manifest: test_manifest("1.2.0"),
            manifest_bytes: Vec::new(),
            manifest_signature: [0u8; 64],
            verified_notes: Vec::new(),
        };
        assert_eq!(
            indicator_label(&HostPhase::Ready(Box::new(ready)), "0.2.0"),
            "Install 1.2.0"
        );
        // A failed automatic check stays quiet.
        assert_eq!(
            indicator_label(
                &HostPhase::Failed {
                    error: "offline".to_string(),
                    manual: false
                },
                "0.2.0"
            ),
            "Notepad 0.2.0"
        );
        assert!(indicator_accented(&HostPhase::Ready(Box::new(
            ready_clone(detail.clone())
        ))));
    }

    fn ready_clone(detail: AvailableUpdate) -> ReadyUpdate {
        ReadyUpdate {
            detail,
            package: PathBuf::from("/cache/notepad.zip"),
            package_kind: npp_updater::PackageKind::Zip,
            manifest: test_manifest("1.2.0"),
            manifest_bytes: Vec::new(),
            manifest_signature: [0u8; 64],
            verified_notes: Vec::new(),
        }
    }

    fn test_manifest(version: &str) -> npp_updater::UpdateManifest {
        use npp_updater::manifest::{ManifestChannel, NotesLocation, PackageDescription};
        npp_updater::UpdateManifest {
            schema: 1,
            product: "notepad".to_string(),
            channel: ManifestChannel::Stable,
            version: version.to_string(),
            date: "2026-12-23".to_string(),
            architectures: vec![TARGET_ARCHITECTURE.to_string()],
            minimum_windows: "10".to_string(),
            package: PackageDescription {
                package_type: "zip".to_string(),
                name: "notepad.zip".to_string(),
                url: format!(
                    "https://github.com/notepadrust/notepadrust/releases/download/v{version}/notepad-x86_64-pc-windows-msvc.zip"
                ),
                size: 10,
                sha256: "0".repeat(64),
            },
            notes: NotesLocation {
                url: format!(
                    "https://github.com/notepadrust/notepadrust/releases/download/v{version}/release-notes.json"
                ),
            },
            installer: None,
            minimum_updater: None,
            mandatory: None,
        }
    }

    #[test]
    fn whats_new_is_due_only_for_new_official_versions() {
        let current = identity("1.2.0");
        assert!(whats_new_due(&current, None));
        assert!(!whats_new_due(&current, Some("1.2.0")));
        assert!(whats_new_due(&current, Some("1.1.0")));
        // Garbage in the file shows the dialog rather than hiding it.
        assert!(whats_new_due(&current, Some("junk")));
        let development = BuildIdentity {
            version: current.version.clone(),
            kind: npp_updater::BuildKind::Development,
        };
        assert!(!whats_new_due(&development, Some("1.1.0")));
    }

    #[test]
    fn scheduled_checks_follow_the_intervals() {
        let mut host = UpdateHost::default();
        assert!(host.scheduled_check_due(), "the first check is due");
        host.last_scheduled_check = Some(Instant::now());
        assert!(
            !host.scheduled_check_due(),
            "a just-started check is not due again"
        );
        // A successful check pushes the next one a day out.
        let _ = host.apply_event(UpdateEvent {
            phase: Phase::UpToDate,
            became_ready: false,
        });
        assert!(!host.scheduled_check_due());
        // A failed check retries sooner.
        let mut failed = UpdateHost {
            last_scheduled_check: Some(Instant::now()),
            ..UpdateHost::default()
        };
        let _ = failed.apply_event(UpdateEvent {
            phase: Phase::Failed {
                error: "offline".to_string(),
                manual: false,
            },
            became_ready: false,
        });
        assert!(!failed.scheduled_check_due());
    }

    #[test]
    fn channels_map_onto_updater_channels() {
        assert_eq!(channel_of(UpdateChannelPreference::Stable), Channel::Stable);
        assert_eq!(channel_of(UpdateChannelPreference::Beta), Channel::Beta);
    }
}
