//! Shortcut overrides persisted for the Shortcut Mapper.
//!
//! The reference stores the user's modified accelerator table in
//! `shortcuts.xml`: the `userShortcuts` hold every command whose binding
//! differs from the built-in table, and the macro and user-command lists
//! carry their own shortcuts. This module is the same idea in the typed
//! settings store: an override map from the command's identity to its
//! chord, plus validation of the chord's shape.
//!
//! A chord is the key string the keybinding layer parses, like
//! `"ctrl-shift-t"`. An override key absent from the map keeps the built-in
//! binding; an empty chord value means the command's shortcut was cleared,
//! like the reference's disabled accelerator (`_keyCombo._key == 0`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;

/// How long an action name (the override map's key) may be. The real names
/// are static strings from the binding table; the bound only keeps a
/// hand-edited file from storing whole paragraphs.
pub const SHORTCUT_NAME_MAX: usize = 128;
/// How long one chord string may be, like `"ctrl-alt-shift-f12"`.
pub const SHORTCUT_CHORD_MAX: usize = 48;
/// How many overrides may be stored. The binding table counts dozens of
/// commands; the bound keeps a corrupted file from turning the settings
/// store into unbounded memory.
pub const SHORTCUT_OVERRIDES_MAX: usize = 512;

/// The persisted shortcut override model, the reference's `userShortcuts`
/// list.
///
/// The map keys are the command identities the application's binding table
/// reports (its action names, and the saved macro / run-command names).
/// [`ShortcutPreferences::chord_for`] is the one lookup the startup
/// registration needs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutPreferences {
    /// Command identity → chord string. Absent means the built-in default;
    /// an empty string means cleared (no shortcut at all).
    pub overrides: BTreeMap<String, String>,
}

impl ShortcutPreferences {
    /// The chord a command runs with, if the user overrode it.
    ///
    /// `Some("")` means the command's shortcut was cleared;
    /// `None` means the built-in default binding applies.
    pub fn chord_for(&self, command: &str) -> Option<&str> {
        self.overrides.get(command).map(String::as_str)
    }

    /// Records a modified binding for `command`.
    pub fn set(&mut self, command: &str, chord: &str) -> Result<(), SettingsError> {
        let command = command.trim();
        if command.is_empty() {
            return Err(SettingsError::InvalidValue {
                field: "shortcuts.overrides",
                problem: "the command name must not be empty".to_string(),
            });
        }
        validate_chord(chord)?;
        self.overrides
            .insert(command.to_string(), chord.trim().to_string());
        self.validate()
    }

    /// Marks `command` as having no shortcut at all, the reference's
    /// disabled accelerator.
    pub fn clear_command(&mut self, command: &str) {
        self.overrides
            .insert(command.trim().to_string(), String::new());
    }

    /// Drops the override so the built-in default binding applies again.
    pub fn reset_command(&mut self, command: &str) {
        self.overrides.remove(command.trim());
    }

    /// Checks every stored entry, so a hand-edited or older file cannot
    /// smuggle in a chord the keybinding layer would choke on.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.overrides.len() > SHORTCUT_OVERRIDES_MAX {
            return Err(SettingsError::InvalidValue {
                field: "shortcuts.overrides",
                problem: format!(
                    "at most {SHORTCUT_OVERRIDES_MAX} shortcuts may be overridden, got {}",
                    self.overrides.len()
                ),
            });
        }
        for (command, chord) in &self.overrides {
            if command.trim().is_empty() || command.len() > SHORTCUT_NAME_MAX {
                return Err(SettingsError::InvalidValue {
                    field: "shortcuts.overrides",
                    problem: format!(
                        "the command name must be between 1 and {SHORTCUT_NAME_MAX} characters"
                    ),
                });
            }
            // The empty chord is the cleared marker, valid by definition.
            if !chord.is_empty() {
                validate_chord(chord)?;
            }
        }
        Ok(())
    }
}

/// The chord's shape check, shared by [`ShortcutPreferences::set`] and
/// [`ShortcutPreferences::validate`]: lowercase key segments joined by
/// single dashes, no whitespace, within [`SHORTCUT_CHORD_MAX`]. Whether a
/// chord names a real key (or conflicts with another command) is decided by
/// the application layer, which owns the binding table.
pub fn validate_chord(chord: &str) -> Result<(), SettingsError> {
    let chord = chord.trim();
    if chord.is_empty() {
        return Err(SettingsError::InvalidValue {
            field: "shortcuts.overrides",
            problem: "the chord must not be empty; to clear a shortcut use the empty value"
                .to_string(),
        });
    }
    if chord.len() > SHORTCUT_CHORD_MAX {
        return Err(SettingsError::InvalidValue {
            field: "shortcuts.overrides",
            problem: format!("the chord must be at most {SHORTCUT_CHORD_MAX} characters"),
        });
    }
    if !chord
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(SettingsError::InvalidValue {
            field: "shortcuts.overrides",
            problem: "the chord must be lowercase key names joined by dashes, like ctrl-shift-t"
                .to_string(),
        });
    }
    // Segments between the dashes must be non-empty. The one exception is
    // a single trailing dash naming the minus key itself (`ctrl--`): the
    // dash and its separator drop off together, and what remains must
    // still be well-formed. Anything else with an empty segment is
    // malformed.
    let body = match chord.strip_suffix('-') {
        Some(rest) if rest.ends_with('-') => &rest[..rest.len() - 1],
        _ => chord,
    };
    if body.split('-').any(|segment| segment.is_empty()) {
        return Err(SettingsError::InvalidValue {
            field: "shortcuts.overrides",
            problem: "the chord's key names must not be empty; ctrl-- names the minus key"
                .to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_command_keeps_its_default_binding() {
        let preferences = ShortcutPreferences::default();
        assert_eq!(preferences.chord_for("npp::Save"), None);
        preferences.validate().expect("defaults validate");
    }

    #[test]
    fn a_modified_command_reports_its_chord() {
        let mut preferences = ShortcutPreferences::default();
        preferences
            .set("npp::Save", "ctrl-alt-s")
            .expect("valid chord");
        assert_eq!(preferences.chord_for("npp::Save"), Some("ctrl-alt-s"));
        assert_eq!(preferences.chord_for("npp::Open"), None);
    }

    #[test]
    fn a_cleared_command_is_distinguished_from_a_default_one() {
        let mut preferences = ShortcutPreferences::default();
        preferences.clear_command("npp::Save");
        assert_eq!(preferences.chord_for("npp::Save"), Some(""));
        assert_eq!(preferences.chord_for("npp::Open"), None);
        preferences.reset_command("npp::Save");
        assert_eq!(preferences.chord_for("npp::Save"), None);
    }

    #[test]
    fn the_minus_key_chord_is_accepted() {
        // ctrl-- is the zoom-out pair's real binding in this application.
        validate_chord("ctrl--").expect("the minus key is a valid chord");
    }

    #[test]
    fn malformed_chords_are_rejected() {
        assert!(validate_chord("").is_err());
        assert!(validate_chord("   ").is_err());
        assert!(validate_chord("Ctrl-S").is_err(), "uppercase is rejected");
        assert!(validate_chord("ctrl s").is_err(), "whitespace is rejected");
        assert!(
            validate_chord("ctrl--x").is_err(),
            "doubled dashes mid-chord"
        );
        assert!(validate_chord(&"c".repeat(SHORTCUT_CHORD_MAX + 1)).is_err());
    }

    #[test]
    fn set_rejects_empty_command_names() {
        let mut preferences = ShortcutPreferences::default();
        assert!(preferences.set("   ", "ctrl-s").is_err());
        assert!(preferences.set("", "ctrl-s").is_err());
    }

    #[test]
    fn a_hand_edited_file_with_bad_entries_fails_validation() {
        let mut preferences = ShortcutPreferences::default();
        preferences
            .overrides
            .insert("npp::Save".to_string(), "Ctrl-S".to_string());
        assert!(preferences.validate().is_err());
    }

    #[test]
    fn an_overlong_command_name_is_rejected() {
        let mut preferences = ShortcutPreferences::default();
        preferences
            .overrides
            .insert("x".repeat(SHORTCUT_NAME_MAX + 1), "ctrl-s".to_string());
        assert!(preferences.validate().is_err());
    }

    #[test]
    fn the_override_count_is_bounded() {
        let mut preferences = ShortcutPreferences::default();
        for index in 0..SHORTCUT_OVERRIDES_MAX {
            preferences
                .overrides
                .insert(format!("cmd-{index}"), "ctrl-s".to_string());
        }
        preferences.validate().expect("the bound itself is allowed");
        preferences
            .overrides
            .insert("one-too-many".to_string(), "ctrl-s".to_string());
        assert!(preferences.validate().is_err());
    }

    #[test]
    fn overrides_round_trip_through_the_map() {
        // BTreeMap keeps the file deterministic: the same overrides always
        // serialize to the same bytes.
        let mut left = ShortcutPreferences::default();
        let mut right = ShortcutPreferences::default();
        left.set("npp::Save", "ctrl-alt-s").unwrap();
        right.set("npp::Save", "ctrl-alt-s").unwrap();
        assert_eq!(left, right);
        let document = toml::to_string(&left).expect("serializes");
        let round: ShortcutPreferences = toml::from_str(&document).expect("deserializes back");
        assert_eq!(round, left);
    }
}
