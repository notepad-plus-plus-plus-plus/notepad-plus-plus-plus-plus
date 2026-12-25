#![forbid(unsafe_code)]

//! Typed, platform-aware application settings and persistence.
//!
//! This crate owns everything a preference needs before it reaches the UI:
//! the typed [`Preferences`] model with explicit defaults, the
//! platform-dependent configuration directory, TOML persistence with atomic
//! writes, recovery rules for missing and malformed files, and schema
//! versioning with forward migrations. It does not depend on GPUI.
//!
//! # Typed preferences with explicit defaults
//!
//! [`Preferences`] is a plain data struct; every field has a documented
//! default, and [`Preferences::default`] constructs them explicitly rather
//! than deriving them. Unknown keys in a settings file are ignored, and
//! missing keys or whole missing sections fall back to their defaults, so a
//! hand-trimmed file still loads.
//!
//! # Platform-aware configuration paths
//!
//! [`user_config_dir`] resolves the per-user configuration directory on
//! Windows, macOS, and Unix conventions, and [`user_settings_file`] names the
//! settings file inside it. [`PreferencesStore::user_default`] builds a store
//! for that file; [`PreferencesStore::at`] pins an explicit path for tests
//! and portable use.
//!
//! # Safe persistence
//!
//! [`PreferencesStore::save`] follows the same protocol as document saving
//! in `npp-core`: write a uniquely named temporary file in the destination
//! directory, flush and fsync it, close it, and rename it over the
//! destination. A failed save leaves the previous settings file
//! byte-identical and removes the partial temporary file.
//!
//! # Session state
//!
//! Recent files and the last-session snapshot are not preferences, but they
//! need the same durability. [`SessionStore`] keeps them in a separate
//! `session.toml` with the same atomic-write and recovery protocols, bounded
//! by [`GeneralPreferences::recent_files_limit`].
//!
//! # Macros and saved run commands
//!
//! Recorded macros ([`MacroEntry`], [`MacroStep`]) and Run-menu commands
//! ([`RunCommandEntry`]) persist in the settings file under the
//! `automation` section, taking the place the reference gives `shortcuts.xml`
//! with the same typed-defaults and atomic-write guarantees.
//!
//! # Malformed-file recovery
//!
//! Loading never destroys data:
//!
//! - a missing file yields [`LoadedPreferences::Defaults`] and is not created
//!   until the first save;
//! - malformed TOML, wrong-typed values, and out-of-range values surface as
//!   [`SettingsError`] variants that name the file and the problem;
//! - a file written by a newer schema ([`SettingsError::NewerSchema`]) is
//!   refused instead of being silently downgraded or overwritten.
//!
//! [`PreferencesStore::load_or_default`] wraps this into a
//! fallible-but-convenient result: defaults plus the error for the caller to
//! display. The broken file on disk stays untouched; replacing it is an
//! explicit user action through [`PreferencesStore::save`].
//!
//! # Schema versioning and migration
//!
//! Files carry a `schema_version` key. Version 0 is the unversioned flat
//! layout written by pre-release builds; [`crate::migrate`] upgrades it to
//! the current layout. The migration chain is a list of per-step functions,
//! so future schema changes append a step and old files keep loading.
//!
//! # No secrets
//!
//! The schema deliberately contains no credential, token, or key fields, and
//! none may be added: application settings must never store authentication
//! data.

pub use automation::{
    AUTOMATION_COMMAND_MAX, AUTOMATION_NAME_MAX, AutomationPreferences, CaseOp,
    DecimalSeparatorKind, LineEndingKind, LineOp, MACRO_STEPS_MAX, MACROS_MAX, MacroCommand,
    MacroEntry, MacroStep, RUN_COMMANDS_MAX, RUN_HISTORY_MAX, RunCommandEntry, SortModeKind,
    SortOrderKind, TabSpaceOp, TextOp,
};
pub use backup::{BackupStore, SNAPSHOT_TEXT_MAX, SnapshotDocument};
pub use completion::{AUTOC_FROM_CHAR_MAX, AUTOC_FROM_CHAR_MIN, CompletionPreferences};
pub use error::SettingsError;
pub use paths::{
    user_backup_dir, user_config_dir, user_session_file, user_settings_file, user_updates_dir,
};
pub use prefs::{
    BackupOnSave, BackupPreferences, DefaultEncoding, EditorPreferences, FilePreferences,
    GeneralPreferences, LineEndingPreference, Preferences, SNAPSHOT_INTERVAL_MAX,
    SNAPSHOT_INTERVAL_MIN, SearchMode, SearchPreferences, Theme, ZOOM_LEVEL_MAX, ZOOM_LEVEL_MIN,
};
pub use session::{
    LoadedSession, SessionState, SessionStore, StoredBookmarkRanges, StoredViewState,
    StoredWindowBounds, WindowMode,
};
pub use shortcuts::{SHORTCUT_CHORD_MAX, ShortcutPreferences, validate_chord};
pub use store::{LoadedPreferences, PreferencesStore};
pub use updates::{REMEMBERED_VERSIONS_LIMIT, UpdateChannelPreference, UpdatePreferences};

mod automation;
mod backup;
mod completion;
mod error;
mod migrate;
mod paths;
mod prefs;
mod session;
mod shortcuts;
mod store;
mod updates;
