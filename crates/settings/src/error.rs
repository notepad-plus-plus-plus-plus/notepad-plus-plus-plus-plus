//! Errors reported while loading or saving preferences.

use std::io;
use std::path::PathBuf;

/// Everything that can go wrong while reading or writing the settings file.
///
/// Loading never destroys data: a failed load leaves the file on disk
/// untouched, and a failed save leaves the previous file byte-identical.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SettingsError {
    /// The per-user configuration directory could not be determined because
    /// the platform provides no usable home/base directory.
    #[error("cannot determine the user configuration directory on this platform")]
    ConfigDirUnknown,

    /// The settings file exists but could not be understood: it is not valid
    /// TOML, not valid UTF-8, declares a malformed schema version, or contains
    /// a value of the wrong type. The file is left untouched so the user (or
    /// a newer application) can still recover it.
    #[error(
        "settings file {} could not be read: {reason}",
        path.display()
    )]
    Malformed {
        /// The unreadable file.
        path: PathBuf,
        /// What was wrong, including the parser's own diagnostic.
        reason: String,
    },

    /// An update preference is outside its allowed shape.
    #[error("invalid update preference: {0}")]
    InvalidUpdatePreference(String),

    /// A value parsed successfully but is outside its allowed range or
    /// otherwise rejected by the preference model.
    #[error("invalid value for `{field}`: {problem}")]
    InvalidValue {
        /// The rejected setting, in `section.field` notation.
        field: &'static str,
        /// What is wrong with the value, including the allowed range.
        problem: String,
    },

    /// The settings file was written by a newer application (its schema
    /// version is higher than this build supports). Overwriting it would
    /// silently destroy settings this build cannot understand, so loading
    /// refuses and the caller should surface the message instead of saving.
    #[error(
        "settings file {} was written by a newer application (schema version {found} > {supported}); \
         upgrade the application instead of overwriting the file",
        path.display()
    )]
    NewerSchema {
        /// The refused file.
        path: PathBuf,
        /// The schema version found in the file.
        found: u32,
        /// The highest schema version this build supports.
        supported: u32,
    },

    /// A filesystem operation failed. `context` names the step (creating the
    /// settings directory, writing the temporary file, replacing the
    /// destination); a failed save never destroys the previous file.
    #[error("{context}")]
    Io {
        /// What the failed operation was doing, including the paths involved.
        context: String,
        /// The underlying filesystem error.
        #[source]
        source: io::Error,
    },
}

impl SettingsError {
    pub(crate) fn io(context: impl Into<String>, source: io::Error) -> Self {
        SettingsError::Io {
            context: context.into(),
            source,
        }
    }
}
