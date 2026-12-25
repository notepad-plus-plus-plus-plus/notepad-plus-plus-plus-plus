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

/// What the workspace watcher observed about one watched directory tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirWatchEvent {
    /// The directory tree's content signature changed: a file or folder
    /// was added, removed, renamed, or rewritten inside it.
    Changed(PathBuf),
    /// The root directory itself is gone (renamed or deleted); the caller
    /// retires the workspace root.
    Gone(PathBuf),
}

impl DirWatchEvent {
    /// The watched root the event concerns.
    pub fn root(&self) -> &Path {
        match self {
            DirWatchEvent::Changed(root) | DirWatchEvent::Gone(root) => root,
        }
    }
}

/// Hard cap on the entries one signature walk visits, bounding the poll
/// cost for a workspace rooted inside an enormous tree. Beyond the cap the
/// signature changes to a sentinel so the panel still refreshes.
const DIR_SIGNATURE_ENTRY_CAP: usize = 50_000;

/// A content signature of a directory tree: a stable hash over every entry
/// name and kind plus each file's modification time, so any structural or
/// content change inside the tree changes the signature. Folder timestamps
/// stay out of the hash — children already encode structural changes, and
/// NTFS updates a folder's timestamp lazily, after the creating handle
/// closes, which would make two reads of an untouched tree disagree.
///
/// `None` means the path does not exist (or cannot be listed).
fn directory_signature(root: &Path) -> Option<u64> {
    fn mix(state: &mut u64, bytes: &[u8]) {
        // FNV-1a mixing; cheap, stable across runs, and good enough to
        // detect differences, not to be cryptographically strong.
        for &byte in bytes {
            *state ^= u64::from(byte);
            *state = (*state).wrapping_mul(0x1000_0000_01b3);
        }
    }

    fn walk(dir: &Path, state: &mut u64, budget: &mut usize) {
        if *budget == 0 {
            // Out of budget: fold a sentinel in so the signature differs
            // from any complete walk, and stop.
            mix(state, b"\x01over-cap\x02");
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => {
                mix(state, b"\x01unreadable\x02");
                return;
            }
        };
        let mut names: Vec<(String, bool, Option<SystemTime>)> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            let modified = entry.metadata().ok().and_then(|meta| meta.modified().ok());
            names.push((name, is_dir, modified));
        }
        // Order-independent: hash children in sorted order.
        names.sort();
        for (name, is_dir, modified) in names {
            if *budget == 0 {
                // Out of budget: fold a sentinel in so the signature differs
                // from any complete walk, and stop walking.
                mix(state, b"\x01over-cap\x02");
                return;
            }
            *budget -= 1;
            mix(state, name.as_bytes());
            mix(state, if is_dir { b"d" } else { b"f" });
            // Only a file's modification time enters the signature. A
            // folder's own timestamp is redundant — its children's names
            // and kinds already encode every structural change — and on
            // NTFS it is updated lazily, after the creating handle closes,
            // which made two reads of an untouched tree disagree.
            if !is_dir
                && let Some(modified) = modified
                && let Ok(stamp) = modified.duration_since(SystemTime::UNIX_EPOCH)
            {
                // Nanosecond precision: writes inside the same second are
                // the common case, and the reference's directory watcher
                // reports them immediately.
                mix(state, &stamp.as_nanos().to_le_bytes());
            }
            if is_dir {
                walk(&dir.join(name), state, budget);
            }
        }
    }

    let mut state = 0xcbf2_9ce4_8422_2325u64;
    let mut budget = DIR_SIGNATURE_ENTRY_CAP;
    walk(root, &mut state, &mut budget);
    // A missing root reads as Err on read_dir; distinguish it by mixing the
    // error kind into the state, which walk does with the sentinel.
    if !root.is_dir() {
        return None;
    }
    Some(state)
}

/// The workspace roots being watched and their last-known content
/// signatures.
///
/// Same protocol as [`WatchRegistry`]: the application thread writes (add,
/// remove, and after a refresh it accepted the new state), the watcher
/// thread scans and adopts changed signatures as it reports them.
#[derive(Debug, Default)]
pub struct DirWatchRegistry {
    known: BTreeMap<PathBuf, Option<u64>>,
}

impl DirWatchRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        DirWatchRegistry::default()
    }

    /// Starts watching `root` from its current content signature.
    pub fn insert(&mut self, root: impl Into<PathBuf>) {
        let root = root.into();
        let signature = directory_signature(&root);
        self.known.insert(root, signature);
    }

    /// Stops watching `root`.
    pub fn remove(&mut self, root: &Path) {
        self.known.remove(root);
    }

    /// Replaces the watched set with `roots` in order, keeping the known
    /// signatures of roots that survive.
    pub fn set_roots(&mut self, roots: &[PathBuf]) {
        self.known.retain(|root, _| roots.contains(root));
        for root in roots {
            self.known
                .entry(root.clone())
                .or_insert_with(|| directory_signature(root));
        }
    }

    /// Compares every watched root against the disk and returns one event
    /// per real change, adopting the new signature as the baseline.
    pub fn scan(&mut self) -> Vec<DirWatchEvent> {
        let mut events = Vec::new();
        for (root, signature) in &self.known {
            let current = directory_signature(root);
            if current == *signature {
                continue;
            }
            if current.is_none() {
                events.push(DirWatchEvent::Gone(root.clone()));
            } else {
                events.push(DirWatchEvent::Changed(root.clone()));
            }
        }
        for event in &events {
            let root = event.root();
            let signature = directory_signature(root);
            if let Some(entry) = self.known.get_mut(root) {
                *entry = signature;
            }
        }
        events
    }
}

/// Shared workspace-registry handle for the application and watcher
/// threads.
pub type SharedDirWatchRegistry = Arc<Mutex<DirWatchRegistry>>;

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

/// The workspace-directory counterpart of [`run_watcher`]: wakes every
/// `interval`, scans each watched root's content signature, and sends one
/// [`DirWatchEvent`] per real change until the receiver drops.
pub fn run_dir_watcher(
    registry: SharedDirWatchRegistry,
    sender: Sender<DirWatchEvent>,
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

/// Coalesces a drain window's worth of watch events: one entry per path,
/// the path's LAST event wins, first-appearance order preserved.
///
/// A poll cycle reports a path at most once, but the consumer's drain
/// window can span several cycles — and a file rewritten twice, or
/// modified and then deleted, produces multiple events for one path. The
/// last event is the state the disk is in now, so the consumer handles
/// one decision per file: a Modified followed by a Removed in the same
/// batch surfaces as Removed, and a Modified repeated five times prompts
/// once.
pub fn coalesce_watch_events(events: Vec<FileWatchEvent>) -> Vec<FileWatchEvent> {
    let mut latest: Vec<FileWatchEvent> = Vec::new();
    for event in events {
        let path = event.path().to_path_buf();
        if let Some(slot) = latest.iter_mut().find(|known| known.path() == path) {
            *slot = event;
        } else {
            latest.push(event);
        }
    }
    latest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn write(path: &Path, text: &str) {
        std::fs::write(path, text).expect("write test file");
    }

    #[test]
    fn coalescing_keeps_the_last_event_per_path() {
        let modified = FileWatchEvent::Modified(PathBuf::from("/a.txt"));
        let modified_again = FileWatchEvent::Modified(PathBuf::from("/a.txt"));
        let removed = FileWatchEvent::Removed(PathBuf::from("/b.txt"));

        let coalesced = coalesce_watch_events(vec![
            modified.clone(),
            modified_again.clone(),
            removed.clone(),
        ]);
        // The repeated modification collapses to its last occurrence, the
        // other path keeps its event, and the order is first-appearance.
        assert_eq!(coalesced, vec![modified_again, removed]);
    }

    #[test]
    fn a_file_modified_then_removed_in_one_batch_counts_as_removed() {
        let path = PathBuf::from("/tmp.txt");
        let coalesced = coalesce_watch_events(vec![
            FileWatchEvent::Modified(path.clone()),
            FileWatchEvent::Removed(path.clone()),
        ]);
        assert_eq!(coalesced, vec![FileWatchEvent::Removed(path)]);
    }

    #[test]
    fn coalescing_an_empty_batch_is_empty() {
        assert!(coalesce_watch_events(Vec::new()).is_empty());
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

    #[test]
    fn directory_signature_is_stable_and_detects_changes() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        write(&dir.path().join("a.txt"), "one");
        std::fs::create_dir(dir.path().join("sub")).expect("make subdir");
        write(&dir.path().join("sub").join("b.txt"), "two");

        let before = directory_signature(dir.path());
        assert_eq!(
            before,
            directory_signature(dir.path()),
            "an untouched tree is stable"
        );

        // A content change inside a subfolder changes the signature.
        std::thread::sleep(Duration::from_millis(20));
        write(&dir.path().join("sub").join("b.txt"), "three");
        let after_edit = directory_signature(dir.path());
        assert_ne!(before, after_edit, "an edit is detected");
        assert_eq!(
            after_edit,
            directory_signature(dir.path()),
            "and stays stable"
        );

        // A structural change is detected too.
        std::fs::create_dir(dir.path().join("new")).expect("add a folder");
        assert_ne!(
            after_edit,
            directory_signature(dir.path()),
            "an added folder is detected"
        );
    }

    #[test]
    fn directory_signature_of_a_missing_root_is_none() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let missing = dir.path().join("does-not-exist");
        assert_eq!(directory_signature(&missing), None);
        assert_eq!(directory_signature(&dir.path().join("a-file.txt")), None);
    }

    #[test]
    fn dir_registry_reports_each_change_once_and_adopts_it() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        write(&dir.path().join("doc.txt"), "first");
        let root = dir.path().to_path_buf();

        let mut registry = DirWatchRegistry::new();
        registry.insert(&root);
        assert!(registry.scan().is_empty(), "an untouched root is silent");

        std::thread::sleep(Duration::from_millis(20));
        write(&root.join("doc.txt"), "second");
        assert_eq!(
            registry.scan(),
            vec![DirWatchEvent::Changed(root.clone())],
            "the change is reported once"
        );
        assert!(registry.scan().is_empty(), "and not re-reported");

        // Removing the whole root reports Gone, not Changed.
        std::fs::remove_dir_all(&root).expect("remove the workspace root");
        assert_eq!(registry.scan(), vec![DirWatchEvent::Gone(root.clone())]);
    }

    #[test]
    fn dir_registry_set_roots_adds_and_retires() {
        let one = tempfile::TempDir::new().expect("temp dir");
        let two = tempfile::TempDir::new().expect("temp dir");
        write(&one.path().join("a.txt"), "a");
        write(&two.path().join("b.txt"), "b");

        let mut registry = DirWatchRegistry::new();

        // A surviving root keeps its baseline and a new root adopts the
        // current signature, so a re-baseline alone reports nothing.
        registry.set_roots(&[one.path().to_path_buf()]);
        assert!(registry.scan().is_empty());
        registry.set_roots(&[two.path().to_path_buf(), one.path().to_path_buf()]);
        assert!(
            registry.scan().is_empty(),
            "no event for re-baselined roots"
        );

        // Retiring `one` removes it: a later change inside it reports
        // nothing, while the retained root still reports its changes.
        registry.set_roots(&[two.path().to_path_buf()]);
        std::thread::sleep(Duration::from_millis(20));
        write(&one.path().join("a.txt"), "changed after retire");
        assert!(
            registry.scan().is_empty(),
            "a retired root no longer reports"
        );

        std::thread::sleep(Duration::from_millis(20));
        write(&two.path().join("b.txt"), "changed and still watched");
        assert_eq!(
            registry.scan(),
            vec![DirWatchEvent::Changed(two.path().to_path_buf())],
            "the surviving root still reports"
        );
    }

    #[test]
    fn dir_watcher_thread_sends_events_until_the_receiver_drops() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        write(&dir.path().join("doc.txt"), "hello");
        let root = dir.path().to_path_buf();

        let registry: SharedDirWatchRegistry = Arc::new(Mutex::new(DirWatchRegistry::new()));
        registry.lock().expect("lock").insert(&root);

        let (sender, receiver) = channel();
        std::thread::spawn(move || run_dir_watcher(registry, sender, Duration::from_millis(10)));

        std::thread::sleep(Duration::from_millis(30));
        write(&root.join("new.txt"), "appeared");
        std::thread::sleep(Duration::from_millis(60));

        let event = receiver
            .try_recv()
            .expect("the workspace watcher reports the change");
        assert_eq!(event, DirWatchEvent::Changed(root));

        drop(receiver);
        std::thread::sleep(Duration::from_millis(60));
    }
}
