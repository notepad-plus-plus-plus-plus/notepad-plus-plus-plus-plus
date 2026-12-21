//! The macro and user-command data model shared by the editor shell and the
//! persisted preferences.
//!
//! The reference application stores recorded macros and saved Run-menu
//! commands in `shortcuts.xml`; this project keeps them in the typed
//! settings store instead, with the same durability rules as every other
//! preference. The model here is deliberately plain data: the application
//! records steps, the shell replays them, and the store only persists them.
//!
//! A recorded macro is a sequence of [`MacroStep`]s. Typing is recorded as
//! caret-relative steps with the same semantics the reference's Scintilla
//! messages carry: `SCI_REPLACESEL` becomes [`MacroStep::ReplaceSelection`],
//! `SCI_DELETEBACK` becomes [`MacroStep::Backspace`], and so on. Menu
//! commands record as [`MacroStep::Command`] and replay by re-running the
//! command, so an Insert Date Time step expands at playback time, exactly
//! like the reference records the command id rather than the produced text.

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;
use crate::shortcuts::validate_chord;

/// The largest number of saved macros. Beyond this the record/save commands
/// refuse instead of letting the settings file grow without bound.
pub const MACROS_MAX: usize = 256;
/// The largest number of steps one macro may contain.
pub const MACRO_STEPS_MAX: usize = 100_000;
/// The largest number of saved Run-menu commands.
pub const RUN_COMMANDS_MAX: usize = 256;
/// The largest number of Run-dialog history entries the editor keeps.
pub const RUN_HISTORY_MAX: usize = 16;
/// The largest name a saved macro or run command may carry, in characters.
pub const AUTOMATION_NAME_MAX: usize = 256;
/// The largest command line a run command may carry, in characters.
pub const AUTOMATION_COMMAND_MAX: usize = 4096;

/// Everything persisted for the Macro and Run menus.
///
/// Default: empty lists — the menus exist but hold nothing until the user
/// records a macro or saves a command.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutomationPreferences {
    /// Macros saved by name, shown in the Macro menu and the Run a Macro
    /// dialog.
    pub macros: Vec<MacroEntry>,
    /// Commands saved by name from the Run dialog, shown in the Run menu.
    pub run_commands: Vec<RunCommandEntry>,
    /// The command lines the Run dialog executed, most recent first. The
    /// list is capped at [`RUN_HISTORY_MAX`]; duplicates move to the front.
    pub run_history: Vec<String>,
}

impl AutomationPreferences {
    /// Checks every list against its documented cap and every entry against
    /// its name and content rules. Returns the first violation.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.macros.len() > MACROS_MAX {
            return Err(cap_error(
                "automation.macros",
                MACROS_MAX,
                self.macros.len(),
            ));
        }
        if self.run_commands.len() > RUN_COMMANDS_MAX {
            return Err(cap_error(
                "automation.run_commands",
                RUN_COMMANDS_MAX,
                self.run_commands.len(),
            ));
        }
        if self.run_history.len() > RUN_HISTORY_MAX {
            return Err(cap_error(
                "automation.run_history",
                RUN_HISTORY_MAX,
                self.run_history.len(),
            ));
        }

        for (index, macro_entry) in self.macros.iter().enumerate() {
            check_name("automation.macros", index, &macro_entry.name)?;
            if macro_entry.steps.len() > MACRO_STEPS_MAX {
                return Err(cap_error(
                    "automation.macros",
                    MACRO_STEPS_MAX,
                    macro_entry.steps.len(),
                ));
            }
            check_shortcut("automation.macros", index, macro_entry.shortcut.as_deref())?;
        }

        for (index, command) in self.run_commands.iter().enumerate() {
            check_name("automation.run_commands", index, &command.name)?;
            check_command("automation.run_commands", index, &command.command)?;
            check_shortcut(
                "automation.run_commands",
                index,
                command.shortcut.as_deref(),
            )?;
        }

        for (index, entry) in self.run_history.iter().enumerate() {
            check_command("automation.run_history", index, entry)?;
        }
        Ok(())
    }

    /// Adds or moves `command_line` to the front of the run history, keeping
    /// the list within [`RUN_HISTORY_MAX`].
    pub fn remember_run(&mut self, command_line: String) {
        self.run_history.retain(|entry| entry != &command_line);
        self.run_history.insert(0, command_line);
        self.run_history.truncate(RUN_HISTORY_MAX);
    }
}

fn cap_error(field: &'static str, cap: usize, got: usize) -> SettingsError {
    SettingsError::InvalidValue {
        field,
        problem: format!("the list must hold at most {cap} entries, got {got}"),
    }
}

fn check_name(field: &'static str, index: usize, name: &str) -> Result<(), SettingsError> {
    let trimmed = name.trim();
    let problem = |message: String| SettingsError::InvalidValue {
        field,
        problem: format!("entry {index}: {message}"),
    };
    if trimmed.is_empty() {
        return Err(problem("the name must not be empty".to_string()));
    }
    if trimmed.chars().count() > AUTOMATION_NAME_MAX {
        return Err(problem(format!(
            "the name must hold at most {AUTOMATION_NAME_MAX} characters"
        )));
    }
    Ok(())
}

fn check_command(field: &'static str, index: usize, command: &str) -> Result<(), SettingsError> {
    let trimmed = command.trim();
    let problem = |message: String| SettingsError::InvalidValue {
        field,
        problem: format!("entry {index}: {message}"),
    };
    if trimmed.is_empty() {
        return Err(problem("the command line must not be empty".to_string()));
    }
    if trimmed.chars().count() > AUTOMATION_COMMAND_MAX {
        return Err(problem(format!(
            "the command line must hold at most {AUTOMATION_COMMAND_MAX} characters"
        )));
    }
    Ok(())
}

/// A macro or run-command shortcut must be a well-formed chord: the same
/// shape check the Shortcut Mapper's overrides use, reported against the
/// owning list.
fn check_shortcut(
    field: &'static str,
    index: usize,
    shortcut: Option<&str>,
) -> Result<(), SettingsError> {
    let Some(chord) = shortcut else {
        return Ok(());
    };
    if let Err(SettingsError::InvalidValue { problem, .. }) = validate_chord(chord) {
        return Err(SettingsError::InvalidValue {
            field,
            problem: format!("entry {index}: {problem}"),
        });
    }
    Ok(())
}

/// One saved macro: a display name and the steps it replays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroEntry {
    /// The name the Macro menu and the Run a Macro dialog show.
    pub name: String,
    /// The steps playback runs, in recording order.
    pub steps: Vec<MacroStep>,
    /// The shortcut the Shortcut Mapper assigned this macro, like
    /// `"ctrl-shift-9"` — the reference's macro list in `shortcuts.xml`
    /// carries its accelerator. None means no shortcut is assigned.
    #[serde(default)]
    pub shortcut: Option<String>,
}

/// One command saved by name from the Run dialog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunCommandEntry {
    /// The name the Run menu shows.
    pub name: String,
    /// The command line, with `$(...)` variables unexpanded: expansion
    /// happens at execution time so the command tracks the active document.
    pub command: String,
    /// The shortcut the Shortcut Mapper assigned this command, like the
    /// reference's `UserCommand` list in `shortcuts.xml`. None means no
    /// shortcut is assigned.
    #[serde(default)]
    pub shortcut: Option<String>,
}

/// One recorded macro step.
///
/// The text steps are caret-relative with the reference's Scintilla
/// semantics: nothing here names a byte offset, so a macro recorded in one
/// document replays wherever the caret happens to be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MacroStep {
    /// Deletes the current selection (or inserts at the caret when nothing
    /// is selected) and inserts `text`: the `SCI_REPLACESEL` semantics.
    ReplaceSelection {
        /// The text to insert.
        text: String,
    },
    /// Deletes `count` characters before the caret, like repeated
    /// `SCI_DELETEBACK`; a selection deletes the selection instead.
    Backspace {
        /// How many characters to delete.
        count: u32,
    },
    /// Deletes `count` characters after the caret, like repeated
    /// `SCI_CLEAR` over the following characters; a selection deletes the
    /// selection instead.
    DeleteForward {
        /// How many characters to delete.
        count: u32,
    },
    /// Deletes the current selection; a no-op when the selection is empty.
    /// Recorded for cut and explicit selection deletions.
    DeleteSelection,
    /// A menu command recorded by identity: playback re-runs it so effects
    /// like date-time insertion re-expand at playback time.
    Command {
        /// The command to re-run.
        command: MacroCommand,
    },
}

/// The menu commands macro recording captures.
///
/// The set mirrors the reference's recordable command table: the text and
/// line commands the Macro menu user can reach from the Edit menu, plus the
/// Insert commands the reference explicitly records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", content = "with", rename_all = "kebab-case")]
pub enum MacroCommand {
    /// Convert Case of Text commands.
    Case {
        /// Which conversion, including the blend flag.
        case: CaseOp,
    },
    /// Blank Operations commands that reshape whole text regions.
    Text {
        /// Which text operation.
        text: TextOp,
    },
    /// Convert Line Endings commands.
    ConvertEndings {
        /// The line ending every terminator becomes.
        line_ending: LineEndingKind,
    },
    /// Sort Lines commands in the lexicographic, integer, and length modes.
    Sort {
        /// Sort direction.
        order: SortOrderKind,
        /// What the lines compare by.
        mode: SortModeKind,
        /// Whether lexicographic comparisons fold case.
        case_insensitive: bool,
    },
    /// Sort Lines As Decimals commands.
    DecimalSort {
        /// Sort direction.
        order: SortOrderKind,
        /// Which decimal separator the numbers use.
        separator: DecimalSeparatorKind,
    },
    /// Reverse Line Order.
    ReverseLineOrder,
    /// Randomize Line Order.
    ShuffleLines,
    /// Remove Duplicate Lines.
    RemoveDuplicateLines,
    /// Remove Consecutive Duplicate Lines.
    RemoveConsecutiveDuplicateLines,
    /// Line Operations commands.
    Line {
        /// Which line operation, carrying the column count Split needs.
        line: LineOp,
    },
    /// Indent commands.
    Indent {
        /// `true` increases, `false` decreases.
        increase: bool,
    },
    /// Toggle Line Comment.
    ToggleLineComment,
    /// Stream Comment: wrap the selection in the language's stream tokens.
    StreamComment,
    /// Stream Uncomment: remove the surrounding stream-comment tokens.
    StreamUncomment,
    /// Blank Operations tab/space conversions.
    TabSpace {
        /// Which conversion.
        conversion: TabSpaceOp,
    },
    /// Insert Date Time commands.
    InsertDateTime {
        /// The short (time-first) or the long variant.
        long: bool,
        /// `true` expands the saved customized pattern instead.
        customized: bool,
    },
    /// Insert file path or file name at the cursor.
    InsertFilePath {
        /// `true` inserts just the file name.
        name_only: bool,
    },
    /// Go to Line, recorded with the requested 1-based line so playback
    /// jumps the caret the same way the command did.
    GoToLine {
        /// The 1-based line the command was given.
        line: u32,
    },
}

/// The case conversions macro recording captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaseOp {
    /// UPPERCASE.
    Upper,
    /// lowercase.
    Lower,
    /// Proper Case, with the blend flag the reference's commands carry.
    Title {
        /// Only word-initial characters change.
        blend: bool,
    },
    /// Sentence case, with the blend flag.
    Sentence {
        /// Only sentence-initial characters change.
        blend: bool,
    },
    /// iNVERT cASE.
    Invert,
    /// ranDOm CasE; playback draws a fresh randomness, like re-running the
    /// command in the reference.
    Random,
}

/// The whole-text operations macro recording captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextOp {
    /// Trim Trailing Space.
    TrimTrailing,
    /// Trim Leading Space.
    TrimLeading,
    /// Trim Leading and Trailing Space.
    TrimAll,
    /// Remove Empty Lines (Containing Blank characters).
    RemoveBlankLines,
    /// Remove Empty Lines.
    RemoveEmptyLines,
    /// Collapse Consecutive Blank Lines.
    CollapseBlankLines,
}

/// The line endings Convert Line Endings records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineEndingKind {
    /// Unix LF.
    Lf,
    /// Windows CRLF.
    Crlf,
    /// Classic Mac CR.
    Cr,
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortOrderKind {
    /// Ascending.
    Ascending,
    /// Descending.
    Descending,
}

/// What sorted lines compare by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortModeKind {
    /// Lexicographic text comparison.
    Lexicographic,
    /// Integer comparison of leading numbers.
    Integer,
    /// Line length comparison.
    Length,
}

/// The decimal separator Sort Lines As Decimals distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DecimalSeparatorKind {
    /// Dot separators (123.45).
    Dot,
    /// Comma separators (123,45).
    Comma,
}

/// The line operations macro recording captures, including the column count
/// Split Lines was given when it was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", content = "with", rename_all = "kebab-case")]
pub enum LineOp {
    /// Duplicate Current Line.
    Duplicate,
    /// Delete Current Line.
    Delete,
    /// Move Up Current Line.
    MoveUp,
    /// Move Down Current Line.
    MoveDown,
    /// Join Lines.
    Join,
    /// Split Lines at a fixed column count.
    Split {
        /// The characters per line the recording used.
        columns: usize,
    },
    /// Insert Blank Line Above Current.
    InsertBlankAbove,
    /// Insert Blank Line Below Current.
    InsertBlankBelow,
}

/// The tab/space conversions Blank Operations records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabSpaceOp {
    /// Tab to Space.
    TabToSpace,
    /// Space to Tab (All).
    SpaceToTabAll,
    /// Space to Tab (Leading).
    SpaceToTabLeading,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_automation_is_empty_and_valid() {
        let automation = AutomationPreferences::default();
        assert!(automation.macros.is_empty());
        assert!(automation.run_commands.is_empty());
        assert!(automation.run_history.is_empty());
        automation.validate().expect("defaults validate");
    }

    #[test]
    fn macro_entry_round_trips_through_toml() {
        let entry = MacroEntry {
            name: "sort and trim".to_string(),
            steps: vec![
                MacroStep::ReplaceSelection {
                    text: "hello".to_string(),
                },
                MacroStep::Backspace { count: 3 },
                MacroStep::DeleteForward { count: 1 },
                MacroStep::DeleteSelection,
                MacroStep::Command {
                    command: MacroCommand::Sort {
                        order: SortOrderKind::Descending,
                        mode: SortModeKind::Integer,
                        case_insensitive: false,
                    },
                },
                MacroStep::Command {
                    command: MacroCommand::Line {
                        line: LineOp::Split { columns: 40 },
                    },
                },
                MacroStep::Command {
                    command: MacroCommand::InsertDateTime {
                        long: true,
                        customized: false,
                    },
                },
            ],
            shortcut: None,
        };

        let document = toml::to_string(&entry).expect("serializes");
        let restored: MacroEntry = toml::from_str(&document).expect("deserializes");
        assert_eq!(restored, entry);
    }

    #[test]
    fn empty_name_is_rejected() {
        let automation = AutomationPreferences {
            macros: vec![MacroEntry {
                name: "   ".to_string(),
                steps: Vec::new(),
                shortcut: None,
            }],
            ..AutomationPreferences::default()
        };
        let error = automation.validate().expect_err("blank name rejected");
        assert!(error.to_string().contains("automation.macros"));
        assert!(error.to_string().contains("entry 0"));
    }

    #[test]
    fn empty_run_command_is_rejected() {
        let automation = AutomationPreferences {
            run_commands: vec![RunCommandEntry {
                name: "build".to_string(),
                command: String::new(),
                shortcut: None,
            }],
            ..AutomationPreferences::default()
        };
        let error = automation.validate().expect_err("blank command rejected");
        assert!(error.to_string().contains("automation.run_commands"));
        assert!(error.to_string().contains("entry 0"));
    }

    #[test]
    fn list_caps_are_enforced() {
        let flood = (0..(MACROS_MAX + 1))
            .map(|index| MacroEntry {
                name: format!("m{index}"),
                steps: Vec::new(),
                shortcut: None,
            })
            .collect();
        let automation = AutomationPreferences {
            macros: flood,
            ..AutomationPreferences::default()
        };
        let error = automation.validate().expect_err("too many macros");
        assert!(error.to_string().contains("automation.macros"));
    }

    #[test]
    fn run_history_is_capped_and_deduplicated() {
        let mut automation = AutomationPreferences::default();
        for index in 0..(RUN_HISTORY_MAX + 4) {
            automation.remember_run(format!("cmd {index}"));
        }
        assert_eq!(automation.run_history.len(), RUN_HISTORY_MAX);
        assert_eq!(
            automation.run_history[0],
            format!("cmd {}", RUN_HISTORY_MAX + 3)
        );
        assert_eq!(automation.run_history.last().unwrap(), "cmd 4");

        // A re-run moves the entry to the front instead of duplicating it.
        automation.remember_run("cmd 10".to_string());
        assert_eq!(automation.run_history[0], "cmd 10");
        assert_eq!(
            automation
                .run_history
                .iter()
                .filter(|e| **e == "cmd 10")
                .count(),
            1
        );
    }

    #[test]
    fn step_tags_use_kebab_names() {
        let step = MacroStep::ReplaceSelection {
            text: "x".to_string(),
        };
        let document = toml::to_string(&step).expect("serializes");
        assert!(
            document.contains("kind = \"replace-selection\""),
            "{document}"
        );

        let command = MacroStep::Command {
            command: MacroCommand::ConvertEndings {
                line_ending: LineEndingKind::Crlf,
            },
        };
        let document = toml::to_string(&command).expect("serializes");
        assert!(
            document.contains("name = \"convert-endings\""),
            "{document}"
        );
    }

    #[test]
    fn a_macro_shortcut_must_be_a_well_formed_chord() {
        let automation = AutomationPreferences {
            macros: vec![MacroEntry {
                name: "trim".to_string(),
                steps: Vec::new(),
                shortcut: Some("Ctrl-S".to_string()),
            }],
            ..AutomationPreferences::default()
        };
        let error = automation.validate().expect_err("malformed chord rejected");
        assert!(error.to_string().contains("automation.macros"));
        assert!(error.to_string().contains("entry 0"), "{error}");

        let automation = AutomationPreferences {
            macros: vec![MacroEntry {
                name: "trim".to_string(),
                steps: Vec::new(),
                shortcut: Some("ctrl-shift-9".to_string()),
            }],
            ..AutomationPreferences::default()
        };
        automation.validate().expect("a shaped chord is accepted");
    }

    #[test]
    fn a_run_command_shortcut_must_be_a_well_formed_chord() {
        let automation = AutomationPreferences {
            run_commands: vec![RunCommandEntry {
                name: "build".to_string(),
                command: "make".to_string(),
                shortcut: Some("ctrl alt x".to_string()),
            }],
            ..AutomationPreferences::default()
        };
        let error = automation.validate().expect_err("malformed chord rejected");
        assert!(
            error.to_string().contains("automation.run_commands"),
            "{error}"
        );
    }

    #[test]
    fn an_older_settings_file_without_shortcuts_still_loads() {
        // The `shortcut` field is #[serde(default)]: an older file that
        // predates Shortcut Mapper editing must load with None.
        let document = r#"
            name = "sort"
            [[steps]]
            kind = "replace-selection"
            text = "x"
        "#;
        let entry: MacroEntry = toml::from_str(document).expect("older file loads");
        assert_eq!(entry.name, "sort");
        assert_eq!(entry.shortcut, None);
    }
}
