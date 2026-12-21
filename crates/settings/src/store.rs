//! Reading, writing, and recovering the settings file.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::SettingsError;
use crate::migrate::{self, CURRENT_SCHEMA_VERSION};
use crate::prefs::Preferences;

/// How many unique temporary file names `save` tries before giving up.
const TEMP_NAME_ATTEMPTS: u32 = 64;

/// A settings file at a fixed path.
///
/// The store is stateless: every [`load`](Self::load) and
/// [`save`](Self::save) call works directly on the file at
/// [`path`](Self::path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferencesStore {
    path: PathBuf,
}

/// The outcome of loading the settings file.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadedPreferences {
    /// No settings file existed, so the defaults are in effect. The file is
    /// not created until the first save.
    Defaults,
    /// Settings were restored from disk. `migrated_from` records the schema
    /// version the file declared when it was older than the current schema
    /// and a migration ran; the next `save` rewrites the file in the current
    /// schema.
    Restored {
        /// The restored and validated preferences, boxed so the empty
        /// `Defaults` variant does not carry the whole payload's size.
        preferences: Box<Preferences>,
        /// Previous schema version, if the file was migrated on load.
        migrated_from: Option<u32>,
    },
}

impl LoadedPreferences {
    /// Takes the preferences in effect, whatever the outcome was.
    pub fn into_preferences(self) -> Preferences {
        match self {
            LoadedPreferences::Defaults => Preferences::default(),
            LoadedPreferences::Restored { preferences, .. } => *preferences,
        }
    }

    /// `true` when the settings came from the built-in defaults because no
    /// file existed.
    pub fn is_defaults(&self) -> bool {
        matches!(self, LoadedPreferences::Defaults)
    }

    /// The schema version the file was migrated from, if a migration ran.
    pub fn migrated_from(&self) -> Option<u32> {
        match self {
            LoadedPreferences::Defaults => None,
            LoadedPreferences::Restored { migrated_from, .. } => *migrated_from,
        }
    }
}

impl PreferencesStore {
    /// Builds a store for the platform's per-user settings file (see
    /// [`crate::user_settings_file`]).
    pub fn user_default() -> Result<Self, SettingsError> {
        crate::user_settings_file().map(|path| PreferencesStore { path })
    }

    /// Builds a store for an explicit path. Tests and portable installs use
    /// this to avoid touching the user's real configuration.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        PreferencesStore { path: path.into() }
    }

    /// The file this store reads and writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads the settings file.
    ///
    /// - Missing file: [`LoadedPreferences::Defaults`].
    /// - Valid file: [`LoadedPreferences::Restored`], migrated to the current
    ///   schema when it declares an older version.
    /// - Malformed TOML, wrong-typed values, out-of-range values, or a newer
    ///   schema: [`SettingsError`]; the file on disk is never modified.
    pub fn load(&self) -> Result<LoadedPreferences, SettingsError> {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadedPreferences::Defaults);
            }
            // read_to_string reports undecodable bytes as InvalidData; the
            // file exists but is not text this crate can read.
            Err(source) if source.kind() == std::io::ErrorKind::InvalidData => {
                return Err(SettingsError::Malformed {
                    path: self.path.clone(),
                    reason: "the file is not valid UTF-8 (settings are always UTF-8 encoded)"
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

        let (preferences, migrated_from) = self.parse_and_validate(raw)?;
        Ok(LoadedPreferences::Restored {
            preferences: Box::new(preferences),
            migrated_from,
        })
    }

    /// Convenience wrapper for callers that can proceed with defaults: loads
    /// the file, or returns the built-in defaults plus the error so the
    /// application can show it. A broken file is never rewritten here; only
    /// an explicit `save` replaces it.
    pub fn load_or_default(&self) -> (Preferences, Option<SettingsError>) {
        match self.load() {
            Ok(outcome) => (outcome.into_preferences(), None),
            Err(error) => (Preferences::default(), Some(error)),
        }
    }

    /// Writes `preferences` to the settings file.
    ///
    /// The values are validated first, then serialized in the current schema
    /// and written atomically: a uniquely named temporary file in the
    /// destination directory is written, fsynced, closed, and renamed over
    /// the destination. A failed save leaves the previous file byte-identical
    /// and deletes the partial temporary file.
    pub fn save(&self, preferences: &Preferences) -> Result<(), SettingsError> {
        preferences.validate()?;
        let payload = render(preferences)?;
        atomic_write(&self.path, payload.as_bytes())
    }

    /// Parses, migrates, and validates raw file contents, returning the
    /// preferences and the schema version a migration upgraded from.
    fn parse_and_validate(&self, raw: String) -> Result<(Preferences, Option<u32>), SettingsError> {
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

        let migrated_from = (version < CURRENT_SCHEMA_VERSION).then_some(version);
        if let Some(from) = migrated_from {
            migrate::run_migrations(&mut document, from)?;
        }
        document.remove(migrate::schema_version_key());

        let preferences: Preferences = toml::Value::Table(document)
            .try_into()
            .map_err(|error| malformed(error.to_string()))?;
        preferences.validate()?;

        Ok((preferences, migrated_from))
    }
}

/// Serializes `preferences` in the current schema, with a one-line header so
/// a hand-opened file identifies itself.
fn render(preferences: &Preferences) -> Result<String, SettingsError> {
    #[derive(Serialize)]
    struct StoredPreferences<'a> {
        schema_version: u32,
        #[serde(flatten)]
        preferences: &'a Preferences,
    }

    let body = toml::to_string_pretty(&StoredPreferences {
        schema_version: CURRENT_SCHEMA_VERSION,
        preferences,
    })
    .map_err(|error| {
        SettingsError::io(
            "failed to serialize the preferences as TOML",
            std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()),
        )
    })?;

    Ok(format!(
        "# Notepad++++ settings. The application rewrites this file; keep a\n\
         # copy elsewhere if you edit it by hand.\n\n{body}"
    ))
}

/// Writes `payload` to `dest` through a temporary file in the destination
/// directory, then renames it over `dest`.
///
/// Mirrors the atomic save protocol of `npp-core`: `create_new` guarantees
/// nothing existing is clobbered by the temporary file, `sync_all` flushes it
/// to disk, and the file is closed before the rename so the rename works on
/// every platform. On any failure the temporary file is deleted and `dest`
/// keeps its previous contents. Shared with the session store, which keeps
/// its own file with the same protocol.
pub(crate) fn atomic_write(dest: &Path, payload: &[u8]) -> Result<(), SettingsError> {
    let dir = match dest.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };

    fs::create_dir_all(&dir).map_err(|source| {
        SettingsError::io(
            format!("failed to create the settings directory {}", dir.display()),
            source,
        )
    })?;

    let (temp_path, mut temp_file) = create_temp_beside(&dir, dest)?;
    let guard = TempGuard { path: temp_path };

    if let Err(source) = temp_file.write_all(payload) {
        return Err(SettingsError::io(
            format!(
                "failed to write the temporary settings file beside {}",
                dest.display()
            ),
            source,
        ));
    }
    if let Err(source) = temp_file.sync_all() {
        return Err(SettingsError::io(
            format!(
                "failed to flush the temporary settings file for {}",
                dest.display()
            ),
            source,
        ));
    }
    // Close the handle before renaming so the rename works on all platforms.
    drop(temp_file);

    fs::rename(&guard.path, dest).map_err(|source| {
        SettingsError::io(
            format!(
                "failed to replace {} with the freshly written settings file",
                dest.display()
            ),
            source,
        )
    })?;
    // After a successful rename the temporary path no longer exists; dropping
    // the guard then is a harmless no-op.
    Ok(())
}

/// Creates a uniquely named temporary file in `dir` (the destination's
/// directory) using `create_new`, so nothing existing can be clobbered.
fn create_temp_beside(dir: &Path, dest: &Path) -> Result<(PathBuf, fs::File), SettingsError> {
    let stem = dest
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let pid = std::process::id();
    for attempt in 0..TEMP_NAME_ATTEMPTS {
        let candidate = dir.join(format!(
            ".{}.tmp-{}-{}-{attempt}",
            stem.to_string_lossy(),
            pid,
            nanos
        ));
        match fs::File::options()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(source) if source.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(SettingsError::io(
                    format!(
                        "failed to create a temporary file beside {} in {}",
                        dest.display(),
                        dir.display()
                    ),
                    source,
                ));
            }
        }
    }
    Err(SettingsError::io(
        format!(
            "failed to find an unused temporary file name beside {} after \
             {TEMP_NAME_ATTEMPTS} attempts",
            dest.display()
        ),
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "temporary file name collisions",
        ),
    ))
}

/// Deletes the temporary file it guards, unless it was already renamed away.
struct TempGuard {
    path: PathBuf,
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        // After a successful rename this fails harmlessly; the path is gone.
        let _ = fs::remove_file(&self.path);
    }
}
