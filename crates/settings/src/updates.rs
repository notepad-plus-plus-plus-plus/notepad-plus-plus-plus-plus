//! Update-system preferences and persisted update state.
//!
//! The application's update behaviour lives here, persisted through
//! the ordinary settings store like every other preference, so no
//! second settings file exists. Versions the user dismissed or was
//! already notified about are small, bounded lists of version
//! strings: they are user choices about notifications, not a cache
//! of update data (which lives in the update cache directory).

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;

/// How many remembered versions the dismissed and notified lists
/// keep. A version leaves the lists only by this bound; the lists
/// never grow without limit.
pub const REMEMBERED_VERSIONS_LIMIT: usize = 10;

/// Update behaviour and channel choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePreferences {
    /// Look for updates on a schedule, about a minute after start
    /// and daily after that. Manual checks work either way.
    ///
    /// Default: `true`. Development builds never check on a
    /// schedule regardless of this setting.
    pub check_automatically: bool,
    /// Show the in-app notice when a downloaded update is ready to
    /// install. The status-bar indicator stays either way.
    ///
    /// Default: `true`.
    pub notify_when_ready: bool,
    /// Show the What's New dialog after an update. When off, a
    /// subtle notice appears instead.
    ///
    /// Default: `true`.
    pub show_whats_new: bool,
    /// Download a found update in the background without asking.
    ///
    /// Default: `true`.
    pub download_automatically: bool,
    /// The update channel to consider.
    ///
    /// Default: `Stable`.
    pub channel: UpdateChannelPreference,
    /// Versions the user dismissed; they are not offered again but
    /// never disable checking.
    ///
    /// Default: empty.
    pub dismissed_versions: Vec<String>,
    /// Versions the user was already notified about, newest last;
    /// each version notifies at most once.
    ///
    /// Default: empty.
    pub notified_versions: Vec<String>,
    /// The last version whose What's New was presented, so the
    /// dialog cannot appear repeatedly.
    ///
    /// Default: `None`.
    pub last_whats_new_version: Option<String>,
}

impl Default for UpdatePreferences {
    fn default() -> Self {
        UpdatePreferences {
            check_automatically: true,
            notify_when_ready: true,
            show_whats_new: true,
            download_automatically: true,
            channel: UpdateChannelPreference::default(),
            dismissed_versions: Vec::new(),
            notified_versions: Vec::new(),
            last_whats_new_version: None,
        }
    }
}

/// The update channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannelPreference {
    /// Stable releases only.
    #[default]
    Stable,
    /// Stable releases plus pre-releases.
    Beta,
}

impl UpdatePreferences {
    /// Validates the lists. Version strings stay opaque here: they
    /// come from the verified update metadata, which only ever
    /// produces semantic versions, so a comparison is string
    /// equality and anything else in the file simply never matches
    /// a real release.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.dismissed_versions.len() > REMEMBERED_VERSIONS_LIMIT
            || self.notified_versions.len() > REMEMBERED_VERSIONS_LIMIT
        {
            return Err(SettingsError::InvalidUpdatePreference(
                "the remembered-version lists exceed their limit".to_string(),
            ));
        }
        Ok(())
    }

    /// Records that the user was notified about `version`, keeping
    /// the list bounded.
    pub fn mark_notified(&mut self, version: &str) {
        remember(&mut self.notified_versions, version);
    }

    /// Records that the user dismissed `version`, keeping the list
    /// bounded.
    pub fn dismiss(&mut self, version: &str) {
        remember(&mut self.dismissed_versions, version);
    }

    /// Whether the user dismissed `version`.
    pub fn is_dismissed(&self, version: &str) -> bool {
        self.dismissed_versions.iter().any(|each| each == version)
    }

    /// Whether `version` was already notified about.
    pub fn was_notified(&self, version: &str) -> bool {
        self.notified_versions.iter().any(|each| each == version)
    }
}

/// Appends `version` to `list`, dropping the same version if it is
/// already there and trimming the oldest beyond the limit.
fn remember(list: &mut Vec<String>, version: &str) {
    list.retain(|each| each != version);
    list.push(version.to_string());
    let excess = list.len().saturating_sub(REMEMBERED_VERSIONS_LIMIT);
    list.drain(0..excess);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let preferences = UpdatePreferences::default();
        assert!(preferences.check_automatically);
        assert!(preferences.notify_when_ready);
        assert!(preferences.show_whats_new);
        assert!(preferences.download_automatically);
        assert_eq!(preferences.channel, UpdateChannelPreference::Stable);
        assert!(preferences.dismissed_versions.is_empty());
        assert!(preferences.notified_versions.is_empty());
        assert!(preferences.last_whats_new_version.is_none());
        assert!(preferences.validate().is_ok());
    }

    #[test]
    fn dismissed_and_notified_versions_are_remembered_once() {
        let mut preferences = UpdatePreferences::default();
        preferences.mark_notified("1.2.0");
        preferences.mark_notified("1.2.0");
        preferences.dismiss("1.2.0");
        assert!(preferences.was_notified("1.2.0"));
        assert!(preferences.is_dismissed("1.2.0"));
        assert_eq!(preferences.notified_versions, vec!["1.2.0".to_string()]);
        assert_eq!(preferences.dismissed_versions, vec!["1.2.0".to_string()]);
    }

    #[test]
    fn remembered_lists_stay_bounded() {
        let mut preferences = UpdatePreferences::default();
        for minor in 0..20 {
            preferences.mark_notified(&format!("1.{minor}.0"));
        }
        assert!(preferences.notified_versions.len() <= REMEMBERED_VERSIONS_LIMIT);
        // The newest stay.
        assert!(preferences.was_notified("1.19.0"));
        assert!(!preferences.was_notified("1.0.0"));
    }

    #[test]
    fn unbounded_lists_are_rejected() {
        let mut notified_versions = Vec::new();
        for index in 0..REMEMBERED_VERSIONS_LIMIT + 1 {
            notified_versions.push(format!("1.{index}.0"));
        }
        let preferences = UpdatePreferences {
            notified_versions,
            ..UpdatePreferences::default()
        };
        assert!(preferences.validate().is_err());
    }
}
