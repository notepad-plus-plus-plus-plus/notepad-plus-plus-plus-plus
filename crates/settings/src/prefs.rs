//! The typed preference model with explicit defaults and validation.

use serde::{Deserialize, Serialize};

use crate::automation::AutomationPreferences;
use crate::completion::CompletionPreferences;
use crate::error::SettingsError;
use crate::shortcuts::ShortcutPreferences;
use crate::updates::UpdatePreferences;

/// Allowed inclusive range for [`EditorPreferences::font_size`], in points.
pub const FONT_SIZE_MIN: f64 = 5.0;
/// Allowed inclusive maximum for [`EditorPreferences::font_size`], in points.
pub const FONT_SIZE_MAX: f64 = 72.0;
/// Allowed inclusive range for [`EditorPreferences::tab_size`].
pub const TAB_SIZE_MIN: u8 = 1;
/// Allowed inclusive maximum for [`EditorPreferences::tab_size`].
pub const TAB_SIZE_MAX: u8 = 16;
/// Allowed inclusive range for [`EditorPreferences::zoom_level`], where 1.0
/// is 100%.
pub const ZOOM_LEVEL_MIN: f64 = 0.5;
/// Allowed inclusive maximum for [`EditorPreferences::zoom_level`].
pub const ZOOM_LEVEL_MAX: f64 = 2.0;
/// Allowed inclusive range for [`GeneralPreferences::recent_files_limit`].
pub const RECENT_FILES_LIMIT_MIN: u32 = 1;
/// Allowed inclusive maximum for [`GeneralPreferences::recent_files_limit`].
pub const RECENT_FILES_LIMIT_MAX: u32 = 100;

/// The shortest snapshot interval, in seconds. Below this the writes cost
/// more than they protect.
pub const SNAPSHOT_INTERVAL_MIN: u32 = 5;
/// The longest snapshot interval, in seconds.
pub const SNAPSHOT_INTERVAL_MAX: u32 = 3600;
/// Allowed inclusive range for [`SearchPreferences::max_results`].
pub const SEARCH_MAX_RESULTS_MIN: u32 = 1;
/// Allowed inclusive maximum for [`SearchPreferences::max_results`].
pub const SEARCH_MAX_RESULTS_MAX: u32 = 1_000_000;

/// All persisted user preferences, grouped by area.
///
/// Every field has an explicit default: the per-section structs implement
/// `Default` manually with the documented values, and `Preferences::default`
/// composes them. Unknown keys in a settings file are ignored; missing keys
/// or sections fall back to these defaults.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// Session and history behaviour.
    pub general: GeneralPreferences,
    /// Editing behaviour and appearance.
    pub editor: EditorPreferences,
    /// Defaults applied to files the user opens or creates.
    pub files: FilePreferences,
    /// Defaults the Find in Files dialog starts from.
    pub search: SearchPreferences,
    /// Recorded macros and saved Run-menu commands.
    pub automation: AutomationPreferences,
    /// The Backup-on-save behaviour.
    pub backup: BackupPreferences,
    /// The Shortcut Mapper's persisted overrides.
    pub shortcuts: ShortcutPreferences,
    /// Word-completion behaviour, the reference's Auto-Completion tab.
    pub completion: CompletionPreferences,
    /// Update-system behaviour and channel.
    pub updates: UpdatePreferences,
}

impl Preferences {
    /// Checks every range-limited field and returns the first violation.
    ///
    /// Defaults always validate; this rejects only values that came from a
    /// settings file or from programmatic construction.
    pub fn validate(&self) -> Result<(), SettingsError> {
        self.general.validate()?;
        self.editor.validate()?;
        self.files.validate()?;
        self.search.validate()?;
        self.automation.validate()?;
        self.backup.validate()?;
        self.shortcuts.validate()?;
        self.completion.validate()?;
        self.updates.validate()?;
        Ok(())
    }
}

/// Session and history behaviour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralPreferences {
    /// Reopen the tabs and layout from the previous run at startup.
    ///
    /// Default: `true`.
    pub restore_last_session: bool,
    /// How many entries the recent-files list keeps, between
    /// [`RECENT_FILES_LIMIT_MIN`] and [`RECENT_FILES_LIMIT_MAX`].
    ///
    /// Default: `10`.
    pub recent_files_limit: u32,
    /// The strftime-style pattern the customized Insert Date Time command
    /// expands. Empty means the command inserts nothing.
    ///
    /// Default: `"%Y-%m-%d %H:%M:%S"`.
    pub date_time_format: String,
    /// Periodically snapshot buffers with unsaved work so a crash can offer
    /// them back at the next start.
    ///
    /// Default: `true`.
    pub snapshot_enabled: bool,
    /// How often the snapshot pass runs, in seconds, between
    /// [`SNAPSHOT_INTERVAL_MIN`] and [`SNAPSHOT_INTERVAL_MAX`].
    ///
    /// Default: `130`, the reference's snapshot periodicity.
    pub snapshot_interval_seconds: u32,
}

impl Default for GeneralPreferences {
    fn default() -> Self {
        GeneralPreferences {
            restore_last_session: true,
            recent_files_limit: 10,
            date_time_format: "%Y-%m-%d %H:%M:%S".to_string(),
            snapshot_enabled: true,
            snapshot_interval_seconds: 130,
        }
    }
}

impl GeneralPreferences {
    fn validate(&self) -> Result<(), SettingsError> {
        check_range(
            "general.recent_files_limit",
            f64::from(self.recent_files_limit),
            f64::from(RECENT_FILES_LIMIT_MIN),
            f64::from(RECENT_FILES_LIMIT_MAX),
        )?;
        check_range(
            "general.snapshot_interval_seconds",
            f64::from(self.snapshot_interval_seconds),
            f64::from(SNAPSHOT_INTERVAL_MIN),
            f64::from(SNAPSHOT_INTERVAL_MAX),
        )
    }
}

/// Editing behaviour and appearance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorPreferences {
    /// Font family used for editing text. The logical name `monospace` asks
    /// the platform layer to pick its default monospaced system font, which
    /// keeps this setting independent of the operating system.
    ///
    /// Default: `"monospace"`.
    pub font_family: String,
    /// Font size in points, between [`FONT_SIZE_MIN`] and [`FONT_SIZE_MAX`].
    ///
    /// Default: `13.0`.
    pub font_size: f64,
    /// Columns one tab character occupies, between [`TAB_SIZE_MIN`] and
    /// [`TAB_SIZE_MAX`].
    ///
    /// Default: `4`.
    pub tab_size: u8,
    /// Insert spaces when the Tab key is pressed instead of a tab character.
    ///
    /// Default: `false` (real tab characters, like the reference editor).
    pub insert_spaces: bool,
    /// Show the line-number gutter.
    ///
    /// Default: `true`.
    pub show_line_numbers: bool,
    /// Highlight the line the caret is on.
    ///
    /// Default: `true`.
    pub highlight_current_line: bool,
    /// Wrap long lines at the window edge instead of scrolling sideways.
    ///
    /// Default: `false`.
    pub word_wrap: bool,
    /// Render spaces, tabs, and line-terminator glyphs in the editor.
    ///
    /// Default: `false`.
    pub show_whitespace: bool,
    /// Draw the vertical guides that mark each indentation level.
    ///
    /// Default: `true`.
    pub indent_guides: bool,
    /// Show the Document Map: the zoomed-out overview column beside the
    /// editor with the viewport rectangle, click or drag to scroll.
    ///
    /// Default: `false`.
    pub show_document_map: bool,
    /// Indent new lines like the line the caret left (the reference's
    /// Settings → Preferences → MISC "Auto-indent").
    ///
    /// Default: `true`.
    pub smart_indent: bool,
    /// Interface zoom factor, between [`ZOOM_LEVEL_MIN`] and
    /// [`ZOOM_LEVEL_MAX`]. 1.0 is 100%; the value scales the window's root
    /// font size.
    ///
    /// Default: `1.0`.
    pub zoom_level: f64,
    /// Colour scheme.
    ///
    /// Default: [`Theme::System`].
    pub theme: Theme,
}

impl Default for EditorPreferences {
    fn default() -> Self {
        EditorPreferences {
            font_family: "monospace".to_string(),
            font_size: 13.0,
            tab_size: 4,
            insert_spaces: false,
            show_line_numbers: true,
            highlight_current_line: true,
            word_wrap: false,
            show_whitespace: false,
            indent_guides: true,
            show_document_map: false,
            smart_indent: true,
            zoom_level: 1.0,
            theme: Theme::System,
        }
    }
}

impl EditorPreferences {
    fn validate(&self) -> Result<(), SettingsError> {
        if self.font_family.trim().is_empty() {
            return Err(SettingsError::InvalidValue {
                field: "editor.font_family",
                problem: "the font family must not be empty".to_string(),
            });
        }
        if !self.font_size.is_finite() {
            return Err(SettingsError::InvalidValue {
                field: "editor.font_size",
                problem: format!(
                    "the font size must be a finite number between {FONT_SIZE_MIN} and \
                     {FONT_SIZE_MAX}"
                ),
            });
        }
        check_range(
            "editor.font_size",
            self.font_size,
            FONT_SIZE_MIN,
            FONT_SIZE_MAX,
        )?;
        check_range(
            "editor.tab_size",
            f64::from(u32::from(self.tab_size)),
            f64::from(u32::from(TAB_SIZE_MIN)),
            f64::from(u32::from(TAB_SIZE_MAX)),
        )?;
        if !self.zoom_level.is_finite() {
            return Err(SettingsError::InvalidValue {
                field: "editor.zoom_level",
                problem: format!(
                    "the zoom level must be a finite number between {ZOOM_LEVEL_MIN} and \
                     {ZOOM_LEVEL_MAX}"
                ),
            });
        }
        check_range(
            "editor.zoom_level",
            self.zoom_level,
            ZOOM_LEVEL_MIN,
            ZOOM_LEVEL_MAX,
        )
    }
}

/// Defaults applied to files the user opens or creates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilePreferences {
    /// Line ending used for new files, and for the explicit "normalize line
    /// endings" command. [`LineEndingPreference::Auto`] picks the platform
    /// default; existing files keep their own endings unless the user
    /// normalizes them.
    ///
    /// Default: [`LineEndingPreference::Auto`].
    pub default_line_ending: LineEndingPreference,
    /// Encoding used for new files. Legacy encodings are chosen per document
    /// in the user interface, not as a persistent default, so no legacy
    /// option exists here.
    ///
    /// Default: [`DefaultEncoding::Utf8`].
    pub default_encoding: DefaultEncoding,
}

impl Default for FilePreferences {
    fn default() -> Self {
        FilePreferences {
            default_line_ending: LineEndingPreference::Auto,
            default_encoding: DefaultEncoding::Utf8,
        }
    }
}

impl FilePreferences {
    fn validate(&self) -> Result<(), SettingsError> {
        Ok(())
    }
}

/// Defaults the Find in Files dialog starts from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchPreferences {
    /// Search mode the dialog starts in.
    ///
    /// Default: [`SearchMode::Literal`].
    pub mode: SearchMode,
    /// Treat upper and lower case as equal.
    ///
    /// Default: `false` (case-sensitive).
    pub match_case: bool,
    /// Match the pattern only at word boundaries.
    ///
    /// Default: `false`.
    pub whole_word: bool,
    /// Upper bound on delivered matches per search, between
    /// [`SEARCH_MAX_RESULTS_MIN`] and [`SEARCH_MAX_RESULTS_MAX`]. Results are
    /// streamed, never accumulated unbounded in memory.
    ///
    /// Default: `10_000`.
    pub max_results: u32,
}

impl Default for SearchPreferences {
    fn default() -> Self {
        SearchPreferences {
            mode: SearchMode::Literal,
            match_case: false,
            whole_word: false,
            max_results: 10_000,
        }
    }
}

impl SearchPreferences {
    fn validate(&self) -> Result<(), SettingsError> {
        check_range(
            "search.max_results",
            f64::from(self.max_results),
            f64::from(SEARCH_MAX_RESULTS_MIN),
            f64::from(SEARCH_MAX_RESULTS_MAX),
        )
    }
}

/// Colour scheme for the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    /// Follow the operating system's light or dark preference.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
    /// Pure black surfaces on the OLED-style dark scheme.
    OledBlack,
    /// The light Windows desktop scheme.
    Fluent,
    /// The retired warm dark studio scheme; the setting still parses so
    /// an existing preference never fails, and the application wears
    /// OLED Black instead.
    Spatial,
    /// The airy light scheme with soft indigo accents.
    Glass,
}

/// Line-ending choice for new files and explicit normalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LineEndingPreference {
    /// Use the platform convention: CRLF on Windows, LF elsewhere.
    #[default]
    Auto,
    /// Line feed (Unix).
    Lf,
    /// Carriage return plus line feed (Windows).
    Crlf,
    /// Bare carriage return (classic Mac).
    Cr,
}

/// Encoding used for files the application creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DefaultEncoding {
    /// UTF-8 without a byte-order mark.
    #[default]
    #[serde(rename = "utf-8")]
    Utf8,
    /// UTF-8 with a byte-order mark, for tools that require one.
    #[serde(rename = "utf-8-with-bom")]
    Utf8WithBom,
}

/// Search matching mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SearchMode {
    /// Treat the pattern as literal text.
    #[default]
    Literal,
    /// Treat the pattern as a regular expression.
    Regex,
}

/// Range check shared by the per-section validators.
fn check_range(field: &'static str, value: f64, min: f64, max: f64) -> Result<(), SettingsError> {
    if !(value >= min && value <= max) {
        return Err(SettingsError::InvalidValue {
            field,
            problem: format!("the value must be between {min} and {max}, got {value}"),
        });
    }
    Ok(())
}

/// How the Backup-on-save preference copies the previous version of a
/// file before every save, the reference's Settings → Preferences →
/// Backup radio group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupOnSave {
    /// No backup copy is made (the reference's default).
    #[default]
    None,
    /// `<name>.bak` beside the file (or in the custom directory); every
    /// save overwrites it with the previous version.
    Simple,
    /// `<name>.<YYYY-MM-DD_HHMMSS>.bak` in an `nppBackup` subfolder (or
    /// the custom directory), so every save keeps its own previous
    /// version.
    Verbose,
}

/// The Backup-on-save behaviour, the reference's Backup preference tab.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupPreferences {
    /// Which backup copy, if any, a save makes of the previous version.
    pub on_save: BackupOnSave,
    /// Back up into a chosen directory instead of the file's own.
    pub use_custom_directory: bool,
    /// The custom backup directory; only consulted while
    /// [`Self::use_custom_directory`] is set and non-empty.
    pub custom_directory: String,
}

impl BackupPreferences {
    /// Checks every range-limited field and returns the first violation.
    ///
    /// Defaults always validate; this rejects only values that came from a
    /// settings file or from programmatic construction.
    pub fn validate(&self) -> Result<(), SettingsError> {
        // A bound keeps a stray settings file from storing a whole path
        // database; real directories fit comfortably.
        if self.custom_directory.len() > CUSTOM_DIRECTORY_LIMIT {
            return Err(SettingsError::InvalidValue {
                field: "backup.custom_directory",
                problem: format!("longer than the {CUSTOM_DIRECTORY_LIMIT}-character limit"),
            });
        }
        Ok(())
    }
}

/// How long the custom backup directory may be, a plausibility bound like
/// the other preference limits.
const CUSTOM_DIRECTORY_LIMIT: usize = 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        Preferences::default()
            .validate()
            .expect("documented defaults must always validate");
    }

    #[test]
    fn defaults_match_documented_values() {
        let prefs = Preferences::default();
        assert_eq!(
            prefs.general.recent_files_limit, 10,
            "keep the default in sync with the field docs"
        );
        assert_eq!(prefs.editor.font_size, 13.0);
        assert_eq!(prefs.editor.tab_size, 4);
        assert!(!prefs.editor.insert_spaces);
        assert!(prefs.general.restore_last_session);
        assert_eq!(prefs.general.date_time_format, "%Y-%m-%d %H:%M:%S");
        assert_eq!(prefs.search.max_results, 10_000);
        assert!(prefs.automation.macros.is_empty());
        assert!(prefs.automation.run_commands.is_empty());
        assert!(prefs.shortcuts.overrides.is_empty());
        assert!(prefs.completion.auto_enabled);
    }

    #[test]
    fn range_bounds_are_consistent() {
        // Compile-time check: the documented bounds must be well-ordered.
        const _: () = {
            assert!(FONT_SIZE_MIN > 0.0 && FONT_SIZE_MIN < FONT_SIZE_MAX);
            assert!(TAB_SIZE_MIN >= 1 && TAB_SIZE_MIN < TAB_SIZE_MAX);
            assert!(ZOOM_LEVEL_MIN > 0.0 && ZOOM_LEVEL_MIN < ZOOM_LEVEL_MAX);
            assert!(RECENT_FILES_LIMIT_MIN >= 1 && RECENT_FILES_LIMIT_MIN < RECENT_FILES_LIMIT_MAX);
            assert!(SEARCH_MAX_RESULTS_MIN >= 1 && SEARCH_MAX_RESULTS_MIN < SEARCH_MAX_RESULTS_MAX);
        };
    }

    #[test]
    fn non_finite_zoom_level_is_rejected() {
        let mut prefs = Preferences::default();
        prefs.editor.zoom_level = f64::NAN;
        assert!(prefs.validate().is_err());
        prefs.editor.zoom_level = f64::INFINITY;
        assert!(prefs.validate().is_err());
        prefs.editor.zoom_level = 0.0;
        assert!(prefs.validate().is_err());
        prefs.editor.zoom_level = 1.0;
        assert!(prefs.validate().is_ok());
    }

    #[test]
    fn validation_reports_first_violation() {
        let mut prefs = Preferences::default();
        prefs.editor.tab_size = TAB_SIZE_MAX + 1;
        let error = prefs.validate().expect_err("tab size out of range");
        assert!(
            error.to_string().contains("editor.tab_size"),
            "error should name the field, got: {error}"
        );

        prefs.editor.tab_size = 2;
        prefs.search.max_results = 0;
        let error = prefs.validate().expect_err("max results out of range");
        assert!(
            error.to_string().contains("search.max_results"),
            "error should name the field, got: {error}"
        );
    }

    #[test]
    fn non_finite_font_size_is_rejected() {
        let mut prefs = Preferences::default();
        prefs.editor.font_size = f64::NAN;
        assert!(prefs.validate().is_err());
        prefs.editor.font_size = f64::INFINITY;
        assert!(prefs.validate().is_err());
    }

    #[test]
    fn empty_font_family_is_rejected() {
        let mut prefs = Preferences::default();
        prefs.editor.font_family = "   ".to_string();
        assert!(prefs.validate().is_err());
    }

    #[test]
    fn enums_round_trip_through_toml_names() {
        fn read<T: serde::de::DeserializeOwned>(document: &str, key: &str) -> T {
            let value: toml::Value = toml::from_str(document).expect("document parses");
            value
                .get(key)
                .expect("key present")
                .clone()
                .try_into()
                .expect("value deserializes")
        }

        let theme: Theme = read("theme = \"dark\"", "theme");
        let mode: SearchMode = read("mode = \"regex\"", "mode");
        let ending: LineEndingPreference =
            read("default_line_ending = \"crlf\"", "default_line_ending");
        let encoding: DefaultEncoding =
            read("default_encoding = \"utf-8-with-bom\"", "default_encoding");
        let backup: BackupOnSave = read("on_save = \"verbose\"", "on_save");

        assert_eq!(theme, Theme::Dark);
        assert_eq!(mode, SearchMode::Regex);
        assert_eq!(ending, LineEndingPreference::Crlf);
        assert_eq!(encoding, DefaultEncoding::Utf8WithBom);
        assert_eq!(backup, BackupOnSave::Verbose);
    }

    #[test]
    fn backup_defaults_match_the_reference() {
        let backup = BackupPreferences::default();
        // The reference ships with Backup on save disabled; its enabled-by-
        // default protection is the session snapshot.
        assert_eq!(backup.on_save, BackupOnSave::None);
        assert!(!backup.use_custom_directory);
        assert!(backup.custom_directory.is_empty());
        backup
            .validate()
            .expect("backup defaults must always validate");
    }

    #[test]
    fn an_overlong_custom_directory_is_rejected() {
        let overlong = BackupPreferences {
            custom_directory: "x".repeat(CUSTOM_DIRECTORY_LIMIT + 1),
            ..BackupPreferences::default()
        };
        assert!(overlong.validate().is_err());
        let at_limit = BackupPreferences {
            custom_directory: "x".repeat(CUSTOM_DIRECTORY_LIMIT),
            ..BackupPreferences::default()
        };
        at_limit.validate().expect("the limit itself is allowed");
    }
}
