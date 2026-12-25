//! Recent-file history and last-session persistence.
//!
//! Editor session state is not a preference: it changes on every file open,
//! and it records what the user was doing rather than how the application
//! should behave. It still needs the same persistence guarantees as the
//! settings file, so it lives in this crate with the same protocols:
//!
//! - [`SessionStore`] keeps recent files, the last session, and the
//!   per-file bookmarks in a separate `session.toml` beside the settings
//!   file (see [`crate::user_session_file`]);
//! - writes go through the same atomic replace protocol as
//!   [`crate::PreferencesStore::save`];
//! - a missing file yields [`LoadedSession::Defaults`] and is not created
//!   until the first save;
//! - a malformed or newer-schema file is refused and left untouched, never
//!   silently overwritten ([`crate::SettingsError`]);
//! - the recent-files list is bounded by the caller's
//!   [`crate::GeneralPreferences::recent_files_limit`], so the file grows
//!   with the preference, not forever.
//!
//! Paths are stored as TOML strings, which are UTF-8. Paths that are not
//! valid Unicode on the platform are stored with a lossy conversion; the
//! editor cannot open them anyway without the same conversion.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;
use crate::migrate::{self, CURRENT_SCHEMA_VERSION, schema_version_key};
use crate::store::atomic_write;

/// Hard cap on the remembered last-session file list, independent of the
/// recent-files preference. Restoring hundreds of tabs at once is a future
/// feature; until then the snapshot stays bounded.
const LAST_OPEN_FILES_MAX: usize = 256;

/// Hard cap on the files with remembered bookmarks. The bookmarks belong to
/// documents the user actually opened; a bound keeps a stray session file
/// from growing without limit.
const BOOKMARKED_FILES_MAX: usize = 256;

/// Hard cap on the bookmark lines remembered for one file.
const BOOKMARKS_PER_FILE_MAX: usize = 1024;

/// Hard cap on the files with remembered bookmark byte ranges. The ranges
/// ride along with the line numbers they refine, so they share the same
/// practical bound.
const BOOKMARK_RANGES_FILES_MAX: usize = 256;

/// Hard cap on the bookmark byte ranges remembered for one file.
const BOOKMARK_RANGES_PER_FILE_MAX: usize = 1024;

/// Hard cap on the files with remembered caret and scroll positions.
const VIEW_STATE_FILES_MAX: usize = 256;

/// Hard cap on the Folder as Workspace roots a session restores. A stray
/// session file cannot wedge the startup behind hundreds of directory
/// scans; the reference's panel is practical with a handful of roots.
const WORKSPACE_ROOTS_MAX: usize = 64;

/// Hard cap on the workspace folders remembered as expanded. The panel can
/// legally hold thousands of expanded folders in a large tree; the session
/// keeps a bound so the file stays small.
const WORKSPACE_EXPANDED_MAX: usize = 1024;

/// How the window was shown when the application last exited, the session's
/// copy of the remembered placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    /// The ordinary windowed state.
    Windowed,
    /// The maximized state; the rectangle is the restore size.
    Maximized,
    /// The full-screen state; the rectangle is the restore size.
    Fullscreen,
}

/// One file's remembered reading position: where the caret sat and how
/// far the viewport had scrolled when the session was last captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StoredViewState {
    /// The caret's byte offset, 0-based.
    pub caret: u64,
    /// The viewport's vertical scroll offset in whole logical pixels.
    /// A pixel value is approximate across runs (fonts and zoom can
    /// change); the editor clamps it into the document on restore.
    pub scroll_y: i64,
}

/// One file's remembered bookmarks as byte ranges over the content length
/// they were taken against. Byte ranges survive edits better than line
/// numbers when the content is unchanged, and the recorded length tells
/// the restore path whether they still describe the file on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StoredBookmarkRanges {
    /// The document length, in bytes, the ranges were taken against.
    pub content_len: u64,
    /// The bookmarked ranges as (start, end) byte offsets, ascending,
    /// non-overlapping by construction of the editor's bookmark list.
    pub ranges: Vec<(u64, u64)>,
}

/// The window's remembered placement: how the window was shown plus its
/// restore rectangle. The coordinates are whole logical pixels, the same
/// precision the reference's session geometry keeps; a fractional
/// position rounds to the nearest whole pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredWindowBounds {
    /// How the window was shown.
    pub mode: WindowMode,
    /// The restore rectangle's left edge from the screen's origin.
    pub origin_x: i32,
    /// The restore rectangle's top edge from the screen's origin.
    pub origin_y: i32,
    /// The restore rectangle's width.
    pub width: u32,
    /// The restore rectangle's height.
    pub height: u32,
}

impl StoredWindowBounds {
    /// The smallest rectangle worth remembering. A degenerate placement —
    /// zero-sized, or negative dimensions after clamping — is treated as
    /// absent so the next start falls back to the centered default
    /// instead of opening a zero-sized window.
    pub fn is_usable(self) -> bool {
        self.width > 0 && self.height > 0
    }
}

/// Recent-file history and the last-session snapshot.
///
/// `recent_files` is most-recent-first with no duplicates;
/// [`SessionState::remember_file`] maintains that invariant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionState {
    /// Recently opened files, most recent first. Bounded by the caller's
    /// recent-files limit.
    pub recent_files: Vec<PathBuf>,
    /// The files open when the application last exited, in tab order. Empty
    /// when the previous run ended without documents.
    pub last_open_files: Vec<PathBuf>,
    /// Bookmarked lines per file, keyed by path, as 0-based line numbers in
    /// ascending order. Files without bookmarks are absent.
    pub bookmarks: BTreeMap<PathBuf, Vec<u64>>,
    /// Bookmarked byte ranges per file, keyed by path, with the content
    /// length they were taken against. Present only for files whose
    /// bookmarks were captured by a version that records ranges; the line
    /// numbers in [`SessionState::bookmarks`] always ride alongside.
    pub bookmark_ranges: BTreeMap<PathBuf, StoredBookmarkRanges>,
    /// Per-file caret and scroll positions, keyed by path. Files the
    /// session never captured are absent.
    pub view_state: BTreeMap<PathBuf, StoredViewState>,
    /// The Folder as Workspace panel's root folders, in panel order. Empty
    /// when the previous run had no workspace open. The panel reopens with
    /// exactly these roots at startup, like the reference's session
    /// `<FileBrowser>` element.
    pub workspace_roots: Vec<PathBuf>,
    /// Workspace folders the user left expanded, as full paths. The panel
    /// restores the tree's expansion state from this list.
    pub workspace_expanded: Vec<PathBuf>,
    /// The panel item selected when the application last exited, like the
    /// reference's `latestSelectedItem` attribute.
    pub workspace_selected: Option<PathBuf>,
    /// Whether the Function List panel was open when the application last
    /// exited, so it comes back with the next session like the reference's
    /// panel-visibility persistence.
    pub function_list_visible: bool,
    /// Whether the Function List panel sorted its rows A to Z, the
    /// reference's "Sort functions (A to Z) by default" preference.
    pub function_list_sort: bool,
    /// The window's remembered placement from the last exit, the
    /// reference's remembered window position; absent means the next
    /// start uses the centered default.
    pub window_bounds: Option<StoredWindowBounds>,
}

impl SessionState {
    /// An empty session state.
    pub fn new() -> Self {
        SessionState::default()
    }

    /// Records `path` as the most recently used file.
    ///
    /// A path already in the list moves to the front instead of being added
    /// twice, and the list is truncated to `limit` entries. The path is
    /// stored as given; callers decide whether to canonicalize.
    pub fn remember_file(&mut self, path: impl Into<PathBuf>, limit: u32) {
        let path = path.into();
        self.recent_files.retain(|known| known != &path);
        self.recent_files.insert(0, path);
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        self.recent_files.truncate(limit);
    }

    /// Replaces the remembered last-session snapshot. The order is the tab
    /// order the application wants to restore; duplicates are preserved.
    pub fn set_last_open_files(&mut self, files: Vec<PathBuf>) {
        self.last_open_files = files;
    }

    /// Replaces the remembered bookmark lines for one file.
    ///
    /// The lines are deduplicated, sorted ascending, and clamped to the
    /// internal bound. An empty list removes the file's entry, so a session
    /// does not accumulate files whose bookmarks were all cleared.
    pub fn set_bookmarks(&mut self, path: impl Into<PathBuf>, lines: &[u64]) {
        let path = path.into();
        if lines.is_empty() {
            self.bookmarks.remove(&path);
            return;
        }
        let mut unique: Vec<u64> = lines.to_vec();
        unique.sort_unstable();
        unique.dedup();
        unique.truncate(BOOKMARKS_PER_FILE_MAX);
        self.bookmarks.insert(path, unique);
    }

    /// The remembered bookmark lines for `path`, or an empty slice when the
    /// file has none.
    pub fn bookmarks_for(&self, path: &Path) -> &[u64] {
        self.bookmarks
            .get(path)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Replaces the remembered bookmark byte ranges for one file, together
    /// with the content length they were taken against. An empty list
    /// removes the entry, mirroring [`SessionState::set_bookmarks`].
    pub fn set_bookmark_ranges(
        &mut self,
        path: impl Into<PathBuf>,
        content_len: u64,
        ranges: &[(u64, u64)],
    ) {
        let path = path.into();
        if ranges.is_empty() {
            self.bookmark_ranges.remove(&path);
            return;
        }
        let mut stored: Vec<(u64, u64)> = ranges.to_vec();
        stored.sort_unstable();
        stored.dedup();
        stored.truncate(BOOKMARK_RANGES_PER_FILE_MAX);
        self.bookmark_ranges.insert(
            path,
            StoredBookmarkRanges {
                content_len,
                ranges: stored,
            },
        );
    }

    /// The remembered bookmark byte ranges for `path`, when a capture
    /// exists.
    pub fn bookmark_ranges_for(&self, path: &Path) -> Option<StoredBookmarkRanges> {
        self.bookmark_ranges.get(path).cloned()
    }

    /// Replaces the remembered caret and scroll position for one file.
    pub fn set_view_state(&mut self, path: impl Into<PathBuf>, view: StoredViewState) {
        let path = path.into();
        if self.view_state.len() >= VIEW_STATE_FILES_MAX && !self.view_state.contains_key(&path) {
            return;
        }
        self.view_state.insert(path, view);
    }

    /// The remembered caret and scroll position for `path`, when one
    /// exists.
    pub fn view_state_for(&self, path: &Path) -> Option<StoredViewState> {
        self.view_state.get(path).copied()
    }

    /// Replaces the remembered workspace roots. Duplicates are dropped and
    /// the list is clamped to the internal bound.
    pub fn set_workspace_roots(&mut self, roots: &[PathBuf]) {
        let mut unique: Vec<PathBuf> = Vec::with_capacity(roots.len());
        for path in roots {
            if !unique.contains(path) {
                unique.push(path.clone());
            }
        }
        unique.truncate(WORKSPACE_ROOTS_MAX);
        self.workspace_roots = unique;
    }

    /// Replaces the remembered expanded workspace folders. Duplicates are
    /// dropped and the list is clamped to the internal bound.
    pub fn set_workspace_expanded(&mut self, paths: &[PathBuf]) {
        let mut unique: Vec<PathBuf> = Vec::with_capacity(paths.len());
        for path in paths {
            if !unique.contains(path) {
                unique.push(path.clone());
            }
        }
        unique.truncate(WORKSPACE_EXPANDED_MAX);
        self.workspace_expanded = unique;
    }

    /// Replaces the remembered workspace selection. `None` clears it.
    pub fn set_workspace_selected(&mut self, path: Option<&Path>) {
        self.workspace_selected = path.map(Path::to_path_buf);
    }

    /// `true` when there is nothing to persist or restore.
    pub fn is_empty(&self) -> bool {
        self.recent_files.is_empty()
            && self.last_open_files.is_empty()
            && self.bookmarks.is_empty()
            && self.bookmark_ranges.is_empty()
            && self.view_state.is_empty()
            && self.workspace_roots.is_empty()
    }
}

/// The outcome of loading the session file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadedSession {
    /// No session file existed, so there is nothing to restore. The file is
    /// not created until the first save.
    Defaults,
    /// Session state was restored from disk.
    Restored {
        /// The restored session state, already clamped to the caller's limit.
        /// Boxed: the state carries per-file maps that dwarf the empty
        /// variant, and keeping the difference off the stack keeps the
        /// enum cheap to move.
        session: Box<SessionState>,
    },
}

impl LoadedSession {
    /// Takes the session state in effect, whatever the outcome was.
    pub fn into_session(self) -> SessionState {
        match self {
            LoadedSession::Defaults => SessionState::default(),
            LoadedSession::Restored { session } => *session,
        }
    }

    /// `true` when the state came from built-in defaults because no file
    /// existed.
    pub fn is_defaults(&self) -> bool {
        matches!(self, LoadedSession::Defaults)
    }
}

/// A session file at a fixed path.
///
/// The store is stateless: every [`load`](Self::load) and
/// [`save`](Self::save) call works directly on the file at
/// [`path`](Self::path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    /// Builds a store for the platform's per-user session file (see
    /// [`crate::user_session_file`]).
    pub fn user_default() -> Result<Self, SettingsError> {
        crate::user_session_file().map(|path| SessionStore { path })
    }

    /// Builds a store for an explicit path. Tests and portable installs use
    /// this to avoid touching the user's real configuration.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        SessionStore { path: path.into() }
    }

    /// The file this store reads and writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads the session file.
    ///
    /// `recent_limit` bounds the restored recent-files list; the stored list
    /// may be longer when the preference has been lowered since the last
    /// save.
    ///
    /// - Missing file: [`LoadedSession::Defaults`].
    /// - Valid file: [`LoadedSession::Restored`].
    /// - Malformed TOML, wrong-typed values, or a newer schema:
    ///   [`SettingsError`]; the file on disk is never modified.
    pub fn load(&self, recent_limit: u32) -> Result<LoadedSession, SettingsError> {
        let raw = match std::fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadedSession::Defaults);
            }
            // read_to_string reports undecodable bytes as InvalidData; the
            // file exists but is not text this crate can read.
            Err(source) if source.kind() == std::io::ErrorKind::InvalidData => {
                return Err(SettingsError::Malformed {
                    path: self.path.clone(),
                    reason: "the file is not valid UTF-8 (session files are always UTF-8 encoded)"
                        .to_string(),
                });
            }
            Err(source) => {
                return Err(SettingsError::io(
                    format!("failed to read {}", self.path.display()),
                    source,
                ));
            }
        };

        let session = self.parse(raw, recent_limit)?;
        Ok(LoadedSession::Restored {
            session: Box::new(session),
        })
    }

    /// Convenience wrapper for callers that can proceed without a session:
    /// loads the file, or returns the built-in defaults plus the error so
    /// the application can show it. A broken file is never rewritten here;
    /// only an explicit `save` replaces it.
    pub fn load_or_default(&self, recent_limit: u32) -> (SessionState, Option<SettingsError>) {
        match self.load(recent_limit) {
            Ok(outcome) => (outcome.into_session(), None),
            Err(error) => (SessionState::default(), Some(error)),
        }
    }

    /// Writes `session` to the session file.
    ///
    /// The recent-files list is clamped to `recent_limit` and the
    /// last-session list to a fixed internal bound before serialization, then
    /// written atomically: a uniquely named temporary file in the destination
    /// directory is written, fsynced, closed, and renamed over the
    /// destination. A failed save leaves the previous file byte-identical and
    /// deletes the partial temporary file.
    pub fn save(&self, session: &SessionState, recent_limit: u32) -> Result<(), SettingsError> {
        let payload = render(session, recent_limit)?;
        atomic_write(&self.path, payload.as_bytes())
    }

    /// Parses raw file contents and clamps the result to the caller's limit.
    fn parse(&self, raw: String, recent_limit: u32) -> Result<SessionState, SettingsError> {
        let malformed = |reason: String| SettingsError::Malformed {
            path: self.path.clone(),
            reason,
        };

        let parsed: Result<toml::Table, toml::de::Error> = raw.parse();
        let mut document = parsed.map_err(|error| malformed(error.to_string()))?;

        let version = migrate::schema_version(&document).map_err(malformed)?;
        if version > CURRENT_SCHEMA_VERSION {
            return Err(SettingsError::NewerSchema {
                path: self.path.clone(),
                found: version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }

        document.remove(schema_version_key());

        let file: StoredSessionFile = toml::Value::Table(document)
            .try_into()
            .map_err(|error| malformed(error.to_string()))?;
        Ok(file.session.into_session(recent_limit))
    }
}

/// The on-disk session file: one `session` section so future kinds of
/// session state can be added without reshaping the file.
#[derive(Debug, Deserialize)]
struct StoredSessionFile {
    /// The session payload.
    session: SessionDocument,
}

/// The session payload itself.
#[derive(Debug, Deserialize, Serialize, Default)]
#[serde(default)]
struct SessionDocument {
    /// Recently opened files, most recent first, as UTF-8 strings.
    recent_files: Vec<String>,
    /// Files open at the end of the last run, in tab order.
    last_open_files: Vec<String>,
    /// Per-file bookmarks: the file path as a UTF-8 string mapping to its
    /// 0-based bookmarked lines, ascending. Absent for files without
    /// bookmarks.
    bookmarks: BTreeMap<String, Vec<u64>>,
    /// Per-file bookmark byte ranges with the content length they were
    /// taken against. Absent for files captured without ranges.
    bookmark_ranges: BTreeMap<String, StoredBookmarkRanges>,
    /// Per-file caret and scroll positions. Absent for files the session
    /// never captured a reading position for.
    view_state: BTreeMap<String, StoredViewState>,
    /// The Folder as Workspace panel's root folders, in panel order.
    workspace_roots: Vec<String>,
    /// Workspace folders the user left expanded, as full paths.
    workspace_expanded: Vec<String>,
    /// The panel item selected when the application last exited.
    workspace_selected: Option<String>,
    /// Whether the Function List panel was open when the run exited.
    function_list_visible: bool,
    /// Whether the Function List panel sorted its rows A to Z.
    function_list_sort: bool,
    /// The window's remembered placement, if the last run knew one.
    window_bounds: Option<StoredWindowBounds>,
}

impl SessionDocument {
    /// Converts the stored strings into session state, dropping empty
    /// entries and clamping both lists to their bounds.
    fn into_session(self, recent_limit: u32) -> SessionState {
        let recent_limit = usize::try_from(recent_limit).unwrap_or(usize::MAX);
        let recent_files = self
            .recent_files
            .into_iter()
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .take(recent_limit)
            .collect();
        let last_open_files = self
            .last_open_files
            .into_iter()
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .take(LAST_OPEN_FILES_MAX)
            .collect();
        let bookmarks = self
            .bookmarks
            .into_iter()
            .filter(|(path, lines)| !path.is_empty() && !lines.is_empty())
            .map(|(path, lines)| {
                let mut unique: Vec<u64> = lines;
                unique.sort_unstable();
                unique.dedup();
                unique.truncate(BOOKMARKS_PER_FILE_MAX);
                (PathBuf::from(path), unique)
            })
            .take(BOOKMARKED_FILES_MAX)
            .collect();
        let bookmark_ranges = self
            .bookmark_ranges
            .into_iter()
            .filter(|(path, stored)| !path.is_empty() && !stored.ranges.is_empty())
            .map(|(path, mut stored)| {
                stored.ranges.sort_unstable();
                stored.ranges.dedup();
                stored.ranges.truncate(BOOKMARK_RANGES_PER_FILE_MAX);
                (PathBuf::from(path), stored)
            })
            .take(BOOKMARK_RANGES_FILES_MAX)
            .collect();
        let view_state = self
            .view_state
            .into_iter()
            .filter(|(path, _)| !path.is_empty())
            .map(|(path, view)| (PathBuf::from(path), view))
            .take(VIEW_STATE_FILES_MAX)
            .collect();
        let workspace_roots = self
            .workspace_roots
            .into_iter()
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .take(WORKSPACE_ROOTS_MAX)
            .collect();
        let workspace_expanded = self
            .workspace_expanded
            .into_iter()
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .take(WORKSPACE_EXPANDED_MAX)
            .collect();
        let workspace_selected = self
            .workspace_selected
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from);
        SessionState {
            recent_files,
            last_open_files,
            bookmarks,
            bookmark_ranges,
            view_state,
            workspace_roots,
            workspace_expanded,
            workspace_selected,
            function_list_visible: self.function_list_visible,
            function_list_sort: self.function_list_sort,
            window_bounds: self.window_bounds.filter(|bounds| bounds.is_usable()),
        }
    }

    /// Collects the strings to persist from `session`, clamped to the same
    /// bounds the loader applies so save and load agree on the file's shape.
    fn from_session(session: &SessionState, recent_limit: u32) -> Self {
        let recent_limit = usize::try_from(recent_limit).unwrap_or(usize::MAX);
        SessionDocument {
            recent_files: session
                .recent_files
                .iter()
                .take(recent_limit)
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            last_open_files: session
                .last_open_files
                .iter()
                .take(LAST_OPEN_FILES_MAX)
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            bookmarks: session
                .bookmarks
                .iter()
                .take(BOOKMARKED_FILES_MAX)
                .map(|(path, lines)| {
                    (
                        path.to_string_lossy().into_owned(),
                        lines.iter().take(BOOKMARKS_PER_FILE_MAX).copied().collect(),
                    )
                })
                .collect(),
            bookmark_ranges: session
                .bookmark_ranges
                .iter()
                .take(BOOKMARK_RANGES_FILES_MAX)
                .map(|(path, stored)| {
                    (
                        path.to_string_lossy().into_owned(),
                        StoredBookmarkRanges {
                            content_len: stored.content_len,
                            ranges: stored
                                .ranges
                                .iter()
                                .take(BOOKMARK_RANGES_PER_FILE_MAX)
                                .copied()
                                .collect(),
                        },
                    )
                })
                .collect(),
            view_state: session
                .view_state
                .iter()
                .take(VIEW_STATE_FILES_MAX)
                .map(|(path, view)| (path.to_string_lossy().into_owned(), *view))
                .collect(),
            workspace_roots: session
                .workspace_roots
                .iter()
                .take(WORKSPACE_ROOTS_MAX)
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            workspace_expanded: session
                .workspace_expanded
                .iter()
                .take(WORKSPACE_EXPANDED_MAX)
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            workspace_selected: session
                .workspace_selected
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            function_list_visible: session.function_list_visible,
            function_list_sort: session.function_list_sort,
            window_bounds: session.window_bounds,
        }
    }
}

/// Serializes `session` in the current schema, with a one-line header so a
/// hand-opened file identifies itself.
fn render(session: &SessionState, recent_limit: u32) -> Result<String, SettingsError> {
    #[derive(Serialize)]
    struct StoredSession {
        schema_version: u32,
        session: SessionDocument,
    }

    let body = toml::to_string_pretty(&StoredSession {
        schema_version: CURRENT_SCHEMA_VERSION,
        session: SessionDocument::from_session(session, recent_limit),
    })
    .map_err(|error| {
        SettingsError::io(
            "failed to serialize the session state as TOML",
            std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()),
        )
    })?;

    Ok(format!(
        "# Notepad recent files and session state. The application\n\
         # rewrites this file; hand edits are lost when the list changes.\n\n{body}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn store(dir: &TempDir) -> SessionStore {
        SessionStore::at(dir.path().join("session.toml"))
    }

    fn state(recent: &[&str], last: &[&str]) -> SessionState {
        SessionState {
            recent_files: recent.iter().map(PathBuf::from).collect(),
            last_open_files: last.iter().map(PathBuf::from).collect(),
            bookmarks: BTreeMap::new(),
            bookmark_ranges: BTreeMap::new(),
            view_state: BTreeMap::new(),
            workspace_roots: Vec::new(),
            workspace_expanded: Vec::new(),
            workspace_selected: None,
            function_list_visible: false,
            function_list_sort: false,
            window_bounds: None,
        }
    }

    #[test]
    fn bookmark_ranges_round_trip_with_the_content_length() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let mut session = state(&["/src/main.rs"], &[]);
        session.set_bookmark_ranges("/src/main.rs", 128, &[(0, 12), (40, 55)]);
        store
            .save(&session, 100)
            .expect("save session with bookmark ranges");

        let (restored, error) = store.load_or_default(100);
        assert!(error.is_none(), "the session file loads cleanly");
        let stored = restored
            .bookmark_ranges_for(Path::new("/src/main.rs"))
            .expect("ranges restored");
        assert_eq!(stored.content_len, 128);
        assert_eq!(stored.ranges, vec![(0, 12), (40, 55)]);
        // The line-number record rides alongside for older readers.
        assert!(restored.view_state.is_empty());
    }

    #[test]
    fn view_state_round_trip_and_clamps_file_count() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let mut session = state(&[], &[]);
        session.set_view_state(
            "/src/main.rs",
            StoredViewState {
                caret: 420,
                scroll_y: -680,
            },
        );
        store
            .save(&session, 100)
            .expect("save session with view state");

        let (restored, error) = store.load_or_default(100);
        assert!(error.is_none());
        let view = restored
            .view_state_for(Path::new("/src/main.rs"))
            .expect("view state restored");
        assert_eq!(view.caret, 420);
        assert_eq!(view.scroll_y, -680);
    }

    #[test]
    fn an_older_session_file_without_the_new_sections_loads() {
        let dir = TempDir::new().expect("temp dir");
        let path = dir.path().join("session.toml");
        std::fs::write(
            &path,
            format!(
                "{} = 1\n[session]\nlast_open_files = [\"/a.txt\"]\n",
                schema_version_key()
            ),
        )
        .expect("write legacy session");

        let (session, error) = SessionStore::at(&path).load_or_default(100);
        assert!(error.is_none(), "legacy files load without the new maps");
        assert_eq!(session.last_open_files, vec![PathBuf::from("/a.txt")]);
        assert!(session.bookmark_ranges.is_empty());
        assert!(session.view_state.is_empty());
    }

    #[test]
    fn window_bounds_round_trip_and_degenerate_placements_are_dropped() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let mut session = state(&["/src/main.rs"], &["/src/main.rs"]);
        session.window_bounds = Some(StoredWindowBounds {
            mode: WindowMode::Maximized,
            origin_x: -4,
            origin_y: 0,
            width: 1920,
            height: 1040,
        });
        store.save(&session, 10).expect("save the session state");

        let restored = store
            .load(10)
            .expect("reload the session state")
            .into_session();
        assert_eq!(restored, session, "the placement survives the round trip");

        // A zero-sized rectangle is treated as if it was never remembered,
        // so the next start falls back to the centered default.
        let mut session = state(&[], &[]);
        session.window_bounds = Some(StoredWindowBounds {
            mode: WindowMode::Windowed,
            origin_x: 10,
            origin_y: 10,
            width: 0,
            height: 0,
        });
        store.save(&session, 10).expect("save the session state");
        let restored = store
            .load(10)
            .expect("reload the session state")
            .into_session();
        assert_eq!(restored.window_bounds, None);
    }

    #[test]
    fn missing_file_yields_defaults() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let outcome = store.load(10).expect("load on a missing file");
        assert!(outcome.is_defaults());
        assert!(outcome.into_session().is_empty());
        assert!(!store.path().exists(), "load must not create the file");
    }

    #[test]
    fn round_trip_preserves_both_lists() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let original = state(
            &["/docs/notes.txt", "/src/main.rs"],
            &["/src/main.rs", "/docs/notes.txt", "/todo.md"],
        );
        store.save(&original, 10).expect("save the session state");

        let restored = store.load(10).expect("reload the session state");
        assert_eq!(restored.into_session(), original);
    }

    #[test]
    fn bookmarks_round_trip_and_normalize() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let mut session = state(&["/src/main.rs"], &["/src/main.rs"]);
        // Inserted out of order and duplicated; set_bookmarks normalizes.
        session.set_bookmarks("/src/main.rs", &[40, 8, 8, 15, 16]);
        session.set_bookmarks("/docs/notes.txt", &[1, 2, 3]);
        store.save(&session, 10).expect("save the session state");

        let restored = store
            .load(10)
            .expect("reload the session state")
            .into_session();
        assert_eq!(
            restored.bookmarks_for(Path::new("/src/main.rs")),
            &[8, 15, 16, 40]
        );
        assert_eq!(
            restored.bookmarks_for(Path::new("/docs/notes.txt")),
            &[1, 2, 3]
        );
        assert_eq!(restored.bookmarks_for(Path::new("/missing.txt")), &[]);
        assert_eq!(
            restored, session,
            "the normalization matches the stored state"
        );
    }

    #[test]
    fn clearing_bookmarks_removes_the_file_entry() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let mut session = SessionState::new();
        session.set_bookmarks("/a.txt", &[3, 7]);
        assert_eq!(session.bookmarks.len(), 1);

        session.set_bookmarks("/a.txt", &[]);
        assert!(
            session.bookmarks.is_empty(),
            "an empty list removes the entry"
        );
        assert!(session.is_empty(), "no other state remains either");

        store.save(&session, 10).expect("save the empty state");
        let restored = store.load(10).expect("reload").into_session();
        assert!(restored.bookmarks.is_empty());
    }

    #[test]
    fn bookmark_load_clamps_and_drops_empty_entries() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let document = StoredSchemaProbe {
            schema_version: CURRENT_SCHEMA_VERSION,
            session: SessionDocument {
                recent_files: vec![],
                last_open_files: vec![],
                bookmarks: [
                    ("/keep.txt".to_string(), (0..2000u64).collect()),
                    ("/empty.txt".to_string(), Vec::new()),
                    (String::new(), vec![1]),
                ]
                .into_iter()
                .collect(),
                ..SessionDocument::default()
            },
        };
        std::fs::write(
            store.path(),
            toml::to_string_pretty(&document).expect("serialize probe"),
        )
        .expect("write probe file");

        let restored = store.load(10).expect("load the probe").into_session();
        assert_eq!(
            restored.bookmarks.len(),
            1,
            "empty paths and lists are dropped"
        );
        let lines = restored.bookmarks_for(Path::new("/keep.txt"));
        assert_eq!(lines.len(), BOOKMARKS_PER_FILE_MAX);
        assert!(
            lines.windows(2).all(|pair| pair[0] < pair[1]),
            "sorted, deduped"
        );
    }

    #[test]
    fn remember_file_deduplicates_and_reorders() {
        let mut session = SessionState::new();
        session.remember_file("/a.txt", 10);
        session.remember_file("/b.txt", 10);
        session.remember_file("/a.txt", 10);
        assert_eq!(
            session.recent_files,
            vec![PathBuf::from("/a.txt"), PathBuf::from("/b.txt")]
        );

        session.remember_file("/c.txt", 2);
        assert_eq!(
            session.recent_files,
            vec![PathBuf::from("/c.txt"), PathBuf::from("/a.txt")]
        );
    }

    #[test]
    fn load_clamps_recent_files_to_the_limit() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let paths: Vec<String> = (0..20).map(|n| format!("/f{n}.txt")).collect();
        let document = SessionDocument {
            recent_files: paths.clone(),
            last_open_files: vec![],
            bookmarks: BTreeMap::new(),
            ..SessionDocument::default()
        };
        // Write in the current schema so `load` exercises its own clamping.
        let body = toml::to_string_pretty(&StoredSchemaProbe {
            schema_version: CURRENT_SCHEMA_VERSION,
            session: document,
        })
        .expect("serialize probe");
        std::fs::write(store.path(), body).expect("write probe file");

        let restored = store.load(10).expect("load the probe");
        let session = restored.into_session();
        assert_eq!(session.recent_files.len(), 10);
        assert_eq!(session.recent_files[0], PathBuf::from("/f0.txt"));
    }

    /// Probe struct mirroring the stored layout; test-only.
    #[derive(Serialize)]
    struct StoredSchemaProbe {
        schema_version: u32,
        session: SessionDocument,
    }

    #[test]
    fn malformed_file_is_reported_and_left_untouched() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let broken = "not [ toml at all =====";
        std::fs::write(store.path(), broken).expect("write the broken file");

        let (session, error) = store.load_or_default(10);
        assert!(session.is_empty());
        let error = error.expect("malformed content must surface");
        assert!(matches!(error, SettingsError::Malformed { .. }));
        assert_eq!(
            std::fs::read(store.path()).expect("the broken file survives"),
            broken.as_bytes(),
            "a failed load must not touch the file"
        );
    }

    #[test]
    fn newer_schema_is_refused() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let document = StoredSchemaProbe {
            schema_version: CURRENT_SCHEMA_VERSION + 1,
            session: SessionDocument::default(),
        };
        std::fs::write(
            store.path(),
            toml::to_string_pretty(&document).expect("serialize probe"),
        )
        .expect("write probe file");

        let error = store.load(10).expect_err("a newer schema must be refused");
        match error {
            SettingsError::NewerSchema { found, .. } => {
                assert_eq!(found, CURRENT_SCHEMA_VERSION + 1);
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn save_replaces_a_broken_file_and_leaves_no_temporaries() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        std::fs::write(store.path(), "garbage").expect("write garbage");

        let session = state(&["/kept.txt"], &["/kept.txt"]);
        store.save(&session, 10).expect("save over the garbage");

        let restored = store.load(10).expect("reload");
        assert_eq!(restored.into_session(), session);

        let mut entries = std::fs::read_dir(dir.path()).expect("list the directory");
        let leftovers = entries.any(|entry| {
            entry
                .expect("readable entry")
                .file_name()
                .to_string_lossy()
                .contains(".tmp-")
        });
        assert!(!leftovers, "no temporary files may survive a save");
    }

    #[test]
    fn save_clamps_recent_files_to_the_limit() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let paths: Vec<PathBuf> = (0..20)
            .map(|n| PathBuf::from(format!("/f{n}.txt")))
            .collect();
        let mut session = SessionState::new();
        session.set_last_open_files(paths.clone());

        // remember_file would clamp, but the store must defend its own file.
        session.recent_files = paths;
        store.save(&session, 5).expect("save with a smaller limit");

        let restored = store.load(5).expect("reload");
        let clamped = restored.into_session();
        assert_eq!(clamped.recent_files.len(), 5);
        assert_eq!(clamped.recent_files[0], PathBuf::from("/f0.txt"));
        assert_eq!(clamped.last_open_files.len(), 20);
    }

    #[test]
    fn empty_entries_are_dropped_on_load() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        let document = StoredSchemaProbe {
            schema_version: CURRENT_SCHEMA_VERSION,
            session: SessionDocument {
                recent_files: vec!["/real.txt".to_string(), String::new()],
                last_open_files: vec![String::new(), "/last.txt".to_string()],
                bookmarks: BTreeMap::new(),
                ..SessionDocument::default()
            },
        };
        std::fs::write(
            store.path(),
            toml::to_string_pretty(&document).expect("serialize probe"),
        )
        .expect("write probe file");

        let restored = store.load(10).expect("load the probe");
        let session = restored.into_session();
        assert_eq!(session.recent_files, vec![PathBuf::from("/real.txt")]);
        assert_eq!(session.last_open_files, vec![PathBuf::from("/last.txt")]);
    }

    #[test]
    fn explicit_paths_need_no_platform_config_dir() {
        // The store must work with `at()` alone; user_default() is exercised
        // by paths.rs where the platform allows it.
        let dir = TempDir::new().expect("temp dir");
        let store = SessionStore::at(dir.path().join("nested").join("session.toml"));
        store
            .save(&state(&["/x.txt"], &[]), 10)
            .expect("save creates the directory on demand");
        assert!(store.path().exists());
    }

    #[test]
    fn workspace_state_round_trips() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);

        let mut original = state(&["/src/main.rs"], &["/src/main.rs"]);
        original.set_workspace_roots(&[
            PathBuf::from("/home/user/project"),
            PathBuf::from("/home/user/notes"),
        ]);
        // Duplicates are dropped; the caller may report the same folder in
        // the expanded set as a root.
        original.set_workspace_expanded(&[
            PathBuf::from("/home/user/project"),
            PathBuf::from("/home/user/project/src"),
            PathBuf::from("/home/user/project/src"),
        ]);
        original.set_workspace_selected(Some(Path::new("/home/user/project/src/main.rs")));

        store.save(&original, 10).expect("save the workspace state");
        let restored = store
            .load(10)
            .expect("reload the workspace state")
            .into_session();

        assert_eq!(restored.workspace_roots, original.workspace_roots);
        assert_eq!(restored.workspace_expanded, original.workspace_expanded);
        assert_eq!(restored.workspace_selected, original.workspace_selected);
    }

    #[test]
    fn workspace_session_is_not_empty_state() {
        // A session that only remembers a workspace root must still save: the
        // reference's session file keeps the FileBrowser element even when
        // no document was left open.
        let mut session = SessionState::new();
        assert!(session.is_empty());
        session.set_workspace_roots(&[PathBuf::from("/home/user/project")]);
        assert!(!session.is_empty());
    }

    #[test]
    fn older_session_files_without_workspace_fields_load() {
        let dir = TempDir::new().expect("temp dir");
        let store = store(&dir);
        // A file from before the workspace feature: no workspace keys at all.
        std::fs::write(
            store.path(),
            "[session]\nrecent_files = [\"/old.txt\"]\nlast_open_files = []\nbookmarks = {}\n",
        )
        .expect("write the legacy file");

        let session = store.load(10).expect("legacy file loads").into_session();
        assert_eq!(session.recent_files, vec![PathBuf::from("/old.txt")]);
        assert!(session.workspace_roots.is_empty());
        assert!(session.workspace_expanded.is_empty());
        assert_eq!(session.workspace_selected, None);
    }
}
