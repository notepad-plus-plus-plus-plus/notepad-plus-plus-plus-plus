//! Platform-aware configuration paths.
//!
//! Windows, macOS, and Unix disagree about where per-user configuration
//! belongs. [`user_config_dir`] follows each platform's convention through
//! the `dirs` crate and names a subdirectory for this application, so the
//! settings file never lands in a hard-coded, platform-specific path.

use std::path::PathBuf;

use crate::error::SettingsError;

/// Directory name this application uses inside the platform configuration
/// directory.
const APP_CONFIG_DIR: &str = "notepadrust";

/// Returns the per-user configuration directory for this application:
///
/// - Windows: `%APPDATA%\notepadrust`
/// - macOS: `~/Library/Application Support/notepadrust`
/// - Linux and other Unix: `$XDG_CONFIG_HOME/notepadrust`,
///   falling back to `~/.config/notepadrust`
///
/// The directory is not created; [`crate::PreferencesStore::save`] creates
/// it on demand. Returns [`SettingsError::ConfigDirUnknown`] when the
/// platform exposes no usable base directory (for example, no home
/// directory).
pub fn user_config_dir() -> Result<PathBuf, SettingsError> {
    dirs::config_dir()
        .map(|base| base.join(APP_CONFIG_DIR))
        .ok_or(SettingsError::ConfigDirUnknown)
}

/// Returns the full path of the per-user settings file:
/// `<user_config_dir>/settings.toml`.
pub fn user_settings_file() -> Result<PathBuf, SettingsError> {
    user_config_dir().map(|dir| dir.join("settings.toml"))
}

/// Returns the full path of the per-user session file:
/// `<user_config_dir>/session.toml`.
///
/// Session state (recent files, the last-session snapshot) is kept in its own
/// file, separate from [`user_settings_file`], so the two can be cleared or
/// recovered independently.
pub fn user_session_file() -> Result<PathBuf, SettingsError> {
    user_config_dir().map(|dir| dir.join("session.toml"))
}

/// Returns the per-user update cache directory:
/// `%LOCALAPPDATA%/notepadrust/updates` on Windows and the platform's
/// equivalent elsewhere.
///
/// Downloaded update packages are machine-local caches, not roaming
/// data, so they follow the platform's *local* data directory rather
/// than the roaming directory the settings live in. The directory is
/// not created; the update cache creates it on demand.
pub fn user_updates_dir() -> Result<PathBuf, SettingsError> {
    dirs::data_local_dir()
        .map(|base| base.join(APP_CONFIG_DIR).join("updates"))
        .ok_or(SettingsError::ConfigDirUnknown)
}

/// Returns the full path of the per-user crash-recovery backup directory:
/// `<user_config_dir>/backups`.
///
/// The directory is not created; [`crate::BackupStore::save`] creates it on
/// demand, the same way the settings file appears only on first save.
pub fn user_backup_dir() -> Result<PathBuf, SettingsError> {
    user_config_dir().map(|dir| dir.join("backups"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_file_lives_inside_the_config_dir() {
        match user_settings_file() {
            Ok(file) => {
                let dir = user_config_dir().expect("config dir resolved above");
                assert_eq!(file.parent(), Some(dir.as_path()));
                assert_eq!(
                    file.file_name(),
                    Some(std::ffi::OsStr::new("settings.toml"))
                );
            }
            // Sandboxes and service accounts without a home directory have
            // no platform config dir; the store still works with explicit
            // paths, so there is nothing to assert here.
            Err(SettingsError::ConfigDirUnknown) => {}
            Err(error) => panic!("unexpected error: {error}"),
        }
    }
}
