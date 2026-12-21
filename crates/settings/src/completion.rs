//! Auto-completion preferences, the reference's Settings → Preferences →
//! Auto-Completion tab.
//!
//! The reference defaults the tab to "Enable auto-completion on each
//! input", completing functions and words from the first character, and
//! ignoring numbers (`_autocStatus = autoc_both`, `_autocFromLen = 1`,
//! `_autocIgnoreNumbers = true` in `Parameters.h`). Function completion
//! there needs per-language API files this application does not ship, so
//! the model carries the word-completion settings the editor implements;
//! the function side stays unclaimed until API files exist.

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;

/// The shortest prefix length that may trigger auto-completion while
/// typing, in bytes.
pub const AUTOC_FROM_CHAR_MIN: u8 = 1;
/// The longest prefix length that may trigger auto-completion while
/// typing. The reference's spinner has no practical ceiling; this bound
/// keeps a stray settings file plausible.
pub const AUTOC_FROM_CHAR_MAX: u8 = 16;

/// The word-completion behaviour.
///
/// Defaults match the reference's Auto-Completion tab, minus the parts that
/// depend on per-language API files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompletionPreferences {
    /// Complete automatically as the user types, after the prefix reaches
    /// [`Self::from_char`] characters. When false, completion shows only
    /// through the explicit command (Ctrl+Space in the reference).
    ///
    /// Default: `true` (`autoc_both`).
    pub auto_enabled: bool,
    /// The prefix length, in bytes, that auto-completion waits for.
    ///
    /// Default: `1` (`_autocFromLen`).
    pub from_char: u8,
    /// Offer nothing when the prefix is all digits, the reference's
    /// "Ignore numbers" checkbox (`_autocIgnoreNumbers`).
    ///
    /// Default: `true`.
    pub ignore_numbers: bool,
    /// The Enter key inserts the highlighted candidate.
    ///
    /// Default: `true` (`_autocInsertSelectedUseENTER`).
    pub insert_selected_with_enter: bool,
    /// The Tab key inserts the highlighted candidate.
    ///
    /// Default: `true` (`_autocInsertSelectedUseTAB`).
    pub insert_selected_with_tab: bool,
}

impl Default for CompletionPreferences {
    fn default() -> Self {
        CompletionPreferences {
            auto_enabled: true,
            from_char: 1,
            ignore_numbers: true,
            insert_selected_with_enter: true,
            insert_selected_with_tab: true,
        }
    }
}

impl CompletionPreferences {
    /// Checks [`Self::from_char`] against its range. Defaults always
    /// validate.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if !(AUTOC_FROM_CHAR_MIN..=AUTOC_FROM_CHAR_MAX).contains(&self.from_char) {
            return Err(SettingsError::InvalidValue {
                field: "completion.from_char",
                problem: format!(
                    "the value must be between {AUTOC_FROM_CHAR_MIN} and {AUTOC_FROM_CHAR_MAX}"
                ),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_reference_tab() {
        let completion = CompletionPreferences::default();
        assert!(completion.auto_enabled, "autoc_both: completion on input");
        assert_eq!(completion.from_char, 1, "_autocFromLen = 1");
        assert!(completion.ignore_numbers, "_autocIgnoreNumbers = true");
        assert!(completion.insert_selected_with_enter);
        assert!(completion.insert_selected_with_tab);
        completion.validate().expect("defaults validate");
    }

    #[test]
    fn from_char_out_of_range_is_rejected() {
        let mut completion = CompletionPreferences {
            from_char: AUTOC_FROM_CHAR_MIN,
            ..CompletionPreferences::default()
        };
        completion.validate().expect("the minimum is allowed");
        completion.from_char = AUTOC_FROM_CHAR_MAX;
        completion.validate().expect("the maximum is allowed");
        completion.from_char = AUTOC_FROM_CHAR_MAX + 1;
        let error = completion.validate().expect_err("above the maximum");
        assert!(error.to_string().contains("completion.from_char"));
        completion.from_char = 0;
        assert!(completion.validate().is_err(), "below the minimum");
    }

    #[test]
    fn auto_completion_can_be_disabled_like_the_reference() {
        let completion = CompletionPreferences {
            auto_enabled: false,
            ..CompletionPreferences::default()
        };
        completion.validate().expect("disabled still validates");
    }
}
