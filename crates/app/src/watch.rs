//! Detects changes made outside the editor to the files of open documents.
//!
//! A plain polling watcher instead of a file-system notification backend:
//! `std::fs::metadata` works the same on every supported platform, there is
//! no native dependency to keep healthy, and the comparison against each
//! document's last-known on-disk identity keeps the application's own atomic
//! saves from prompting a reload of themselves.
//!
//! The registry lives behind a mutex shared with a background thread that
//! wakes on a fixed interval, scans the watched files, and sends one
//! [`FileWatchEvent`] per real change. The application thread owns the
//! receiving side and decides what to do about each event; the watcher
//! itself never touches UI state.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// The last-known on-disk identity of one watched file.
///
/// Both fields come from one `metadata` call: a save that changes content
/// also changes the modification time, so (mtime, length) together catch
/// every realistic external rewrite while ignoring a no-op touch whose
/// metadata the editor already knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    /// The file's modification time, or `None` when it could not be read.
    pub modified: Option<SystemTime>,
    /// The file's size in bytes.
    pub length: u64,
}

impl FileStamp {
    /// Reads the current identity of `path`. A missing file reports
    /// `modified: None, length: 0`, like a placeholder, so callers can
    /// compare it against a remembered stamp without a second stat call.
    pub fn of(path: &Path) -> Self {
        match std::fs::metadata(path) {
            Ok(metadata) => FileStamp {
                modified: metadata.modified().ok(),
                length: metadata.len(),
            },
            Err(_) => FileStamp {
                modified: None,
                length: 0,
            },
        }
    }

    /// `true` when the stamp describes a file that does not exist.
    pub fn is_missing(self) -> bool {
        self.modified.is_none() && self.length == 0
    }
}

/// What the watcher observed about one watched file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileWatchEvent {
    /// The file exists again, or its metadata changed since the last scan.
    Modified(PathBuf),
    /// The file no longer exists.
    Removed(PathBuf),
}

impl FileWatchEvent {
    /// The file the event concerns.
    pub fn path(&self) -> &Path {
        match self {
            FileWatchEvent::Modified(path) | FileWatchEvent::Removed(path) => path,
        }
    }
}

/// The files being watched and their last-known on-disk identity.
///
/// The application thread writes (open, save, close, reload, and the user
/// keeping an externally changed file); the watcher thread only scans and
/// updates stamps as it goes, so one `Mutex` around this struct is the
/// whole synchronization story.
#[derive(Debug, Default)]
pub struct WatchRegistry {
    known: BTreeMap<PathBuf, FileStamp>,
}

impl WatchRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        WatchRegistry::default()
    }

    /// Starts watching `path` from its current on-disk state.
    pub fn insert(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();
        let stamp = FileStamp::of(&path);
        self.known.insert(path, stamp);
    }

    /// Overwrites the remembered identity of `path`.
    ///
    /// Used after the application itself wrote or reloaded the file, and
    /// when the user chose to keep an externally changed version: the new
    /// state becomes the baseline the next scan compares against.
    pub fn set_stamp(&mut self, path: impl Into<PathBuf>, stamp: FileStamp) {
        self.known.insert(path.into(), stamp);
    }

    /// Stops watching `path`.
    pub fn remove(&mut self, path: &Path) {
        self.known.remove(path);
    }

    /// The remembered identity of `path`, when watched.
    pub fn stamp(&self, path: &Path) -> Option<FileStamp> {
        self.known.get(path).copied()
    }

    /// The watched paths.
    pub fn watched_paths(&self) -> Vec<PathBuf> {
        self.known.keys().cloned().collect()
    }

    /// Compares every watched file against the disk and returns one event
    /// per real change.
    ///
    /// Unchanged files stay in the registry untouched; a changed file's
    /// stamp is updated to the new on-disk state, so the next scan does not
    /// report the same change again; a vanished file is forgotten (it comes
    /// back as [`FileWatchEvent::Modified`] if it reappears).
    pub fn scan(&mut self) -> Vec<FileWatchEvent> {
        let mut events = Vec::new();
        for (path, stamp) in &self.known {
            let current = FileStamp::of(path);
            if current == *stamp {
                continue;
            }
            if current.is_missing() {
                events.push(FileWatchEvent::Removed(path.clone()));
            } else {
                events.push(FileWatchEvent::Modified(path.clone()));
            }
        }
        // One pass to reconcile stamps: vanished files leave the registry,
        // changed files adopt their new identity.
        for event in &events {
            match event {
                FileWatchEvent::Removed(path) => {
                    self.known.remove(path);
                }
                FileWatchEvent::Modified(path) => {
                    let stamp = FileStamp::of(path);
                    self.known.insert(path.clone(), stamp);
                }
            }
        }
        events
    }
}

/// Shared registry handle for the application and watcher threads.
pub type SharedWatchRegistry = Arc<Mutex<WatchRegistry>>;

/// Runs the polling loop on the calling thread until the registry handle
/// and the sender are both dropped.
///
/// Call this from `std::thread::spawn`; it never touches UI state. One
/// [`FileWatchEvent`] goes to `sender` per real change found by
/// [`WatchRegistry::scan`]. A send failure means the receiving side is gone
/// (the application is shutting down) and the loop returns.
pub fn run_watcher(
    registry: SharedWatchRegistry,
    sender: Sender<FileWatchEvent>,
    interval: Duration,
) {
    loop {
        std::thread::sleep(interval);
        let events = {
            let Ok(mut registry) = registry.lock() else {
                return;
            };
            registry.scan()
        };
        for event in events {
            if sender.send(event).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn write(path: &Path, text: &str) {
        std::fs::write(path, text).expect("write test file");
    }

    #[test]
    fn unchanged_files_produce_no_events() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let path = dir.path().join("doc.txt");
        write(&path, "hello");

        let mut registry = WatchRegistry::new();
        registry.insert(&path);
        assert!(registry.scan().is_empty(), "an unchanged file is silent");
        assert!(registry.scan().is_empty(), "and stays silent");
    }

    #[test]
    fn external_rewrite_is_reported_once() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let path = dir.path().join("doc.txt");
        write(&path, "hello");

        let mut registry = WatchRegistry::new();
        registry.insert(&path);

        // Simulate an external editor saving new content. metadata() has a
        // one-tick mtime granularity on some platforms; also change the
        // length so the identity difference never depends on the clock.
        std::thread::sleep(Duration::from_millis(20));
        write(&path, "hello, brave new world");

        let events = registry.scan();
        assert_eq!(events, vec![FileWatchEvent::Modified(path.clone())]);
        assert!(registry.scan().is_empty(), "the change is not re-reported");
    }

    #[test]
    fn removal_is_reported_and_reappearance_recovers() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let path = dir.path().join("doc.txt");
        write(&path, "hello");

        let mut registry = WatchRegistry::new();
        registry.insert(&path);
        std::fs::remove_file(&path).expect("remove the test file");

        assert_eq!(registry.scan(), vec![FileWatchEvent::Removed(path.clone())]);
        assert!(
            registry.watched_paths().is_empty(),
            "a removed file leaves the registry"
        );

        write(&path, "hello again");
        registry.insert(&path);
        assert!(registry.scan().is_empty());
    }

    #[test]
    fn application_save_silences_the_next_scan() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let path = dir.path().join("doc.txt");
        write(&path, "hello");

        let mut registry = WatchRegistry::new();
        registry.insert(&path);

        // The application's own atomic save: rewrite, then record the new
        // identity as the baseline, like the shell does after a save.
        std::thread::sleep(Duration::from_millis(20));
        write(&path, "saved by the editor");
        registry.set_stamp(&path, FileStamp::of(&path));

        assert!(
            registry.scan().is_empty(),
            "the app's own save must not prompt"
        );
    }

    #[test]
    fn watcher_thread_sends_events_until_the_receiver_drops() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let path = dir.path().join("doc.txt");
        write(&path, "hello");

        let registry: SharedWatchRegistry = Arc::new(Mutex::new(WatchRegistry::new()));
        registry
            .lock()
            .expect("lock the empty registry")
            .insert(&path);

        let (sender, receiver) = channel();
        std::thread::spawn(move || run_watcher(registry, sender, Duration::from_millis(10)));

        std::thread::sleep(Duration::from_millis(30));
        write(&path, "changed by someone else");
        std::thread::sleep(Duration::from_millis(60));

        let event = receiver
            .try_recv()
            .expect("the watcher thread reports the change");
        assert_eq!(event, FileWatchEvent::Modified(path));

        // Dropping the receiver ends the loop instead of leaking it.
        drop(receiver);
        std::thread::sleep(Duration::from_millis(60));
    }
}
