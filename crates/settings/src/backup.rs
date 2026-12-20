//! Crash-recovery snapshots of unsaved documents.
//!
//! The application periodically snapshots every buffer with unsaved work —
//! a modified file or an untitled document — into the per-user backup
//! directory (see [`crate::user_backup_dir`]). A clean exit removes the
//! snapshots it has nothing to say about; a crash leaves them behind, so
//! the next start can offer the user their unsaved work back.
//!
//! One file per buffer, `*.toml`, written with the same atomic-replace
//! protocol as every other file in this crate: a failed snapshot write
//! never damages anything, and a half-written snapshot is a temporary file
//! that never reaches its final name. Malformed snapshot files (a snapshot
//! is ours, so this means disk damage or tampering) are skipped by
//! [`BackupStore::load_all`] and never crash the start-up path.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;
use crate::migrate::CURRENT_SCHEMA_VERSION;
use crate::store::atomic_write;

/// Hard cap on the text one snapshot stores, in characters. A larger buffer
/// is skipped with its key left in place: the cost of re-entering hours of
/// typing is high, but snapshotting a 500 MB buffer into a TOML file on
/// every tick would hurt exactly the users this feature protects.
pub const SNAPSHOT_TEXT_MAX: usize = 20_000_000;

/// One unsaved buffer's snapshot: what the editor was holding, where the
/// buffer came from, and when the snapshot was taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotDocument {
    /// The stable per-tab key this snapshot belongs to. The application
    /// generates it when the tab is created and keeps it for the tab's
    /// lifetime, so successive snapshots overwrite each other and a
    /// recovered tab keeps the same key.
    pub key: String,
    /// The file this buffer was loaded from or last saved to, when it has
    /// one. Untitled buffers snapshot with `None`.
    pub path: Option<PathBuf>,
    /// The encoding name of the document's detection (the display label,
    /// e.g. `"UTF-8"` or `"ANSI (Windows-1252)"`).
    pub encoding: String,
    /// Whether the document's detection saw a byte-order mark.
    pub had_bom: bool,
    /// The encoding the user selected explicitly, when that happened,
    /// stored under the same display-label convention.
    pub selected: Option<String>,
    /// The buffer text.
    pub text: String,
    /// Unix timestamp (seconds) of the snapshot, for the recovery dialog.
    pub saved_at: i64,
}

/// The on-disk snapshot payload.
#[derive(Debug, Serialize, Deserialize)]
struct StoredSnapshot {
    schema_version: u32,
    snapshot: StoredSnapshotBody,
}

/// The snapshot body, mirroring [`SnapshotDocument`] with string-typed
/// paths.
#[derive(Debug, Serialize, Deserialize)]
struct StoredSnapshotBody {
    key: String,
    path: Option<String>,
    encoding: String,
    had_bom: bool,
    selected: Option<String>,
    text: String,
    saved_at: i64,
}

impl StoredSnapshotBody {
    fn from_document(document: &SnapshotDocument) -> Self {
        StoredSnapshotBody {
            key: document.key.clone(),
            path: document
                .path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            encoding: document.encoding.clone(),
            had_bom: document.had_bom,
            selected: document.selected.clone(),
            text: document.text.clone(),
            saved_at: document.saved_at,
        }
    }

    fn into_document(self) -> SnapshotDocument {
        SnapshotDocument {
            key: self.key,
            path: self.path.filter(|path| !path.is_empty()).map(PathBuf::from),
            encoding: self.encoding,
            had_bom: self.had_bom,
            selected: self.selected.filter(|name| !name.is_empty()),
            text: self.text,
            saved_at: self.saved_at,
        }
    }
}

/// Renders `document` as TOML with the schema header.
fn render(document: &SnapshotDocument) -> Result<String, SettingsError> {
    let body = toml::to_string_pretty(&StoredSnapshot {
        schema_version: CURRENT_SCHEMA_VERSION,
        snapshot: StoredSnapshotBody::from_document(document),
    })
    .map_err(|error| {
        SettingsError::io(
            "failed to serialize a crash-recovery snapshot as TOML",
            std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()),
        )
    })?;
    Ok(format!(
        "# Notepad++++ crash-recovery snapshot. The application rewrites\n\
         # and removes this file; hand edits are lost.\n\n{body}"
    ))
}

/// Parses one snapshot file's contents.
fn parse(raw: &str, path: &Path) -> Result<SnapshotDocument, SettingsError> {
    let malformed = |reason: String| SettingsError::Malformed {
        path: path.to_path_buf(),
        reason,
    };
    let parsed: StoredSnapshot =
        toml::from_str(raw).map_err(|error: toml::de::Error| malformed(error.to_string()))?;
    if parsed.schema_version > CURRENT_SCHEMA_VERSION {
        return Err(SettingsError::NewerSchema {
            path: path.to_path_buf(),
            found: parsed.schema_version,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }
    if parsed.snapshot.key.is_empty() {
        return Err(malformed("the snapshot has no key".to_string()));
    }
    Ok(parsed.snapshot.into_document())
}

/// The crash-recovery snapshot directory.
///
/// The store is stateless: every call works directly on the directory at
/// [`dir`](Self::dir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupStore {
    dir: PathBuf,
}

impl BackupStore {
    /// Builds a store for the platform's per-user backup directory (see
    /// [`crate::user_backup_dir`]).
    pub fn user_default() -> Result<Self, SettingsError> {
        crate::user_backup_dir().map(|dir| BackupStore { dir })
    }

    /// Builds a store for an explicit directory. Tests and portable
    /// installs use this to avoid touching the user's real backups.
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        BackupStore { dir: dir.into() }
    }

    /// The directory this store writes snapshots into.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes `document`'s snapshot file, replacing any previous snapshot
    /// with the same key atomically.
    ///
    /// A [`SNAPSHOT_TEXT_MAX`]-capped buffer is still written, truncated:
    /// partial recovery beats none, and the truncation is what the cap
    /// means. The file is named `<key>.toml`, so the key must be a safe
    /// file name; the application generates the keys.
    pub fn save(&self, document: &SnapshotDocument) -> Result<PathBuf, SettingsError> {
        if document.key.is_empty()
            || document.key.chars().any(|ch| {
                ch == '/'
                    || ch == '\\'
                    || ch == '.' && (document.key == "." || document.key == "..")
            })
        {
            return Err(SettingsError::io(
                "a snapshot key must be a plain file name",
                std::io::Error::new(std::io::ErrorKind::InvalidInput, document.key.clone()),
            ));
        }
        let mut stored = document.clone();
        stored.text.truncate(SNAPSHOT_TEXT_MAX);
        let target = self.dir.join(format!("{}.toml", stored.key));
        let payload = render(&stored)?;
        atomic_write(&target, payload.as_bytes())?;
        Ok(target)
    }

    /// Removes the snapshot for `key`. A missing file is fine: removing a
    /// snapshot that was never written is the common no-op case.
    pub fn remove(&self, key: &str) -> Result<(), SettingsError> {
        let target = self.dir.join(format!("{key}.toml"));
        match std::fs::remove_file(&target) {
            Ok(()) => Ok(()),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(SettingsError::io(
                format!("failed to remove {}", target.display()),
                source,
            )),
        }
    }

    /// Loads every readable snapshot in the directory, newest first.
    ///
    /// Malformed and newer-schema files are skipped — a snapshot is
    /// written by this application, so such a file means damage, and
    /// refusing to start over it would hurt the user more than losing the
    /// file. Temporaries (`.tmp-` prefixes left by a crashed write) never
    /// load because they do not match the final-name pattern until
    /// renamed.
    pub fn load_all(&self) -> Vec<SnapshotDocument> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut snapshots = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext != "toml") {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(document) = parse(&raw, &path) {
                snapshots.push(document);
            }
        }
        snapshots.sort_by_key(|document| std::cmp::Reverse(document.saved_at));
        snapshots
    }

    /// Removes every snapshot file in the directory, used after the user
    /// declines recovery or after a restore consumed them.
    pub fn clear_all(&self) -> Result<(), SettingsError> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext != "toml") {
                continue;
            }
            std::fs::remove_file(&path).map_err(|source| {
                SettingsError::io(format!("failed to remove {}", path.display()), source)
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn document(key: &str, text: &str) -> SnapshotDocument {
        SnapshotDocument {
            key: key.to_string(),
            path: Some(PathBuf::from("/docs/notes.txt")),
            encoding: "UTF-8".to_string(),
            had_bom: false,
            selected: None,
            text: text.to_string(),
            saved_at: 1_800_000_000,
        }
    }

    fn store(dir: &tempfile::TempDir) -> BackupStore {
        BackupStore::at(dir.path().join("backups"))
    }

    #[test]
    fn snapshot_round_trips() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        let original = SnapshotDocument {
            path: None,
            selected: Some("UTF-16 LE".to_string()),
            had_bom: true,
            ..document("unsaved-1", "work in progress\nsecond line")
        };
        store.save(&original).expect("save the snapshot");

        let loaded = store.load_all();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0], original, "the snapshot round-trips exactly");
    }

    #[test]
    fn later_snapshots_replace_earlier_ones_by_key() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        store
            .save(&document("unsaved-1", "first draft"))
            .expect("save");
        store
            .save(&SnapshotDocument {
                text: "second draft".to_string(),
                ..document("unsaved-1", "first draft")
            })
            .expect("save again");

        let loaded = store.load_all();
        assert_eq!(loaded.len(), 1, "one file per key");
        assert_eq!(loaded[0].text, "second draft");
    }

    #[test]
    fn load_all_orders_newest_first_and_skips_garbage() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        let mut older = document("unsaved-1", "old");
        older.saved_at = 1_000_000_000;
        let mut newer = document("unsaved-2", "new");
        newer.saved_at = 1_900_000_000;
        store.save(&older).expect("save older");
        store.save(&newer).expect("save newer");
        std::fs::write(store.dir().join("broken.toml"), "not [ toml =====").expect("write garbage");

        let loaded = store.load_all();
        assert_eq!(loaded.len(), 2, "the malformed file is skipped");
        assert_eq!(loaded[0].key, "unsaved-2", "newest first");
        assert_eq!(loaded[1].key, "unsaved-1");
    }

    #[test]
    fn remove_is_a_no_op_for_missing_snapshots() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        store.remove("unsaved-9").expect("removing nothing is fine");
        store.save(&document("unsaved-1", "kept")).expect("save");
        store.remove("unsaved-1").expect("remove the snapshot");
        assert!(store.load_all().is_empty());
    }

    #[test]
    fn clear_all_removes_only_snapshot_files() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        store.save(&document("unsaved-1", "a")).expect("save a");
        store.save(&document("unsaved-2", "b")).expect("save b");
        let keeper = store.dir().join("keeper.txt");
        std::fs::write(&keeper, "not a snapshot").expect("write a foreign file");

        store.clear_all().expect("clear the snapshots");
        assert!(store.load_all().is_empty());
        assert!(keeper.exists(), "foreign files stay");
    }

    #[test]
    fn unsafe_keys_are_rejected() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        let error = store
            .save(&document("nested/escape", "nope"))
            .expect_err("path separators must be rejected");
        assert!(matches!(error, SettingsError::Io { .. }));
    }

    #[test]
    fn oversized_text_is_truncated_not_dropped() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        let big = document("unsaved-1", &"x".repeat(SNAPSHOT_TEXT_MAX + 10));
        store.save(&big).expect("save the oversized snapshot");
        let loaded = store.load_all();
        assert_eq!(loaded[0].text.len(), SNAPSHOT_TEXT_MAX);
    }

    #[test]
    fn a_newer_schema_file_is_skipped_not_fatal() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        store.save(&document("unsaved-1", "kept")).expect("save");
        let newer = store.dir().join("future.toml");
        std::fs::write(
            &newer,
            toml::to_string_pretty(&StoredSnapshot {
                schema_version: CURRENT_SCHEMA_VERSION + 1,
                snapshot: StoredSnapshotBody::from_document(&document("future", "x")),
            })
            .expect("serialize probe"),
        )
        .expect("write probe file");

        let loaded = store.load_all();
        assert_eq!(loaded.len(), 1, "only the current-schema file loads");
        assert_eq!(loaded[0].key, "unsaved-1");
    }

    #[test]
    fn save_and_load_preserve_the_timestamp() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let store = store(&dir);
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or(Duration::from_secs(0))
            .as_secs() as i64;
        let mut snapshot = document("unsaved-1", "stamped");
        snapshot.saved_at = now;
        store.save(&snapshot).expect("save");
        assert_eq!(store.load_all()[0].saved_at, now);
    }
}
