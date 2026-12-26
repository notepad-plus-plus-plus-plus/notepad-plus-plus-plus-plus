//! The application shell: title bar, menu bar, editor area, status bar, and
//! the in-application path prompt.
//!
//! gpui 0.3 exposes no native open/save file dialogs, so File → Open and
//! File → Save As present a small in-window path prompt instead. The prompt
//! accepts an absolute or relative path and reports filesystem errors
//! through a dialog.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local};

use gpui_kit::{
    assets::IconName,
    component::button::{Button, ButtonVariants},
    component::checkbox::Checkbox,
    component::input::{
        Copy, Cut, Editor, EditorState, GutterDecoration, GutterDecorationCollection, Input,
        InputEdit, InputEditsEvent, InputEvent, InputState, Paste, Position, RangeDecoration,
        RangeDecorationCollection, RangeDecorationStyle, Redo, Replace, Rope, RopeExt, Search,
        SelectAll, TabSize, Undo,
    },
    component::list::ListItem,
    component::menu::{AppMenuBar, PopupMenu, PopupMenuItem},
    component::notification::Notification,
    component::status_bar::StatusBar,
    component::tab::{Tab, TabBar},
    component::tree::{TreeEntry, TreeEvent, TreeState, tree},
    component::{
        ActiveTheme, Disableable, GlobalState, Selectable, Sizable, Size, TitleBar, WindowExt,
    },
    *,
};

// The rope helpers' offset clamping takes sum_tree's Bias; the version is
// pinned in Cargo.toml to the one the gpui stack resolves to.
use sum_tree::Bias;

use gpui_kit::Priority;

// The Git integration: the engine-side plumbing lives in the git module,
// the render half in git_ui; both are impl blocks on this shell.
mod git;
mod git_ui;
use git::{
    GitCloneDialog, GitCommitDialog, GitPanel, GitRefresh, GitStageActiveFile, GitStageAll,
    GitUnstageActiveFile, GitUnstageAll, ToggleGitPanel,
};

use npp_core::{
    ColumnValue, DecimalSeparator, Detection, Document, DocumentStats, Encoding, EngineDocument,
    IndentUnit, LineEnding, LineEndingCensus, SortMode, SortOptions, SortOrder, ToolError,
    ascii_to_hex, base64_decode, base64_encode, collapse_blank_lines, collect_marked_lines_text,
    collect_word_candidates, convert_line_endings, dec_to_ipv4, decrease_indent, delete_lines,
    delete_marked_lines, document_stats, duplicate_lines, hex_color_to_rgb, hex_to_ascii,
    hex_to_ipv4, hex_to_ipv6, hsl_color_to_rgb, increase_indent, insert_blank_line_above,
    insert_blank_line_below, insert_column_at, ipv4_to_dec, ipv4_to_hex, ipv6_compress,
    ipv6_expand, ipv6_to_hex, join_lines, line_count, matching_brace, md5_hex, move_lines_down,
    move_lines_up, remove_blank_lines, remove_duplicate_lines, remove_empty_lines,
    rgb_color_to_hex, rgb_color_to_hsl, sha1_hex, sha256_hex, sha512_hex, sort_lines,
    sort_lines_decimal, spaces_to_tabs, split_lines, stream_comment, stream_uncomment,
    tabs_to_spaces, to_invert_case, to_lower, to_random_case, to_sentence_case, to_title_case,
    to_upper, toggle_line_comments, trim_all_whitespace, trim_leading_whitespace,
    trim_trailing_whitespace, url_decode, url_encode, word_range,
};
use npp_function_list::{
    FunctionEntry as ParsedFunction, Language as FunctionLanguage, PARSE_CAP_BYTES,
    parse as parse_functions,
};
use npp_search::{
    BufferQuery, ReplaceEvent, ReplaceFileResult, ReplaceInFilesOptions, ReplaceOutcome,
    ReplaceSkip, ReplaceSummary, ResultsCollector, SearchEvent, SearchHandle, SearchMode,
    SearchOptions, count_matches, find_in_buffer, spawn_replace_in_files, spawn_search,
};
use npp_settings::{
    AUTOC_FROM_CHAR_MAX, AUTOC_FROM_CHAR_MIN, BackupOnSave, BackupPreferences, BackupStore, CaseOp,
    DecimalSeparatorKind, LineEndingKind, LineEndingPreference, LineOp, LoadedPreferences,
    LoadedSession, MACRO_STEPS_MAX, MACROS_MAX, MacroCommand, MacroEntry, MacroStep, Preferences,
    PreferencesStore, RUN_COMMANDS_MAX, RunCommandEntry, SessionState, SessionStore,
    ShortcutPreferences, SnapshotDocument, SortModeKind, SortOrderKind, StoredWindowBounds,
    TabSpaceOp, TextOp, UpdateChannelPreference, WindowMode, ZOOM_LEVEL_MAX, ZOOM_LEVEL_MIN,
};

use crate::char_panel;
use crate::clipboard_history::ClipboardHistory;
use crate::plugin_bridge::PluginBridge;
use crate::update::{self, UpdateHost, indicator_accented, indicator_label, whats_new_due};
use crate::watch::{
    DirWatchEvent, DirWatchRegistry, FileStamp, FileWatchEvent, SharedDirWatchRegistry,
    SharedWatchRegistry, WatchRegistry, coalesce_watch_events, run_dir_watcher, run_watcher,
};
use crate::workspace::{RootAdd, WorkspaceRoot, evaluate_new_root, tree_items};
use npp_plugin_bridge::interop::WidgetEdit;
use npp_plugin_bridge::sink::ViewId;

// Actions dispatched by the menu bar and keyboard shortcuts.
actions!(
    npp,
    [
        NewFile,
        OpenFile,
        ReloadFile,
        Save,
        SaveAs,
        Quit,
        ToggleLineNumbers,
        ToggleWordWrap,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        GoToLine,
        GoToMatchingBrace,
        SelectMatchingBraces,
        CountAll,
        StyleAllOccurrences,
        RemoveStyledOccurrences,
        FindInFiles,
        ReplaceInFiles,
        // Search → Find Next / Find Previous (F3 / Shift+F3): repeat the
        // last search in one direction with wrap-around.
        FindNext,
        FindPrevious,
        OpenDocumentSwitcher,
        ToggleBookmark,
        NextBookmark,
        PreviousBookmark,
        ClearBookmarks,
        ToggleShowWhitespace,
        ToggleIndentGuides,
        ToggleDarkMode,
        // View → Document Map: the zoomed-out overview column beside the
        // editor, click or drag to scroll.
        ToggleDocumentMap,
        // View → Theme Gallery: the colour-scheme card picker.
        OpenThemeGallery,
        // View → Clone to Other View: splits the editor into two panes
        // over the same document; the command again merges them back.
        CloneToOtherView,
        // View → Sidebar: the left column with the Explorer, Documents,
        // and Bookmarks panels.
        ToggleSidebar,
        // View → Sidebar → panel switches.
        SidebarExplorer,
        SidebarDocuments,
        SidebarBookmarks,
        // View → Toggle Full Screen (F11): the window fills the screen and
        // comes back without losing layout state.
        ToggleFullScreen,
        // Settings → Preferences: edits the persisted preferences and
        // applies the editor-visible ones to every open tab.
        OpenPreferences,
        // Settings → Import/Export Settings: write the current settings to
        // a file or adopt a file's settings.
        ExportSettings,
        ImportSettings,
        // Settings → Shortcut Mapper: the table of every shell binding.
        OpenShortcutMapper,
        // View → Post-it Mode (F12): the reference's chromeless editing
        // surface.
        TogglePostIt,
        // Edit → Word Completion (Ctrl+Space): the reference's
        // IDM_EDIT_AUTOCOMPLETE popup over the caret, plus the keys an
        // open popup consumes (up/down to walk it, enter/tab to insert,
        // escape to close).
        WordCompletion,
        CompletionUp,
        CompletionDown,
        CompletionConfirm,
        CompletionTabInsert,
        CompletionCancel,
        // The Windows… dialog's keys while its query field has focus:
        // up/down walk the ranked rows, enter opens the selection, escape
        // cancels back to the tab the reader came from.
        SwitcherUp,
        SwitcherDown,
        SwitcherConfirm,
        SwitcherCancel,
        // Help menu: the project home page and the About dialog.
        OpenProjectHome,
        OpenAboutDialog,
        // Help menu: the update system's entry points.
        CheckForUpdates,
        OpenWhatsNew,
        // Code folding (View menu). FoldAtLevel carries the nesting level to
        // fold: level 1 folds every candidate no other candidate contains,
        // level 2 every candidate inside a level-1 candidate, and so on.
        FoldAll,
        UnfoldAll,
        // Read-only mode (Edit menu). A per-session flag on the active
        // document: the buffer refuses edits until it is cleared.
        ToggleReadOnly,
        // Case conversions and whole-buffer text operations (Edit menu).
        Uppercase,
        Lowercase,
        TitleCase,
        TitleCaseBlend,
        SentenceCase,
        SentenceCaseBlend,
        InvertCase,
        RandomCase,
        TrimTrailingWhitespace,
        TrimLeadingWhitespace,
        TrimAllWhitespace,
        RemoveBlankLines,
        RemoveEmptyLines,
        CollapseBlankLines,
        SortLinesAscending,
        SortLinesDescending,
        SortLexicographicCaseInsensitiveAscending,
        SortLexicographicCaseInsensitiveDescending,
        SortIntegerAscending,
        SortIntegerDescending,
        SortDecimalCommaAscending,
        SortDecimalCommaDescending,
        SortDecimalDotAscending,
        SortDecimalDotDescending,
        SortByLengthAscending,
        SortByLengthDescending,
        ReverseLineOrder,
        ShuffleLines,
        RemoveConsecutiveDuplicateLines,
        RemoveDuplicateLines,
        // Line operations (Edit → Line Operations).
        DuplicateLine,
        DeleteCurrentLine,
        MoveLinesUp,
        MoveLinesDown,
        JoinLines,
        SplitLines,
        InsertBlankLineAbove,
        InsertBlankLineBelow,
        // Line-ending conversions (Edit → Convert Line Endings).
        ConvertEolToLf,
        ConvertEolToCrlf,
        ConvertEolToCr,
        // Utility tools (Tools menu): transport encodings. The hash tools
        // carry their algorithm in the GenerateHash / HashSelection payload
        // actions below.
        ToolUrlEncode,
        ToolUrlDecode,
        ToolBase64Encode,
        ToolBase64Decode,
        ToolAsciiToHex,
        ToolHexToAscii,
        // IPv4/IPv6 and color conversions (Tools menu). The hash tools
        // carry their algorithm in the GenerateHash / HashSelection payload
        // actions above.
        ToolIpv4ToHex,
        ToolIpv4ToDec,
        ToolDecToIpv4,
        ToolHexToIpv4,
        ToolIpv6Expand,
        ToolIpv6Compress,
        ToolIpv6ToHex,
        ToolHexToIpv6,
        ToolHexColorToRgb,
        ToolRgbColorToHex,
        ToolRgbColorToHsl,
        ToolHslColorToRgb,
        // Indentation (Edit → Indent).
        IncreaseLineIndent,
        DecreaseLineIndent,
        // Blank Operations tab/space conversions.
        TabToSpace,
        SpaceToTabAll,
        SpaceToTabLeading,
        // Language support: comment toggle and explicit language selection.
        ToggleLineComment,
        // Stream comments: wrap the selection in the language's stream
        // tokens and remove them again, the reference's Ctrl+Shift+Q pair.
        StreamComment,
        StreamUncomment,
        // Insert submenu: date, time, and file identity.
        InsertDateTimeShort,
        InsertDateTimeLong,
        InsertDateTimeCustomized,
        InsertFilePath,
        InsertFileName,
        // Copy to Clipboard submenu.
        CopyFullPathToClipboard,
        CopyFileNameToClipboard,
        CopyDirPathToClipboard,
        // File → Close, Save a Copy As, Rename.
        CloseFile,
        SaveCopyAs,
        RenameFile,
        // File → Save Session / Load Session: the named session files of
        // the reference's IDM_FILE_SAVESESSION / IDM_FILE_LOADSESSION.
        SaveSession,
        LoadSession,
        // Multi-tab document handling.
        SaveAll,
        CloseAll,
        CloseAllButThis,
        NextTab,
        PreviousTab,
        // File → Open Recent's session commands, the reference's
        // Restore Recent Closed File / Open All Recent Files /
        // Empty Recent Files List.
        RestoreClosedFile,
        OpenAllRecentFiles,
        EmptyRecentFilesList,
        // File → Open Containing Folder: reveal the current file's folder
        // in the platform file manager.
        OpenContainingFolder,
        // View → Summary: the document's file identity and counts.
        ShowSummary,
        // Search → Mark All / Clear All Marks.
        MarkAll,
        ClearAllMarks,
        // Search → Find All in Current Document: every match into the
        // results panel.
        FindAllCurrentDocument,
        // Search → Bookmark's marked-line commands: cut, copy, remove, and
        // invert on the bookmarked lines.
        CutMarkedLines,
        CopyMarkedLines,
        RemoveMarkedLines,
        RemoveUnmarkedLines,
        InverseBookmark,
        // Search → Highlight Occurrences (the smart-highlighting toggle).
        HighlightOccurrences,
        // Edit → Column Editor (insert text or numbers down a column).
        OpenColumnEditor,
        // Macro menu: recording, playback, and management. Recording is a
        // single toggle action like the reference's
        // IDM_MACRO_STARTRECORDINGMACRO / IDM_MACRO_STOPRECORDINGMACRO
        // pair, which the menu labels from one slot.
        ToggleMacroRecording,
        PlaybackRecordedMacro,
        RunAMacroDialog,
        SaveCurrentMacroDialog,
        ClearRecordedMacros,
        // Run menu: the F5 command prompt and the commands saved from it.
        OpenRunDialog,
        ClearRunCommands,
        // Folder as Workspace: add the first root (or one more), close the
        // panel, or toggle its visibility while roots stay.
        OpenWorkspaceFolder,
        CloseWorkspace,
        ToggleWorkspacePanel,
        // View → Function List: the symbol panel of the reference's
        // IDM_VIEW_FUNC_LIST.
        ToggleFunctionList,
        // Edit → Character Panel: the 256-byte insertion grid.
        OpenCharacterPanel,
        // Edit → Clipboard History: the multi-entry paste ring.
        OpenClipboardHistory,
        // Edit → Multi-Selecting: drops the latest added selection, or
        // skips it and selects the next occurrence (the payload forms
        // below carry the match flags).
        MultiSelectUndo,
        MultiSelectSkip
    ]
);

/// Re-opens the current file decoded with an explicit encoding.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct ReopenWithEncoding {
    /// The encoding the user picked.
    pub choice: EncodingChoice,
}

/// Switches the current document's save format in memory.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct ConvertToEncoding {
    /// The encoding the user picked.
    pub choice: EncodingChoice,
}

/// An encoding the user can pick in the Encoding menu.
///
/// UTF-8 exists both with and without a byte-order mark because that is a
/// real, observable difference for the tools that read the file; UTF-16
/// always carries its BOM; the legacy code pages have no BOM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EncodingChoice {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Latin1,
    Windows1252,
    Windows1250,
    Windows1251,
    Koi8R,
    ShiftJis,
    EucKr,
    Gbk,
    Big5,
}

impl EncodingChoice {
    /// The document-core encoding this choice decodes and saves with.
    fn encoding(self) -> Encoding {
        match self {
            EncodingChoice::Utf8 | EncodingChoice::Utf8Bom => Encoding::Utf8,
            EncodingChoice::Utf16Le => Encoding::Utf16Le,
            EncodingChoice::Utf16Be => Encoding::Utf16Be,
            EncodingChoice::Latin1 => Encoding::Latin1,
            EncodingChoice::Windows1252 => Encoding::Windows1252,
            EncodingChoice::Windows1250 => Encoding::Windows1250,
            EncodingChoice::Windows1251 => Encoding::Windows1251,
            EncodingChoice::Koi8R => Encoding::Koi8R,
            EncodingChoice::ShiftJis => Encoding::ShiftJis,
            EncodingChoice::EucKr => Encoding::EucKr,
            EncodingChoice::Gbk => Encoding::Gbk,
            EncodingChoice::Big5 => Encoding::Big5,
        }
    }

    /// Whether saves re-emit the byte-order mark.
    fn had_bom(self) -> bool {
        matches!(self, EncodingChoice::Utf8Bom)
    }

    /// The menu-visible name.
    fn label(self) -> &'static str {
        match self {
            EncodingChoice::Utf8 => "UTF-8",
            EncodingChoice::Utf8Bom => "UTF-8 with BOM",
            EncodingChoice::Utf16Le => "UTF-16 LE",
            EncodingChoice::Utf16Be => "UTF-16 BE",
            EncodingChoice::Latin1 => "ISO 8859-1 (Latin-1)",
            EncodingChoice::Windows1252 => "ANSI (Windows-1252)",
            EncodingChoice::Windows1250 => "Central European (Windows-1250)",
            EncodingChoice::Windows1251 => "Cyrillic (Windows-1251)",
            EncodingChoice::Koi8R => "Cyrillic (KOI8-R)",
            EncodingChoice::ShiftJis => "Japanese (Shift-JIS)",
            EncodingChoice::EucKr => "Korean (EUC-KR)",
            EncodingChoice::Gbk => "Chinese (GBK)",
            EncodingChoice::Big5 => "Traditional Chinese (Big5)",
        }
    }

    /// Every choice the Encoding menu offers, in display order.
    const ALL: &'static [EncodingChoice] = &[
        EncodingChoice::Utf8,
        EncodingChoice::Utf8Bom,
        EncodingChoice::Utf16Le,
        EncodingChoice::Utf16Be,
        EncodingChoice::Latin1,
        EncodingChoice::Windows1252,
        EncodingChoice::Windows1250,
        EncodingChoice::Windows1251,
        EncodingChoice::Koi8R,
        EncodingChoice::ShiftJis,
        EncodingChoice::EucKr,
        EncodingChoice::Gbk,
        EncodingChoice::Big5,
    ];
}

/// Folds every fold candidate at one nesting level. Level 1 folds the
/// candidates no other candidate contains; each further level folds one
/// nesting step deeper, like the reference's Fold Level menu.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct FoldAtLevel {
    /// The nesting level to fold, starting at 1.
    pub level: usize,
}

/// Selects every occurrence of the selected text — or, with no selection,
/// the word at the caret — as one multi-selection, the reference's
/// IDM_EDIT_MULTISELECTALL family.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct MultiSelectAll {
    /// Whether occurrences must match the case of the selected text.
    pub case_sensitive: bool,
    /// Whether occurrences must span whole words.
    pub whole_word: bool,
}

/// Adds the next occurrence of the selected text to the multi-selection,
/// wrapping around the document end, the reference's
/// IDM_EDIT_MULTISELECTNEXT family.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct MultiSelectNext {
    /// Whether the next occurrence must match the case of the text.
    pub case_sensitive: bool,
    /// Whether the next occurrence must span a whole word.
    pub whole_word: bool,
}

/// Opens the Generate prompt for a hash tool.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct GenerateHash {
    /// The hash algorithm the prompt computes.
    pub tool: ToolOperation,
}

/// Hashes the selected text into the clipboard for a hash tool.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct HashSelection {
    /// The hash algorithm to apply.
    pub tool: ToolOperation,
}

/// Opens a file chosen from the File → Open Recent submenu.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct OpenRecentFile {
    /// The file to open.
    pub path: PathBuf,
}

/// Runs one loaded bridge plugin's menu command. The command id is
/// the bridge's (`ID_PLUGINS_CMD`-based) id; the WM_COMMAND router
/// in the window sinks recognizes the same value, so the in-app menu
/// and any plugin-synthesized menu traffic agree.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct RunPluginCommand {
    /// The bridge command id to run.
    pub cmd_id: u32,
}

/// Plays a macro saved by name, chosen from the Macro menu.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct PlaybackNamedMacro {
    /// The saved macro's name, matching its MacroEntry.
    pub name: String,
}

/// Runs a command saved by name, chosen from the Run menu.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct ExecuteRunCommand {
    /// The saved command's name, matching its RunCommandEntry.
    pub name: String,
}

/// Sets the active document's syntax language explicitly.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = npp, no_json)]
pub struct SetLanguage {
    /// The language the user picked.
    pub language: LanguageChoice,
}

/// The languages the application ships: one tree-sitter grammar each, its
/// menu label, and its line-comment token. The grammars come from the
/// `crates/app/Cargo.toml` tree-sitter features; a language appears here
/// only when its highlighting actually works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LanguageChoice {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Cpp,
    Toml,
    Yaml,
}

impl LanguageChoice {
    /// Every language the Language menu offers, in display order.
    const ALL: &'static [LanguageChoice] = &[
        LanguageChoice::Rust,
        LanguageChoice::Python,
        LanguageChoice::JavaScript,
        LanguageChoice::TypeScript,
        LanguageChoice::Cpp,
        LanguageChoice::Toml,
        LanguageChoice::Yaml,
    ];

    /// The menu-visible name.
    fn label(self) -> &'static str {
        match self {
            LanguageChoice::Rust => "Rust",
            LanguageChoice::Python => "Python",
            LanguageChoice::JavaScript => "JavaScript",
            LanguageChoice::TypeScript => "TypeScript",
            LanguageChoice::Cpp => "C / C++",
            LanguageChoice::Toml => "TOML",
            LanguageChoice::Yaml => "YAML",
        }
    }

    /// The highlighter name the editor state understands.
    fn highlighter(self) -> &'static str {
        match self {
            LanguageChoice::Rust => "rust",
            LanguageChoice::Python => "python",
            LanguageChoice::JavaScript => "javascript",
            LanguageChoice::TypeScript => "typescript",
            LanguageChoice::Cpp => "cpp",
            LanguageChoice::Toml => "toml",
            LanguageChoice::Yaml => "yaml",
        }
    }

    /// The line-comment token the Toggle Line Comment command inserts.
    fn comment_token(self) -> &'static str {
        match self {
            LanguageChoice::Rust
            | LanguageChoice::JavaScript
            | LanguageChoice::TypeScript
            | LanguageChoice::Cpp => "//",
            LanguageChoice::Python | LanguageChoice::Toml | LanguageChoice::Yaml => "#",
        }
    }

    /// The stream-comment token pair the Stream Comment command wraps
    /// with, the reference's getCommentStart / getCommentEnd. Languages
    /// without stream comments answer `None`, and the command falls back
    /// to the line comment like the reference's BlockToStreamComment path.
    fn stream_comment_tokens(self) -> Option<(&'static str, &'static str)> {
        match self {
            LanguageChoice::Rust
            | LanguageChoice::JavaScript
            | LanguageChoice::TypeScript
            | LanguageChoice::Cpp => Some(("/*", "*/")),
            LanguageChoice::Python | LanguageChoice::Toml | LanguageChoice::Yaml => None,
        }
    }
}

/// How many recent files the File menu lists.
const RECENT_MENU_LIMIT: usize = 10;

/// The most occurrences Style All Occurrences decorates, bounding the
/// decoration memory for pathological documents (the reference marks
/// everything; a marker storm on a generated file is not useful).
const MAX_STYLED_OCCURRENCES: usize = 10_000;

/// The bookmark mark color, a steady blue like the reference's bookmark
/// sidebar.
const BOOKMARK_COLOR: Hsla = Hsla {
    h: 0.58,
    s: 0.86,
    l: 0.55,
    a: 0.9,
};

/// The Mark All mark color: a red dot like the reference's mark margin.
const MARK_COLOR: Hsla = Hsla {
    h: 0.0,
    s: 0.85,
    l: 0.55,
    a: 0.9,
};

/// The styled-occurrence fill color: a soft amber highlight.
const STYLE_COLOR: Hsla = Hsla {
    h: 0.11,
    s: 0.95,
    l: 0.62,
    a: 0.38,
};

/// The smart-highlight fill color: a soft cyan, distinct from the amber
/// Style All Occurrences fill so both can be on at once.
const SMART_COLOR: Hsla = Hsla {
    h: 0.52,
    s: 0.85,
    l: 0.60,
    a: 0.30,
};

/// The brace-match fill color: a soft violet on both brackets of the pair
/// around the caret, quiet enough to live under every keystroke.
const BRACE_COLOR: Hsla = Hsla {
    h: 0.75,
    s: 0.55,
    l: 0.62,
    a: 0.40,
};

/// The root font size at 100% zoom (gpui's default).
const BASE_REM: f32 = 16.0;

/// Multiplicative zoom step per Zoom In / Zoom Out command.
const ZOOM_STEP: f32 = 1.1;

/// Smallest allowed zoom level.
const ZOOM_MIN: f32 = 0.5;

/// Largest allowed zoom level.
const ZOOM_MAX: f32 = 2.0;

/// Document Map column width in logical pixels.
const DOCUMENT_MAP_WIDTH: f32 = 92.0;

/// Most lines the Document Map draws bars for; larger documents sample
/// every Nth line so the paint stays bounded.
const DOCUMENT_MAP_MAX_LINES: usize = 4096;

/// Inner margin between the Document Map's edge and its bars.
const DOCUMENT_MAP_BAR_MARGIN: f32 = 5.0;

/// The Document Map viewport rectangle's translucency.
const DOCUMENT_MAP_VIEWPORT_ALPHA: f32 = 0.18;

/// Smallest Document Map viewport rectangle height in logical pixels.
const DOCUMENT_MAP_VIEWPORT_MIN: f32 = 6.0;

/// The widest a document tab grows before its label truncates with an
/// ellipsis; a long name narrows instead of pushing its neighbors' close
/// buttons out of reach.
const TAB_MAX_WIDTH: f32 = 200.0;

/// The gap between a tab's modified dot and its close button.
const TAB_SUFFIX_GAP: f32 = 3.0;

/// The modified-document dot's diameter, in logical pixels.
const TAB_MODIFIED_DOT: f32 = 6.0;

/// The status bar's one text size: every segment reads at the same
/// optical weight, the way the reference's bar does.
const STATUS_BAR_TEXT: f32 = 12.0;

/// Everything the dynamic parts of the menu bar show.
///
/// The menus are rebuilt whenever one of these changes: the recent-file
/// list, the macro recording state (the Start/Stop Recording slot swaps
/// labels like the reference's single menu slot), the saved macros, or the
/// saved Run commands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuBarState {
    /// The File → Open Recent submenu.
    pub recent_files: Vec<PathBuf>,
    /// Whether a macro recording is in progress right now.
    pub recording_macro: bool,
    /// Whether a stopped recording is waiting (Playback / Run a Macro can
    /// use it, and Save Currently Recorded Macro can persist it).
    pub has_recorded_macro: bool,
    /// The macros saved in the settings store.
    pub macros: Vec<MacroEntry>,
    /// The Run commands saved in the settings store.
    pub run_commands: Vec<RunCommandEntry>,
    /// The Plugins menu: one submenu per loaded plugin, from the
    /// bridge's menu model. Empty until the plugin scan completes (or
    /// on platforms without the plugin ABI).
    pub plugin_menus: Vec<npp_plugin_bridge::menu::PluginMenu>,
}

impl gpui_kit::Global for MenuBarState {}

/// Builds and installs the application menu bar.
///
/// Called at startup with the restored session's recent files and again
/// whenever one of the dynamic menu inputs changes. The menus are installed
/// twice: on the platform (`App::set_menus`, used by native menu bars) and
/// in the `GlobalState` the in-application `AppMenuBar` renders from; the
/// caller reloads that bar after installing. `gpui::Menu` is not `Clone`,
/// so the set is constructed once per destination.
pub fn install_menus(state: MenuBarState, cx: &mut App) {
    cx.set_menus(build_menus(&state));
    // The in-application menu bar does not read the platform menu set; it
    // renders from this global. Without the mirror the bar stays empty.
    GlobalState::global_mut(cx).set_app_menus(
        build_menus(&state)
            .into_iter()
            .map(gpui_kit::Menu::owned)
            .collect(),
    );
}

/// Constructs the application menu set from the current dynamic state.
fn build_menus(state: &MenuBarState) -> Vec<gpui_kit::Menu> {
    let recent: Vec<MenuItem> = state
        .recent_files
        .iter()
        .take(RECENT_MENU_LIMIT)
        .map(|path| {
            MenuItem::action(
                path.display().to_string(),
                OpenRecentFile { path: path.clone() },
            )
        })
        .collect();

    let mut file_items = vec![
        MenuItem::action("New", NewFile),
        MenuItem::action("Open…", OpenFile),
        MenuItem::action("Open Containing Folder", OpenContainingFolder),
        MenuItem::separator(),
    ];
    if !recent.is_empty() {
        // The reference's Recent Files submenu closes with the three session
        // commands; like them, the submenu disappears once the list is
        // empty.
        let mut items = recent;
        items.push(MenuItem::separator());
        items.push(MenuItem::action(
            "Restore Recent Closed File",
            RestoreClosedFile,
        ));
        items.push(MenuItem::action(
            "Open All Recent Files",
            OpenAllRecentFiles,
        ));
        items.push(MenuItem::action(
            "Empty Recent Files List",
            EmptyRecentFilesList,
        ));
        file_items.push(MenuItem::submenu(Menu {
            name: "Open Recent".into(),
            disabled: false,
            items,
        }));
        file_items.push(MenuItem::separator());
    }
    file_items.extend([
        MenuItem::action("Save", Save),
        MenuItem::action("Save As…", SaveAs),
        MenuItem::action("Save a Copy As…", SaveCopyAs),
        MenuItem::action("Save All", SaveAll),
        MenuItem::separator(),
        MenuItem::action("Close", CloseFile),
        MenuItem::action("Close All", CloseAll),
        MenuItem::action("Close All But This", CloseAllButThis),
        MenuItem::action("Rename…", RenameFile),
        MenuItem::separator(),
        MenuItem::action("Reload from Disk", ReloadFile),
        MenuItem::separator(),
        MenuItem::action("Save Session…", SaveSession),
        MenuItem::action("Load Session…", LoadSession),
        MenuItem::separator(),
        MenuItem::action("Open Folder as Workspace…", OpenWorkspaceFolder),
        MenuItem::action("Close Folder as Workspace", CloseWorkspace),
        MenuItem::separator(),
        MenuItem::action("Exit", Quit),
    ]);

    vec![
        Menu {
            name: "File".into(),
            disabled: false,
            items: file_items,
        },
        Menu {
            name: "Edit".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
                MenuItem::separator(),
                MenuItem::action("Cut", Cut),
                MenuItem::action("Copy", Copy),
                MenuItem::action("Paste", Paste),
                MenuItem::action("Clipboard History…", OpenClipboardHistory),
                MenuItem::separator(),
                MenuItem::action("Select All", SelectAll),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Multi-select All".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action(
                            "Ignore Case & Whole Word",
                            MultiSelectAll {
                                case_sensitive: false,
                                whole_word: false,
                            },
                        ),
                        MenuItem::action(
                            "Match Case Only",
                            MultiSelectAll {
                                case_sensitive: true,
                                whole_word: false,
                            },
                        ),
                        MenuItem::action(
                            "Match Whole Word Only",
                            MultiSelectAll {
                                case_sensitive: false,
                                whole_word: true,
                            },
                        ),
                        MenuItem::action(
                            "Match Case & Whole Word",
                            MultiSelectAll {
                                case_sensitive: true,
                                whole_word: true,
                            },
                        ),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Multi-select Next".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action(
                            "Ignore Case & Whole Word",
                            MultiSelectNext {
                                case_sensitive: false,
                                whole_word: false,
                            },
                        ),
                        MenuItem::action(
                            "Match Case Only",
                            MultiSelectNext {
                                case_sensitive: true,
                                whole_word: false,
                            },
                        ),
                        MenuItem::action(
                            "Match Whole Word Only",
                            MultiSelectNext {
                                case_sensitive: false,
                                whole_word: true,
                            },
                        ),
                        MenuItem::action(
                            "Match Case & Whole Word",
                            MultiSelectNext {
                                case_sensitive: true,
                                whole_word: true,
                            },
                        ),
                    ],
                }),
                MenuItem::action("Undo the Latest Added Multi-Select", MultiSelectUndo),
                MenuItem::action("Skip Current & Go to Next Multi-select", MultiSelectSkip),
                MenuItem::action("Toggle Line Comment", ToggleLineComment),
                MenuItem::action("Stream Comment", StreamComment),
                MenuItem::action("Stream Uncomment", StreamUncomment),
                MenuItem::action("Read-Only", ToggleReadOnly),
                MenuItem::action("Column Editor…", OpenColumnEditor),
                MenuItem::action("Character Panel", OpenCharacterPanel),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Insert".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Date Time (short)", InsertDateTimeShort),
                        MenuItem::action("Date Time (long)", InsertDateTimeLong),
                        MenuItem::action("Date Time (customized)", InsertDateTimeCustomized),
                        MenuItem::separator(),
                        MenuItem::action("Current File Path", InsertFilePath),
                        MenuItem::action("Current File Name", InsertFileName),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Copy to Clipboard".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Copy Current Full File path", CopyFullPathToClipboard),
                        MenuItem::action("Copy Current Filename", CopyFileNameToClipboard),
                        MenuItem::action("Copy Current Dir. Path", CopyDirPathToClipboard),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Indent".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Increase Line Indent", IncreaseLineIndent),
                        MenuItem::action("Decrease Line Indent", DecreaseLineIndent),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Convert Case of Text".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("UPPERCASE", Uppercase),
                        MenuItem::action("lowercase", Lowercase),
                        MenuItem::action("Proper Case", TitleCase),
                        MenuItem::action("Proper Case (blend)", TitleCaseBlend),
                        MenuItem::action("Sentence case", SentenceCase),
                        MenuItem::action("Sentence case (blend)", SentenceCaseBlend),
                        MenuItem::action("iNVERT cASE", InvertCase),
                        MenuItem::action("ranDOm CasE", RandomCase),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Line Operations".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Duplicate Current Line", DuplicateLine),
                        MenuItem::action("Remove Duplicate Lines", RemoveDuplicateLines),
                        MenuItem::action(
                            "Remove Consecutive Duplicate Lines",
                            RemoveConsecutiveDuplicateLines,
                        ),
                        MenuItem::separator(),
                        MenuItem::action("Split Lines", SplitLines),
                        MenuItem::action("Join Lines", JoinLines),
                        MenuItem::action("Move Up Current Line", MoveLinesUp),
                        MenuItem::action("Move Down Current Line", MoveLinesDown),
                        MenuItem::action("Delete Current Line", DeleteCurrentLine),
                        MenuItem::separator(),
                        MenuItem::action("Remove Empty Lines", RemoveEmptyLines),
                        MenuItem::action(
                            "Remove Empty Lines (Containing Blank characters)",
                            RemoveBlankLines,
                        ),
                        MenuItem::action("Insert Blank Line Above Current", InsertBlankLineAbove),
                        MenuItem::action("Insert Blank Line Below Current", InsertBlankLineBelow),
                        MenuItem::separator(),
                        MenuItem::action("Reverse Line Order", ReverseLineOrder),
                        MenuItem::action("Randomize Line Order", ShuffleLines),
                        MenuItem::separator(),
                        MenuItem::action(
                            "Sort Lines Lexicographically Ascending",
                            SortLinesAscending,
                        ),
                        MenuItem::action(
                            "Sort Lines Lex. Ascending Ignoring Case",
                            SortLexicographicCaseInsensitiveAscending,
                        ),
                        MenuItem::action("Sort Lines As Integers Ascending", SortIntegerAscending),
                        MenuItem::action(
                            "Sort Lines As Decimals (Comma) Ascending",
                            SortDecimalCommaAscending,
                        ),
                        MenuItem::action(
                            "Sort Lines As Decimals (Dot) Ascending",
                            SortDecimalDotAscending,
                        ),
                        MenuItem::action("Sort Lines By Length Ascending", SortByLengthAscending),
                        MenuItem::separator(),
                        MenuItem::action(
                            "Sort Lines Lexicographically Descending",
                            SortLinesDescending,
                        ),
                        MenuItem::action(
                            "Sort Lines Lex. Descending Ignoring Case",
                            SortLexicographicCaseInsensitiveDescending,
                        ),
                        MenuItem::action(
                            "Sort Lines As Integers Descending",
                            SortIntegerDescending,
                        ),
                        MenuItem::action(
                            "Sort Lines As Decimals (Comma) Descending",
                            SortDecimalCommaDescending,
                        ),
                        MenuItem::action(
                            "Sort Lines As Decimals (Dot) Descending",
                            SortDecimalDotDescending,
                        ),
                        MenuItem::action("Sort Lines By Length Descending", SortByLengthDescending),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Blank Operations".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Trim Trailing Space", TrimTrailingWhitespace),
                        MenuItem::action("Trim Leading Space", TrimLeadingWhitespace),
                        MenuItem::action("Trim Leading and Trailing Space", TrimAllWhitespace),
                        MenuItem::separator(),
                        // Not shipped by the reference's Blank Operations
                        // submenu; the collapse command comes from the
                        // checklist and lives with the other blank tools.
                        MenuItem::action("Collapse Consecutive Blank Lines", CollapseBlankLines),
                        MenuItem::separator(),
                        MenuItem::action("Tab to Space", TabToSpace),
                        MenuItem::action("Space to Tab (All)", SpaceToTabAll),
                        MenuItem::action("Space to Tab (Leading)", SpaceToTabLeading),
                    ],
                }),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Convert Line Endings".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Windows (CRLF)", ConvertEolToCrlf),
                        MenuItem::action("Unix (LF)", ConvertEolToLf),
                        MenuItem::action("classic Mac (CR)", ConvertEolToCr),
                    ],
                }),
            ],
        },
        Menu {
            name: "Search".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Find…", Search),
                MenuItem::action("Find Next", FindNext),
                MenuItem::action("Find Previous", FindPrevious),
                MenuItem::action("Find All in Current Document", FindAllCurrentDocument),
                MenuItem::action("Replace…", Replace),
                MenuItem::separator(),
                MenuItem::action("Find in Files…", FindInFiles),
                MenuItem::action("Replace in Files…", ReplaceInFiles),
                MenuItem::separator(),
                MenuItem::action("Go to Matching Brace", GoToMatchingBrace),
                MenuItem::action("Select Matching Braces", SelectMatchingBraces),
                MenuItem::separator(),
                MenuItem::action("Style All Occurrences", StyleAllOccurrences),
                MenuItem::action("Remove Styled Occurrences", RemoveStyledOccurrences),
                MenuItem::action("Highlight Occurrences", HighlightOccurrences),
                MenuItem::separator(),
                MenuItem::action("Mark All…", MarkAll),
                MenuItem::action("Clear All Marks", ClearAllMarks),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Bookmark".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Toggle Bookmark", ToggleBookmark),
                        MenuItem::action("Next Bookmark", NextBookmark),
                        MenuItem::action("Previous Bookmark", PreviousBookmark),
                        MenuItem::action("Clear All Bookmarks", ClearBookmarks),
                        MenuItem::separator(),
                        MenuItem::action("Cut Marked Lines", CutMarkedLines),
                        MenuItem::action("Copy Marked Lines", CopyMarkedLines),
                        MenuItem::action("Remove Marked Lines", RemoveMarkedLines),
                        MenuItem::action("Remove Unmarked Lines", RemoveUnmarkedLines),
                        MenuItem::action("Inverse Bookmark", InverseBookmark),
                    ],
                }),
                MenuItem::separator(),
                MenuItem::action("Count All…", CountAll),
                MenuItem::action("Go to Line…", GoToLine),
            ],
        },
        Menu {
            name: "View".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Toggle Full Screen", ToggleFullScreen),
                MenuItem::action("Post-it Mode", TogglePostIt),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Reset Zoom", ZoomReset),
                MenuItem::separator(),
                MenuItem::action("Line Numbers", ToggleLineNumbers),
                MenuItem::action("Word Wrap", ToggleWordWrap),
                MenuItem::action("Show Whitespace", ToggleShowWhitespace),
                MenuItem::action("Indent Guides", ToggleIndentGuides),
                MenuItem::separator(),
                MenuItem::action("Fold All", FoldAll),
                MenuItem::action("Unfold All", UnfoldAll),
                MenuItem::submenu(Menu {
                    name: "Fold Level".into(),
                    disabled: false,
                    items: (1..=8)
                        .map(|level| {
                            MenuItem::action(format!("Level {level}"), FoldAtLevel { level })
                        })
                        .collect(),
                }),
                MenuItem::separator(),
                MenuItem::action("Dark Mode", ToggleDarkMode),
                MenuItem::action("Theme Gallery…", OpenThemeGallery),
                MenuItem::action("Summary…", ShowSummary),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Sidebar".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Show Sidebar", ToggleSidebar),
                        MenuItem::separator(),
                        MenuItem::action("Explorer", SidebarExplorer),
                        MenuItem::action("Documents", SidebarDocuments),
                        MenuItem::action("Bookmarks", SidebarBookmarks),
                    ],
                }),
                MenuItem::separator(),
                MenuItem::action("Folder as Workspace", ToggleWorkspacePanel),
                MenuItem::action("Function List", ToggleFunctionList),
                MenuItem::action("Document Map", ToggleDocumentMap),
                MenuItem::action("Clone to Other View", CloneToOtherView),
            ],
        },
        Menu {
            name: "Encoding".into(),
            disabled: false,
            items: vec![
                MenuItem::submenu(Menu {
                    name: "Re-open with Encoding".into(),
                    disabled: false,
                    items: EncodingChoice::ALL
                        .iter()
                        .map(|choice| {
                            MenuItem::action(choice.label(), ReopenWithEncoding { choice: *choice })
                        })
                        .collect(),
                }),
                MenuItem::submenu(Menu {
                    name: "Convert to".into(),
                    disabled: false,
                    items: EncodingChoice::ALL
                        .iter()
                        .map(|choice| {
                            MenuItem::action(choice.label(), ConvertToEncoding { choice: *choice })
                        })
                        .collect(),
                }),
            ],
        },
        Menu {
            name: "Language".into(),
            disabled: false,
            items: LanguageChoice::ALL
                .iter()
                .map(|language| {
                    MenuItem::action(
                        language.label(),
                        SetLanguage {
                            language: *language,
                        },
                    )
                })
                .collect(),
        },
        Menu {
            name: "Window".into(),
            disabled: false,
            items: vec![MenuItem::action("Windows…", OpenDocumentSwitcher)],
        },
        Menu {
            name: "Tools".into(),
            disabled: false,
            items: [
                ToolOperation::Md5,
                ToolOperation::Sha1,
                ToolOperation::Sha256,
                ToolOperation::Sha512,
            ]
            .into_iter()
            .flat_map(|tool| {
                // The reference groups each hash under its own submenu with
                // the Generate dialog first and the selection shortcut second.
                vec![MenuItem::submenu(Menu {
                    name: tool.label().into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Generate…", GenerateHash { tool }),
                        MenuItem::action(
                            "Generate from selection into clipboard",
                            HashSelection { tool },
                        ),
                    ],
                })]
            })
            .chain([
                MenuItem::separator(),
                MenuItem::action("URL Encode", ToolUrlEncode),
                MenuItem::action("URL Decode", ToolUrlDecode),
                MenuItem::action("Base64 Encode", ToolBase64Encode),
                MenuItem::action("Base64 Decode", ToolBase64Decode),
                MenuItem::separator(),
                MenuItem::action("ASCII → HEX", ToolAsciiToHex),
                MenuItem::action("HEX → ASCII", ToolHexToAscii),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "IPv4".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("IPv4 to Hex", ToolIpv4ToHex),
                        MenuItem::action("IPv4 to Dec", ToolIpv4ToDec),
                        MenuItem::action("Dec to IPv4", ToolDecToIpv4),
                        MenuItem::action("Hex to IPv4", ToolHexToIpv4),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "IPv6".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("IPv6 to Expanded", ToolIpv6Expand),
                        MenuItem::action("IPv6 to Compressed", ToolIpv6Compress),
                        MenuItem::action("IPv6 to Hex", ToolIpv6ToHex),
                        MenuItem::action("Hex to IPv6", ToolHexToIpv6),
                    ],
                }),
                MenuItem::submenu(Menu {
                    name: "Color".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Hex to RGB", ToolHexColorToRgb),
                        MenuItem::action("RGB to Hex", ToolRgbColorToHex),
                        MenuItem::action("RGB to HSL", ToolRgbColorToHsl),
                        MenuItem::action("HSL to Hex", ToolHslColorToRgb),
                    ],
                }),
            ])
            .collect(),
        },
        Menu {
            name: "Macro".into(),
            disabled: false,
            items: {
                let mut items = vec![
                    // One slot like the reference: the label swaps between
                    // Start Recording and Stop Recording with the state.
                    MenuItem::action(
                        if state.recording_macro {
                            "Stop Recording"
                        } else {
                            "Start Recording"
                        },
                        ToggleMacroRecording,
                    ),
                    MenuItem::action("Playback", PlaybackRecordedMacro),
                    MenuItem::action("Run a Macro Multiple Times…", RunAMacroDialog),
                    MenuItem::action("Save Currently Recorded Macro…", SaveCurrentMacroDialog),
                ];
                if !state.macros.is_empty() {
                    items.push(MenuItem::separator());
                    items.extend(state.macros.iter().map(|macro_entry| {
                        MenuItem::action(
                            macro_entry.name.clone(),
                            PlaybackNamedMacro {
                                name: macro_entry.name.clone(),
                            },
                        )
                    }));
                }
                items.push(MenuItem::separator());
                items.push(MenuItem::action(
                    "Clear Recorded Macros",
                    ClearRecordedMacros,
                ));
                items
            },
        },
        Menu {
            name: "Run".into(),
            disabled: false,
            items: {
                let mut items = vec![MenuItem::action("Run…", OpenRunDialog)];
                if !state.run_commands.is_empty() {
                    items.push(MenuItem::separator());
                    items.extend(state.run_commands.iter().map(|command| {
                        MenuItem::action(
                            command.name.clone(),
                            ExecuteRunCommand {
                                name: command.name.clone(),
                            },
                        )
                    }));
                    // The reference deletes saved commands through the
                    // Shortcut Mapper; until that exists, this management
                    // command takes its place.
                    items.push(MenuItem::separator());
                    items.push(MenuItem::action(
                        "Clear All Saved Run Commands",
                        ClearRunCommands,
                    ));
                }
                items
            },
        },
        Menu {
            // The Plugins menu: one submenu per loaded bridge plugin,
            // between Run and Settings like the reference's placement
            // neighborhood. Items dispatch the bridge's command ids;
            // separators mirror the plugin's own array.
            name: "Plugins".into(),
            disabled: false,
            items: if state.plugin_menus.is_empty() {
                // No plugins loaded: an empty menu (the plugin
                // compatibility page that explains how to install
                // plugins lands with the M8 documentation).
                Vec::new()
            } else {
                let mut items = Vec::new();
                for plugin in &state.plugin_menus {
                    let mut submenu = Vec::with_capacity(plugin.items.len());
                    for item in &plugin.items {
                        if item.separator {
                            submenu.push(MenuItem::separator());
                        } else {
                            submenu.push(MenuItem::action(
                                item.name.clone(),
                                RunPluginCommand {
                                    cmd_id: item.cmd_id,
                                },
                            ));
                        }
                    }
                    items.push(MenuItem::submenu(Menu {
                        name: plugin.name.clone().into(),
                        disabled: false,
                        items: submenu,
                    }));
                }
                items
            },
        },
        Menu {
            // The Git menu: the panel, the repository-level staging
            // directions, and the commit/clone dialogs. Every entry
            // works through the same background operations the panel's
            // buttons run.
            name: "Git".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Show Git Panel", ToggleGitPanel),
                MenuItem::action("Refresh", GitRefresh),
                MenuItem::separator(),
                MenuItem::action("Stage Active File", GitStageActiveFile),
                MenuItem::action("Unstage Active File", GitUnstageActiveFile),
                MenuItem::action("Stage All", GitStageAll),
                MenuItem::action("Unstage All", GitUnstageAll),
                MenuItem::separator(),
                MenuItem::action("Commit…", GitCommitDialog),
                MenuItem::action("Clone Repository…", GitCloneDialog),
            ],
        },
        Menu {
            name: "Settings".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Preferences…", OpenPreferences),
                MenuItem::separator(),
                MenuItem::action("Import Settings…", ImportSettings),
                MenuItem::action("Export Settings…", ExportSettings),
                MenuItem::separator(),
                MenuItem::action("Shortcut Mapper…", OpenShortcutMapper),
            ],
        },
        Menu {
            name: "Help".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Project Home Page", OpenProjectHome),
                MenuItem::action("Check for Updates…", CheckForUpdates),
                MenuItem::action("What's New", OpenWhatsNew),
                MenuItem::action("About Notepad", OpenAboutDialog),
            ],
        },
    ]
}

/// One shell keybinding: the default key string, the command it runs, the
/// registration that installs any chord onto that command, and the
/// action's identity. The Shortcut Mapper displays and edits the same
/// entries startup registers, so the list and the bindings cannot drift
/// apart; the persisted [`ShortcutPreferences`] overrides reshape what
/// startup installs.
pub struct ShortcutEntry {
    /// The default key string, like "ctrl-shift-t".
    pub binding: &'static str,
    /// The command's label, for the Shortcut Mapper.
    pub label: &'static str,
    /// Installs `chord` onto this entry's action. The chord is loaded at
    /// run time — the persisted overrides name their keys from the settings
    /// file — so a chord the key parser rejects reports false instead of
    /// installing half a binding.
    install: fn(&str, &mut App) -> bool,
    /// The action's full identity ("npp::Save"), the key the override
    /// map stores.
    identity: fn() -> &'static str,
}

impl ShortcutEntry {
    /// The action's full identity, the key the persisted overrides use.
    pub fn identity(&self) -> &'static str {
        (self.identity)()
    }

    /// Installs `chord` onto this entry's action, reporting whether the
    /// key parser accepted it.
    pub fn install(&self, chord: &str, cx: &mut App) -> bool {
        (self.install)(chord, cx)
    }

    const fn new(
        binding: &'static str,
        label: &'static str,
        install: fn(&str, &mut App) -> bool,
        identity: fn() -> &'static str,
    ) -> Self {
        ShortcutEntry {
            binding,
            label,
            install,
            identity,
        }
    }
}

/// Declares one [`ShortcutEntry`] with a single default key string.
macro_rules! shortcut {
    ($binding:literal, $action:ident, $label:literal) => {
        ShortcutEntry::new(
            $binding,
            $label,
            |chord: &str, cx: &mut App| install_chord::<$action>(chord, cx),
            <$action as Action>::name_for_type,
        )
    };
}

/// Loads and installs a runtime chord onto one action with no context,
/// the shape every [`SHELL_SHORTCUTS`] entry uses. A chord the key parser
/// rejects (an unknown key, a hand-edited settings file) installs nothing
/// and reports false; startup treats that as a diagnostic, not a crash.
fn install_chord<A: Action + Default>(chord: &str, cx: &mut App) -> bool {
    match KeyBinding::load(chord, Box::new(A::default()), None, false, None, cx) {
        Ok(binding) => {
            cx.bind_keys([binding]);
            true
        }
        Err(_) => false,
    }
}

/// Every shell keybinding in the reference's default shape: the key
/// string, its command, and its display label. `register_keybindings`
/// installs them all at startup, and the Shortcut Mapper lists them.
pub const SHELL_SHORTCUTS: &[ShortcutEntry] = &[
    shortcut!("ctrl-n", NewFile, "New File"),
    shortcut!("ctrl-o", OpenFile, "Open…"),
    shortcut!("ctrl-s", Save, "Save"),
    shortcut!("ctrl-shift-s", SaveAs, "Save As…"),
    shortcut!("ctrl-r", ReloadFile, "Reload from Disk"),
    shortcut!(
        "ctrl-shift-t",
        RestoreClosedFile,
        "Restore Recent Closed File"
    ),
    shortcut!("alt-w", OpenDocumentSwitcher, "Windows…"),
    shortcut!("ctrl-tab", NextTab, "Next Tab"),
    shortcut!("ctrl-shift-tab", PreviousTab, "Previous Tab"),
    shortcut!("ctrl-g", GoToLine, "Go to Line…"),
    shortcut!("ctrl-f", Search, "Find…"),
    shortcut!("ctrl-h", Replace, "Replace…"),
    shortcut!("f3", FindNext, "Find Next"),
    shortcut!("shift-f3", FindPrevious, "Find Previous"),
    shortcut!("ctrl-shift-f", FindInFiles, "Find in Files…"),
    shortcut!("ctrl-shift-h", ReplaceInFiles, "Replace in Files…"),
    shortcut!("ctrl-b", GoToMatchingBrace, "Go to Matching Brace"),
    shortcut!("ctrl-alt-b", SelectMatchingBraces, "Select Both Braces"),
    shortcut!("ctrl-q", ToggleLineComment, "Toggle Line Comment"),
    shortcut!("ctrl-shift-q", StreamComment, "Stream Comment"),
    shortcut!("ctrl-d", DuplicateLine, "Duplicate Current Line"),
    shortcut!("ctrl-j", JoinLines, "Join Lines"),
    shortcut!("ctrl-i", SplitLines, "Split Lines"),
    shortcut!("ctrl-shift-up", MoveLinesUp, "Move Lines Up"),
    shortcut!("ctrl-shift-down", MoveLinesDown, "Move Lines Down"),
    shortcut!("ctrl-shift-l", DeleteCurrentLine, "Delete Current Line"),
    shortcut!("ctrl-shift-u", Uppercase, "UPPERCASE"),
    shortcut!("ctrl-u", Lowercase, "lowercase"),
    shortcut!("alt-u", TitleCase, "Title Case"),
    shortcut!("alt-shift-u", TitleCaseBlend, "Title Case (Blend)"),
    shortcut!("ctrl-alt-u", SentenceCase, "Sentence Case"),
    shortcut!(
        "ctrl-alt-shift-u",
        SentenceCaseBlend,
        "Sentence Case (Blend)"
    ),
    shortcut!("ctrl-f2", ToggleBookmark, "Toggle Bookmark"),
    shortcut!("f2", NextBookmark, "Next Bookmark"),
    shortcut!("shift-f2", PreviousBookmark, "Previous Bookmark"),
    shortcut!("ctrl-=", ZoomIn, "Zoom In"),
    shortcut!("ctrl--", ZoomOut, "Zoom Out"),
    shortcut!("ctrl-0", ZoomReset, "Zoom Reset"),
    shortcut!("f11", ToggleFullScreen, "Toggle Full Screen"),
    shortcut!("ctrl-alt-g", ToggleGitPanel, "Show Git Panel"),
    shortcut!("f12", TogglePostIt, "Post-it Mode"),
    shortcut!(
        "ctrl-shift-r",
        ToggleMacroRecording,
        "Start / Stop Recording Macro"
    ),
    shortcut!(
        "ctrl-shift-p",
        PlaybackRecordedMacro,
        "Playback Recorded Macro"
    ),
    shortcut!("f5", OpenRunDialog, "Run…"),
    shortcut!("ctrl-space", WordCompletion, "Word Completion"),
];

/// Installs every shell keybinding at startup, the single source the
/// [`SHELL_SHORTCUTS`] table declares, reshaped by the persisted overrides:
/// a command whose override names a chord installs that chord instead of
/// its default, a cleared override installs nothing, and an absent
/// override keeps the default. Saved macros and run commands with assigned
/// shortcuts bind alongside, like the reference's macro and UserCommand
/// accelerators.
///
/// Conflicting chords are resolved by registration order — the later
/// binding wins — so the table order is deterministic; the Shortcut
/// Mapper's conflict warning exists so users resolve them before they
/// matter, exactly the reference's stance.
pub fn register_keybindings(
    cx: &mut App,
    shortcuts: &ShortcutPreferences,
    macros: &[MacroEntry],
    run_commands: &[RunCommandEntry],
) {
    for entry in SHELL_SHORTCUTS {
        match effective_chord(entry, shortcuts) {
            Some(chord) => {
                if !entry.install(&chord, cx) {
                    eprintln!(
                        "ignored unparseable shortcut {chord:?} for {} — the default applies",
                        entry.label
                    );
                }
            }
            None => continue,
        }
    }
    for macro_entry in macros {
        if let Some(chord) = macro_entry
            .shortcut
            .as_deref()
            .filter(|chord| !chord.is_empty())
        {
            install_named_chord(
                chord,
                PlaybackNamedMacro {
                    name: macro_entry.name.clone(),
                },
                cx,
            );
        }
    }
    for command in run_commands {
        if let Some(chord) = command
            .shortcut
            .as_deref()
            .filter(|chord| !chord.is_empty())
        {
            install_named_chord(
                chord,
                ExecuteRunCommand {
                    name: command.name.clone(),
                },
                cx,
            );
        }
    }
}

/// Loads and installs a data-carrying action's chord at startup or while
/// running, the macro and run-command shortcuts' shape.
fn install_named_chord<A: Action>(chord: &str, action: A, cx: &mut App) {
    match KeyBinding::load(chord, Box::new(action), None, false, None, cx) {
        Ok(binding) => cx.bind_keys([binding]),
        Err(_) => eprintln!("ignored unparseable shortcut {chord:?}"),
    }
}

/// Suppresses one already-installed chord: the keymap's shadow marker,
/// bound later, takes the chord away from `identity`'s earlier binding —
/// how a modified shortcut stops its old key immediately without a
/// restart.
fn unbind_chord(chord: &str, identity: &'static str, cx: &mut App) {
    if let Ok(binding) = KeyBinding::load(
        chord,
        Box::new(Unbind(SharedString::from(identity))),
        None,
        false,
        None,
        cx,
    ) {
        cx.bind_keys([binding]);
    }
}

/// Builds one completion navigation action for [`COMPLETION_KEYS`].
type CompletionActionBuilder = fn() -> Box<dyn Action>;

/// The chords the completion popup consumes while it is open, with the
/// action each installs: Up/Down walk the list, Enter and Tab insert, and
/// Escape closes — the keys the reference's auto-completion list takes
/// from the editor, per the Enter/Tab insert preferences.
const COMPLETION_KEYS: &[(&str, CompletionActionBuilder)] = &[
    ("up", || Box::new(CompletionUp) as Box<dyn Action>),
    ("down", || Box::new(CompletionDown) as Box<dyn Action>),
    ("enter", || Box::new(CompletionConfirm) as Box<dyn Action>),
    ("tab", || Box::new(CompletionTabInsert) as Box<dyn Action>),
    ("escape", || Box::new(CompletionCancel) as Box<dyn Action>),
];

/// The predicate for the editor's Input context, where the popup's keys
/// must shadow the editor's own movement bindings. A later binding in the
/// same context wins, so these take the chords away from the editor for as
/// long as the popup is open.
fn input_context() -> Option<std::rc::Rc<KeyBindingContextPredicate>> {
    KeyBindingContextPredicate::parse("Input")
        .ok()
        .map(std::rc::Rc::new)
}

/// Installs the completion popup's keys into the editor's Input context.
/// The bindings shadow the editor's own because they are registered
/// later; [`release_completion_keys`] removes them again through the
/// keymap's shadow marker.
fn install_completion_keys(cx: &mut App) {
    let Some(context) = input_context() else {
        return;
    };
    for (chord, make) in COMPLETION_KEYS {
        if let Ok(binding) = KeyBinding::load(chord, make(), Some(context.clone()), false, None, cx)
        {
            cx.bind_keys([binding]);
        }
    }
}

/// Removes the popup's keys again: an unbind marker per chord suppresses
/// the completion action's binding without touching the editor's own
/// bindings, whose action names differ.
fn release_completion_keys(cx: &mut App) {
    let Some(context) = input_context() else {
        return;
    };
    for (chord, _) in COMPLETION_KEYS {
        let identity: &'static str = match *chord {
            "up" => "npp::CompletionUp",
            "down" => "npp::CompletionDown",
            "enter" => "npp::CompletionConfirm",
            "tab" => "npp::CompletionTabInsert",
            _ => "npp::CompletionCancel",
        };
        if let Ok(binding) = KeyBinding::load(
            chord,
            Box::new(Unbind(SharedString::from(identity))),
            Some(context.clone()),
            false,
            None,
            cx,
        ) {
            cx.bind_keys([binding]);
        }
    }
}

/// The document switcher dialog's keys, installed into the Input context
/// while the dialog is open: the query field has focus, so these shadow
/// the input's own movement and the shell's confirm bindings for exactly
/// as long as the dialog shows.
const SWITCHER_KEYS: &[(&str, SwitcherActionBuilder)] = &[
    ("up", || Box::new(SwitcherUp) as Box<dyn Action>),
    ("down", || Box::new(SwitcherDown) as Box<dyn Action>),
    ("enter", || Box::new(SwitcherConfirm) as Box<dyn Action>),
    ("escape", || Box::new(SwitcherCancel) as Box<dyn Action>),
];

/// Builds one switcher navigation action for [`SWITCHER_KEYS`].
type SwitcherActionBuilder = fn() -> Box<dyn Action>;

/// Installs the switcher's keys into the editor's Input context, the same
/// shadowing arrangement the completion popup uses.
fn install_switcher_keys(cx: &mut App) {
    let Some(context) = input_context() else {
        return;
    };
    for (chord, make) in SWITCHER_KEYS {
        if let Ok(binding) = KeyBinding::load(chord, make(), Some(context.clone()), false, None, cx)
        {
            cx.bind_keys([binding]);
        }
    }
}

/// Removes the switcher's keys again: an unbind marker per chord
/// suppresses the switcher action's binding without touching the input's
/// own bindings, whose action names differ.
fn release_switcher_keys(cx: &mut App) {
    let Some(context) = input_context() else {
        return;
    };
    for (chord, _) in SWITCHER_KEYS {
        let identity: &'static str = match *chord {
            "up" => "npp::SwitcherUp",
            "down" => "npp::SwitcherDown",
            "enter" => "npp::SwitcherConfirm",
            _ => "npp::SwitcherCancel",
        };
        if let Ok(binding) = KeyBinding::load(
            chord,
            Box::new(Unbind(SharedString::from(identity))),
            Some(context.clone()),
            false,
            None,
            cx,
        ) {
            cx.bind_keys([binding]);
        }
    }
}

/// The chord an entry runs with: its override when one exists (an empty
/// override means cleared and installs nothing), the default binding
/// otherwise.
fn effective_chord(entry: &ShortcutEntry, shortcuts: &ShortcutPreferences) -> Option<String> {
    match shortcuts.chord_for(entry.identity()) {
        Some("") => None,
        Some(override_chord) => Some(override_chord.to_string()),
        None => Some(entry.binding.to_string()),
    }
}

/// The entries the Shortcut Mapper shows for `filter`, with the row's
/// index into [`SHELL_SHORTCUTS`]: the mapper's selection needs the table
/// position, not the filtered position, so a changed filter keeps the
/// selection stable.
fn filtered_shortcut_rows(filter: &str) -> Vec<(usize, &'static ShortcutEntry)> {
    let needle = filter.trim().to_lowercase();
    SHELL_SHORTCUTS
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            needle.is_empty()
                || entry.label.to_lowercase().contains(&needle)
                || entry.binding.contains(&needle)
        })
        .collect()
}

/// A modifier checkbox of the shortcut edit card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModifierKind {
    Ctrl,
    Alt,
    Shift,
}

/// The Shortcut Mapper's tabs, the reference's first three: Menu commands,
/// Macro commands, and User commands. The reference's Scintilla-keys and
/// plugin-command tabs need engine-internal and plugin bindings this
/// application does not own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapperTab {
    /// The shell binding table, the reference's "Menu commands" tab.
    Menu,
    /// The saved macros, the reference's "Macro commands" tab.
    Macros,
    /// The saved Run-menu commands, the reference's "User commands" tab.
    UserCommands,
}

impl MapperTab {
    /// The tab bar's label.
    fn label(self) -> &'static str {
        match self {
            MapperTab::Menu => "Menu commands",
            MapperTab::Macros => "Macro commands",
            MapperTab::UserCommands => "User commands",
        }
    }
}

/// A row of the Shortcut Mapper: which tab, and which list index — the
/// [`SHELL_SHORTCUTS`] table for [`MapperTab::Menu`], the saved-macro list
/// for [`MapperTab::Macros`], the saved-run-command list for
/// [`MapperTab::UserCommands`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapperRow {
    tab: MapperTab,
    index: usize,
}

/// The keys the shortcut edit card offers, the reference's named-key
/// dropdown: display name and the chord segment the keybinding layer
/// parses. The first entry is the reference's "None", the cleared
/// shortcut.
const NAMED_KEYS: &[(&str, &str)] = &[
    ("None", ""),
    ("Backspace", "backspace"),
    ("Tab", "tab"),
    ("Enter", "enter"),
    ("Esc", "escape"),
    ("Spacebar", "space"),
    ("Page up", "pageup"),
    ("Page down", "pagedown"),
    ("End", "end"),
    ("Home", "home"),
    ("Left", "left"),
    ("Up", "up"),
    ("Right", "right"),
    ("Down", "down"),
    ("INS", "insert"),
    ("DEL", "delete"),
    ("0", "0"),
    ("1", "1"),
    ("2", "2"),
    ("3", "3"),
    ("4", "4"),
    ("5", "5"),
    ("6", "6"),
    ("7", "7"),
    ("8", "8"),
    ("9", "9"),
    ("A", "a"),
    ("B", "b"),
    ("C", "c"),
    ("D", "d"),
    ("E", "e"),
    ("F", "f"),
    ("G", "g"),
    ("H", "h"),
    ("I", "i"),
    ("J", "j"),
    ("K", "k"),
    ("L", "l"),
    ("M", "m"),
    ("N", "n"),
    ("O", "o"),
    ("P", "p"),
    ("Q", "q"),
    ("R", "r"),
    ("S", "s"),
    ("T", "t"),
    ("U", "u"),
    ("V", "v"),
    ("W", "w"),
    ("X", "x"),
    ("Y", "y"),
    ("Z", "z"),
    ("F1", "f1"),
    ("F2", "f2"),
    ("F3", "f3"),
    ("F4", "f4"),
    ("F5", "f5"),
    ("F6", "f6"),
    ("F7", "f7"),
    ("F8", "f8"),
    ("F9", "f9"),
    ("F10", "f10"),
    ("F11", "f11"),
    ("F12", "f12"),
];

/// The keys the reference's `Shortcut::isValid` gates: letters, digits,
/// spacebar, backspace, and enter type text, so a shortcut on them needs
/// the Ctrl or Alt modifier or the chord would fire mid-typing.
fn key_needs_modifier(key: &str) -> bool {
    let single_char = key.len() == 1;
    single_char || key == "space" || key == "backspace" || key == "enter"
}

/// The shortcut edit card's validity rule, the reference's `isValid`: a key
/// that types text needs Ctrl or Alt; every other named key stands alone;
/// the None key is always valid (it clears the shortcut).
fn edit_is_valid(key: &str, ctrl: bool, alt: bool) -> bool {
    !key_needs_modifier(key) || ctrl || alt
}

/// Composes the modifiers and the key segment into the chord the binding
/// table stores, like "ctrl-alt-shift-p". The None key yields no chord at
/// all: the command's shortcut is cleared.
fn compose_chord(ctrl: bool, alt: bool, shift: bool, key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    let mut chord = String::new();
    if ctrl {
        chord.push_str("ctrl-");
    }
    if alt {
        chord.push_str("alt-");
    }
    if shift {
        chord.push_str("shift-");
    }
    chord.push_str(key);
    Some(chord)
}

/// Splits a chord back into modifiers and the trailing key segment, the
/// inverse of [`compose_chord`]. Modifier order in a stored chord does not
/// matter; an unrecognized segment joins the key (so `ctrl--` keeps its
/// minus key).
fn decompose_chord(chord: &str) -> (bool, bool, bool, String) {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut rest = chord;
    loop {
        if let Some(tail) = rest.strip_prefix("ctrl-") {
            ctrl = true;
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("alt-") {
            alt = true;
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("shift-") {
            shift = true;
            rest = tail;
        } else {
            break;
        }
    }
    (ctrl, alt, shift, rest.to_string())
}

/// The chord a mapper row currently runs with: the shell table's effective
/// chord, or the saved list's assigned shortcut. `None` means no shortcut
/// at all.
fn row_chord(
    row: MapperRow,
    shortcuts: &ShortcutPreferences,
    macros: &[MacroEntry],
    run_commands: &[RunCommandEntry],
) -> Option<String> {
    match row.tab {
        MapperTab::Menu => SHELL_SHORTCUTS
            .get(row.index)
            .and_then(|entry| effective_chord(entry, shortcuts)),
        MapperTab::Macros => macros
            .get(row.index)
            .and_then(|entry| entry.shortcut.clone().filter(|chord| !chord.is_empty())),
        MapperTab::UserCommands => run_commands
            .get(row.index)
            .and_then(|entry| entry.shortcut.clone().filter(|chord| !chord.is_empty())),
    }
}

/// Every chord the three mapper tabs currently assign, with its row and
/// the label of its owner — the conflict check's world.
fn assigned_chords(
    shortcuts: &ShortcutPreferences,
    macros: &[MacroEntry],
    run_commands: &[RunCommandEntry],
) -> Vec<(MapperRow, String, String)> {
    let mut all: Vec<(MapperRow, String, String)> = SHELL_SHORTCUTS
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            effective_chord(entry, shortcuts).map(|chord| {
                (
                    MapperRow {
                        tab: MapperTab::Menu,
                        index,
                    },
                    chord,
                    entry.label.to_string(),
                )
            })
        })
        .collect();
    all.extend(macros.iter().enumerate().filter_map(|(index, entry)| {
        entry
            .shortcut
            .clone()
            .filter(|chord| !chord.is_empty())
            .map(|chord| {
                (
                    MapperRow {
                        tab: MapperTab::Macros,
                        index,
                    },
                    chord,
                    entry.name.clone(),
                )
            })
    }));
    all.extend(
        run_commands
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                entry
                    .shortcut
                    .clone()
                    .filter(|chord| !chord.is_empty())
                    .map(|chord| {
                        (
                            MapperRow {
                                tab: MapperTab::UserCommands,
                                index,
                            },
                            chord,
                            entry.name.clone(),
                        )
                    })
            }),
    );
    all
}

/// Whether `chord` is already assigned to another row, the live warning
/// behind the reference's "CONFLICT FOUND!": the row being edited keeps
/// its own chord without warning, everything else with the same chord
/// warns. The conflicting owner's label comes back for display.
fn chord_conflict(
    chord: &str,
    owner: Option<MapperRow>,
    shortcuts: &ShortcutPreferences,
    macros: &[MacroEntry],
    run_commands: &[RunCommandEntry],
) -> Option<String> {
    assigned_chords(shortcuts, macros, run_commands)
        .into_iter()
        .find(|(row, assigned, _)| assigned == chord && Some(*row) != owner)
        .map(|(_, _, label)| label)
}

/// The binding string as the Shortcut Mapper displays it: "ctrl-shift-tab"
/// becomes "Ctrl+Shift+Tab", and the zoom pair keeps its visible equals and
/// minus keys.
fn pretty_binding(binding: &str) -> String {
    // "ctrl--" names the minus key itself; the separator empties around it
    // collapse into one entry.
    let mut keys: Vec<&str> = Vec::new();
    for part in binding.split('-') {
        if part.is_empty() {
            if !keys.last().is_some_and(|last| *last == "-") {
                keys.push("-");
            }
        } else {
            keys.push(part);
        }
    }
    keys.iter()
        .map(|part| match *part {
            "ctrl" => "Ctrl".to_string(),
            "shift" => "Shift".to_string(),
            "alt" => "Alt".to_string(),
            "-" => "-".to_string(),
            "tab" => "Tab".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            // Function keys stay fully upper-case, like the reference's F11.
            key if (2..=3).contains(&key.len())
                && key.starts_with('f')
                && key[1..].chars().all(|digit| digit.is_ascii_digit()) =>
            {
                key.to_uppercase()
            }
            // Single characters, the letters and the zoom pair's equals,
            // keep their one glyph and take the shift shape.
            other => {
                let mut characters = other.chars();
                match (characters.next(), characters.as_str()) {
                    (Some(single), "") => single.to_uppercase().to_string(),
                    _ => other.to_string(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub const APP_NAME: &str = "Notepad";

/// Files grouped in the Find in Files results panel before the rest is
/// counted instead of stored.
const FIND_RESULT_FILE_CAP: usize = 200;
/// Matches retained by the Find in Files run (engine cap and collector cap;
/// everything beyond is counted and reported).
const FIND_RESULT_MATCH_CAP: u64 = 2000;

/// The switcher's rows are bounded so a large recent-files history cannot
/// produce an endless dialog; ranking happens over this many entries.
const SWITCHER_RECENT_CAP: usize = 64;

/// The most rows the switcher dialog renders at once.
const SWITCHER_ROW_CAP: usize = 32;
/// Rewritten/failed files listed in the Replace in Files panel before the
/// rest is counted instead of stored.
const REPLACE_RESULT_FILE_CAP: usize = 200;
/// Events forwarded to the shell per bridge update: a burst of matches
/// costs one entity update instead of one per match.
const EVENT_BATCH: usize = 256;
/// How long the event bridge sleeps when the engine channel is empty.
const BRIDGE_POLL_INTERVAL: Duration = Duration::from_millis(60);
/// How often the file watcher re-stats the open documents' files.
const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(1500);

/// How often the clipboard poll reads the system clipboard, the portable
/// stand-in for the reference's WM_DRAWCLIPBOARD viewer hook.
const CLIPBOARD_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Counts generated snapshot keys. Uniqueness within a run is all a key
/// needs: a recovered tab keeps the key of its old snapshots.
static SNAPSHOT_KEY_COUNTER: AtomicU64 = AtomicU64::new(1);
/// Fixed height of the bottom-docked results panels.
const RESULTS_PANEL_HEIGHT: f32 = 280.0;

/// The document-core encoding with this display label, used to decode the
/// encoding metadata of a crash-recovery snapshot.
fn encoding_from_label(label: &str) -> Option<Encoding> {
    let all = [
        Encoding::Utf8,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Latin1,
        Encoding::Windows1252,
        Encoding::Windows1250,
        Encoding::Windows1251,
        Encoding::Koi8R,
        Encoding::ShiftJis,
        Encoding::EucKr,
        Encoding::Gbk,
        Encoding::Big5,
    ];
    all.into_iter().find(|encoding| encoding.label() == label)
}

/// Splits the reference's filter box contents into glob patterns: entries
/// are separated by whitespace or commas, and empty entries are dropped.
fn parse_filter_globs(raw: &str) -> Vec<String> {
    raw.split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The human-readable reason a Replace in Files run skipped a file.
fn describe_replace_skip(reason: ReplaceSkip) -> &'static str {
    match reason {
        ReplaceSkip::Binary => "binary",
        ReplaceSkip::Undecodable => "not UTF-8 or UTF-16 with BOM",
        ReplaceSkip::TooLarge => "too large",
    }
}

/// Recompute the line-ending census on every change only below this size;
/// bigger documents defer the recompute to a debounced background pass
/// (the revision-guarded stats flush) so a keystroke never costs a full
/// scan and the totals still converge.
const CENSUS_INLINE_LIMIT: usize = 200_000;

/// How long the deferred census/stats recompute waits after the last edit
/// before running on a background thread. Short enough to feel
/// immediate, long enough that a burst of edits computes once.
const STATS_FLUSH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(400);
/// The Git status refresh's debounce: watcher events, saves, and
/// staging bursts collapse into one refresh per window.
const GIT_REFRESH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(300);
/// The gutter indicators' flush debounce: one background diff round per
/// pause in edits.
const GIT_GUTTER_FLUSH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);
/// How long a refresh runs before the panel shows its loading
/// indicator — shorter refreshes never flash one.
const GIT_INDICATOR_DELAY: std::time::Duration = std::time::Duration::from_millis(300);

/// The gutter indicator colors: additions green, replacements amber —
/// the same hues diff views conventionally use, at the bookmark marks'
/// alpha.
const GIT_ADDED_COLOR: Hsla = Hsla {
    h: 0.33,
    s: 0.72,
    l: 0.45,
    a: 0.9,
};
const GIT_MODIFIED_COLOR: Hsla = Hsla {
    h: 0.11,
    s: 0.9,
    l: 0.52,
    a: 0.9,
};

/// The diff view's line colors: added green, deleted red.
const GIT_DIFF_ADD_TEXT: Hsla = Hsla {
    h: 0.33,
    s: 0.72,
    l: 0.45,
    a: 1.0,
};
const GIT_DIFF_DEL_TEXT: Hsla = Hsla {
    h: 0.0,
    s: 0.8,
    l: 0.58,
    a: 1.0,
};

/// The word-completion popup over the active tab, the reference's
/// auto-completion list: the candidates collected for the typed prefix,
/// the highlighted row, and the byte range an accepted candidate
/// replaces.
#[derive(Clone)]
struct CompletionState {
    /// The tab the popup belongs to; a popup belongs to exactly one tab
    /// and closes when that tab loses focus or goes away.
    editor: EntityId,
    /// The candidates, sorted by the collection rules.
    candidates: Vec<String>,
    /// The highlighted candidate, walked by Up/Down.
    selected: usize,
    /// The prefix byte range: from the word's start to the caret;
    /// accepting it replaces this range.
    prefix: Range<usize>,
}

/// The shortcut edit card's state: the row being edited and the chord
/// being composed for it, the reference's ShortcutMapperSubDlg.
#[derive(Clone)]
struct ShortcutEdit {
    /// The row being edited.
    target: MapperRow,
    /// Whether the name field is editable (macros and run commands rename;
    /// menu commands are fixed).
    name_editable: bool,
    /// The Ctrl modifier checkbox.
    ctrl: bool,
    /// The Alt modifier checkbox.
    alt: bool,
    /// The Shift modifier checkbox.
    shift: bool,
    /// The chosen key's chord segment; "" is the None key, which clears
    /// the shortcut.
    key: String,
}

impl ShortcutEdit {
    /// The chord being composed, if the key is not None.
    fn chord(&self) -> Option<String> {
        compose_chord(self.ctrl, self.alt, self.shift, &self.key)
    }
}

/// A document opened in the editor, with the format metadata needed to save
/// it back the way it was read.
#[derive(Clone)]
pub struct OpenedDocument {
    /// The file this document was loaded from or last saved to.
    pub path: PathBuf,
    /// What encoding detection found in the file's bytes; for explicitly
    /// selected encodings this is the selected encoding itself.
    pub detection: Detection,
    /// The encoding a user chose explicitly, when that happened.
    pub selected: Option<Encoding>,
}

impl OpenedDocument {
    /// The encoding this document saves in.
    ///
    /// `Detection::encoding` already reflects an explicit selection, so the
    /// selected encoding is bookkeeping the status bar surfaces, not a
    /// separate save target.
    fn encoding(&self) -> Encoding {
        self.detection.encoding
    }

    /// The name shown in the title bar.
    fn display_name(&self) -> String {
        Path::new(&self.path).file_name().map_or_else(
            || self.path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }
}

/// The content the window starts with, resolved by `main` before the window
/// opens: the editor text, its file metadata when it came from a file,
/// and whether `-ro` asked for a read-only tab.
pub struct StartupDocument {
    pub text: String,
    pub opened: Option<OpenedDocument>,
    /// The reference's `-ro` flag: command-line files open as read-only
    /// buffers for this session.
    pub read_only: bool,
    /// The session's remembered reading position for this file, when the
    /// file was open at the last exit. Applied after the content lands so
    /// a restored session continues where the reader left off.
    pub view: Option<npp_settings::StoredViewState>,
}

/// Where the command line asked the caret to start, the reference's
/// `-p` position flag winning over the `-n` line / `-c` column pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchCursor {
    /// A 0-based byte position (`-p`).
    Position(usize),
    /// A 1-based line (`-n`) and its optional 1-based column (`-c`);
    /// the column counts characters like the reference's SCI_FINDCOLUMN,
    /// not tab-expanded display columns.
    LineColumn { line: u64, column: Option<u64> },
}

/// Everything `main` resolves about the launch before the window opens:
/// one document per opening tab, plus where the command line asked the
/// caret to start, which lands on the last opened file like the
/// reference's switchToFile.
pub struct Startup {
    /// One document per opening tab.
    pub documents: Vec<StartupDocument>,
    /// The `-n`/`-c`/`-p` caret placement, if any.
    pub cursor: Option<LaunchCursor>,
}

/// What a document switcher row opens: an already-open tab, or a recent
/// file the session remembers that is not open right now.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SwitcherTarget {
    /// The tab at this index.
    Tab(usize),
    /// A recent file to open through the ordinary open path.
    Recent(PathBuf),
}

/// One ranked row of the document switcher dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SwitcherRow {
    /// What opening the row does.
    target: SwitcherTarget,
    /// The row's primary label: the tab's display name or the file name.
    label: String,
    /// The row's secondary text: the file's path.
    detail: String,
    /// The query's matched byte offsets inside `label`, in query order,
    /// for highlighting. Empty when no query is typed.
    label_hits: Vec<usize>,
}

/// The switcher rows for `query`, best first.
///
/// With an empty query the rows are the open tabs in tab order (the
/// active tab first, since the caller puts it at index 0) followed by the
/// recent files that are not open — exactly the reference's Windows list.
/// With a query, every open tab and every unopened recent file is ranked
/// through the search engine's fuzzy ranker: a name match weighs more
/// than a path match, recency breaks ties, and rows that match neither
/// field drop out. Each row carries the matched offsets so the dialog can
/// highlight them.
fn build_switcher_rows(
    query: &str,
    open_tabs: &[(usize, String, String)],
    recent_files: &[PathBuf],
) -> Vec<SwitcherRow> {
    let mut items: Vec<npp_search::fuzzy::RankItem> = Vec::new();
    let mut tab_of: Vec<Option<usize>> = Vec::new();
    let mut open_paths: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (index, (tab_index, label, path)) in open_tabs.iter().enumerate() {
        items.push(npp_search::fuzzy::RankItem {
            name: label.clone(),
            description: path.clone(),
            recency: index,
        });
        tab_of.push(Some(*tab_index));
        if !path.is_empty() {
            open_paths.insert(path.clone());
        }
    }
    // A recent file that is already open is the open tab: listing it
    // twice would give one document two rows with two behaviors.
    for (position, path) in recent_files.iter().enumerate() {
        let description = path.to_string_lossy().into_owned();
        if open_paths.contains(&description) {
            continue;
        }
        items.push(npp_search::fuzzy::RankItem {
            name: file_name_of(path),
            description,
            recency: open_tabs.len() + position,
        });
        tab_of.push(None);
    }

    npp_search::fuzzy::rank(&items, query)
        .into_iter()
        .map(|ranked| {
            let item = &items[ranked.index];
            SwitcherRow {
                target: tab_of[ranked.index]
                    .map(SwitcherTarget::Tab)
                    .unwrap_or_else(|| SwitcherTarget::Recent(PathBuf::from(&item.description))),
                label: item.name.clone(),
                detail: item.description.clone(),
                label_hits: ranked.name_indices,
            }
        })
        .collect()
}

/// The remembered caret offset a restored session lands on, clamped into
/// the document and onto a character boundary at or before the offset.
///
/// A session's caret can outlive its document: the file changed on disk
/// between runs, so the remembered offset may sit past the new end or in
/// the middle of a multi-byte character. Both cases land on the nearest
/// legal position at or before the offset instead of refusing the restore.
fn restore_caret_offset(caret: usize, rope: &Rope) -> Option<usize> {
    if rope.len() == 0 {
        return None;
    }
    Some(rope.clip_offset(caret.min(rope.len()), Bias::Left))
}

/// The caret offset the launch cursor resolves to, with the reference's
/// clamping: a position past the document sits at its end, a position
/// inside a multi-byte character moves past that character
/// (`SCI_POSITIONBEFORE` + `SCI_POSITIONAFTER`), and a line or column
/// past its end stops at the last line's start / the line's content end,
/// in front of its ending characters like `SCI_FINDCOLUMN`.
fn launch_cursor_offset(cursor: LaunchCursor, rope: &Rope) -> usize {
    match cursor {
        LaunchCursor::Position(position) => {
            let len = rope.len();
            rope.clip_offset(position.min(len), Bias::Right)
        }
        LaunchCursor::LineColumn { line, column } => {
            let lines = rope.lines_len();
            let row = ((line.max(1) - 1) as usize).min(lines.saturating_sub(1));
            let character = column.map(|column| (column.max(1) - 1) as u32).unwrap_or(0);
            let mut offset = rope.position_to_offset(&Position {
                line: row as u32,
                character,
            });
            // A column beyond the line would land after its ending
            // characters, because the line slice counts them; pull back in
            // front of any trailing CR/LF so the caret stops at the content
            // end. A line with no ending, like the last one, keeps its own
            // end.
            let line_start = rope.line_start_offset(row);
            while offset > line_start && matches!(rope.char_at(offset - 1), Some('\n') | Some('\r'))
            {
                offset -= 1;
            }
            offset
        }
    }
}

/// Rounds a logical pixel to the nearest whole number, the precision the
/// session's rectangle keeps. Pixels are `f32`s under the hood; the round
/// trip through whole pixels cannot drift, only quantize, and a non-finite
/// pixel falls back to zero.
fn whole_pixel(value: Pixels) -> i32 {
    let value = f64::from(value);
    if value.is_finite() {
        value.round() as i32
    } else {
        0
    }
}

/// The Document Map's click target: the vertical scroll offset that puts
/// the document position at `ratio` of the content in the viewport's
/// centre, as the negative offset the editor's `set_scroll_y_f64` takes
/// (0.0 is the top). Documents shorter than the viewport have nothing to
/// scroll, and the target clamps to the scrollable range so the map's
/// edges stop at the first and last lines.
fn document_map_target_scroll(ratio: f64, content_height: f64, viewport_height: f64) -> f64 {
    if content_height <= viewport_height || content_height <= 0.0 {
        return 0.0;
    }
    let max_scroll = content_height - viewport_height;
    -(ratio * content_height - viewport_height / 2.0).clamp(0.0, max_scroll)
}

/// Converts the window's current placement into the session's whole-pixel
/// copy, the reference's remembered window position. A degenerate
/// rectangle — a zero-sized window, or dimensions that do not survive the
/// whole-pixel rounding — is remembered as absent so the next start falls
/// back to the centered default instead of opening a zero-sized window.
fn stored_window_bounds(bounds: WindowBounds) -> Option<StoredWindowBounds> {
    let mode = match bounds {
        WindowBounds::Windowed(_) => WindowMode::Windowed,
        WindowBounds::Maximized(_) => WindowMode::Maximized,
        WindowBounds::Fullscreen(_) => WindowMode::Fullscreen,
    };
    let bounds = bounds.get_bounds();
    let width = whole_pixel(bounds.size.width);
    let height = whole_pixel(bounds.size.height);
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(StoredWindowBounds {
        mode,
        origin_x: whole_pixel(bounds.origin.x),
        origin_y: whole_pixel(bounds.origin.y),
        width: width.unsigned_abs(),
        height: height.unsigned_abs(),
    })
}

/// The remembered placement as the window options the platform opens with:
/// `None` means the session held nothing usable and the caller falls back
/// to the centered default.
pub fn restored_window_bounds(bounds: StoredWindowBounds) -> Option<WindowBounds> {
    if !bounds.is_usable() {
        return None;
    }
    let rectangle = Bounds {
        origin: point(px(bounds.origin_x as f32), px(bounds.origin_y as f32)),
        size: size(px(bounds.width as f32), px(bounds.height as f32)),
    };
    Some(match bounds.mode {
        WindowMode::Windowed => WindowBounds::Windowed(rectangle),
        WindowMode::Maximized => WindowBounds::Maximized(rectangle),
        WindowMode::Fullscreen => WindowBounds::Fullscreen(rectangle),
    })
}

/// The byte ranges of every occurrence of `term` in `rope`, in document
/// order, capped like the other occurrence tools. Empty terms match
/// nothing; the caps keep a pathological document from wedging the
/// editor with tens of thousands of live carets.
fn multi_select_ranges(
    rope: &Rope,
    term: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Vec<Range<usize>> {
    if term.is_empty() {
        return Vec::new();
    }
    let query = BufferQuery {
        pattern: term.to_owned(),
        mode: SearchMode::Literal,
        case_sensitive,
        whole_word,
    };
    find_in_buffer(&engine_view(rope), &query, Some(MAX_STYLED_OCCURRENCES))
        .map(|matches| matches.into_iter().map(|m| m.byte_range).collect())
        .unwrap_or_default()
}

/// The occurrence that joins the multi-selection next: the first match
/// starting at or after the last selection's end, wrapping to the
/// document's start, like SCI_MULTIPLESELECTADDNEXT's wrap. A match that
/// is selected already means the circle closed and there is nothing new
/// to add.
fn multi_select_next_range(
    existing: &[Range<usize>],
    matches: &[Range<usize>],
) -> Option<Range<usize>> {
    let last_end = existing.last()?.end;
    let next = matches
        .iter()
        .find(|m| m.start >= last_end)
        .or_else(|| matches.first())?;
    if existing.contains(next) {
        None
    } else {
        Some(next.clone())
    }
}

/// The bookmarked rows of `rope`, ascending: a bookmark keeps its line's
/// start offset, so the row is where that offset falls.
fn bookmark_rows(rope: &Rope, bookmarks: &[Range<usize>]) -> Vec<usize> {
    let mut rows: Vec<usize> = bookmarks
        .iter()
        .map(|range| rope.offset_to_point(range.start).row)
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// The rows that survive deleting `removed`: each kept row shifts up by
/// the rows that went away before it, like the bookmarked lines after the
/// reference's Remove Marked / Unmarked Lines.
fn surviving_rows(kept: &[usize], removed: &[usize]) -> Vec<usize> {
    kept.iter()
        .map(|row| row - removed.iter().filter(|gone| *gone < row).count())
        .collect()
}

/// The complement of the marked rows over `line_count`: every unmarked
/// row, ascending — Remove Unmarked Lines deletes these.
fn unmarked_rows(marked: &[usize], line_count: usize) -> Vec<usize> {
    let marked: std::collections::BTreeSet<usize> = marked.iter().copied().collect();
    (0..line_count)
        .filter(|row| !marked.contains(row))
        .collect()
}

/// Sorts the selection set into document order for the "latest added
/// selection" bookkeeping: Scintilla's DROPSELECTIONN addresses the last
/// one in document order, not the last one added.
fn sorted_selections(selections: &[(Range<usize>, bool)]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = selections.iter().map(|(range, _)| range.clone()).collect();
    ranges.sort_by_key(|range| (range.start, range.end));
    ranges
}

/// The parsed state of the Function List panel for the tab it was
/// parsed from (`function_list_tab`). The reference re-parses on buffer
/// activation, language change, and its Reload button — not on every
/// keystroke — and this panel keeps the same model: the staleness
/// check in `render` re-parses when the active tab moves, and edits
/// wait for the panel's Refresh button.
enum FunctionListStatus {
    /// The symbols, in document order.
    Fresh(Vec<ParsedFunction>),
    /// The active tab's language has no rule set (the reference's
    /// absent-association case).
    NoParser,
    /// The document is beyond the parse cap.
    TooLarge,
}

/// The left sidebar's switchable panels, the reference's sidebar tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SidebarPanel {
    /// The Folder as Workspace explorer tree.
    Explorer,
    /// The open documents, one row per tab.
    Documents,
    /// The active tab's bookmarked lines.
    Bookmarks,
    /// The Git panel: repository status, staging, and the commit and
    /// clone entry points.
    Git,
}

impl SidebarPanel {
    /// The panel's header label.
    fn label(self) -> &'static str {
        match self {
            SidebarPanel::Explorer => "Explorer",
            SidebarPanel::Documents => "Documents",
            SidebarPanel::Bookmarks => "Bookmarks",
            SidebarPanel::Git => "Git",
        }
    }

    /// Every panel, in sidebar order.
    const ALL: [SidebarPanel; 4] = [
        SidebarPanel::Explorer,
        SidebarPanel::Documents,
        SidebarPanel::Bookmarks,
        SidebarPanel::Git,
    ];
}

/// One open document tab: its own editor state (the authoritative editable
/// buffer) plus the format metadata, modification flag, statistics, and
/// decorations that belong to that document alone.
struct DocumentTab {
    /// The editable buffer. No second copy of the text is kept anywhere;
    /// the editor's rope is the document.
    editor: Entity<EditorState>,
    /// The file this tab was loaded from or last saved to, with the format
    /// metadata needed to save it back the way it was read.
    document: Option<OpenedDocument>,
    /// The language the user picked explicitly (Language menu); it wins
    /// over the file extension until another pick or a document swap.
    language: Option<LanguageChoice>,
    /// The encoding an untitled document converts to before it has a path;
    /// the next save applies it, and opening a file clears it.
    pending_encoding: Option<EncodingChoice>,
    /// Whether this tab refuses edits (Edit → Read-Only). A per-session
    /// flag on the buffer; it is not written to disk or to the session.
    read_only: bool,
    /// The crash-recovery snapshot key this tab writes under, assigned on
    /// the first snapshot pass that needs one. `None` for tabs with nothing
    /// unsaved and for files whose work has been saved since.
    snapshot_key: Option<String>,
    modified: bool,
    census: LineEndingCensus,
    /// Line, word, and character totals shown in the status bar.
    stats: DocumentStats,
    /// How many content changes this tab has seen, in order. Background
    /// work (the deferred census and stats recompute for large buffers)
    /// captures the revision with its snapshot and refuses to apply when
    /// the tab has moved on — stale results never overwrite newer state.
    revision: u64,
    /// Whether the census and stats lag the buffer: documents beyond the
    /// inline limit defer their recompute to a debounced background pass,
    /// and this flag marks the work as pending.
    stats_stale: bool,
    /// Bookmarked lines as byte ranges, one per line, in document order.
    bookmarks: Vec<Range<usize>>,
    /// Highlights from Style All Occurrences, or `None` until first used.
    style_decorations: Option<RangeDecorationCollection>,
    /// The smart-highlighted occurrences of a term, with the term itself
    /// so repeating the command on the same token clears the highlight.
    smart_decorations: Option<RangeDecorationCollection>,
    smart_term: Option<String>,
    /// The bookmark marks in the gutter, or `None` until first used.
    bookmark_decorations: Option<GutterDecorationCollection>,
    /// The Mark All marks in the gutter, or `None` until first used.
    mark_decorations: Option<GutterDecorationCollection>,
    /// The fill on the bracket pair around the caret, or `None` until the
    /// caret first sits next to a bracket.
    brace_decorations: Option<RangeDecorationCollection>,
    /// The bracket pair currently highlighted, so a caret move that leaves
    /// the pair unchanged does not touch the decorations.
    brace_pair: Option<(usize, usize)>,
    /// The buffer text as of the tab's last edit event, for the macro
    /// recorder to diff against. Kept per tab so a recording survives tab
    /// switches; replaced wholesale on programmatic content swaps.
    macro_snapshot_rope: Rope,
    /// The selection as of the tab's last edit event: how the recorder
    /// tells a backspace (caret at the removed range's end) from a delete
    /// (caret at its start) and a typed-over selection from a pure edit.
    macro_snapshot_selection: Range<usize>,
    /// The Git change indicators in the gutter (added green, modified
    /// amber), or `None` until the file's first Git flush. Regenerated
    /// on save, on load, and on every Git status refresh.
    git_decorations: Option<GutterDecorationCollection>,
}

impl DocumentTab {
    /// The name the tab strip and title show.
    fn display_name(&self) -> String {
        self.document
            .as_ref()
            .map_or_else(|| "Untitled".to_string(), OpenedDocument::display_name)
    }

    /// The language this document behaves as: the explicit pick first, the
    /// file extension second, and nothing for an unrecognised untitled
    /// buffer.
    fn language(&self) -> Option<LanguageChoice> {
        self.language.or_else(|| {
            self.document
                .as_ref()
                .and_then(|document| language_for_path(&document.path))
        })
    }

    /// Whether this tab is a fresh, untouched untitled buffer: no file, no
    /// edits, no text. Such a tab is reused instead of stacking empty tabs.
    fn is_pristine(&self, cx: &App) -> bool {
        self.document.is_none() && !self.modified && self.editor.read(cx).text().len_chars() == 0
    }

    /// Drops the tab's decoration collections with their editor state.
    fn dispose_decorations(&mut self, cx: &mut App) {
        if let Some(handle) = &self.style_decorations {
            handle.dispose(cx);
        }
        if let Some(handle) = &self.smart_decorations {
            handle.dispose(cx);
        }
        if let Some(handle) = &self.bookmark_decorations {
            handle.dispose(cx);
        }
        if let Some(handle) = &self.mark_decorations {
            handle.dispose(cx);
        }
        if let Some(handle) = &self.brace_decorations {
            handle.dispose(cx);
        }
        if let Some(handle) = &self.git_decorations {
            handle.dispose(cx);
        }
        self.style_decorations = None;
        self.smart_decorations = None;
        self.smart_term = None;
        self.bookmark_decorations = None;
        self.mark_decorations = None;
        self.brace_decorations = None;
        self.brace_pair = None;
        self.git_decorations = None;
    }
}

/// The whole-buffer text operations the Edit menu applies through the
/// transform core. Every operation returns a new rope and never mutates the
/// input, matching `npp_core::transform`'s contract; the operations are
/// whole-document (selection-scoped transforms need the editor selection
/// API and are not wired yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextOperation {
    TrimTrailingWhitespace,
    TrimLeadingWhitespace,
    TrimAllWhitespace,
    RemoveBlankLines,
    RemoveEmptyLines,
    CollapseBlankLines,
    ConvertEndings(LineEnding),
}

impl TextOperation {
    /// Applies the operation to the engine document.
    fn apply(self, text: &EngineDocument) -> EngineDocument {
        match self {
            Self::TrimTrailingWhitespace => trim_trailing_whitespace(text),
            Self::TrimLeadingWhitespace => trim_leading_whitespace(text),
            Self::TrimAllWhitespace => trim_all_whitespace(text),
            Self::RemoveBlankLines => remove_blank_lines(text),
            Self::RemoveEmptyLines => remove_empty_lines(text),
            Self::CollapseBlankLines => collapse_blank_lines(text),
            Self::ConvertEndings(style) => convert_line_endings(text, style),
        }
    }
}

/// A Tools-menu operation: hashing, or one of the transport encodings.
///
/// Crate-visible because the payload actions carry it across the action
/// system; the `shell` module itself stays private to the binary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolOperation {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    UrlEncode,
    UrlDecode,
    Base64Encode,
    Base64Decode,
    AsciiToHex,
    HexToAscii,
    Ipv4ToHex,
    Ipv4ToDec,
    DecToIpv4,
    HexToIpv4,
    Ipv6Expand,
    Ipv6Compress,
    Ipv6ToHex,
    HexToIpv6,
    HexColorToRgb,
    RgbColorToHex,
    RgbColorToHsl,
    HslColorToRgb,
}

impl ToolOperation {
    /// The menu-visible name of the tool.
    fn label(self) -> &'static str {
        match self {
            ToolOperation::Md5 => "MD5",
            ToolOperation::Sha1 => "SHA-1",
            ToolOperation::Sha256 => "SHA-256",
            ToolOperation::Sha512 => "SHA-512",
            ToolOperation::UrlEncode => "URL Encode",
            ToolOperation::UrlDecode => "URL Decode",
            ToolOperation::Base64Encode => "Base64 Encode",
            ToolOperation::Base64Decode => "Base64 Decode",
            ToolOperation::AsciiToHex => "ASCII to HEX",
            ToolOperation::HexToAscii => "HEX to ASCII",
            ToolOperation::Ipv4ToHex => "IPv4 to Hex",
            ToolOperation::Ipv4ToDec => "IPv4 to Dec",
            ToolOperation::DecToIpv4 => "Dec to IPv4",
            ToolOperation::HexToIpv4 => "Hex to IPv4",
            ToolOperation::Ipv6Expand => "IPv6 to Expanded",
            ToolOperation::Ipv6Compress => "IPv6 to Compressed",
            ToolOperation::Ipv6ToHex => "IPv6 to Hex",
            ToolOperation::HexToIpv6 => "Hex to IPv6",
            ToolOperation::HexColorToRgb => "Hex to RGB",
            ToolOperation::RgbColorToHex => "RGB to Hex",
            ToolOperation::RgbColorToHsl => "RGB to HSL",
            ToolOperation::HslColorToRgb => "HSL to Hex",
        }
    }

    /// Applies the tool to `text`. Hashing never fails; the decoders do,
    /// and their errors are reportable rather than silent rewrites.
    fn apply(self, text: &str) -> Result<String, ToolError> {
        match self {
            ToolOperation::Md5 => Ok(md5_hex(text)),
            ToolOperation::Sha1 => Ok(sha1_hex(text)),
            ToolOperation::Sha256 => Ok(sha256_hex(text)),
            ToolOperation::Sha512 => Ok(sha512_hex(text)),
            ToolOperation::UrlEncode => Ok(url_encode(text)),
            ToolOperation::UrlDecode => url_decode(text),
            ToolOperation::Base64Encode => Ok(base64_encode(text)),
            ToolOperation::Base64Decode => base64_decode(text),
            ToolOperation::AsciiToHex => Ok(ascii_to_hex(text)),
            ToolOperation::HexToAscii => hex_to_ascii(text),
            ToolOperation::Ipv4ToHex => ipv4_to_hex(text),
            ToolOperation::Ipv4ToDec => ipv4_to_dec(text),
            ToolOperation::DecToIpv4 => dec_to_ipv4(text),
            ToolOperation::HexToIpv4 => hex_to_ipv4(text),
            ToolOperation::Ipv6Expand => ipv6_expand(text),
            ToolOperation::Ipv6Compress => ipv6_compress(text),
            ToolOperation::Ipv6ToHex => ipv6_to_hex(text),
            ToolOperation::HexToIpv6 => hex_to_ipv6(text),
            ToolOperation::HexColorToRgb => hex_color_to_rgb(text),
            ToolOperation::RgbColorToHex => rgb_color_to_hex(text),
            ToolOperation::RgbColorToHsl => rgb_color_to_hsl(text),
            ToolOperation::HslColorToRgb => hsl_color_to_rgb(text),
        }
    }
}

/// The two directions Find Next and Find Previous step in.
#[derive(Clone, Copy)]
enum SearchStep {
    /// From the caret towards the end of the document, wrapping around.
    Next,
    /// From the caret towards the start of the document, wrapping around.
    Previous,
}

/// How many times a macro playback runs: the Run a Macro dialog's fixed
/// count, or the reference's run-until-end-of-file loop.
enum PlaybackPlan {
    /// A fixed number of passes.
    Times(u32),
    /// Repeat until the caret stops advancing through the document.
    UntilEndOfFile,
}

/// Which operation the path prompt is performing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    Open,
    SaveAs,
    /// Write the current buffer to a copy without switching to it.
    SaveCopyAs,
    /// Save to a new path and remove the old file.
    Rename,
    /// Jump the cursor to a 1-based line number.
    GoToLine,
    /// Split the selection's lines at a fixed character count.
    SplitLines,
    /// Count the occurrences of a term in the current document.
    CountAll,
    /// Mark every line that contains a term.
    MarkAll,
    /// Search a directory tree for the term (Find in Files).
    FindInFiles,
    /// Rewrite every file of a directory tree that contains the term.
    ReplaceInFiles,
    /// List the open documents and switch to the chosen one.
    DocumentSwitcher,
    /// Hash the prompt's text with the given tool, like the reference's
    /// Tools → hash → Generate dialogs.
    GenerateHash(ToolOperation),
    /// Insert text or a number sequence down the selected lines' column.
    ColumnEditor,
    /// Edit the persisted preferences.
    Preferences,
    /// Run a saved or just-recorded macro, once, N times, or until the
    /// macro no longer advances through the document.
    RunMacroDialog,
    /// Name and persist the macro recorded most recently.
    SaveMacroDialog,
    /// The Run menu's command prompt (F5).
    Run,
    /// Name and save the command the Run prompt currently holds.
    SaveRunCommand,
    /// Write the open files to a named session file.
    SaveSession,
    /// Open every file a named session file lists.
    LoadSession,
    /// Add a folder as a workspace root in the Folder as Workspace panel.
    OpenWorkspaceRoot,
    /// The Edit → Character Panel insertion grid.
    CharacterPanel,
    /// The Edit → Clipboard History paste ring.
    ClipboardHistory,
    /// Write the current settings to a chosen file, the Settings menu's
    /// export.
    ExportSettings,
    /// Adopt a chosen file's settings, the Settings menu's import.
    ImportSettings,
    /// The Help menu's About box.
    About,
    /// The Settings menu's Shortcut Mapper list.
    ShortcutMapper,
    /// The View menu's colour-scheme card picker.
    ThemeGallery,
    /// The update dialog: status, release notes, and the install
    /// action.
    Update,
    /// The post-update release-notes presentation.
    WhatIsNew,
    /// The Git panel's commit prompt: the staged files commit with the
    /// message the input holds.
    GitCommit,
    /// The Git panel's clone prompt: URL and destination directory.
    GitClone,
}

impl DialogKind {
    fn title(&self) -> &'static str {
        match self {
            DialogKind::Open => "Open file",
            DialogKind::SaveAs => "Save as",
            DialogKind::SaveCopyAs => "Save a copy as",
            DialogKind::Rename => "Rename",
            DialogKind::GoToLine => "Go to line",
            DialogKind::SplitLines => "Split lines",
            DialogKind::CountAll => "Count All",
            DialogKind::MarkAll => "Mark All",
            DialogKind::FindInFiles => "Find in Files",
            DialogKind::ReplaceInFiles => "Replace in Files",
            DialogKind::DocumentSwitcher => "Windows",
            DialogKind::GenerateHash(tool) => tool.label(),
            DialogKind::ColumnEditor => "Column Editor",
            DialogKind::Preferences => "Preferences",
            DialogKind::RunMacroDialog => "Run a Macro Multiple Times",
            DialogKind::SaveMacroDialog => "Save Currently Recorded Macro",
            DialogKind::Run => "Run",
            DialogKind::SaveRunCommand => "Save Command",
            DialogKind::SaveSession => "Save Session",
            DialogKind::LoadSession => "Load Session",
            DialogKind::ExportSettings => "Export Settings",
            DialogKind::ImportSettings => "Import Settings",
            DialogKind::About => "About Notepad",
            DialogKind::ShortcutMapper => "Shortcut Mapper",
            DialogKind::OpenWorkspaceRoot => "Open Folder as Workspace",
            DialogKind::CharacterPanel => "Character Panel",
            DialogKind::ClipboardHistory => "Clipboard History",
            DialogKind::ThemeGallery => "Theme Gallery",
            DialogKind::Update => "Update Notepad",
            DialogKind::WhatIsNew => "What's New in Notepad",
            DialogKind::GitCommit => "Commit",
            DialogKind::GitClone => "Clone Repository",
        }
    }

    fn confirm_label(&self) -> &'static str {
        match self {
            DialogKind::Open => "Open",
            DialogKind::SaveAs => "Save",
            DialogKind::SaveCopyAs => "Save",
            DialogKind::Rename => "Rename",
            DialogKind::GoToLine => "Go",
            DialogKind::SplitLines => "Split",
            DialogKind::CountAll => "Count",
            DialogKind::MarkAll => "Mark",
            DialogKind::FindInFiles => "Find All",
            DialogKind::ReplaceInFiles => "Replace All",
            DialogKind::DocumentSwitcher => "Activate",
            DialogKind::GenerateHash(_) => "Generate",
            DialogKind::ColumnEditor => "Insert",
            DialogKind::Preferences => "OK",
            DialogKind::RunMacroDialog => "Run",
            DialogKind::SaveMacroDialog => "Save",
            DialogKind::Run => "Run",
            DialogKind::SaveRunCommand => "Save",
            DialogKind::SaveSession => "Save",
            DialogKind::LoadSession => "Load",
            DialogKind::OpenWorkspaceRoot => "Open",
            DialogKind::CharacterPanel => "Close",
            DialogKind::ClipboardHistory => "Close",
            DialogKind::ExportSettings => "Export",
            DialogKind::ImportSettings => "Import",
            DialogKind::About => "Close",
            DialogKind::ShortcutMapper => "Close",
            DialogKind::ThemeGallery => "Close",
            DialogKind::Update => "Close",
            DialogKind::WhatIsNew => "Close",
            DialogKind::GitCommit => "Commit",
            DialogKind::GitClone => "Clone",
        }
    }
}

/// A case conversion, matching Notepad++'s Convert Case of Text commands.
///
/// `blend` marks the reference's BLEND variants: only word- or
/// sentence-initial characters are rewritten and the rest is left exactly
/// as it was, while the force variants lowercase everything else too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaseKind {
    Upper,
    Lower,
    Title { blend: bool },
    Sentence { blend: bool },
    Invert,
    Random,
}

impl CaseKind {
    /// Applies the conversion to the engine document.
    fn apply(self, text: &EngineDocument) -> EngineDocument {
        match self {
            Self::Upper => to_upper(text),
            Self::Lower => to_lower(text),
            Self::Title { blend } => to_title_case(text, blend),
            Self::Sentence { blend } => to_sentence_case(text, blend),
            Self::Invert => to_invert_case(text),
            Self::Random => to_random_case(text, random_seed()),
        }
    }
}

/// A per-invocation seed for the random case conversion, taken from the
/// clock: the core operation is seed-deterministic for testability, and
/// each user invocation gets a fresh draw.
fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0)
}

/// A line-oriented editing command applied to the selection's lines (or the
/// current line without a selection), matching the Edit → Line Operations
/// menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineOperation {
    Duplicate,
    Delete,
    MoveUp,
    MoveDown,
    Join,
    Split { columns: usize },
    InsertBlankAbove,
    InsertBlankBelow,
}

/// Where a scoped operation applies: the whole document, or the byte range
/// spanned by the selection's lines.
enum Scope {
    Whole,
    /// The byte range and the 0-based line indices it spans.
    Lines {
        start: usize,
        end: usize,
        from_line: usize,
        to_line: usize,
    },
}

/// How a save chooses line endings: opened documents keep theirs, untitled
/// documents follow the preference.
enum EndOfLinePolicy {
    Preserve,
    Normalize(LineEnding),
}

/// The in-flight or finished state of one Find in Files run.
struct FindInFilesRun {
    /// Bounded, incremental collector: events are pushed as they arrive and
    /// snapshots read on every redraw.
    collector: ResultsCollector,
    /// `true` while the engine is still streaming results.
    running: bool,
    /// Cancellation handle for the active run.
    handle: Option<SearchHandle>,
}

/// One match of a Find All in Current Document run: where it sits and the
/// line text the results panel shows.
struct DocumentFindMatch {
    /// The match's byte range; a click selects it.
    byte_range: Range<usize>,
    /// The match's 1-based line, for the row label.
    line: u64,
    /// The line's text, trimmed for the row label.
    text: String,
}

/// The in-flight or finished state of one Find All in Current Document
/// run: the term, the retained matches, and how many more were dropped by
/// the panel's cap.
struct DocumentFindResults {
    /// The term the run searched for.
    term: String,
    /// The matches the panel lists, in document order.
    matches: Vec<DocumentFindMatch>,
    /// Matches beyond the cap, counted instead of stored.
    dropped: usize,
}

/// The in-flight or finished state of one Replace in Files run.
struct ReplaceInFilesRun {
    /// Per-file results (rewritten and failed files), retained up to
    /// [`REPLACE_RESULT_FILE_CAP`] entries.
    results: Vec<ReplaceFileResult>,
    /// Files beyond the retention cap, counted instead of stored.
    dropped_files: u64,
    /// The final summary, present once the run finished.
    summary: Option<ReplaceSummary>,
    /// `true` while the engine is still rewriting files.
    running: bool,
    /// Cancellation handle for the active run.
    handle: Option<SearchHandle>,
}

/// The window root: everything visible in the editor window.
pub struct AppShell {
    /// One editor state per open document; the buffer itself lives in the
    /// active tab's editor state.
    tabs: Vec<DocumentTab>,
    /// The index of the visible tab.
    active: usize,
    menu_bar: Entity<AppMenuBar>,
    path_input: Entity<InputState>,
    /// The Shortcut Mapper's filter box.
    shortcut_filter_input: Entity<InputState>,
    /// The open word-completion popup, when one is up over the active tab.
    completion: Option<CompletionState>,
    /// Guards the auto-trigger against the popup's own inserts: an
    /// accepted candidate inserts through the same edit path typing does,
    /// so the flag tells the observer this edit is the popup's and must
    /// not reopen it (the reference's SCN_AUTOCCOMPLETED never feeds
    /// SCN_CHARADDED).
    completion_inserted: bool,
    /// Whether the completion popup's key bindings are installed in the
    /// editor's Input context; the same flag guards against installing
    /// them twice.
    completion_keys_installed: bool,
    /// The Shortcut Mapper's active tab.
    mapper_tab: MapperTab,
    /// The row selected in the Shortcut Mapper, by tab and list index.
    mapper_selection: Option<MapperRow>,
    /// The shortcut edit card open over the Shortcut Mapper: the
    /// reference's ShortcutMapperSubDlg (Ctrl/Alt/Shift, a named key, a
    /// live conflict warning).
    shortcut_edit: Option<ShortcutEdit>,
    /// The edit card's name field (macros and run commands rename; menu
    /// commands show their fixed label).
    shortcut_name_input: Entity<InputState>,
    goto_input: Entity<InputState>,
    split_input: Entity<InputState>,
    count_input: Entity<InputState>,
    mark_input: Entity<InputState>,
    hash_input: Entity<InputState>,
    column_text_input: Entity<InputState>,
    column_number_input: Entity<InputState>,
    /// Find in Files / Replace in Files prompt fields.
    fif_pattern_input: Entity<InputState>,
    fif_replacement_input: Entity<InputState>,
    fif_directory_input: Entity<InputState>,
    fif_filters_input: Entity<InputState>,
    fif_excluded_input: Entity<InputState>,
    /// Find in Files match flags, remembered across invocations like the
    /// reference keeps its dialog state.
    fif_regex_mode: bool,
    fif_case_sensitive: bool,
    fif_whole_word: bool,
    /// The update system's host: the service-thread handle and the
    /// phase the status bar and dialogs render. The editor works
    /// normally whether or not the service ever started.
    update: UpdateHost,
    /// The release notes the open What's New dialog is showing, and
    /// the expansions of its per-release sections.
    whats_new_notes: Option<Vec<npp_updater::ReleaseNotes>>,
    whats_new_expanded: std::collections::BTreeSet<String>,
    /// The preference edits the Preferences dialog is collecting. `None`
    /// unless the dialog is open; confirming applies the copy, cancelling
    /// drops it.
    pending_preferences: Option<Preferences>,
    prefs_tab_input: Entity<InputState>,
    prefs_recent_input: Entity<InputState>,
    prefs_interval_input: Entity<InputState>,
    prefs_backup_dir_input: Entity<InputState>,
    /// The Editor section's font fields: the family renders the document
    /// text (the logical name `monospace` keeps the platform default),
    /// and the size scales it.
    prefs_font_family_input: Entity<InputState>,
    prefs_font_size_input: Entity<InputState>,
    /// The active or last Find in Files run, shown in the results panel.
    fif_find_results: Option<FindInFilesRun>,
    /// The Find All in Current Document results, while the panel shows
    /// them.
    document_find_results: Option<DocumentFindResults>,
    /// The active or last Replace in Files run, shown in its results panel.
    fif_replace_results: Option<ReplaceInFilesRun>,
    /// Whether the deferred-stats flush task is already pending, so a
    /// burst of edits schedules exactly one background pass.
    stats_flush_scheduled: bool,
    /// The row highlighted in the document switcher dialog.
    switcher_selection: usize,
    /// The query field of the document switcher dialog; its text narrows
    /// and ranks the rows the way a fuzzy launcher does.
    switcher_query: Entity<InputState>,
    /// The ranked rows the switcher dialog presents, rebuilt whenever the
    /// query changes or the dialog opens. Empty when the dialog is closed.
    switcher_matches: Vec<SwitcherRow>,
    /// The tab that was active when the switcher opened: escape and the
    /// backdrop click restore it, so previewing rows never commits the
    /// reader to a tab they did not choose.
    switcher_origin: usize,
    /// The macro recording in progress: `Some` from Start Recording until
    /// Stop Recording. Steps accumulate in recording order.
    recording: Option<Vec<MacroStep>>,
    /// The most recent completed recording, what Playback and the Run a
    /// Macro dialog's "Current recorded macro" entry play.
    recorded_macro: Option<Vec<MacroStep>>,
    /// `true` while macro steps replay. Replayed edits are suppressed from
    /// recording, exactly like the reference's `_playingBackMacro` guard.
    playing_back: bool,
    /// How many small programmatic edits to skip in the recorder: Insert
    /// commands record themselves as command steps, so their text edits
    /// (date-time expansion, path insertion) must not double-record as
    /// typed steps.
    suppress_typed_recording: u32,
    /// The row highlighted in the Run a Macro dialog's macro list.
    run_macro_selection: usize,
    /// Whether the Run a Macro dialog plays until end of file instead of a
    /// fixed number of times.
    run_macro_until_eof: bool,
    /// The Run a Macro dialog's repeat count.
    run_macro_times_input: Entity<InputState>,
    /// The Save Macro dialog's name field.
    save_macro_name_input: Entity<InputState>,
    /// The Auto-Completion pane's "From Nth char" field.
    prefs_autoc_from_input: Entity<InputState>,
    /// The Run prompt's command line.
    run_command_input: Entity<InputState>,
    /// The Save Command dialog's name field.
    run_command_name_input: Entity<InputState>,
    dialog: Option<DialogKind>,
    preferences: Preferences,
    /// Whether Post-it mode hides every piece of chrome except the editor,
    /// the reference's F12 surface. The panel and tab state survive the
    /// toggle and return when it is cleared.
    post_it: bool,
    session: SessionState,
    session_store: Option<SessionStore>,
    /// The last multi-select flags the Edit → Multi-Selecting commands
    /// used, the reference's `_multiSelectFlag`: Skip repeats the last
    /// search, so the flags live here.
    multi_select_flags: (bool, bool),
    /// The open files' last-known on-disk identity, shared with the watcher
    /// thread. Empty when nothing is open.
    watch_registry: SharedWatchRegistry,
    /// Crash-recovery snapshots of unsaved buffers. `None` when the
    /// platform has no usable configuration directory.
    backup: Option<BackupStore>,
    /// Suppresses the modified flag while a buffer is being replaced
    /// programmatically (open, new, restore).
    restoring: bool,
    /// Window zoom level; 1.0 is 100%, applied to the window's rem size.
    zoom_level: f32,
    /// Folder as Workspace panel: the scanned roots. Empty when no
    /// workspace is open.
    workspace_roots: Vec<WorkspaceRoot>,
    /// Function List panel: whether it is docked on the right.
    function_list_visible: bool,
    /// Function List panel: whether symbols sort A to Z within their
    /// groups, the reference's "Sort functions (A to Z) by default".
    function_list_sort: bool,
    /// Function List panel: the filter text.
    function_list_filter: Entity<InputState>,
    /// The tab the Function List panel's symbols were parsed from;
    /// a mismatch with `active` triggers the re-parse on render.
    function_list_tab: usize,
    /// Function List panel: the parsed symbols of `function_list_tab`.
    function_list: FunctionListStatus,
    /// The component tree state rendering the workspace panel's rows.
    workspace_tree: Entity<TreeState>,
    /// The workspace folders the user left expanded, remembered in the
    /// session like the reference's expanded-path list.
    workspace_expanded: BTreeSet<PathBuf>,
    /// Whether the panel shows; roots can stay loaded while hidden.
    workspace_visible: bool,
    /// Watches the workspace roots' content signatures from a background
    /// thread, like the file registry does for open documents.
    dir_watch_registry: SharedDirWatchRegistry,
    /// The clipboard ring, newest first, shared with the Edit → Clipboard
    /// History dialog.
    clipboard_history: ClipboardHistory,
    /// The last clipboard text the poll saw, so an unchanged clipboard
    /// does not re-record.
    last_clipboard_text: Option<String>,
    /// The split view's clone pane: a second editor over the active tab's
    /// document with its own scroll and caret, mirroring the primary and
    /// writing edits back into it. `None` until View → Clone to Other
    /// View splits the editor.
    split_view: Option<Entity<EditorState>>,
    /// Whether the left sidebar column is open (View → Sidebar).
    sidebar_visible: bool,
    /// The sidebar's active panel.
    sidebar_panel: SidebarPanel,
    /// The Notepad++ plugin bridge, attached after the window exists.
    /// `None` until then, on attach failure, and on platforms without
    /// the plugin ABI. The set inside never moves once attached: the
    /// window sinks hold its address.
    plugin_bridge: Option<PluginBridge>,
    /// The Git panel: repository status, staging, the diff dock, and a
    /// running clone. The engine operations live in the git module.
    git: GitPanel,
    /// The Git status refresh's generation counter: every refresh bumps
    /// it, and a result applies only when its generation is still the
    /// current one.
    git_generation: u64,
    /// Whether a Git status refresh is already scheduled (debounce
    /// guard).
    git_refresh_scheduled: bool,
    /// Whether a Git gutter flush is already scheduled (debounce guard).
    git_gutter_flush_scheduled: bool,
    /// The file whose diff the bottom dock shows.
    git_diff_selected: Option<PathBuf>,
    /// The last Git error the diff generation hit, for the panel's
    /// failure note.
    git_last_error: Option<String>,
    /// The commit dialog's message input.
    git_commit_message: Entity<InputState>,
    /// The clone dialog's URL input.
    git_clone_url: Entity<InputState>,
    /// The clone dialog's destination input.
    git_clone_dest: Entity<InputState>,
}

impl AppShell {
    /// Builds the window contents from the startup documents (one per
    /// restored tab; the caller guarantees the list is never empty) and the
    /// saved preferences and session state.
    pub fn new(
        startup: Startup,
        preferences: Preferences,
        session: SessionState,
        session_store: Option<SessionStore>,
        backup: Option<BackupStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let documents = startup.documents;
        let mut tabs = Vec::with_capacity(documents.len());
        for document in &documents {
            tabs.push(Self::build_tab(document, &preferences, window, cx));
        }

        let git_commit_message =
            cx.new(|cx| InputState::new(window, cx).placeholder("Commit message"));
        let git_clone_url = cx.new(|cx| InputState::new(window, cx).placeholder("Repository URL"));
        let git_clone_dest =
            cx.new(|cx| InputState::new(window, cx).placeholder("Destination directory"));
        let path_input = cx.new(|cx| InputState::new(window, cx).placeholder("File path"));
        let shortcut_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter commands or keys"));
        let shortcut_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let goto_input = cx.new(|cx| InputState::new(window, cx).placeholder("Line number"));
        let split_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Characters per line"));
        let count_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search term"));
        let mark_input = cx.new(|cx| InputState::new(window, cx).placeholder("Mark term"));
        let hash_input = cx.new(|cx| InputState::new(window, cx).placeholder("Text"));
        let column_text_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Text to insert"));
        let column_number_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Number to insert: start step"));
        let fif_pattern_input = cx.new(|cx| InputState::new(window, cx).placeholder("Find what"));
        let fif_replacement_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Replace with"));
        let fif_directory_input = cx.new(|cx| InputState::new(window, cx).placeholder("Directory"));
        let fif_filters_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filters, e.g. *.rs *.toml"));
        let fif_excluded_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Excluded filters"));
        let prefs_tab_input = cx.new(|cx| InputState::new(window, cx).placeholder("Tab size"));
        let prefs_recent_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Recent files limit"));
        let prefs_interval_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Snapshot interval (seconds)"));
        let prefs_backup_dir_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Backup directory"));
        let prefs_font_family_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Font family"));
        let prefs_font_size_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Font size"));
        let function_list_filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter symbols"));
        // Filter keystrokes re-render the panel's rows; the input owns
        // its own caret and selection rendering.
        cx.observe(&function_list_filter, |_: &mut Self, _, cx| cx.notify())
            .detach();
        let run_macro_times_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Times to run"));
        let save_macro_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Macro name"));
        let prefs_autoc_from_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("From Nth char"));
        let run_command_input = cx.new(|cx| InputState::new(window, cx).placeholder("Command"));
        let run_command_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Command name"));
        let switcher_query = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter open documents and recent files")
        });
        let menu_bar = AppMenuBar::new(cx);

        // Watches the open files for changes made outside the editor: the
        // registry starts empty and fills from the tab set below.
        let (watch_tx, watch_rx) = std::sync::mpsc::channel();
        let watch_registry: SharedWatchRegistry = Arc::new(Mutex::new(WatchRegistry::new()));
        {
            let registry = watch_registry.clone();
            std::thread::spawn(move || run_watcher(registry, watch_tx, WATCH_POLL_INTERVAL));
        }

        // The Folder as Workspace panel's tree state, and the signature
        // watcher that refreshes roots changed outside the editor, the
        // same polling pattern as the open-file watcher above.
        let (dir_watch_tx, dir_watch_rx) = std::sync::mpsc::channel();
        let dir_watch_registry: SharedDirWatchRegistry =
            Arc::new(Mutex::new(DirWatchRegistry::new()));
        {
            let registry = dir_watch_registry.clone();
            std::thread::spawn(move || {
                run_dir_watcher(registry, dir_watch_tx, WATCH_POLL_INTERVAL)
            });
        }
        let workspace_tree = cx.new(|cx| TreeState::new(cx));

        // The saved zoom applies to the whole window from the first frame.
        let zoom_level = preferences
            .editor
            .zoom_level
            .clamp(ZOOM_LEVEL_MIN, ZOOM_LEVEL_MAX) as f32;

        let mut shell = AppShell {
            tabs,
            active: 0,
            menu_bar,
            path_input,
            shortcut_filter_input,
            completion: None,
            completion_inserted: false,
            completion_keys_installed: false,
            mapper_tab: MapperTab::Menu,
            mapper_selection: None,
            shortcut_edit: None,
            shortcut_name_input,
            goto_input,
            split_input,
            count_input,
            mark_input,
            hash_input,
            column_text_input,
            column_number_input,
            fif_pattern_input,
            fif_replacement_input,
            fif_directory_input,
            fif_filters_input,
            fif_excluded_input,
            // The Find in Files flags start from the persisted search
            // preferences — the settings file's search section is what the
            // dialog remembers across runs; the in-memory copies below
            // carry the flags while the dialog lives and write back on
            // every run.
            fif_regex_mode: matches!(preferences.search.mode, npp_settings::SearchMode::Regex),
            fif_case_sensitive: !preferences.search.match_case,
            fif_whole_word: preferences.search.whole_word,
            update: UpdateHost::default(),
            whats_new_notes: None,
            whats_new_expanded: std::collections::BTreeSet::new(),
            pending_preferences: None,
            prefs_tab_input,
            prefs_recent_input,
            prefs_interval_input,
            prefs_backup_dir_input,
            prefs_font_family_input,
            prefs_font_size_input,
            fif_find_results: None,
            document_find_results: None,
            fif_replace_results: None,
            stats_flush_scheduled: false,
            switcher_selection: 0,
            switcher_query,
            switcher_matches: Vec::new(),
            switcher_origin: 0,
            recording: None,
            recorded_macro: None,
            playing_back: false,
            suppress_typed_recording: 0,
            run_macro_selection: 0,
            run_macro_until_eof: false,
            run_macro_times_input,
            save_macro_name_input,
            prefs_autoc_from_input,
            run_command_input,
            run_command_name_input,
            dialog: None,
            preferences,
            post_it: false,
            session,
            session_store,
            multi_select_flags: (false, false),
            watch_registry,
            backup,
            restoring: false,
            zoom_level,
            workspace_roots: Vec::new(),
            workspace_tree: workspace_tree.clone(),
            workspace_expanded: BTreeSet::new(),
            workspace_visible: false,
            function_list_visible: false,
            function_list_sort: false,
            function_list_filter,
            function_list_tab: 0,
            function_list: FunctionListStatus::NoParser,
            dir_watch_registry,
            clipboard_history: ClipboardHistory::new(),
            last_clipboard_text: None,
            split_view: None,
            sidebar_visible: false,
            sidebar_panel: SidebarPanel::Explorer,
            plugin_bridge: None,
            git: GitPanel::default(),
            git_generation: 0,
            git_refresh_scheduled: false,
            git_gutter_flush_scheduled: false,
            git_diff_selected: None,
            git_last_error: None,
            git_commit_message: git_commit_message.clone(),
            git_clone_url: git_clone_url.clone(),
            git_clone_dest: git_clone_dest.clone(),
        };
        window.set_rem_size(px(BASE_REM * zoom_level));

        let editors: Vec<Entity<EditorState>> =
            shell.tabs.iter().map(|tab| tab.editor.clone()).collect();
        for editor in editors {
            shell.watch_editor(editor, window, cx);
        }

        // The switcher's query field: every keystroke re-ranks the rows
        // the dialog shows. The previewing side of a selection change
        // lives in the navigation actions and row clicks, which have the
        // window the activation path needs.
        {
            let query = shell.switcher_query.clone();
            cx.observe(&query, |this, _, cx| {
                this.rebuild_switcher_matches(cx);
            })
            .detach();
        }

        // Restores the Folder as Workspace panel: roots that still exist
        // rescan now, the remembered expansion set re-derives each folder's
        // state, and the panel opens when at least one root survived, like
        // the reference's session restore.
        {
            shell.workspace_expanded = shell
                .session
                .workspace_expanded
                .iter()
                .filter(|path| path.is_dir())
                .cloned()
                .collect();
            let roots: Vec<PathBuf> = shell
                .session
                .workspace_roots
                .iter()
                .filter(|root| root.is_dir())
                .cloned()
                .collect();
            for root in &roots {
                shell
                    .workspace_roots
                    .push(WorkspaceRoot::scan(root.clone()));
            }
            shell.workspace_visible = !shell.workspace_roots.is_empty();
            shell.sidebar_visible = shell.workspace_visible;
            shell.sidebar_panel = SidebarPanel::Explorer;
            shell.rebuild_workspace_tree(cx);
            shell.sync_dir_watch_roots();
            // Restores the Function List panel's remembered state: the
            // panel reopens with the session, and the A-Z sorting comes
            // back with it, like the reference's panel persistence.
            shell.function_list_visible = shell.session.function_list_visible;
            shell.function_list_sort = shell.session.function_list_sort;
            if let Some(selected) = shell.session.workspace_selected.clone()
                && selected.is_file()
            {
                let id: SharedString = selected.to_string_lossy().into_owned().into();
                shell.workspace_tree.update(cx, |state, cx| {
                    if state.index_of(&id).is_some() {
                        state.reveal_item(&id, ScrollStrategy::Top, cx);
                    }
                });
            }
        }

        // Expansion events keep the remembered set in step with the tree;
        // the panel rebuilds from the set, so the state survives rescans
        // and restarts. The path is the item id, and the event fires from
        // the tree's own click and keyboard handling.
        cx.subscribe(&workspace_tree, |shell, _tree, event: &TreeEvent, cx| {
            let path = match event {
                TreeEvent::Expanded(id) => {
                    let path = PathBuf::from(id.as_ref());
                    shell.workspace_expanded.insert(path);
                    true
                }
                TreeEvent::Collapsed(id) => {
                    let path = PathBuf::from(id.as_ref());
                    shell.workspace_expanded.remove(&path);
                    false
                }
            };
            if path {
                shell.session.set_workspace_expanded(
                    &shell.workspace_expanded.iter().cloned().collect::<Vec<_>>(),
                );
            }
            cx.notify();
        })
        .detach();

        // Forwards workspace watcher events: a changed root rescans, a
        // vanished root retires, each reported once like the file watcher.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                // Same batch discipline as the file watcher: one shell
                // update per drain window, one tree rebuild per changed
                // root however many events arrived.
                let mut batch = Vec::new();
                loop {
                    match dir_watch_rx.try_recv() {
                        Ok(event) => batch.push(event),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return,
                    }
                }
                if !batch.is_empty() {
                    this.update_in(cx, |shell, window, cx| {
                        shell.handle_dir_watch_events(batch, window, cx);
                    })
                    .ok();
                }
                cx.background_executor()
                    .timer(WATCH_POLL_INTERVAL / 4)
                    .await;
            }
        })
        .detach();

        // Restores the bookmarks the previous session saved for these files.
        for index in 0..shell.tabs.len() {
            shell.restore_session_bookmarks(index, cx);
        }

        shell.sync_watch_registry();

        // The update system: cleans leftovers of an interrupted
        // update, starts the service thread, bridges its events, and
        // schedules the checks. A host without a cache directory
        // leaves everything else working.
        if let Some(dir) = npp_updater::install::InstallRequest::current_install_dir() {
            npp_updater::install::clean_interrupted_replacements(&dir);
        }
        let (mut update_host, update_events) = update::UpdateHost::start(
            npp_updater::current_build_identity(),
            npp_settings::user_updates_dir().ok(),
        );
        update_host.phase = update::HostPhase::Idle;
        if let Some(events) = update_events {
            shell.bridge_update_events(events, window, cx);
        }
        shell.update = update_host;
        shell.schedule_update_checks(window, cx);
        shell.present_whats_new_if_due(window, cx);

        // Forwards watcher events into the shell: one drain window's
        // worth of events becomes one shell update. The watcher's scan
        // reports a path once per cycle, but the drain window can span
        // several cycles — the batch coalesces to the latest state per
        // path, so the reader answers one prompt per file, not per
        // change. The receiving end lives in this loop; the watcher
        // thread stops when the application exits.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let mut batch = Vec::new();
                loop {
                    match watch_rx.try_recv() {
                        Ok(event) => batch.push(event),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return,
                    }
                }
                if !batch.is_empty() {
                    this.update_in(cx, |shell, window, cx| {
                        let latest = coalesce_watch_events(batch);
                        for event in latest {
                            shell.handle_watch_event(event, window, cx);
                        }
                    })
                    .ok();
                }
                cx.background_executor()
                    .timer(WATCH_POLL_INTERVAL / 4)
                    .await;
            }
        })
        .detach();

        // Crash recovery: snapshots a previous run left behind mean it did
        // not end cleanly. The user decides before anything is restored.
        if let Some(backup) = shell.backup.clone() {
            let snapshots = backup.load_all();
            if !snapshots.is_empty() {
                let count = snapshots.len();
                let receiver = window.prompt(
                    PromptLevel::Info,
                    &format!("Unsaved work from the previous session was found ({count} buffer(s)). Restore it?"),
                    None,
                    &["Discard", "Restore"],
                    cx,
                );
                cx.spawn_in(window, async move |this, cx| {
                    let restore = receiver.await == Ok(1);
                    this.update_in(cx, |shell, window, cx| {
                        if restore {
                            shell.restore_snapshots(snapshots, window, cx);
                        } else if let Some(backup) = shell.backup.clone() {
                            let _ = backup.clear_all();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }

        // The command line's -n/-c/-p cursor lands on the last opened
        // file, the reference's switchToFile(lastOpened) target, with its
        // GOTOLINE / FINDCOLUMN / GOTOPOS clamping.
        if let Some(cursor) = startup.cursor
            && !shell.tabs.is_empty()
        {
            shell.active = shell.tabs.len() - 1;
            let editor = shell.tabs[shell.active].editor.clone();
            let offset = launch_cursor_offset(cursor, &editor.read(cx).text().clone());
            editor.update(cx, |state, cx| {
                state.set_selected_range(offset..offset, cx);
            });
        }

        // The snapshot pass: every interval, buffers with unsaved work are
        // written to the backup directory off the UI thread; buffers whose
        // work has been saved since the last pass drop their snapshots.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let interval = this
                    .update(cx, |shell, _cx| {
                        Duration::from_secs(u64::from(
                            shell.preferences.general.snapshot_interval_seconds,
                        ))
                    })
                    .unwrap_or(Duration::from_secs(130));
                cx.background_executor().timer(interval).await;

                let Some(backup) = this
                    .update(cx, |shell, _cx| shell.backup.clone())
                    .ok()
                    .flatten()
                else {
                    return;
                };
                let work = this
                    .update_in(cx, |shell, _window, cx| shell.collect_snapshots(cx))
                    .ok();
                if let Some((documents, removed)) = work {
                    cx.background_executor()
                        .spawn(async move {
                            for key in removed {
                                let _ = backup.remove(&key);
                            }
                            for document in documents {
                                let _ = backup.save(&document);
                            }
                        })
                        .detach();
                }
            }
        })
        .detach();

        // The clipboard poll: the reference's Clipboard History panel hooks
        // the system clipboard viewer; the poll is the portable equivalent,
        // recording every new text the system clipboard holds — including
        // copies made outside the editor — into the ring.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(CLIPBOARD_POLL_INTERVAL)
                    .await;
                // An update failure means the shell is gone; stop polling.
                // A missing clipboard is an ordinary poll result, not a
                // stop.
                if this
                    .update_in(cx, |shell, _window, cx| {
                        shell.poll_clipboard_history(cx);
                    })
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();

        shell
    }

    /// Builds one tab from a startup document: its editor state plus the
    /// format metadata and statistics computed from the loaded text.
    fn build_tab(
        startup: &StartupDocument,
        preferences: &Preferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DocumentTab {
        let language = startup
            .opened
            .as_ref()
            .and_then(|opened| language_for_path(&opened.path));

        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .line_number(preferences.editor.show_line_numbers)
                .soft_wrap(preferences.editor.word_wrap)
                .show_whitespaces(preferences.editor.show_whitespace)
                .indent_guides(preferences.editor.indent_guides)
                .smart_indent(preferences.editor.smart_indent)
                .tab_size(TabSize {
                    tab_size: usize::from(preferences.editor.tab_size),
                    hard_tabs: !preferences.editor.insert_spaces,
                })
                .folding(true)
                // The editor's built-in search panel answers the Search and
                // Replace actions (Ctrl+F / Ctrl+H): find, replace, whole
                // word, and match case, matching as the query is typed.
                .searchable(true)
                // A comfortable bottom overscroll: the caret can park a
                // couple of rows past the document end, so the working
                // line never sticks to the window's bottom edge.
                .scroll_beyond_last_line(Some(2))
                // Keep a margin of context rows around the caret when
                // scrolling reveals it, the vertical-scroll-margin most
                // modern editors carry.
                .cursor_surrounding_lines(Some(3));
            if let Some(language) = language {
                state = state.language(language.highlighter());
            }
            state.set_value(startup.text.clone(), window, cx);
            // The session's remembered reading position comes back with the
            // restored content: the caret lands where it sat, clamped into
            // the text, and the viewport returns to its remembered offset.
            // The offset is approximate across runs (fonts and zoom can
            // change); the editor clamps it into the document.
            if let Some(view) = &startup.view
                && let Some(caret) = restore_caret_offset(view.caret as usize, state.text())
            {
                state.set_selected_range(caret..caret, cx);
                state.set_scroll_y_f64(view.scroll_y as f64, cx);
            }
            // The first-party syntax engine serves the highlighting for
            // the languages it covers, installed before the editor's own
            // machinery would take the slot.
            state.set_highlighter_factory(crate::syntax_bridge::highlighter_factory(), cx);
            // `-ro` opens the buffer read-only for the session, like the
            // Edit → Read-Only toggle's editor half.
            if startup.read_only {
                state.set_readonly(true, cx);
            }
            state
        });

        let census = census_for(editor.read(cx).text());
        let stats = document_stats(&engine_view(editor.read(cx).text()));
        let macro_snapshot_rope = editor.read(cx).text().clone();
        let macro_snapshot_selection = editor.read(cx).selected_range();
        DocumentTab {
            editor,
            document: startup.opened.clone(),
            language: None,
            pending_encoding: None,
            read_only: startup.read_only,
            snapshot_key: None,
            modified: false,
            census,
            stats,
            revision: 0,
            stats_stale: false,
            bookmarks: Vec::new(),
            style_decorations: None,
            smart_decorations: None,
            smart_term: None,
            bookmark_decorations: None,
            mark_decorations: None,
            brace_decorations: None,
            brace_pair: None,
            macro_snapshot_rope,
            macro_snapshot_selection,
            git_decorations: None,
        }
    }

    /// Marks the shell for repaint on every editor event and keeps the
    /// tab's state in step with the buffer: the modified flag on content
    /// changes, and the brace-match fill on every caret move. Attached once
    /// per tab.
    fn watch_editor(
        &mut self,
        editor: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entity_id = editor.entity_id();
        cx.observe(&editor, move |this, _, cx| {
            this.update_brace_highlight(entity_id, cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(
            &editor,
            |this: &mut Self, editor, event: &InputEvent, cx: &mut Context<Self>| {
                let changed = matches!(event, InputEvent::Change);
                let changed_entity = editor.entity_id();
                // The modified flag flips inside the tab borrow; the
                // savepoint push runs after it ends.
                let mut was_clean = false;
                if let Some(tab) = this
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.editor.entity_id() == changed_entity)
                    && changed
                    && !this.restoring
                {
                    was_clean = !tab.modified;
                    tab.modified = true;
                    // Every content change advances the tab's revision:
                    // deferred background work matches its captured
                    // revision against this one before applying, so a
                    // slow result never lands on a newer buffer.
                    tab.revision += 1;
                    let rope = tab.editor.read(cx).text();
                    if rope.len_chars() <= CENSUS_INLINE_LIMIT {
                        tab.census = census_for(rope);
                        tab.stats = document_stats(&engine_view(rope));
                    } else {
                        // Large buffers defer: the recompute runs on a
                        // background thread once typing pauses, and the
                        // result applies only if the revision still
                        // holds. Until then the flag marks the work as
                        // pending instead of the totals going stale until
                        // the next save.
                        tab.stats_stale = true;
                        this.schedule_stats_flush(cx);
                    }
                }
                if was_clean {
                    // The bridge's savepoint notification follows
                    // the app's dirty state (Phase A: the app owns
                    // the savepoint).
                    this.observe_bridge_savepoint(true);
                }
                cx.notify();
            },
        )
        .detach();
        // The macro recorder: every edit event carries the precise byte
        // ranges of what was removed and inserted, so typed steps are
        // classified without diffing guesses. The completion observer
        // shares the event and needs the window for the inserts it makes.
        cx.subscribe_in(&editor, window, {
            let editor = editor.clone();
            move |this: &mut Self,
                  _: &Entity<EditorState>,
                  event: &InputEditsEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                this.observe_macro_edits(&editor, event, cx);
                this.observe_completion_edits(&editor, event, window, cx);
                // The split view's clone pane mirrors the active tab's
                // edits; clone-side edits travel the other way through
                // the clone's own subscription.
                this.sync_split_from_primary(&editor, event, window, cx);
                // The plugin bridge's forward mirror and notification
                // pump see the same stream, and its host snapshot
                // stays fresh for the window procedures' queries.
                this.observe_bridge_edits(&editor, event);
                this.refresh_plugin_bridge_snapshot(cx);
            }
        })
        .detach();
    }

    /// Pushes the bridge's savepoint notification for the active
    /// document (the dirty transition the reference reports as
    /// `SCN_SAVEPOINTLEFT`/`…REACHED`).
    fn observe_bridge_savepoint(&mut self, dirty: bool) {
        if let Some(bridge) = self.plugin_bridge.as_mut() {
            bridge.observe_savepoint(ViewId::Main, dirty);
        }
    }

    /// Schedules the one-shot deferred-stats flush: a short debounce so a
    /// burst of edits (typing, a paste) computes once instead of once per
    /// keystroke.
    fn schedule_stats_flush(&mut self, cx: &mut Context<Self>) {
        if self.stats_flush_scheduled {
            return;
        }
        self.stats_flush_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STATS_FLUSH_DEBOUNCE).await;
            this.update(cx, |shell, cx| {
                shell.stats_flush_scheduled = false;
                shell.flush_dirty_stats(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Recomputes the census and stats of every tab whose deferred work
    /// is pending: a background thread builds the engine document and
    /// walks it, and the result applies only when the tab's revision
    /// still matches the snapshot's. Tabs that kept editing while the
    /// computation ran stay stale and the flush reschedules, so the
    /// totals converge as soon as typing pauses.
    fn flush_dirty_stats(&mut self, cx: &mut Context<Self>) {
        let pending: Vec<(usize, u64, Rope)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.stats_stale)
            .map(|(index, tab)| (index, tab.revision, tab.editor.read(cx).text().clone()))
            .collect();
        if pending.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            for (index, revision, rope) in pending {
                let result = cx
                    .background_executor()
                    .spawn_with_priority(Priority::Low, async move {
                        let engine = npp_core::from_chunks(rope.chunks());
                        (
                            npp_core::line_ending_census(&engine),
                            document_stats(&engine),
                        )
                    })
                    .await;
                this.update(cx, |shell, cx| {
                    let (is_stale, matches_revision) = shell
                        .tabs
                        .get(index)
                        .map(|tab| (tab.stats_stale, tab.revision == revision))
                        .unwrap_or((false, false));
                    // The revision guard: anything the tab did since the
                    // snapshot makes this result stale, and the flag
                    // stays set so a fresh capture follows the debounce.
                    if let Some(tab) = shell.tabs.get_mut(index)
                        && is_stale
                        && matches_revision
                    {
                        (tab.census, tab.stats) = result;
                        tab.stats_stale = false;
                    } else if is_stale {
                        shell.schedule_stats_flush(cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// The visible tab.
    fn tab(&self) -> &DocumentTab {
        &self.tabs[self.active]
    }

    /// The visible tab, mutably.
    fn tab_mut(&mut self) -> &mut DocumentTab {
        &mut self.tabs[self.active]
    }

    /// The visible tab's editor state. Every editor read and write in the
    /// shell goes through here so commands act on the active document.
    fn editor(&self) -> &Entity<EditorState> {
        &self.tab().editor
    }

    /// The visible tab's document metadata, when it has a file.
    fn opened(&self) -> Option<&OpenedDocument> {
        self.tab().document.as_ref()
    }

    /// The paths of every tab that has one, in tab order.
    fn open_paths(&self) -> Vec<PathBuf> {
        self.tabs
            .iter()
            .filter_map(|tab| tab.document.as_ref().map(|document| document.path.clone()))
            .collect()
    }

    /// The branded title-bar row: the mark, the product name, the active
    /// document and its folder, and the Unsaved chip — the reference's
    /// title-bar branding — beside the platform caption buttons.
    fn title_bar_content(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tab = self.tab();
        let name = tab.display_name();
        let folder = tab
            .document
            .as_ref()
            .and_then(|document| document.path.parent())
            .map(|parent| parent.display().to_string());
        let modified = tab.modified;

        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .text_size(px(13.))
            .child(
                // The mark: a rounded accent tile with the product
                // initial, standing in for the prototype's logo asset.
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.))
                    .rounded(px(4.))
                    .bg(theme.accent)
                    .text_color(theme.accent_foreground)
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .child("N"),
            )
            .child(div().font_weight(FontWeight::MEDIUM).child(APP_NAME))
            .child(div().text_color(theme.muted_foreground).child("—"))
            .child(div().font_weight(FontWeight::MEDIUM).child(name))
            .children(folder.map(|folder| {
                div()
                    .text_color(theme.muted_foreground)
                    .child(format!("• {folder}"))
                    .into_any_element()
            }))
            .children(modified.then(|| {
                div()
                    .px(px(6.))
                    .py(px(1.))
                    .rounded(px(4.))
                    .text_size(px(11.))
                    .bg(theme.accent)
                    .text_color(theme.accent_foreground)
                    .child("Unsaved")
                    .into_any_element()
            }))
    }

    /// Switches to the tab at `index`, focusing its editor.
    fn switch_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = index.min(self.tabs.len().saturating_sub(1));
        if index == self.active {
            return;
        }
        // A completion popup belongs to one tab; switching away closes
        // it, like the reference's list losing its anchor.
        self.close_word_completion(cx);
        self.active = index;
        // The split view's clone pane follows the tab the reader is on.
        self.refresh_split_view(window, cx);
        // The plugin bridge's engine mirror re-binds to the newly
        // active tab (the design's Phase A view switching).
        if let Some(bridge) = self.plugin_bridge.as_mut() {
            bridge.rebind(ViewId::Main);
        }
        self.refresh_plugin_bridge_snapshot(cx);
        let editor = self.tab().editor.clone();
        editor.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        // The Git panel describes the repository around the active
        // document; a tab in another repository refreshes it, and the
        // gutter indicators of the newly active tab follow the flush.
        let lookup_changed = self.git_lookup_dir_changed();
        if lookup_changed {
            self.schedule_git_refresh(cx);
        }
        self.git.gutters_dirty = true;
        self.schedule_git_gutter_flush(cx);
        cx.notify();
    }

    /// Activates the next (or previous) tab, wrapping around the strip.
    fn cycle_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() < 2 {
            return;
        }
        let count = self.tabs.len();
        let next = if forward {
            (self.active + 1) % count
        } else {
            (self.active + count - 1) % count
        };
        self.switch_tab(next, window, cx);
    }

    /// Adds a tab loaded from disk and activates it, reporting load
    /// failures in a dialog. The content lands in a pristine untitled tab
    /// when one exists instead of stacking an empty tab behind the file.
    fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // A file already open comes to the front; the reference focuses the
        // existing tab instead of opening a second view of the same file.
        if let Some(index) = self.tabs.iter().position(|tab| {
            tab.document
                .as_ref()
                .is_some_and(|document| document.path == path)
        }) {
            self.switch_tab(index, window, cx);
            return;
        }

        match Self::load_file(&path) {
            Ok((text, detection)) => {
                let target = if self.tabs.len() == 1 && self.tabs[0].is_pristine(cx) {
                    0
                } else {
                    self.push_tab(DocumentTab {
                        editor: cx.new(|cx| {
                            let mut state = EditorState::new(window, cx)
                                .line_number(self.preferences.editor.show_line_numbers)
                                .soft_wrap(self.preferences.editor.word_wrap)
                                .show_whitespaces(self.preferences.editor.show_whitespace)
                                .indent_guides(self.preferences.editor.indent_guides)
                                .smart_indent(self.preferences.editor.smart_indent)
                                .tab_size(TabSize {
                                    tab_size: usize::from(self.preferences.editor.tab_size),
                                    hard_tabs: !self.preferences.editor.insert_spaces,
                                })
                                .folding(true)
                                .searchable(true);
                            state.set_value(String::new(), window, cx);
                            state
                        }),
                        document: None,
                        language: None,
                        pending_encoding: None,
                        read_only: false,
                        snapshot_key: None,
                        modified: false,
                        census: LineEndingCensus::default(),
                        stats: DocumentStats::default(),
                        revision: 0,
                        stats_stale: false,
                        bookmarks: Vec::new(),
                        style_decorations: None,
                        smart_decorations: None,
                        smart_term: None,
                        bookmark_decorations: None,
                        mark_decorations: None,
                        brace_decorations: None,
                        brace_pair: None,
                        macro_snapshot_rope: Rope::from_str(""),
                        macro_snapshot_selection: 0..0,
                        git_decorations: None,
                    })
                };
                let opened = OpenedDocument {
                    path,
                    detection,
                    selected: None,
                };
                self.load_tab_content(target, text, Some(opened), window, cx);
                self.watch_editor(self.tabs[target].editor.clone(), window, cx);
                self.switch_tab(target, window, cx);
                let current = self.tabs[target]
                    .document
                    .as_ref()
                    .map(|document| document.path.clone());
                if let Some(path) = current {
                    self.record_recent(&path, cx);
                }
            }
            Err(problem) => {
                report_problem("Open failed", &problem, window, cx);
            }
        }
    }

    /// Appends a tab and returns its index.
    fn push_tab(&mut self, tab: DocumentTab) -> usize {
        self.tabs.push(tab);
        self.tabs.len() - 1
    }

    /// Starts a fresh, empty untitled tab, reusing the active tab when it
    /// is still pristine so Ctrl+N does not stack empty tabs.
    fn new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.is_pristine(cx)) {
            self.switch_tab(index, window, cx);
            return;
        }
        let startup = StartupDocument {
            text: String::new(),
            opened: None,
            read_only: false,
            view: None,
        };
        let tab = Self::build_tab(&startup, &self.preferences.clone(), window, cx);
        let index = self.push_tab(tab);
        self.watch_editor(self.tabs[index].editor.clone(), window, cx);
        self.switch_tab(index, window, cx);
    }

    /// Replaces the tab at `index` with a fresh untitled buffer.
    fn reset_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let startup = StartupDocument {
            text: String::new(),
            opened: None,
            read_only: false,
            view: None,
        };
        let preferences = self.preferences.clone();
        self.remove_tab_snapshot(index);
        self.tabs[index].dispose_decorations(&mut *cx);
        self.tabs[index] = Self::build_tab(&startup, &preferences, window, cx);
        self.watch_editor(self.tabs[index].editor.clone(), window, cx);
        // A split pane over the tab the reader is on follows the reset.
        if index == self.active {
            self.refresh_split_view(window, cx);
        }
    }

    /// Replaces the whole buffer and the document metadata behind the tab
    /// at `index`.
    ///
    /// `restoring` keeps the Change events this triggers from marking the
    /// fresh buffer as modified.
    fn load_tab_content(
        &mut self,
        index: usize,
        text: String,
        opened: Option<OpenedDocument>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = opened
            .as_ref()
            .and_then(|document| language_for_path(&document.path));

        self.restoring = true;
        self.tabs[index].editor.update(cx, |state, cx| {
            if let Some(language) = language {
                state.set_highlighter(language.highlighter(), cx);
            } else {
                // A buffer without a file loses any highlighter the
                // previous content had.
                state.set_highlighter("plaintext", cx);
            }
            state.set_value(text, window, cx);
        });
        self.restoring = false;
        // A split pane over the active tab follows the new content.
        if index == self.active {
            self.refresh_split_view(window, cx);
        }
        let tab = &mut self.tabs[index];
        tab.document = opened;
        tab.language = None;
        tab.pending_encoding = None;
        tab.modified = false;
        // Styled occurrences and bookmarks belong to the replaced text; the
        // collections are emptied so no stale mark survives a document swap.
        if let Some(handle) = &tab.style_decorations {
            handle.clear(cx);
        }
        tab.bookmarks.clear();
        if let Some(handle) = &tab.bookmark_decorations {
            handle.clear(cx);
        }
        if let Some(handle) = &tab.mark_decorations {
            handle.clear(cx);
        }
        tab.brace_pair = None;
        if let Some(handle) = &tab.brace_decorations {
            handle.clear(cx);
        }
        tab.smart_term = None;
        if let Some(handle) = &tab.smart_decorations {
            handle.clear(cx);
        }
        tab.census = census_for(tab.editor.read(cx).text());
        tab.stats = document_stats(&engine_view(tab.editor.read(cx).text()));
        // The content swap is one revision step; the deferred background
        // work starts from the new baseline.
        tab.revision += 1;
        tab.stats_stale = false;

        // A file the operating system marks read-only loads as a read-only
        // buffer, the reference's `isSysReadOnly` handling: the in-app
        // Edit → Read-Only toggle can still be changed, but the disk
        // attribute keeps refusing the save until it is cleared.
        tab.read_only = tab
            .document
            .as_ref()
            .is_some_and(|document| file_is_read_only(&document.path));
        let editor = tab.editor.clone();
        let read_only = tab.read_only;
        editor.update(cx, |state, cx| {
            state.set_readonly(read_only, cx);
        });

        // The bookmarks the session remembered for this file come back with
        // the document; lines the file no longer has are dropped.
        self.restore_session_bookmarks(index, cx);
        self.sync_watch_registry();
        // The buffer content was replaced from disk, so any snapshot of
        // the previous content is stale.
        self.discard_tab_snapshot(index);
        // The macro recorder's diff baseline follows the swap explicitly:
        // a freshly built tab is not subscribed yet, so it would otherwise
        // keep an empty baseline and misclassify the first typed edit.
        let rope = self.tabs[index].editor.read(cx).text().clone();
        let selection = self.tabs[index].editor.read(cx).selected_range();
        self.tabs[index].macro_snapshot_rope = rope;
        self.tabs[index].macro_snapshot_selection = selection;
        cx.notify();
    }

    /// Closes the tab at `index`, asking about unsaved changes first.
    ///
    /// Closing the last tab leaves a fresh untitled buffer, like the
    /// reference: the window never ends up without an editor.
    fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_discard_changes_for(
            index,
            move |shell, window, cx| {
                let count = shell.tabs.len();
                if count == 1 {
                    shell.reset_tab(0, window, cx);
                    shell.active = 0;
                    shell.sync_session(cx);
                    cx.notify();
                    return;
                }
                shell.tabs[index].dispose_decorations(&mut *cx);
                shell.remove_tab_snapshot(index);
                shell.tabs.remove(index);
                if index == shell.active {
                    // The active tab's slot now belongs to the tab that
                    // slid into it — the one under the reader's mouse for
                    // consecutive closes.
                    shell.active = index.min(shell.tabs.len() - 1);
                } else if shell.active > index {
                    // A background tab closed: the reader's tab slid one
                    // slot left, and focus stays exactly where it was.
                    shell.active -= 1;
                }
                shell.sync_session(cx);
                cx.notify();
            },
            window,
            cx,
        );
    }

    /// Closes every tab, keeping a fresh untitled buffer afterwards.
    fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_discard_any(
            move |shell, window, cx| {
                let count = shell.tabs.len();
                for index in (0..count).rev() {
                    shell.tabs[index].dispose_decorations(&mut *cx);
                    shell.remove_tab_snapshot(index);
                }
                shell.tabs.clear();
                shell.reset_tab(0, window, cx);
                shell.active = 0;
                shell.sync_session(cx);
                cx.notify();
            },
            window,
            cx,
        );
    }

    /// Closes every tab except the active one, asking once when any of
    /// them has unsaved changes.
    fn close_all_but_this(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keep = self.active;
        self.confirm_discard_any_except(
            keep,
            move |shell, _window, cx| {
                let count = shell.tabs.len();
                for index in (0..count).rev() {
                    if index != keep {
                        shell.tabs[index].dispose_decorations(&mut *cx);
                        shell.remove_tab_snapshot(index);
                        shell.tabs.remove(index);
                    }
                }
                shell.active = keep.min(shell.tabs.len() - 1);
                shell.sync_session(cx);
                cx.notify();
            },
            window,
            cx,
        );
    }

    /// Closes every tab to the right of `index`, asking once when any of
    /// them has unsaved changes; the tab at `index` (and everything left
    /// of it) stays untouched whether it is active or not.
    fn close_to_right(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_discard_any_beyond(
            index,
            move |shell, _window, cx| {
                let count = shell.tabs.len();
                for victim in ((index + 1)..count).rev() {
                    shell.tabs[victim].dispose_decorations(&mut *cx);
                    shell.remove_tab_snapshot(victim);
                }
                shell.tabs.truncate(index + 1);
                if shell.active > index {
                    shell.active = index;
                }
                shell.sync_session(cx);
                cx.notify();
            },
            window,
            cx,
        );
    }

    /// Applies a drag reorder from the tab strip: `to` is the slot the
    /// dragged tab occupies once the move has taken it out of `from`
    /// (the bar computes the side of the drop). The dragged document
    /// stays active and follows its tab, the way browser tabs behave.
    fn reorder_tab(
        &mut self,
        from: usize,
        to: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = active_after_reorder(self.active, from, to);
        self.sync_session(cx);
        cx.notify();
    }

    /// Saves every modified tab that has a path; untitled ones are
    /// reported because each needs its own Save As prompt.
    fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut untitled: Vec<String> = Vec::new();
        for index in 0..self.tabs.len() {
            let (modified, has_path, name) = {
                let tab = &self.tabs[index];
                (tab.modified, tab.document.is_some(), tab.display_name())
            };
            if !modified {
                continue;
            }
            if has_path {
                let path = self.tabs[index]
                    .document
                    .as_ref()
                    .map(|document| document.path.clone())
                    .unwrap_or_default();
                self.write_tab_document(index, &path, EndOfLinePolicy::Preserve, window, cx);
            } else {
                untitled.push(name);
            }
        }
        if !untitled.is_empty() {
            report_info(
                "Save All",
                &format!(
                    "Saved every named document. {} still need{} Save As: {}",
                    untitled.len(),
                    if untitled.len() == 1 { "s" } else { "" },
                    untitled.join(", ")
                ),
                window,
                cx,
            );
        }
        self.sync_session(cx);
        cx.notify();
    }

    /// Persists the session's open-file list to match the current tabs.
    fn sync_session(&mut self, cx: &mut Context<Self>) {
        let paths = self.open_paths();
        self.session.set_last_open_files(paths);
        // Every open file's reading position rides along with the session,
        // so a restored run opens where this one left off — the caret and
        // the viewport, not just the file list.
        let views: Vec<(PathBuf, npp_settings::StoredViewState)> = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let document = tab.document.as_ref()?;
                let editor = tab.editor.read(cx);
                Some((
                    document.path.clone(),
                    npp_settings::StoredViewState {
                        caret: editor.selected_range().start as u64,
                        scroll_y: editor.scroll_y_f64().round() as i64,
                    },
                ))
            })
            .collect();
        for (path, view) in views {
            self.session.set_view_state(path, view);
        }
        self.session.set_workspace_roots(
            &self
                .workspace_roots
                .iter()
                .map(|root| root.path.clone())
                .collect::<Vec<_>>(),
        );
        self.session
            .set_workspace_expanded(&self.workspace_expanded.iter().cloned().collect::<Vec<_>>());
        let selected = self
            .workspace_tree
            .read(cx)
            .selected_entry()
            .map(|entry| PathBuf::from(entry.item().id.as_ref()));
        self.session.set_workspace_selected(selected.as_deref());
        self.session.function_list_visible = self.function_list_visible;
        self.session.function_list_sort = self.function_list_sort;
        if let Some(store) = &self.session_store
            && let Err(error) =
                store.save(&self.session, self.preferences.general.recent_files_limit)
        {
            eprintln!("could not save session state: {error}");
        }
        self.sync_watch_registry();
    }

    /// Opens the Open Folder as Workspace prompt with the field cleared,
    /// like the reference's folder picker starts from a blank selection.
    fn open_workspace_root_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.path_input.update(cx, |state, cx| {
            state.set_value(String::new(), window, cx);
        });
        self.dialog = Some(DialogKind::OpenWorkspaceRoot);
        cx.notify();
    }

    /// Adds one workspace root the way the reference's `addRootFolder`
    /// does: a duplicate no-ops, a sub-folder of a root is revealed in the
    /// tree, a folder containing a root is refused with the reference's
    /// message, and anything else scans and joins the panel.
    fn add_workspace_root(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // Canonicalize when possible so the containment checks compare
        // like-for-like paths even when the path came through a symlink or
        // a redundant component.
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !path.is_dir() {
            report_problem(
                "Folder as Workspace",
                &format!("the folder {} does not exist", path.display()),
                window,
                cx,
            );
            return;
        }
        let existing: Vec<PathBuf> = self
            .workspace_roots
            .iter()
            .map(|root| root.path.clone())
            .collect();
        match evaluate_new_root(&existing, &path) {
            RootAdd::Duplicate => {}
            RootAdd::InsideExisting(_) => {
                // The folder belongs to a root already: reveal it in the
                // tree instead of adding a second root, exactly like the
                // reference's `isRelatedRootFolder` path.
                self.workspace_visible = true;
                self.sidebar_visible = true;
                self.sidebar_panel = SidebarPanel::Explorer;
                self.reveal_workspace_path(&path, cx);
                report_info(
                    "Folder as Workspace",
                    &format!(
                        "{} is already part of the workspace; it was revealed in the panel",
                        path.display()
                    ),
                    window,
                    cx,
                );
            }
            RootAdd::ContainsExisting(contained) => {
                report_problem(
                    "Folder as Workspace",
                    &format!(
                        "a sub-folder of the folder you want to add exists ({})\n\
                         please remove its root from the panel before adding {}",
                        contained.display(),
                        path.display()
                    ),
                    window,
                    cx,
                );
            }
            RootAdd::Ready => {
                self.workspace_roots.push(WorkspaceRoot::scan(path.clone()));
                self.workspace_visible = true;
                self.sidebar_visible = true;
                self.sidebar_panel = SidebarPanel::Explorer;
                self.rebuild_workspace_tree(cx);
                if let Ok(mut registry) = self.dir_watch_registry.lock() {
                    registry.insert(path.clone());
                }
                self.reveal_workspace_path(&path, cx);
                self.sync_session(cx);
            }
        }
        cx.notify();
    }

    /// Reveals the item for `path` in the workspace tree, keeping the
    /// selection on the folder the user just added.
    fn reveal_workspace_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let id: SharedString = path.to_string_lossy().into_owned().into();
        self.workspace_tree.update(cx, |state, cx| {
            if state.index_of(&id).is_some() {
                state.reveal_item(&id, ScrollStrategy::Center, cx);
            }
        });
    }

    /// Removes every workspace root and hides the panel (File → Close
    /// Folder as Workspace; the reference panel's Remove All button).
    fn close_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_roots.is_empty() {
            return;
        }
        self.workspace_roots.clear();
        self.workspace_visible = false;
        self.workspace_expanded.clear();
        self.rebuild_workspace_tree(cx);
        self.sync_dir_watch_roots();
        self.sync_session(cx);
        report_info(
            "Folder as Workspace",
            "all root folders were removed from the panel",
            window,
            cx,
        );
        cx.notify();
    }

    /// Shows or hides the panel without dropping the roots (View → Folder
    /// as Workspace toggle).
    fn toggle_workspace_panel(&mut self, cx: &mut Context<Self>) {
        if self.workspace_roots.is_empty() {
            return;
        }
        self.workspace_visible = !self.workspace_visible;
        // Opening the workspace brings the sidebar's Explorer body with
        // it, so the tree is never open behind a closed column.
        if self.workspace_visible {
            self.sidebar_visible = true;
            self.sidebar_panel = SidebarPanel::Explorer;
        }
        cx.notify();
    }

    /// Toggles the Function List panel: opening it parses the active
    /// tab; closing keeps the rows for a quick reopen.
    fn toggle_function_list(&mut self, cx: &mut Context<Self>) {
        self.function_list_visible = !self.function_list_visible;
        if self.function_list_visible {
            self.refresh_function_list(cx);
        } else {
            cx.notify();
        }
    }

    /// Reparses the active tab's symbols for the Function List panel,
    /// the reference's reload: the tab index is stamped so the render
    /// staleness check can skip no-op refreshes.
    fn refresh_function_list(&mut self, cx: &mut Context<Self>) {
        self.function_list_tab = self.active;
        self.function_list = match self.tab().language().and_then(function_list_language) {
            None => FunctionListStatus::NoParser,
            Some(language) => {
                let rope = self.editor().read(cx).text();
                if rope.len() > PARSE_CAP_BYTES {
                    FunctionListStatus::TooLarge
                } else {
                    match parse_functions(language, &rope.to_string()) {
                        npp_function_list::FunctionListResult::Entries(entries) => {
                            FunctionListStatus::Fresh(entries)
                        }
                        npp_function_list::FunctionListResult::NoParser => {
                            FunctionListStatus::NoParser
                        }
                        npp_function_list::FunctionListResult::TooLarge => {
                            FunctionListStatus::TooLarge
                        }
                    }
                }
            }
        };
        cx.notify();
    }

    /// Jumps the editor to the Function List row's symbol: the caret
    /// lands on the identifier and takes focus, like the reference
    /// panel's click-through navigation.
    fn goto_function_list_position(
        &mut self,
        position: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor().update(cx, |state, cx| {
            state.set_selected_range(position..position, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Rescans every root from disk and rebuilds the tree, keeping the
    /// remembered expansion and selection (the panel's Refresh).
    fn refresh_workspace(&mut self, cx: &mut Context<Self>) {
        for root in &mut self.workspace_roots {
            *root = WorkspaceRoot::scan(root.path.clone());
        }
        self.rebuild_workspace_tree(cx);
        self.sync_dir_watch_roots();
        cx.notify();
    }

    /// Removes the workspace root at `index` (the reference panel's Remove
    /// button, which removes the root the selected item belongs to).
    fn remove_workspace_root(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(removed) = self.workspace_roots.get(index).cloned() {
            self.workspace_roots.remove(index);
            self.rebuild_workspace_tree(cx);
            if let Ok(mut registry) = self.dir_watch_registry.lock() {
                registry.remove(&removed.path);
            }
            if self.workspace_roots.is_empty() {
                self.workspace_visible = false;
            }
            self.sync_session(cx);
            cx.notify();
        }
    }

    /// Removes the workspace root whose path is `root_path` (the panel's
    /// right-click Remove entry for a root row).
    fn remove_workspace_root_at_path(&mut self, root_path: &Path, cx: &mut Context<Self>) {
        if let Some(index) = self
            .workspace_roots
            .iter()
            .position(|root| root.path == root_path)
        {
            self.remove_workspace_root(index, cx);
        }
    }

    /// Reveals `path` in the platform file manager: Explorer selects a
    /// file path, Finder's `open -R` reveals, xdg-open has no selection
    /// concept and opens the folder. Shared by File → Open Containing
    /// Folder and the workspace panel's context menu.
    fn reveal_path_in_file_manager(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = path
            .parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let spawned = match std::env::consts::OS {
            "windows" => std::process::Command::new("explorer").arg(path).spawn(),
            "macos" => std::process::Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn(),
            _ => std::process::Command::new("xdg-open").arg(&folder).spawn(),
        };
        if let Err(error) = spawned {
            report_problem(
                "Open Containing Folder",
                &format!("could not open {}: {error}", folder.display()),
                window,
                cx,
            );
        }
    }

    /// Rebuilds the component tree from the scanned roots, re-applying the
    /// remembered expansion and keeping the selected row across rescans.
    fn rebuild_workspace_tree(&mut self, cx: &mut Context<Self>) {
        let items = tree_items(&self.workspace_roots, &self.workspace_expanded);
        let selected_id: Option<SharedString> = self
            .workspace_tree
            .read(cx)
            .selected_entry()
            .map(|entry| entry.item().id.clone());
        self.workspace_tree.update(cx, |state, cx| {
            state.set_items(items, cx);
            if let Some(id) = &selected_id
                && let Some(index) = state.index_of(id)
            {
                state.set_selected_index(Some(index), cx);
            }
        });
    }

    /// Points the signature watcher at exactly the current roots.
    fn sync_dir_watch_roots(&mut self) {
        let roots: Vec<PathBuf> = self
            .workspace_roots
            .iter()
            .map(|root| root.path.clone())
            .collect();
        if let Ok(mut registry) = self.dir_watch_registry.lock() {
            registry.set_roots(&roots);
        }
    }

    /// One reported workspace change: a changed root rescans, a vanished
    /// root retires with a report, each exactly once.
    fn handle_dir_watch_event(
        &mut self,
        event: DirWatchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root_path = event.root().to_path_buf();
        match event {
            DirWatchEvent::Changed(_) => {
                if let Some(index) = self
                    .workspace_roots
                    .iter()
                    .position(|root| root.path == root_path)
                {
                    self.workspace_roots[index] = WorkspaceRoot::scan(root_path);
                    self.rebuild_workspace_tree(cx);
                }
            }
            DirWatchEvent::Gone(_) => {
                if let Some(index) = self
                    .workspace_roots
                    .iter()
                    .position(|root| root.path == root_path)
                {
                    self.workspace_roots.remove(index);
                    self.rebuild_workspace_tree(cx);
                    if let Ok(mut registry) = self.dir_watch_registry.lock() {
                        registry.remove(&root_path);
                    }
                    report_problem(
                        "Folder as Workspace",
                        &format!(
                            "the root folder {} is gone; it was removed from the panel",
                            root_path.display()
                        ),
                        window,
                        cx,
                    );
                    if self.workspace_roots.is_empty() {
                        self.workspace_visible = false;
                    }
                    self.sync_session(cx);
                }
            }
        }
        cx.notify();
    }

    /// Handles one drain window's worth of directory events: a root that
    /// changed and then vanished inside one batch counts as gone, and a
    /// changed root rescans once however many change events arrived for
    /// it — one tree rebuild per batch, not per event.
    fn handle_dir_watch_events(
        &mut self,
        events: Vec<DirWatchEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Last state per root wins; first-appearance order keeps the
        // prompts and rebuilds stable.
        let mut latest: Vec<DirWatchEvent> = Vec::new();
        for event in events {
            if let Some(slot) = latest.iter_mut().find(|known| known.root() == event.root()) {
                *slot = event;
            } else {
                latest.push(event);
            }
        }
        for event in latest {
            self.handle_dir_watch_event(event, window, cx);
        }
    }

    /// The left sidebar: a switchable column with the Explorer, Documents,
    /// and Bookmarks panels, the reference's sidebar tabs. A panel chip
    /// switches the body; the × closes the column (View → Sidebar brings
    /// it back).
    fn sidebar(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.sidebar_visible {
            return None;
        }
        let theme = cx.theme();
        let panel = self.sidebar_panel;
        let mut chips: Vec<AnyElement> = Vec::new();
        for candidate in SidebarPanel::ALL {
            let active = candidate == panel;
            let chip = div()
                .id(match candidate {
                    SidebarPanel::Explorer => "sidebar-chip-explorer",
                    SidebarPanel::Documents => "sidebar-chip-documents",
                    SidebarPanel::Bookmarks => "sidebar-chip-bookmarks",
                    SidebarPanel::Git => "sidebar-chip-git",
                })
                .px(px(8.))
                .py(px(2.))
                .rounded_sm()
                .text_size(px(11.5))
                .text_color(if active {
                    theme.accent_foreground
                } else {
                    theme.muted_foreground
                })
                .bg(if active {
                    theme.accent
                } else {
                    theme.transparent
                })
                .hover(|chip| {
                    let theme = theme.clone();
                    chip.bg(if active {
                        theme.accent
                    } else {
                        theme.secondary
                    })
                })
                .child(candidate.label())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.sidebar_panel = candidate;
                    cx.notify();
                }))
                .into_any_element();
            chips.push(chip);
        }
        let body = match panel {
            SidebarPanel::Explorer => self.sidebar_explorer_body(cx),
            SidebarPanel::Documents => self.sidebar_documents_body(cx),
            SidebarPanel::Bookmarks => self.sidebar_bookmarks_body(cx),
            SidebarPanel::Git => self.git_panel_body(cx),
        };
        Some(
            div()
                .id("sidebar")
                .w(px(280.))
                .h_full()
                .flex_none()
                .flex()
                .flex_col()
                .border_r_1()
                .border_color(theme.sidebar_border)
                .bg(theme.sidebar)
                .child(
                    div()
                        .id("sidebar-header")
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(panel.label()),
                        )
                        .child(
                            Button::new("sidebar-close")
                                .label("×")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sidebar_visible = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .id("sidebar-chips")
                        .flex()
                        .gap(px(4.))
                        .px_2()
                        .py_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .children(chips),
                )
                .child(body)
                .into_any_element(),
        )
    }

    /// Brings a panel to the front of the sidebar, opening the column if
    /// it was closed (View → Sidebar → panel entries).
    fn show_sidebar_panel(&mut self, panel: SidebarPanel, cx: &mut Context<Self>) {
        self.sidebar_panel = panel;
        self.sidebar_visible = true;
        cx.notify();
    }

    /// The Explorer body: the Folder as Workspace tree with its header
    /// controls, or the empty note when no folder is open.
    fn sidebar_explorer_body(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        if self.workspace_visible && !self.workspace_roots.is_empty() {
            let rows = self.workspace_tree_rows(cx);
            div()
                .id("sidebar-explorer")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.muted_foreground)
                                .child("Folder as Workspace"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(Button::new("workspace-add").label("Add").on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.open_workspace_root_prompt(window, cx);
                                    }),
                                ))
                                .child(
                                    Button::new("workspace-remove-all")
                                        .label("Remove All")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_workspace(window, cx);
                                        })),
                                )
                                .child(Button::new("workspace-refresh").label("Refresh").on_click(
                                    cx.listener(|this, _, _window, cx| {
                                        this.refresh_workspace(cx);
                                    }),
                                )),
                        ),
                )
                .child(div().flex_1().min_h_0().child(rows))
                .into_any_element()
        } else {
            div()
                .id("sidebar-explorer-empty")
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(16.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .text_center()
                        .line_height(px(18.))
                        .child(
                            "No workspace folder is open.\nFile → Open Folder as Workspace…\n\
                             adds one here.",
                        ),
                )
                .into_any_element()
        }
    }

    /// The Documents body: one row per open tab — the file name, a dot
    /// while modified, the language on the right — and a click switches to
    /// the tab.
    fn sidebar_documents_body(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let weak_shell = cx.entity().downgrade();
        let rows: Vec<AnyElement> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let active = index == self.active;
                let name = tab.display_name();
                let modified = tab.modified;
                let language = tab
                    .language()
                    .map(|choice| choice.label().to_string())
                    .unwrap_or_default();
                let weak = weak_shell.clone();
                let row = div()
                    .id(SharedString::from(format!("sidebar-doc-{index}")))
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px_2()
                    .text_size(px(12.))
                    .text_color(if active {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    });
                let row = if active { row.bg(theme.secondary) } else { row };
                row.hover(|row| {
                    let theme = theme.clone();
                    row.bg(theme.secondary)
                })
                .child(if active {
                    div()
                        .w(px(2.))
                        .h(px(14.))
                        .rounded_sm()
                        .bg(theme.accent)
                        .into_any_element()
                } else {
                    div().w(px(2.)).into_any_element()
                })
                .child(name)
                .child(if modified {
                    div()
                        .id(SharedString::from(format!("sidebar-doc-dot-{index}")))
                        .size(px(5.))
                        .rounded(px(2.5))
                        .bg(theme.accent)
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.muted_foreground)
                        .child(language),
                )
                .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                    weak.update(app, |shell, cx| {
                        shell.switch_tab(index, window, cx);
                    })
                    .ok();
                })
                .into_any_element()
            })
            .collect();
        div()
            .id("sidebar-documents")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(div().flex().flex_col().py_1().children(rows))
            .into_any_element()
    }

    /// The Bookmarks body: one row per bookmarked line of the active
    /// document — the line number and the line's own text — and a click
    /// puts the caret at the bookmark's line.
    fn sidebar_bookmarks_body(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let rope = self.editor().read(cx).text();
        let weak_shell = cx.entity().downgrade();
        let rows: Vec<AnyElement> =
            self.tab()
                .bookmarks
                .iter()
                .map(|marked| {
                    let line = rope.offset_to_point(marked.start).row;
                    let number = format!("{}", line + 1);
                    let text: String = rope
                        .slice_line(line)
                        .to_string()
                        .trim()
                        .chars()
                        .take(60)
                        .collect();
                    let offset = marked.start;
                    let weak = weak_shell.clone();
                    div()
                        .id(SharedString::from(format!("sidebar-bkm-{line}")))
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px_2()
                        .text_size(px(12.))
                        .hover(|row| {
                            let theme = theme.clone();
                            row.bg(theme.secondary)
                        })
                        .child(
                            div()
                                .w(px(30.))
                                .flex_none()
                                .text_size(px(10.5))
                                .text_color(theme.accent)
                                .child(number),
                        )
                        .child(div().flex_1().min_w_0().overflow_hidden().child(
                            if text.is_empty() {
                                SharedString::from("(empty line)")
                            } else {
                                SharedString::from(text)
                            },
                        ))
                        .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                            weak.update(app, |shell, cx| {
                                shell.editor().update(cx, |state, cx| {
                                    state.set_selected_range(offset..offset, cx);
                                    state.focus(window, cx);
                                });
                                cx.notify();
                            })
                            .ok();
                        })
                        .into_any_element()
                })
                .collect();
        if rows.is_empty() {
            return div()
                .id("sidebar-bookmarks-empty")
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(16.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .text_center()
                        .line_height(px(18.))
                        .child("No bookmarks.\nCtrl+F2 toggles one on the caret's line."),
                )
                .into_any_element();
        }
        div()
            .id("sidebar-bookmarks")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(div().flex().flex_col().py_1().children(rows))
            .into_any_element()
    }

    /// The Folder as Workspace tree with its file-open rows and the
    /// per-row context menu.
    fn workspace_tree_rows(&self, cx: &Context<Self>) -> impl IntoElement {
        // The row renderer must be 'static, and a `Context` is borrowed, so
        // the rows act on the shell through a downgraded handle; each file
        // row binds its own path, and folder rows keep the component's own
        // expand behavior. The reference opens files on the tree's
        // double-click; the single click keeps the panel immediate.
        let weak_shell = cx.entity().downgrade();
        let rows = tree(
            &self.workspace_tree,
            move |ix, entry, _selected, _window, app| {
                let item = entry.item();
                let mut row = ListItem::new(ix)
                    .h(px(24.))
                    .pl(px(12. * entry.depth() as f32));
                row = if item.is_folder() {
                    row.child(
                        div()
                            .id("workspace-chevron")
                            .text_size(px(12.))
                            .text_color(app.theme().foreground)
                            .child(if entry.is_expanded() { "▾" } else { "▸" }),
                    )
                } else {
                    let weak = weak_shell.clone();
                    let path = PathBuf::from(item.id.as_ref());
                    row.on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                        weak.update(app, |shell, cx| {
                            shell.open_workspace_item(&path, window, cx);
                        })
                        .ok();
                    })
                };
                row.child(item.label.clone())
            },
        );

        // The context-menu builder is also 'static: it clones the shell
        // handle and the root paths it needs per right-click.
        let shell_handle = cx.entity();
        let root_paths: Vec<PathBuf> = self
            .workspace_roots
            .iter()
            .map(|root| root.path.clone())
            .collect();
        rows.context_menu(move |_ix, entry, menu, _window, _menu_cx| {
            workspace_context_menu(shell_handle.clone(), &root_paths, entry, menu)
        })
    }

    /// The Function List panel, docked to the right of the editor,
    /// the reference's IDM_VIEW_FUNC_LIST docking panel: a filter box,
    /// a Refresh button (the reference's reload toolbar button), the
    /// A-Z sort toggle (its "Sort functions (A to Z) by default"
    /// preference), and the symbol rows grouped by class. A symbol row
    /// click jumps the editor to the symbol's identifier.
    fn function_list_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.function_list_visible {
            return None;
        }
        let theme = cx.theme();
        let entries = match &self.function_list {
            FunctionListStatus::Fresh(entries) => Some(entries),
            FunctionListStatus::NoParser | FunctionListStatus::TooLarge => None,
        };

        // Row clicks act through a downgraded shell handle, like the
        // workspace tree's rows; each row binds its own jump position.
        let weak_shell = cx.entity().downgrade();
        let mut rows = Vec::new();
        match entries {
            Some(entries) => {
                let filter = self.function_list_filter.read(cx).value().to_string();
                for row in function_list_rows(entries, self.function_list_sort, &filter) {
                    rows.push(match row {
                        FunctionListRow::Group(name) => div()
                            .id(SharedString::from(format!("fl-group-{name}")))
                            .pl_2()
                            .py_1()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(name)
                            .into_any_element(),
                        FunctionListRow::Symbol { name, position } => {
                            let weak = weak_shell.clone();
                            ListItem::new(SharedString::from(format!("fl-sym-{position}")))
                                .h(px(22.))
                                .pl_6()
                                .on_click(
                                    move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                                        weak.update(app, |shell, cx| {
                                            shell.goto_function_list_position(position, window, cx);
                                        })
                                        .ok();
                                    },
                                )
                                .child(name)
                                .into_any_element()
                        }
                    });
                }
                if rows.is_empty() {
                    let note = if filter.trim().is_empty() {
                        "No symbols found"
                    } else {
                        "No symbols match the filter"
                    };
                    rows.push(
                        div()
                            .id("fl-empty")
                            .pl_2()
                            .py_1()
                            .text_size(px(12.))
                            .text_color(theme.muted_foreground)
                            .child(note)
                            .into_any_element(),
                    );
                }
            }
            None => {
                let note = match &self.function_list {
                    FunctionListStatus::TooLarge => {
                        "Document too large to parse — press Refresh after splitting"
                    }
                    _ => "No parser for this document's language",
                };
                rows.push(
                    div()
                        .id("fl-status")
                        .pl_2()
                        .py_1()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .child(note)
                        .into_any_element(),
                );
            }
        }

        let panel = div()
            .id("function-list-panel")
            .w(px(260.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child("Function List"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(
                                Button::new("function-list-refresh")
                                    .label("Refresh")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_function_list(cx);
                                    })),
                            )
                            .child(
                                Button::new("function-list-sort")
                                    .label(if self.function_list_sort {
                                        "Sort A-Z"
                                    } else {
                                        "Sort"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.function_list_sort = !this.function_list_sort;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .child(Input::new(&self.function_list_filter)),
            )
            .child(
                div()
                    .id("function-list-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(div().flex().flex_col().children(rows)),
            );
        Some(panel.into_any_element())
    }

    /// Opens the workspace item `path` names: a file opens in its own tab
    /// (an already-open file comes to the front, exactly like File → Open
    /// with the same path), a folder is left to the tree's own handling.
    fn open_workspace_item(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if path.is_file() {
            self.open_path(path.to_path_buf(), window, cx);
        }
    }

    /// The encoding the active document saves in; an untitled buffer is
    /// UTF-8, the new-document default.
    fn active_encoding(&self) -> Encoding {
        self.opened()
            .map(|document| document.encoding())
            .unwrap_or(Encoding::Utf8)
    }

    /// Inserts the Character Panel's byte at the caret: the byte is
    /// decoded through the active document's code page, a selection is
    /// replaced, and the insertion lands on the undo stack like typed
    /// text, the reference panel's `SCI_REPLACESEL` + `SCI_ADDTEXT`.
    fn insert_character(&mut self, byte: u8, window: &mut Window, cx: &mut Context<Self>) {
        let text = char_panel::byte_char(self.active_encoding(), byte);
        if text.is_empty() {
            // A byte that alone is not a character of its code page
            // inserts nothing, exactly like the reference's failed
            // conversion.
            return;
        }
        self.editor().update(cx, |state, cx| {
            state.insert(text, window, cx);
        });
        cx.notify();
    }

    /// Reads the system clipboard once and records new text into the
    /// history ring, the portable stand-in for the reference's
    /// WM_DRAWCLIPBOARD viewer hook. An empty or unchanged clipboard, and
    /// a clipboard with no text at all, records nothing.
    fn poll_clipboard_history(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let text = item.text().unwrap_or_default();
        if text.is_empty() || self.last_clipboard_text.as_deref() == Some(text.as_str()) {
            return;
        }
        self.last_clipboard_text = Some(text.clone());
        let changed = self.clipboard_history.record(text.as_str());
        if changed && self.dialog.is_some() {
            cx.notify();
        }
    }

    /// Pastes the history entry at `index` at the caret, replacing the
    /// selection like the reference panel's double-click
    /// (`SCI_REPLACESEL` + `SCI_ADDTEXT`).
    fn paste_clipboard_entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.clipboard_history.entry(index).map(str::to_owned) else {
            return;
        };
        self.editor().update(cx, |state, cx| {
            state.insert(text, window, cx);
        });
        // The paste leaves the dialog open, exactly like the reference's
        // panel keeps its place after a double-click paste.
        cx.notify();
    }

    /// Empties the clipboard history (the reference panel's Clear
    /// History button).
    fn clear_clipboard_history(&mut self, cx: &mut Context<Self>) {
        if !self.clipboard_history.entries().is_empty() {
            self.clipboard_history.clear();
            cx.notify();
        }
    }

    /// Opens the Find in Files prompt seeded with the workspace folder the
    /// right-clicked item names (the reference panel's "Find in Files..."
    /// entry runs the search inside that folder).
    fn find_in_files_in_folder(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fif_directory_input.update(cx, |state, cx| {
            state.set_value(folder.to_string_lossy().into_owned(), window, cx);
        });
        self.dialog = Some(DialogKind::FindInFiles);
        self.fif_pattern_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Collects the crash-recovery work the snapshot pass performs.
    ///
    /// Returns the buffers with unsaved work as snapshot documents, and the
    /// keys whose snapshots should be removed because their work has been
    /// saved since. Snapshots are skipped while the feature is disabled,
    /// and keys of tabs that no longer need one are cleaned up in both
    /// cases.
    fn collect_snapshots(&mut self, cx: &Context<Self>) -> (Vec<SnapshotDocument>, Vec<String>) {
        let mut documents = Vec::new();
        let mut removed = Vec::new();
        if self.backup.is_none() {
            return (documents, removed);
        }
        let enabled = self.preferences.general.snapshot_enabled;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or(Duration::from_secs(0))
            .as_secs() as i64;

        for index in 0..self.tabs.len() {
            let text = self.tabs[index].editor.read(cx).text().clone();
            let metadata = self.tabs[index].document.as_ref().map(|document| {
                (
                    document.path.clone(),
                    document.encoding(),
                    document.detection.had_bom,
                    document.selected,
                )
            });
            let unsaved = self.tabs[index].modified || (metadata.is_none() && text.len_chars() > 0);
            if enabled && unsaved {
                let key = self.snapshot_key_for(index);
                let (path, encoding, had_bom, selected) = metadata
                    .map(|(path, encoding, had_bom, selected)| {
                        (Some(path), Some(encoding), had_bom, selected)
                    })
                    .unwrap_or((None, Some(Encoding::Utf8), false, None));
                documents.push(SnapshotDocument {
                    key,
                    path,
                    encoding: encoding.unwrap_or(Encoding::Utf8).label().to_string(),
                    had_bom,
                    selected: selected.map(|encoding| encoding.label().to_string()),
                    text: text.to_string(),
                    saved_at: now,
                });
            } else if let Some(key) = self.tabs[index].snapshot_key.take() {
                removed.push(key);
            }
        }
        (documents, removed)
    }

    /// The tab's snapshot key, generated on first use.
    fn snapshot_key_for(&mut self, index: usize) -> String {
        if let Some(key) = self.tabs[index].snapshot_key.clone() {
            return key;
        }
        let key = format!(
            "unsaved-{}",
            SNAPSHOT_KEY_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        self.tabs[index].snapshot_key = Some(key.clone());
        key
    }

    /// Removes the tab's snapshot file and forgets the key. Used when the
    /// buffer's unsaved work ends: the tab is closed or reset.
    fn remove_tab_snapshot(&mut self, index: usize) {
        self.discard_tab_snapshot(index);
        self.tabs[index].snapshot_key = None;
    }

    /// Removes the tab's snapshot file but keeps the key, for when the
    /// buffer content is replaced from disk (open, reload) and the tab
    /// lives on.
    fn discard_tab_snapshot(&mut self, index: usize) {
        if let (Some(key), Some(backup)) =
            (self.tabs[index].snapshot_key.clone(), self.backup.as_ref())
        {
            let _ = backup.remove(&key);
        }
    }

    /// Restores crash-recovery snapshots as tabs, in the order the store
    /// returned them (newest first).
    ///
    /// Every recovered buffer opens marked modified, exactly as it was:
    /// the snapshot's text is what the editor held, and the file it came
    /// from (when any) is re-attached as the document so Save writes back
    /// where the work belongs.
    fn restore_snapshots(
        &mut self,
        snapshots: Vec<SnapshotDocument>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for snapshot in snapshots {
            let encoding = encoding_from_label(&snapshot.encoding).unwrap_or(Encoding::Utf8);
            let selected = snapshot.selected.as_deref().and_then(encoding_from_label);
            let opened = snapshot.path.map(|path| OpenedDocument {
                path,
                detection: Detection {
                    encoding,
                    had_bom: snapshot.had_bom,
                    confident: true,
                },
                selected,
            });
            let startup = StartupDocument {
                text: snapshot.text,
                opened,
                read_only: false,
                view: None,
            };
            let tab = Self::build_tab(&startup, &self.preferences.clone(), window, cx);
            let index = self.push_tab(tab);
            self.tabs[index].modified = true;
            self.tabs[index].snapshot_key = Some(snapshot.key);
            self.watch_editor(self.tabs[index].editor.clone(), window, cx);
            self.switch_tab(index, window, cx);
        }
        self.sync_session(cx);
        cx.notify();
    }

    /// Saves the final snapshot state and ends the application: buffers
    /// with unsaved work keep (or gain) a snapshot, so the next start
    /// offers them back; saved work drops its snapshot. The window's
    /// placement is remembered in the session first, like the reference's
    /// exit-time geometry save.
    fn handle_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_exit(window, cx);
        cx.quit();
    }

    /// The exit-state capture both a normal quit and the update's
    /// restart perform: remembered window placement, the session's
    /// open-tab list, and snapshots of unsaved work, so the next
    /// start comes back exactly where this run left off.
    fn prepare_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The plugin bridge shuts down first: NPPN_SHUTDOWN goes to
        // every plugin while the windows they know about still exist,
        // then the sinks detach (the subclass comes off and the editor
        // children are destroyed) and the modules release — all before
        // the window itself is destroyed by the quit.
        if let Some(bridge) = self.plugin_bridge.as_mut() {
            bridge.shutdown();
        }
        // The window's placement is only readable while the window is still
        // open, so it is captured here, before the session store is written.
        self.session.window_bounds = stored_window_bounds(window.window_bounds());
        // The session store holds the open-tab list the next start
        // restores; refresh it from the current tabs before exiting so a
        // quit is never more stale than the last open or close.
        self.sync_session(cx);
        if let Some(backup) = self.backup.clone() {
            let (documents, removed) = self.collect_snapshots(cx);
            for key in removed {
                let _ = backup.remove(&key);
            }
            for document in documents {
                let _ = backup.save(&document);
            }
        }
    }

    /// Re-points the watcher at exactly the files the open tabs hold.
    ///
    /// Files no longer open stop being watched and files opened since the
    /// last call start being watched from their current on-disk state;
    /// stamps of files that stayed open are left alone, so a change the
    /// watcher has not scanned yet cannot be masked by an unrelated
    /// open/close. An explicit save refreshes its own stamp through
    /// [`Self::refresh_watch_stamp`] instead.
    fn sync_watch_registry(&mut self) {
        let open: std::collections::BTreeSet<PathBuf> = self.open_paths().into_iter().collect();
        if let Ok(mut registry) = self.watch_registry.lock() {
            for path in registry.watched_paths() {
                if !open.contains(&path) {
                    registry.remove(&path);
                }
            }
            for path in open {
                if registry.stamp(&path).is_none() {
                    registry.insert(path);
                }
            }
        }
    }

    /// Records the file's current on-disk identity as the watcher baseline.
    ///
    /// Called after the application itself wrote the file (a save), so the
    /// watcher does not report the application's own write as an external
    /// change, and when the user chooses to keep an externally changed
    /// version, so the same change is not reported again.
    fn refresh_watch_stamp(&mut self, path: &Path) {
        if let Ok(mut registry) = self.watch_registry.lock() {
            registry.set_stamp(path.to_path_buf(), FileStamp::of(path));
        }
    }

    /// Acts on one file change the watcher thread observed.
    ///
    /// A modified file asks whether to reload it or keep the editor's
    /// version, like the reference's change notification; a removed file
    /// asks whether to close its tab or keep the buffer. Files nobody has
    /// open are ignored, and tabs with the file already gone are skipped.
    fn handle_watch_event(
        &mut self,
        event: FileWatchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = event.path().to_path_buf();
        // The Git panel tracks repository-adjacent changes too; the
        // refresh debounce coalesces any burst into one refresh.
        self.git_handle_file_event(&path, cx);
        let index = self.tabs.iter().position(|tab| {
            tab.document
                .as_ref()
                .is_some_and(|document| document.path == path)
        });
        let Some(index) = index else {
            return;
        };

        match event {
            FileWatchEvent::Modified(_) => {
                let modified = self.tabs[index].modified;
                let (message, detail) = if modified {
                    (
                        "This file has changed on disk.".to_string(),
                        Some("This tab has unsaved changes. Reloading the file discards them."),
                    )
                } else {
                    (
                        "This file has changed on disk. Reload it?".to_string(),
                        None,
                    )
                };
                let receiver = window.prompt(
                    PromptLevel::Warning,
                    &message,
                    detail,
                    &["Keep", "Reload"],
                    cx,
                );
                cx.spawn_in(window, async move |this, cx| {
                    if receiver.await == Ok(1) {
                        this.update_in(cx, |shell, window, cx| {
                            shell.reload_tab(index, window, cx);
                        })
                        .ok();
                    } else {
                        this.update(cx, |shell, _cx| {
                            shell.refresh_watch_stamp(&path);
                        })
                        .ok();
                    }
                })
                .detach();
            }
            FileWatchEvent::Removed(_) => {
                let receiver = window.prompt(
                    PromptLevel::Warning,
                    "This file was removed on disk.",
                    None,
                    &["Keep", "Close"],
                    cx,
                );
                cx.spawn_in(window, async move |this, cx| {
                    if receiver.await == Ok(1) {
                        this.update_in(cx, |shell, window, cx| {
                            shell.close_tab(index, window, cx);
                        })
                        .ok();
                    } else {
                        this.update(cx, |shell, _cx| {
                            shell.refresh_watch_stamp(&path);
                        })
                        .ok();
                    }
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// Runs `proceed` immediately when the tab at `index` has no unsaved
    /// changes; otherwise asks first, because the operation discards them.
    fn confirm_discard_changes_for(
        &mut self,
        index: usize,
        proceed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.tabs[index].modified {
            proceed(self, window, cx);
            return;
        }
        let receiver = window.prompt(
            PromptLevel::Warning,
            "The current document has unsaved changes. Continuing discards them.",
            None,
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if receiver.await == Ok(1) {
                this.update_in(cx, |shell, window, cx| proceed(shell, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Asks once when any open tab has unsaved changes, then runs
    /// `proceed` (Close All semantics).
    fn confirm_discard_any(
        &mut self,
        proceed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.tabs.iter().any(|tab| tab.modified) {
            proceed(self, window, cx);
            return;
        }
        let receiver = window.prompt(
            PromptLevel::Warning,
            "Some documents have unsaved changes. Continuing discards them.",
            None,
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if receiver.await == Ok(1) {
                this.update_in(cx, |shell, window, cx| proceed(shell, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Asks once when any tab other than `keep` has unsaved changes, then
    /// runs `proceed` (Close All But This semantics).
    fn confirm_discard_any_except(
        &mut self,
        keep: usize,
        proceed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .tabs
            .iter()
            .enumerate()
            .any(|(index, tab)| index != keep && tab.modified)
        {
            proceed(self, window, cx);
            return;
        }
        let receiver = window.prompt(
            PromptLevel::Warning,
            "Other documents have unsaved changes. Continuing discards them.",
            None,
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if receiver.await == Ok(1) {
                this.update_in(cx, |shell, window, cx| proceed(shell, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Asks once when any tab beyond `index` has unsaved changes, then
    /// runs `proceed` (Close to the Right semantics).
    fn confirm_discard_any_beyond(
        &mut self,
        index: usize,
        proceed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .tabs
            .iter()
            .enumerate()
            .any(|(position, tab)| position > index && tab.modified)
        {
            proceed(self, window, cx);
            return;
        }
        let receiver = window.prompt(
            PromptLevel::Warning,
            "Documents to the right have unsaved changes. Continuing discards them.",
            None,
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if receiver.await == Ok(1) {
                this.update_in(cx, |shell, window, cx| proceed(shell, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// The legacy single-tab guard: `proceed` runs immediately when the
    /// active tab has no unsaved changes; otherwise asks first, because
    /// the operation discards them.
    fn confirm_discard_changes(
        &mut self,
        proceed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.active;
        self.confirm_discard_changes_for(active, proceed, window, cx);
    }

    /// Reads `path` and decodes it strictly, returning the editor text and
    /// the encoding detection found in the bytes.
    fn load_file(path: &Path) -> Result<(String, Detection), Box<str>> {
        let bytes = std::fs::read(path).map_err(|error| {
            format!("could not read {}: {error}", path.display()).into_boxed_str()
        })?;
        let document = Document::from_bytes(&bytes).map_err(|error| {
            format!("could not open {}: {error}", path.display()).into_boxed_str()
        })?;
        let detection = document.detection();
        Ok((npp_core::to_string(&document.into_text()), detection))
    }

    /// Re-reads the current file from disk, discarding unsaved changes.
    ///
    /// Like the reference's Reload from Disk, a modified buffer is asked
    /// about first and a clean one reloads silently. The buffer's explicit
    /// encoding selection survives the reload (the reference keeps the
    /// buffer's encoding setting), while an auto-detected file is detected
    /// fresh from the new bytes. The recent-files list is untouched.
    fn reload_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.active;
        self.reload_tab(index, window, cx);
    }

    /// Re-reads the tab at `index` from its file, asking about unsaved
    /// changes first like Reload from Disk. The file is decoded the way it
    /// was read, so an explicit encoding selection survives the reload.
    /// The watcher also reuses this for its Reload answer.
    fn reload_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.tabs[index].document.clone() else {
            return;
        };
        let path = document.path.clone();
        let selected = document.selected;
        self.confirm_discard_changes_for(
            index,
            move |shell, window, cx| {
                let loaded = std::fs::read(&path).map_err(|error| {
                    format!("could not read {}: {error}", path.display()).into_boxed_str()
                });
                let loaded = loaded.and_then(|bytes| {
                    let decoded = selected.map_or_else(
                        || Document::from_bytes(&bytes),
                        |encoding| Document::from_bytes_with_encoding(&bytes, encoding),
                    );
                    decoded.map_err(|error| {
                        format!("could not open {}: {error}", path.display()).into_boxed_str()
                    })
                });

                match loaded {
                    Ok(new_document) => {
                        let detection = new_document.detection();
                        let text = npp_core::to_string(&new_document.into_text());
                        shell.load_tab_content(
                            index,
                            text,
                            Some(OpenedDocument {
                                path,
                                detection,
                                selected,
                            }),
                            window,
                            cx,
                        );
                    }
                    Err(problem) => {
                        report_problem("Reload failed", &problem, window, cx);
                    }
                }
            },
            window,
            cx,
        );
    }

    /// Re-reads the current file decoded with an explicit encoding.
    ///
    /// Unsaved changes are asked about first, like Reload from Disk. The
    /// chosen encoding becomes the document's explicit selection, so the
    /// next save writes the file in that encoding — choosing "UTF-8 with
    /// BOM" for a file without one adds the BOM on save, and choosing
    /// plain UTF-8 for a BOM file drops it. Decoding is strict: bytes the
    /// chosen encoding cannot represent are reported, not rewritten.
    fn reopen_with_encoding(
        &mut self,
        choice: EncodingChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.opened().cloned() else {
            return;
        };
        let path = document.path.clone();
        self.confirm_discard_changes(
            move |shell, window, cx| {
                let loaded = std::fs::read(&path)
                    .map_err(|error| {
                        format!("could not read {}: {error}", path.display()).into_boxed_str()
                    })
                    .and_then(|bytes| {
                        Document::from_bytes_with_encoding(&bytes, choice.encoding()).map_err(
                            |error| {
                                format!(
                                    "could not decode {} as {}: {error}",
                                    path.display(),
                                    choice.label()
                                )
                                .into_boxed_str()
                            },
                        )
                    });

                match loaded {
                    Ok(new_document) => {
                        let detection = Detection {
                            encoding: choice.encoding(),
                            had_bom: choice.had_bom(),
                            confident: true,
                        };
                        let text = npp_core::to_string(&new_document.into_text());
                        let index = shell.active;
                        shell.load_tab_content(
                            index,
                            text,
                            Some(OpenedDocument {
                                path,
                                detection,
                                selected: Some(choice.encoding()),
                            }),
                            window,
                            cx,
                        );
                    }
                    Err(problem) => report_problem("Re-open with Encoding", &problem, window, cx),
                }
            },
            window,
            cx,
        );
    }

    /// Switches the current document's save format in memory.
    ///
    /// Like the reference's Encoding menu, the conversion happens on the
    /// spot and lands on disk at the next save. For an untitled buffer the
    /// choice waits for the first save (Save As) and then becomes the
    /// saved document's format.
    fn convert_to_encoding(&mut self, choice: EncodingChoice, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        match &mut tab.document {
            Some(document) => {
                document.detection = Detection {
                    encoding: choice.encoding(),
                    had_bom: choice.had_bom(),
                    confident: true,
                };
                document.selected = Some(choice.encoding());
            }
            None => tab.pending_encoding = Some(choice),
        }
        // The format changed even though the text did not; the file on
        // disk no longer matches what a save would write, so the buffer
        // counts as modified.
        tab.modified = true;
        cx.notify();
    }

    /// Moves the caret to the bracket matching the one at the caret, or
    /// selects both brackets in the select variant.
    ///
    /// The bracket before the caret has priority over the one under it and
    /// an unmatched bracket does nothing, matching the reference command.
    fn go_to_matching_brace(&mut self, select: bool, cx: &mut Context<Self>) {
        let editor = self.editor().read(cx);
        let rope = editor.text().clone();
        let caret = editor.cursor();
        let _ = editor;

        let Some((at, opposite)) = matching_brace(&engine_view(&rope), caret) else {
            return;
        };
        self.editor().update(cx, |state, cx| {
            if select {
                let start = at.min(opposite);
                let end = at.max(opposite) + 1;
                state.set_selected_range(start..end, cx);
            } else {
                state.set_selected_range(opposite..opposite, cx);
            }
        });
        cx.notify();
    }

    /// Highlights every occurrence of the selected text with a colored
    /// fill, replacing any previous styling.
    ///
    /// Like the reference's Style All Occurrences command this requires a
    /// selection — with none there is no token and the command does
    /// nothing. Occurrences match the reference's default find settings:
    /// literal and case-insensitive. The count is capped, because a
    /// pathological document can produce more marks than any screen is
    /// going to show; the cap keeps the decoration memory bounded.
    fn style_all_occurrences(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor().read(cx);
        let selected = editor.selected_value().to_string();
        let rope = editor.text().clone();
        let _ = editor;
        if selected.is_empty() {
            return;
        }

        let query = BufferQuery {
            pattern: selected,
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
        };
        let Ok(matches) = find_in_buffer(&engine_view(&rope), &query, Some(MAX_STYLED_OCCURRENCES))
        else {
            return;
        };
        let decorations = matches
            .into_iter()
            .map(|m| {
                RangeDecoration::new(m.byte_range)
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(STYLE_COLOR)
            })
            .collect();

        let editor = self.tab().editor.clone();
        editor.update(cx, |state, cx| {
            let tab = self.tab_mut();
            match &tab.style_decorations {
                Some(handle) => handle.set(decorations, cx),
                None => {
                    tab.style_decorations =
                        Some(state.create_range_decorations_collection(decorations, cx));
                }
            }
        });
        cx.notify();
    }

    /// Highlights every occurrence of the selected token, or clears the
    /// highlight when the same token is highlighted already.
    ///
    /// This is the reference's smart highlighting, driven by a command
    /// instead of selection changes (the editor emits none). With a
    /// selection the selected text is the token; without one the word under
    /// the caret is. Occurrences match the reference's smart settings:
    /// literal and case-insensitive, capped like the other decorations.
    fn toggle_highlight_occurrences(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor().read(cx);
        let mut term = editor.selected_value().to_string();
        if term.is_empty() {
            term = editor.text().word_at(editor.cursor());
        }
        let rope = editor.text().clone();
        let _ = editor;
        if term.is_empty() {
            return;
        }

        // Repeating the command on the highlighted token clears it, like
        // the reference's smart highlighting loses its state when the
        // selection returns to the same word.
        if self.tab().smart_term.as_deref() == Some(term.as_str()) {
            let tab = self.tab_mut();
            tab.smart_term = None;
            if let Some(handle) = &tab.smart_decorations {
                handle.clear(cx);
            }
            cx.notify();
            return;
        }

        let query = BufferQuery {
            pattern: term.clone(),
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
        };
        let Ok(matches) = find_in_buffer(&engine_view(&rope), &query, Some(MAX_STYLED_OCCURRENCES))
        else {
            return;
        };
        let decorations = matches
            .into_iter()
            .map(|m| {
                RangeDecoration::new(m.byte_range)
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(SMART_COLOR)
            })
            .collect();

        let editor = self.tab().editor.clone();
        editor.update(cx, |state, cx| {
            let tab = self.tab_mut();
            match &tab.smart_decorations {
                Some(handle) => handle.set(decorations, cx),
                None => {
                    tab.smart_decorations =
                        Some(state.create_range_decorations_collection(decorations, cx));
                }
            }
            tab.smart_term = Some(term);
        });
        cx.notify();
    }

    /// Selects every occurrence of the selection — or the word at the
    /// caret, when nothing is selected — as one multi-selection, the
    /// reference's Multi-select All family: the term seeds a literal
    /// search over the whole document with the chosen match flags.
    fn multi_select_all(&mut self, case_sensitive: bool, whole_word: bool, cx: &mut Context<Self>) {
        self.multi_select_flags = (case_sensitive, whole_word);
        let editor = self.editor().clone();
        let (term, rope) = {
            let state = editor.read(cx);
            let rope = state.text().clone();
            let mut term = state.selected_value().to_string();
            if term.is_empty() {
                term = rope.word_at(state.cursor());
            }
            (term, rope)
        };
        let ranges = multi_select_ranges(&rope, &term, case_sensitive, whole_word);
        if ranges.is_empty() {
            return;
        }
        let selections: Vec<_> = ranges.into_iter().map(|range| (range, false)).collect();
        editor.update(cx, |state, cx| state.set_selections(selections, cx));
        cx.notify();
    }

    /// Adds the next occurrence of the selection to the multi-selection,
    /// wrapping around the document's end, the reference's Multi-select
    /// Next family. Without a selection the word at the caret seeds the
    /// search and becomes the first selection.
    fn multi_select_next(
        &mut self,
        case_sensitive: bool,
        whole_word: bool,
        cx: &mut Context<Self>,
    ) {
        self.multi_select_flags = (case_sensitive, whole_word);
        let editor = self.editor().clone();
        let (term, mut existing, rope) = {
            let state = editor.read(cx);
            let rope = state.text().clone();
            let mut term = state.selected_value().to_string();
            let existing = sorted_selections(&state.selections());
            if term.is_empty() {
                term = rope.word_at(state.cursor());
            }
            (term, existing, rope)
        };
        if term.is_empty() {
            return;
        }
        if existing.iter().all(|range| range.is_empty())
            && let Some(word) = rope.word_range(editor.read(cx).cursor())
        {
            // Nothing selected: the word at the caret becomes the first
            // selection, so the next occurrence lands after it like the
            // reference's word-seeded run.
            existing = vec![word];
        }
        let matches = multi_select_ranges(&rope, &term, case_sensitive, whole_word);
        let Some(next) = multi_select_next_range(&existing, &matches) else {
            return;
        };
        existing.push(next);
        existing.sort_by_key(|range| (range.start, range.end));
        let selections: Vec<_> = existing.into_iter().map(|range| (range, false)).collect();
        editor.update(cx, |state, cx| state.set_selections(selections, cx));
        cx.notify();
    }

    /// Drops the latest added multi-selection, the reference's
    /// IDM_EDIT_MULTISELECTUNDO: with several selections the last in
    /// document order goes; with one, the selection collapses to its
    /// caret.
    fn multi_select_undo(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor().clone();
        editor.update(cx, |state, cx| {
            let ranges = sorted_selections(&state.selections());
            let selections = if ranges.len() > 1 {
                let kept = ranges.len() - 1;
                ranges
                    .into_iter()
                    .take(kept)
                    .map(|range| (range, false))
                    .collect()
            } else if let Some(first) = ranges.first() {
                vec![(first.start..first.start, false)]
            } else {
                return;
            };
            state.set_selections(selections, cx);
            cx.notify();
        });
    }

    /// Skips the current latest selection and moves to the next
    /// occurrence, the reference's IDM_EDIT_MULTISELECTSSKIP: the last
    /// used match flags add the next occurrence, then the previous last
    /// selection drops (DROPSELECTIONN n-2) — and when the circle of
    /// occurrences is closed, the same drop still runs.
    fn multi_select_skip(&mut self, cx: &mut Context<Self>) {
        let (case_sensitive, whole_word) = self.multi_select_flags;
        let editor = self.editor().clone();
        let (term, mut set, rope) = {
            let state = editor.read(cx);
            let rope = state.text().clone();
            let mut term = state.selected_value().to_string();
            let existing = sorted_selections(&state.selections());
            if term.is_empty() {
                term = rope.word_at(state.cursor());
            }
            (term, existing, rope)
        };
        if term.is_empty() {
            return;
        }
        if set.iter().all(|range| range.is_empty())
            && let Some(word) = rope.word_range(editor.read(cx).cursor())
        {
            set = vec![word];
        }
        let matches = multi_select_ranges(&rope, &term, case_sensitive, whole_word);
        if let Some(next) = multi_select_next_range(&set, &matches) {
            set.push(next);
        }
        set.sort_by_key(|range| (range.start, range.end));
        if set.len() >= 2 {
            set.remove(set.len() - 2);
        }
        if set.is_empty() {
            return;
        }
        let selections: Vec<_> = set.into_iter().map(|range| (range, false)).collect();
        editor.update(cx, |state, cx| state.set_selections(selections, cx));
        cx.notify();
    }

    /// Removes every styled occurrence, keeping the collection usable.
    fn remove_styled_occurrences(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &self.tab().style_decorations {
            handle.clear(cx);
            cx.notify();
        }
    }

    /// The line range the bookmark commands act on.
    ///
    /// A selection toggles each line it spans (a selection ending at a line
    /// start belongs to the previous line, as everywhere else); without a
    /// selection the current line toggles.
    fn bookmark_line_range(&self, cx: &Context<Self>) -> (usize, usize) {
        let editor = self.editor().read(cx);
        let rope = editor.text();
        let range = editor.selected_range();
        let _ = editor;
        let lines = line_count(&engine_view(rope));
        if lines == 0 {
            return (0, 0);
        }
        let last = lines - 1;
        if range.is_empty() {
            let line = self.cursor_line(cx);
            return (line, line);
        }

        let from_line = rope.offset_to_point(range.start).row;
        let mut to_line = rope.offset_to_point(range.end).row;
        if from_line != to_line && rope.line_start_offset(to_line) == range.end {
            to_line -= 1;
        }
        let from_line = from_line.min(last);
        let to_line = to_line.min(last).max(from_line);
        (from_line, to_line)
    }

    /// Toggles a bookmark on each line of the range and repaints the
    /// gutter marks.
    fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let (from_line, to_line) = self.bookmark_line_range(cx);
        let rope = self.editor().read(cx).text().clone();
        let tab = self.tab_mut();
        for line in from_line..=to_line {
            let range = rope.line_start_offset(line)..rope.line_end_offset(line);
            if tab
                .bookmarks
                .iter()
                .any(|marked| marked.start == range.start)
            {
                tab.bookmarks.retain(|marked| marked.start != range.start);
            } else {
                tab.bookmarks.push(range);
            }
        }
        tab.bookmarks.sort_by_key(|marked| marked.start);
        self.repaint_bookmarks(cx);
        self.persist_bookmarks(cx);
        cx.notify();
    }

    /// Deletes the bookmarked lines from the document after they were
    /// collected, like the reference's Cut / Remove Marked Lines: the
    /// surviving bookmarked lines keep their marks, shifted up by the rows
    /// that went away before them, and everything repaints from the new
    /// offsets.
    fn delete_marked_bookmark_lines(
        &mut self,
        removed_rows: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rope = self.editor().read(cx).text().clone();
        let marked = bookmark_rows(&rope, &self.tab().bookmarks);
        // The lines this delete keeps marked: only those that survive.
        let kept: Vec<usize> = marked
            .iter()
            .copied()
            .filter(|row| !removed_rows.contains(row))
            .collect();
        let next = delete_marked_lines(&engine_view(&rope), &removed_rows);
        let editor = self.editor().clone();
        editor.update(cx, |state, cx| {
            state.replace_all(npp_core::to_string(&next), window, cx);
        });
        let shifted = surviving_rows(&kept, &removed_rows);
        let rope = self.editor().read(cx).text().clone();
        let bookmarks: Vec<Range<usize>> = shifted
            .iter()
            .copied()
            .filter(|row| *row < rope.lines_len())
            .map(|row| rope.line_start_offset(row)..rope.line_end_offset(row))
            .collect();
        let tab = self.tab_mut();
        tab.bookmarks = bookmarks;
        self.repaint_bookmarks(cx);
        self.persist_bookmarks(cx);
        cx.notify();
    }

    /// The marked lines as text, in document order, for the clipboard: the
    /// reference's Copy Marked Lines leaves the document alone.
    fn copy_marked_lines(&mut self, cx: &mut Context<Self>) {
        let rope = self.editor().read(cx).text().clone();
        let rows = bookmark_rows(&rope, &self.tab().bookmarks);
        if rows.is_empty() {
            return;
        }
        let text = collect_marked_lines_text(&engine_view(&rope), &rows);
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.notify();
    }

    /// Cut Marked Lines: the marked lines go to the clipboard and out of
    /// the document, the reference's IDM_SEARCH_CUTMARKEDLINES.
    fn cut_marked_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rope = self.editor().read(cx).text().clone();
        let rows = bookmark_rows(&rope, &self.tab().bookmarks);
        if rows.is_empty() {
            return;
        }
        let text = collect_marked_lines_text(&engine_view(&rope), &rows);
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.delete_marked_bookmark_lines(rows, window, cx);
    }

    /// Remove Marked Lines: the marked lines go, without touching the
    /// clipboard, the reference's IDM_SEARCH_DELETEMARKEDLINES.
    fn remove_marked_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rope = self.editor().read(cx).text().clone();
        let rows = bookmark_rows(&rope, &self.tab().bookmarks);
        if rows.is_empty() {
            return;
        }
        self.delete_marked_bookmark_lines(rows, window, cx);
    }

    /// Remove Unmarked Lines: only the bookmarked lines stay, the
    /// reference's IDM_SEARCH_DELETEUNMARKEDLINES.
    fn remove_unmarked_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rope = self.editor().read(cx).text().clone();
        let rows = bookmark_rows(&rope, &self.tab().bookmarks);
        if rows.is_empty() {
            return;
        }
        let unmarked = unmarked_rows(&rows, rope.lines_len());
        if unmarked.is_empty() {
            return;
        }
        self.delete_marked_bookmark_lines(unmarked, window, cx);
    }

    /// Inverse Bookmark: every unmarked line gains a mark and every marked
    /// line loses it, the reference's IDM_SEARCH_INVERSEMARKS.
    fn inverse_bookmarks(&mut self, cx: &mut Context<Self>) {
        let rope = self.editor().read(cx).text().clone();
        let marked = bookmark_rows(&rope, &self.tab().bookmarks);
        let inverted = unmarked_rows(&marked, rope.lines_len());
        let bookmarks: Vec<Range<usize>> = inverted
            .iter()
            .map(|row| rope.line_start_offset(*row)..rope.line_end_offset(*row))
            .collect();
        let tab = self.tab_mut();
        tab.bookmarks = bookmarks;
        self.repaint_bookmarks(cx);
        self.persist_bookmarks(cx);
        cx.notify();
    }

    /// Find All in Current Document: every match of the search term — the
    /// active search session's query, seeded from the selection or the
    /// word at the caret like Find Next — lands in the results panel with
    /// its line; a click selects the match.
    fn find_all_current_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor().clone();
        let (term, case_insensitive) = {
            let state = editor.read(cx);
            let session = state.search_session();
            let mut term = session.query.clone();
            let case_insensitive = session.case_insensitive;
            if term.is_empty() {
                term = state.selected_text().to_string();
                if term.is_empty() {
                    term = state.text().word_at(state.cursor());
                }
            }
            (term, case_insensitive)
        };
        if term.is_empty() {
            report_info(
                "Find All in Current Document",
                "nothing to search for: type a search first, select text, or rest the caret on a word",
                window,
                cx,
            );
            return;
        }
        let rope = self.editor().read(cx).text().clone();
        // The editor's search panel carries the case flag, like Find Next;
        // whole-word stays a Count All style refinement and off here.
        let query = BufferQuery {
            pattern: term.clone(),
            mode: SearchMode::Literal,
            case_sensitive: !case_insensitive,
            whole_word: false,
        };
        let Ok(found) = find_in_buffer(&engine_view(&rope), &query, Some(MAX_STYLED_OCCURRENCES))
        else {
            return;
        };
        let mut matches = Vec::new();
        let mut dropped = 0usize;
        for found in found {
            if matches.len() >= FIND_RESULT_MATCH_CAP as usize {
                dropped += 1;
                continue;
            }
            let row = rope.offset_to_point(found.byte_range.start).row;
            let text = rope.slice_line(row).to_string();
            let text = text.trim_end_matches(['\n', '\r']).trim().to_string();
            matches.push(DocumentFindMatch {
                byte_range: found.byte_range,
                line: row as u64 + 1,
                text,
            });
        }
        self.document_find_results = Some(DocumentFindResults {
            term,
            matches,
            dropped,
        });
        cx.notify();
    }

    /// Closes the Find All in Current Document panel.
    fn close_document_find_results(&mut self, cx: &mut Context<Self>) {
        self.document_find_results = None;
        cx.notify();
    }

    /// Selects the clicked Find All match in the current document.
    fn select_document_find_match(&mut self, byte_range: Range<usize>, cx: &mut Context<Self>) {
        self.editor().update(cx, |state, cx| {
            state.set_selected_range(byte_range, cx);
        });
        cx.notify();
    }

    /// Remembers the active tab's bookmarked lines in the session state and
    /// saves the session file.
    ///
    /// Untitled documents are skipped: there is no path to key them by, so
    /// their bookmarks stay session-local. The lines are stored as 0-based
    /// numbers; the session store normalizes and bounds them.
    fn persist_bookmarks(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.tab().document.as_ref() else {
            return;
        };
        let path = document.path.clone();
        let rope = self.editor().read(cx).text().clone();
        // Two records of the same bookmarks, each serving a restore case:
        // the byte ranges (with the content length they were taken
        // against) restore exactly when the content is unchanged, and the
        // line numbers degrade gracefully when it changed.
        let lines: Vec<u64> = self
            .tab()
            .bookmarks
            .iter()
            .map(|range| rope.offset_to_point(range.start).row as u64)
            .collect();
        let ranges: Vec<(u64, u64)> = self
            .tab()
            .bookmarks
            .iter()
            .map(|range| (range.start as u64, range.end as u64))
            .collect();
        self.session.set_bookmarks(path.clone(), &lines);
        self.session
            .set_bookmark_ranges(path, rope.len() as u64, &ranges);
        self.sync_session(cx);
    }

    /// Restores the session's remembered bookmarks into the tab at `index`.
    ///
    /// Lines the document no longer has (the file changed while the
    /// application was closed) are dropped; the rest come back as gutter
    /// marks in document order. A tab without a file, or a file the session
    /// knows nothing about, keeps its current bookmarks.
    fn restore_session_bookmarks(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(path) = self.tabs[index]
            .document
            .as_ref()
            .map(|document| document.path.clone())
        else {
            return;
        };
        let rope = self.tabs[index].editor.read(cx).text().clone();

        // Byte ranges recorded against the same content length restore
        // verbatim: they survive the line-remapping lossiness the line
        // numbers suffer when content moved between runs. Anything else
        // falls back to the line numbers, which degrade gracefully.
        let ranges: Vec<Range<usize>> = if let Some(stored) =
            self.session.bookmark_ranges_for(&path)
            && stored.content_len == rope.len() as u64
        {
            stored
                .ranges
                .iter()
                .filter_map(|(start, end)| {
                    let start = (*start as usize).min(rope.len());
                    let end = (*end as usize).min(rope.len());
                    (start < end).then_some(start..end)
                })
                .collect()
        } else {
            let remembered: Vec<usize> = self
                .session
                .bookmarks_for(&path)
                .iter()
                .map(|line| *line as usize)
                .collect();
            if remembered.is_empty() {
                return;
            }
            let lines = line_count(&engine_view(&rope));
            remembered
                .into_iter()
                .filter(|line| *line < lines)
                .map(|line| rope.line_start_offset(line)..rope.line_end_offset(line))
                .collect()
        };
        if ranges.is_empty() {
            return;
        }

        let decorations = ranges
            .iter()
            .map(|range| GutterDecoration::new(range.clone()).with_color(BOOKMARK_COLOR))
            .collect();
        let editor = self.tabs[index].editor.clone();
        editor.update(cx, |state, cx| {
            let tab = &mut self.tabs[index];
            tab.bookmarks = ranges;
            match &tab.bookmark_decorations {
                Some(handle) => handle.set(decorations, cx),
                None => {
                    tab.bookmark_decorations =
                        Some(state.create_gutter_decorations_collection(decorations, cx));
                }
            }
        });
        cx.notify();
    }

    /// Rebuilds the gutter marks from the bookmark list.
    fn repaint_bookmarks(&mut self, cx: &mut Context<Self>) {
        let decorations = self
            .tab()
            .bookmarks
            .iter()
            .map(|range| GutterDecoration::new(range.clone()).with_color(BOOKMARK_COLOR))
            .collect();
        let editor = self.tab().editor.clone();
        editor.update(cx, |state, cx| {
            let tab = self.tab_mut();
            match &tab.bookmark_decorations {
                Some(handle) => handle.set(decorations, cx),
                None => {
                    tab.bookmark_decorations =
                        Some(state.create_gutter_decorations_collection(decorations, cx));
                }
            }
        });
    }

    /// Jumps to the next or previous bookmarked line, wrapping at the
    /// document ends like the reference.
    fn jump_bookmark(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab().bookmarks.is_empty() {
            report_info(
                "Bookmark",
                if forward {
                    "No next bookmark."
                } else {
                    "No previous bookmark."
                },
                window,
                cx,
            );
            return;
        }
        let current = self.cursor_line(cx);
        let lines: Vec<usize> = self
            .tab()
            .bookmarks
            .iter()
            .map(|range| {
                self.editor()
                    .read(cx)
                    .text()
                    .offset_to_point(range.start)
                    .row
            })
            .collect();

        let target = if forward {
            lines.iter().copied().find(|line| *line > current)
        } else {
            lines.iter().copied().rev().find(|line| *line < current)
        }
        .or(if forward {
            lines.first().copied()
        } else {
            lines.last().copied()
        });

        if let Some(line) = target {
            let offset = self.editor().read(cx).text().line_start_offset(line);
            self.editor().update(cx, |state, cx| {
                state.set_selected_range(offset..offset, cx);
            });
            cx.notify();
        }
    }

    /// Clears every bookmark.
    fn clear_bookmarks(&mut self, cx: &mut Context<Self>) {
        if !self.tab().bookmarks.is_empty() {
            self.tab_mut().bookmarks.clear();
            self.repaint_bookmarks(cx);
            self.persist_bookmarks(cx);
            cx.notify();
        }
    }

    /// Counts the occurrences of the prompted term in the current document
    /// and reports the total in an info dialog.
    ///
    /// The count uses the reference's default find settings: a literal,
    /// case-insensitive, non-whole-word match.
    fn count_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.count_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let rope = self.editor().read(cx).text().clone();
        let query = BufferQuery {
            pattern: raw,
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
        };
        match count_matches(&engine_view(&rope), &query) {
            Ok(count) => report_info(
                "Count All",
                &format!("{count} matches were found in the current document."),
                window,
                cx,
            ),
            Err(error) => {
                report_problem(
                    "Count All",
                    &format!("could not count matches: {error}"),
                    window,
                    cx,
                );
            }
        }
    }

    /// Opens the Mark All prompt with the field cleared and focused.
    fn open_mark_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::MarkAll);
        self.mark_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Marks every line that contains the prompted term with a gutter dot
    /// and reports the number of marked lines.
    ///
    /// The match uses the reference's default Mark settings: a literal,
    /// case-insensitive, non-whole-word term. Marking replaces the previous
    /// marks rather than adding to them, and the count is capped like
    /// Style All Occurrences so a pathological document cannot pile up
    /// unbounded decorations.
    fn mark_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.mark_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let rope = self.editor().read(cx).text().clone();
        let query = BufferQuery {
            pattern: raw,
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
        };
        let Ok(matches) = find_in_buffer(&engine_view(&rope), &query, Some(MAX_STYLED_OCCURRENCES))
        else {
            return;
        };

        // One mark per line, in document order; a line with several
        // occurrences gets one dot, like the reference.
        let mut marked_lines: Vec<usize> = matches
            .iter()
            .map(|m| rope.offset_to_point(m.byte_range.start).row)
            .collect();
        marked_lines.sort_unstable();
        marked_lines.dedup();

        let decorations = marked_lines
            .iter()
            .map(|&line| {
                GutterDecoration::new(rope.line_start_offset(line)..rope.line_end_offset(line))
                    .with_color(MARK_COLOR)
            })
            .collect();

        let editor = self.tab().editor.clone();
        editor.update(cx, |state, cx| {
            let tab = self.tab_mut();
            match &tab.mark_decorations {
                Some(handle) => handle.set(decorations, cx),
                None => {
                    tab.mark_decorations =
                        Some(state.create_gutter_decorations_collection(decorations, cx));
                }
            }
        });
        report_info(
            "Mark All",
            &format!(
                "{} line{} marked. The marks replace the previous ones.",
                marked_lines.len(),
                if marked_lines.len() == 1 { "" } else { "s" }
            ),
            window,
            cx,
        );
        cx.notify();
    }

    /// Removes every Mark All mark, keeping the collection usable.
    fn clear_marks(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &self.tab().mark_decorations {
            handle.clear(cx);
            cx.notify();
        }
    }

    /// Jumps to the next occurrence of the last search (the reference's F3).
    fn find_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.repeat_search(SearchStep::Next, window, cx);
    }

    /// Jumps to the previous occurrence of the last search (the reference's
    /// Shift+F3).
    fn find_previous(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.repeat_search(SearchStep::Previous, window, cx);
    }

    /// Repeats the last search in one direction, selecting the match it
    /// lands on.
    ///
    /// With an active search this steps to the next or previous match with
    /// wrap-around, the reference's default Wrap Around. Without an active
    /// search a non-empty selection starts one, mirroring what the editor's
    /// search panel does on Ctrl+F; the reference then searches after the
    /// selection rather than re-selecting it, so the first step skips a
    /// match that only reproduces the seed. An empty query without a
    /// selection does nothing, and a miss is reported as a transient
    /// notification — the reference uses a status-bar message, not a modal.
    fn repeat_search(&mut self, step: SearchStep, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.tab().editor.clone();
        let query = editor.read(cx).search_session().query.clone();
        let found = editor.update(cx, |state, cx| {
            // Everything the seed depends on is read before the state is
            // mutated: the session's query and case mode, the selection's
            // range, and the selected text.
            let session = state.search_session();
            let needs_seed = !session.is_active() || session.query.is_empty();
            let case_insensitive = session.case_insensitive;
            let selection = state.selected_range();
            let seed = state.selected_text().to_string();

            if needs_seed {
                if seed.is_empty() {
                    return None;
                }
                state.set_search_query(seed.clone(), case_insensitive, cx);
            }
            let mut step_once = || match step {
                SearchStep::Next => state.next_search_match(cx),
                SearchStep::Previous => state.previous_search_match(cx),
            };
            let mut range = step_once();
            if needs_seed && range.as_ref() == Some(&selection) {
                range = step_once();
            }
            range
        });

        match found {
            Some(range) => {
                editor.update(cx, |state, cx| {
                    state.set_selected_range(range, cx);
                    state.focus(window, cx);
                });
                cx.notify();
            }
            None if !query.is_empty() => {
                window.push_notification(
                    Notification::warning(format!("Can't find the text \"{query}\"")),
                    cx,
                );
            }
            None => {}
        }
    }

    /// Asks for the Find in Files parameters with the in-window prompt,
    /// pre-filling the directory with the current document's folder.
    fn open_find_in_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.default_fif_directory();
        self.fif_directory_input.update(cx, |state, cx| {
            state.set_value(directory, window, cx);
        });
        self.dialog = Some(DialogKind::FindInFiles);
        self.fif_pattern_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Asks for the Replace in Files parameters, same pre-fill as Find in
    /// Files.
    fn open_replace_in_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.default_fif_directory();
        self.fif_directory_input.update(cx, |state, cx| {
            state.set_value(directory, window, cx);
        });
        self.dialog = Some(DialogKind::ReplaceInFiles);
        self.fif_pattern_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Shows the Windows dialog listing the open documents, starting from
    /// the active tab the way the reference pre-selects the current file.
    fn open_document_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The tab the reader came from: escape and the backdrop restore
        // it, so walking the rows never commits them to a tab they did
        // not choose.
        self.switcher_origin = self.active.min(self.tabs.len().saturating_sub(1));
        self.switcher_query.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.rebuild_switcher_matches(cx);
        self.dialog = Some(DialogKind::DocumentSwitcher);
        install_switcher_keys(cx);
        let query = self.switcher_query.clone();
        query.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Rebuilds the switcher's ranked rows from the current query: the
    /// open tabs (active first) plus the recent files that are not open,
    /// fuzzy-ranked by the search engine when a query is typed.
    fn rebuild_switcher_matches(&mut self, cx: &mut Context<Self>) {
        if self.dialog != Some(DialogKind::DocumentSwitcher) {
            return;
        }
        let query = self.switcher_query.read(cx).value().trim().to_string();
        let active = self.active;
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|&index| (index == active, index));
        let open_tabs: Vec<(usize, String, String)> = order
            .into_iter()
            .map(|index| {
                let tab = &self.tabs[index];
                let path = tab
                    .document
                    .as_ref()
                    .map(|document| document.path.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (index, tab.display_name(), path)
            })
            .collect();
        // A recent that is already open is the open tab (the ranking
        // helper drops the duplicate); only files that still exist come
        // through — the dialog never offers a dead path.
        let recent_files: Vec<PathBuf> = self
            .session
            .recent_files
            .iter()
            .filter(|path| path.is_file())
            .take(SWITCHER_RECENT_CAP)
            .cloned()
            .collect();
        self.switcher_matches = build_switcher_rows(&query, &open_tabs, &recent_files);
        if self.switcher_selection >= self.switcher_matches.len() {
            self.switcher_selection = 0;
        }
    }

    /// Moves the switcher's highlighted row and previews the target: an
    /// open tab's content lands in the editor area immediately, a recent
    /// file stays unopened (opening a file is a real side effect, not a
    /// preview).
    fn switcher_move(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.switcher_matches.is_empty() {
            return;
        }
        let count = self.switcher_matches.len();
        let current = self.switcher_selection as isize;
        let next = (current + delta).rem_euclid(count as isize) as usize;
        self.switcher_selection = next;
        if let SwitcherTarget::Tab(index) = self.switcher_matches[next].target {
            self.preview_tab(index, window, cx);
        }
        cx.notify();
    }

    /// Activates a tab for preview: everything `switch_tab` does except
    /// focusing the editor — the switcher's query field keeps the focus
    /// so typing continues uninterrupted.
    fn preview_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = index.min(self.tabs.len().saturating_sub(1));
        if index != self.active {
            self.close_word_completion(cx);
            self.active = index;
            self.refresh_split_view(window, cx);
            if let Some(bridge) = self.plugin_bridge.as_mut() {
                bridge.rebind(ViewId::Main);
            }
            self.refresh_plugin_bridge_snapshot(cx);
            cx.notify();
        }
    }

    /// Opens the highlighted switcher row: an open tab activates fully
    /// (the editor takes the focus back), a recent file goes through the
    /// ordinary open path.
    fn switcher_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.switcher_matches.get(self.switcher_selection) else {
            self.close_document_switcher(window, cx);
            return;
        };
        match row.target.clone() {
            SwitcherTarget::Tab(index) => {
                self.close_document_switcher(window, cx);
                self.switch_tab(index, window, cx);
            }
            SwitcherTarget::Recent(path) => {
                self.close_document_switcher(window, cx);
                self.open_path(path, window, cx);
            }
        }
    }

    /// Closes the switcher and returns the reader to the tab the dialog
    /// opened over, unless `commit` says a row was chosen.
    fn close_document_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        release_switcher_keys(cx);
        let origin = self.switcher_origin;
        self.dialog = None;
        self.switcher_matches.clear();
        // The preview may have moved the reader to another tab; cancel
        // walks them back to where the dialog opened.
        self.preview_tab(origin, window, cx);
        let editor = self.tab().editor.clone();
        editor.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// The directory a new Find/Replace in Files run starts from: the
    /// current document's folder, or the process directory for untitled
    /// buffers.
    fn default_fif_directory(&self) -> String {
        if let Some(document) = self.opened() {
            if let Some(parent) = Path::new(&document.path).parent() {
                return parent.to_string_lossy().into_owned();
            }
            return document.path.to_string_lossy().into_owned();
        }
        std::env::current_dir()
            .map(|directory| directory.to_string_lossy().into_owned())
            .unwrap_or_else(|_| ".".to_owned())
    }

    /// Reads the dialog fields and starts a Find in Files run. The engine
    /// streams matches on its own thread; the panel fills in as they arrive
    /// and the UI thread never touches the file system.
    fn confirm_find_in_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = self.fif_pattern_input.read(cx).value().trim().to_string();
        if pattern.is_empty() {
            report_problem("Find in Files", "Enter the text to search for.", window, cx);
            return;
        }
        let directory = self.fif_directory_value(cx);
        let filters = self.fif_filters_input.read(cx).value().trim().to_string();
        let excluded = self.fif_excluded_input.read(cx).value().trim().to_string();
        // The dialog's flags persist on every run, so the next start and
        // the next dialog agree on how the user searches.
        self.persist_search_preferences(cx);
        let options = SearchOptions {
            pattern,
            mode: self.fif_mode(),
            case_sensitive: self.fif_case_sensitive,
            whole_word: self.fif_whole_word,
            include_globs: parse_filter_globs(&filters),
            exclude_globs: parse_filter_globs(&excluded),
            respect_ignore_files: true,
            include_hidden: false,
            context_lines: 0,
            max_results: Some(
                u64::from(self.preferences.search.max_results).min(FIND_RESULT_MATCH_CAP),
            ),
        };

        let (rx, handle) = match spawn_search(directory, options) {
            Ok(pair) => pair,
            Err(error) => {
                report_problem("Find in Files", &error.to_string(), window, cx);
                return;
            }
        };
        self.fif_find_results = Some(FindInFilesRun {
            collector: ResultsCollector::new(
                Some(FIND_RESULT_FILE_CAP),
                Some(FIND_RESULT_MATCH_CAP),
            ),
            running: true,
            handle: Some(handle),
        });
        self.dialog = None;
        cx.notify();
        self.bridge_search_events(rx, cx);
    }

    /// Reads the Replace in Files dialog fields and asks for confirmation
    /// before touching the disk: the command rewrites every matching file
    /// in the directory tree, so the reference's confirmation step stands
    /// between the dialog and the engine.
    fn confirm_replace_in_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = self.fif_pattern_input.read(cx).value().trim().to_string();
        if pattern.is_empty() {
            report_problem(
                "Replace in Files",
                "Enter the text to search for.",
                window,
                cx,
            );
            return;
        }
        let directory = self.fif_directory_value(cx);
        let replacement = self.fif_replacement_input.read(cx).value().to_string();
        let filters = self.fif_filters_input.read(cx).value().trim().to_string();
        let excluded = self.fif_excluded_input.read(cx).value().trim().to_string();
        let mode = self.fif_mode();
        // Same persistence contract as Find in Files: the flags survive
        // the process.
        self.persist_search_preferences(cx);
        let options = ReplaceInFilesOptions {
            pattern: pattern.clone(),
            replacement,
            mode,
            case_sensitive: self.fif_case_sensitive,
            whole_word: self.fif_whole_word,
            include_globs: parse_filter_globs(&filters),
            exclude_globs: parse_filter_globs(&excluded),
            respect_ignore_files: true,
            include_hidden: false,
        };

        // The confirmation names the scope so a wrong directory or filter
        // is caught before any file is rewritten.
        let detail = format!(
            "Directory: {}\nFind what: {}\nReplace with: {}",
            directory.display(),
            pattern,
            options.replacement
        );
        let receiver = window.prompt(
            PromptLevel::Warning,
            "Replace in Files rewrites matching files on disk. Continue?",
            Some(&detail),
            &["Cancel", "Replace All"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if receiver.await == Ok(1) {
                this.update_in(cx, |shell, window, cx| {
                    shell.start_replace_in_files(directory, options, window, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Spawns the Replace in Files engine for confirmed options and opens
    /// the streaming results panel. Files are rewritten atomically by the
    /// engine; failures keep the originals and are listed in the panel.
    fn start_replace_in_files(
        &mut self,
        directory: PathBuf,
        options: ReplaceInFilesOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (rx, handle) = match spawn_replace_in_files(directory, options) {
            Ok(pair) => pair,
            Err(error) => {
                report_problem("Replace in Files", &error.to_string(), window, cx);
                return;
            }
        };
        self.fif_replace_results = Some(ReplaceInFilesRun {
            results: Vec::new(),
            dropped_files: 0,
            summary: None,
            running: true,
            handle: Some(handle),
        });
        self.dialog = None;
        cx.notify();
        self.bridge_replace_events(rx, cx);
    }

    /// The trimmed search directory from the dialog, falling back to the
    /// default when the field is blank.
    fn fif_directory_value(&self, cx: &Context<Self>) -> PathBuf {
        let raw = self.fif_directory_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            PathBuf::from(self.default_fif_directory())
        } else {
            PathBuf::from(raw)
        }
    }

    /// The match mode the checkboxes describe.
    fn fif_mode(&self) -> SearchMode {
        if self.fif_regex_mode {
            SearchMode::Regex
        } else {
            SearchMode::Literal
        }
    }

    /// Forwards Find in Files events into the panel state. Called from the
    /// bridge on every batch, never from the UI thread itself.
    fn push_search_event(&mut self, event: SearchEvent, cx: &mut Context<Self>) {
        if let Some(run) = self.fif_find_results.as_mut() {
            run.collector.push(&event);
            if matches!(event, SearchEvent::Done(_)) {
                run.running = false;
                run.handle = None;
            }
            cx.notify();
        }
    }

    /// Forwards Replace in Files events into the panel state.
    fn push_replace_event(&mut self, event: ReplaceEvent, cx: &mut Context<Self>) {
        if let Some(run) = self.fif_replace_results.as_mut() {
            match event {
                ReplaceEvent::File(result) => {
                    if run.results.len() < REPLACE_RESULT_FILE_CAP {
                        run.results.push(result);
                    } else {
                        run.dropped_files += 1;
                    }
                }
                ReplaceEvent::Done(summary) => {
                    run.summary = Some(summary);
                    run.running = false;
                    run.handle = None;
                }
            }
            cx.notify();
        }
    }

    /// Streams Find in Files events to the shell: the engine's channel is
    /// drained in batches between short async sleeps, so the UI thread is
    /// never blocked on file I/O and a burst of matches costs one update
    /// instead of one per match. Dropping the receiver (closing the shell)
    /// stops the engine through its abandon semantics.
    fn bridge_search_events(&self, rx: Receiver<SearchEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                match rx.try_recv() {
                    Ok(event) => {
                        let mut batch = vec![event];
                        while batch.len() < EVENT_BATCH {
                            match rx.try_recv() {
                                Ok(next) => batch.push(next),
                                Err(_) => break,
                            }
                        }
                        for event in batch {
                            let finished = matches!(event, SearchEvent::Done(_));
                            let delivered = this
                                .update(cx, |shell, cx| shell.push_search_event(event, cx))
                                .is_ok();
                            if finished || !delivered {
                                return;
                            }
                        }
                    }
                    Err(TryRecvError::Empty) => {
                        cx.background_executor().timer(BRIDGE_POLL_INTERVAL).await;
                    }
                    Err(TryRecvError::Disconnected) => return,
                }
            }
        })
        .detach();
    }

    /// The Replace in Files counterpart of [`Self::bridge_search_events`].
    fn bridge_replace_events(&self, rx: Receiver<ReplaceEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                match rx.try_recv() {
                    Ok(event) => {
                        let mut batch = vec![event];
                        while batch.len() < EVENT_BATCH {
                            match rx.try_recv() {
                                Ok(next) => batch.push(next),
                                Err(_) => break,
                            }
                        }
                        for event in batch {
                            let finished = matches!(event, ReplaceEvent::Done(_));
                            let delivered = this
                                .update(cx, |shell, cx| shell.push_replace_event(event, cx))
                                .is_ok();
                            if finished || !delivered {
                                return;
                            }
                        }
                    }
                    Err(TryRecvError::Empty) => {
                        cx.background_executor().timer(BRIDGE_POLL_INTERVAL).await;
                    }
                    Err(TryRecvError::Disconnected) => return,
                }
            }
        })
        .detach();
    }

    /// Requests cancellation of the active Find in Files run.
    fn cancel_find_in_files(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self.fif_find_results.as_mut()
            && let Some(handle) = &run.handle
        {
            handle.cancel();
        }
        cx.notify();
    }

    /// Requests cancellation of the active Replace in Files run. Files the
    /// engine already rewrote stay rewritten; the rest are left untouched.
    fn cancel_replace_in_files(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self.fif_replace_results.as_mut()
            && let Some(handle) = &run.handle
        {
            handle.cancel();
        }
        cx.notify();
    }

    /// Dismisses the Find in Files panel. Closing the panel also drops the
    /// event receiver, which stops an abandoned engine run promptly.
    fn close_find_in_files(&mut self, cx: &mut Context<Self>) {
        self.fif_find_results = None;
        cx.notify();
    }

    /// Dismisses the Replace in Files panel.
    fn close_replace_in_files(&mut self, cx: &mut Context<Self>) {
        self.fif_replace_results = None;
        cx.notify();
    }

    /// Opens the result's file (or switches to its tab) and puts the cursor
    /// at the start of the matching line.
    fn jump_to_match(
        &mut self,
        path: PathBuf,
        line_number: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_path(path, window, cx);
        let line_count = self.editor().read(cx).text().lines_len() as u64;
        let line = (line_number.max(1).saturating_sub(1)).min(line_count.saturating_sub(1)) as u32;
        self.editor().update(cx, |state, cx| {
            state.set_cursor_position(Position { line, character: 0 }, window, cx);
        });
        cx.notify();
    }

    /// The bottom-docked Find in Files results panel, present while a run is
    /// streaming or its results are being inspected. Rows are grouped per
    /// file; clicking a match opens that file at that line.
    fn find_results_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let run = self.fif_find_results.as_ref()?;
        let theme = cx.theme();
        let snapshot = run.collector.snapshot();
        let retained: usize = snapshot.files.iter().map(|file| file.matches.len()).sum();

        let status = if run.running {
            format!(
                "Searching… {retained} matches in {} files so far",
                snapshot.files.len()
            )
        } else if snapshot.summary.cancelled {
            format!(
                "Cancelled — {retained} matches in {} files",
                snapshot.files.len()
            )
        } else {
            let mut text = format!("{retained} matches in {} files", snapshot.files.len());
            if snapshot.dropped_matches > 0 {
                text.push_str(&format!(
                    " ({} more matches not shown)",
                    snapshot.dropped_matches
                ));
            }
            if snapshot.dropped_files > 0 {
                text.push_str(&format!(
                    " ({} more files not shown)",
                    snapshot.dropped_files
                ));
            }
            text
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        for (file_index, file) in snapshot.files.iter().enumerate() {
            rows.push(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(file.path.display().to_string())
                    .into_any_element(),
            );
            if file.truncated_in_file {
                rows.push(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.foreground)
                        .child("    … more matches not shown")
                        .into_any_element(),
                );
            }
            for (match_index, found) in file.matches.iter().enumerate() {
                let path = found.path.clone();
                let line_number = found.line_number;
                let label = format!("  {}: {}", found.line_number, found.line_text.trim());
                rows.push(
                    div()
                        .id(SharedString::from(format!(
                            "fif-{file_index}-{match_index}"
                        )))
                        .pl_6()
                        .text_size(px(12.))
                        .text_color(theme.foreground)
                        .cursor_pointer()
                        .child(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.jump_to_match(path.clone(), line_number, window, cx);
                        }))
                        .into_any_element(),
                );
            }
        }

        let mut buttons = Vec::new();
        if run.running {
            buttons.push(
                Button::new("fif-cancel")
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_find_in_files(cx)))
                    .into_any_element(),
            );
        }
        buttons.push(
            Button::new("fif-close")
                .label("Close")
                .on_click(cx.listener(|this, _, _, cx| this.close_find_in_files(cx)))
                .into_any_element(),
        );

        Some(
            div()
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .h(px(RESULTS_PANEL_HEIGHT))
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Find in Files"),
                                )
                                .child(div().text_size(px(12.)).child(status)),
                        )
                        .children(buttons),
                )
                .child(
                    div()
                        .id("fif-results-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .px_3()
                        .py_1()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// The bottom-docked Find All in Current Document panel: one row per
    /// match with its line, plus the run's summary. Clicking a match
    /// selects it in the document.
    fn document_find_results_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let results = self.document_find_results.as_ref()?;
        let theme = cx.theme();
        let mut status = format!("{} matches for \"{}\"", results.matches.len(), results.term);
        if results.dropped > 0 {
            status.push_str(&format!(" ({} more matches not shown)", results.dropped));
        }

        let rows: Vec<AnyElement> = results
            .matches
            .iter()
            .enumerate()
            .map(|(index, found)| {
                let byte_range = found.byte_range.clone();
                div()
                    .id(SharedString::from(format!("doc-find-{index}")))
                    .pl_6()
                    .text_size(px(12.))
                    .text_color(theme.foreground)
                    .cursor_pointer()
                    .child(format!("  {}: {}", found.line, found.text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_document_find_match(byte_range.clone(), cx);
                    }))
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .h(px(RESULTS_PANEL_HEIGHT))
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Find Result"),
                                )
                                .child(div().text_size(px(12.)).child(status)),
                        )
                        .child(
                            Button::new("doc-find-close")
                                .label("Close")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_document_find_results(cx)
                                }))
                                .into_any_element(),
                        ),
                )
                .child(
                    div()
                        .id("doc-find-results-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .px_3()
                        .py_1()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// The bottom-docked Replace in Files panel: one row per rewritten or
    /// failed file, plus the final summary. Clicking a rewritten file opens
    /// it.
    fn replace_results_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let run = self.fif_replace_results.as_ref()?;
        let theme = cx.theme();

        let status = match (&run.summary, run.running) {
            (Some(summary), _) => {
                let mut text = format!(
                    "{} files rewritten, {} replacements",
                    summary.files_replaced, summary.replacements
                );
                if summary.cancelled {
                    text.insert_str(0, "Cancelled — ");
                }
                if summary.files_failed > 0 {
                    text.push_str(&format!(", {} failed", summary.files_failed));
                }
                if summary.files_skipped > 0 {
                    text.push_str(&format!(
                        ", {} skipped (binary or undecodable)",
                        summary.files_skipped
                    ));
                }
                text
            }
            (None, true) => "Replacing…".to_owned(),
            (None, false) => "No results".to_owned(),
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, result) in run.results.iter().enumerate() {
            let path = result.path.clone();
            let label = match &result.outcome {
                ReplaceOutcome::Replaced { replacements } => {
                    format!("{} ({replacements} replacements)", result.path.display())
                }
                ReplaceOutcome::Failed(message) => {
                    format!("{} (failed: {message})", result.path.display())
                }
                ReplaceOutcome::NoMatches => format!("{} (no matches)", result.path.display()),
                ReplaceOutcome::Skipped(reason) => format!(
                    "{} (skipped: {})",
                    result.path.display(),
                    describe_replace_skip(*reason)
                ),
            };
            let clickable = matches!(result.outcome, ReplaceOutcome::Replaced { .. });
            let mut row = div()
                .id(SharedString::from(format!("rif-{index}")))
                .text_size(px(12.))
                .text_color(theme.foreground)
                .child(label);
            if clickable {
                row = row
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(path.clone(), window, cx);
                    }));
            }
            rows.push(row.into_any_element());
        }
        if run.dropped_files > 0 {
            rows.push(
                div()
                    .text_size(px(12.))
                    .text_color(theme.foreground)
                    .child(format!("… {} more files not shown", run.dropped_files))
                    .into_any_element(),
            );
        }

        let mut buttons = Vec::new();
        if run.running {
            buttons.push(
                Button::new("rif-cancel")
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_replace_in_files(cx)))
                    .into_any_element(),
            );
        }
        buttons.push(
            Button::new("rif-close")
                .label("Close")
                .on_click(cx.listener(|this, _, _, cx| this.close_replace_in_files(cx)))
                .into_any_element(),
        );

        Some(
            div()
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .h(px(RESULTS_PANEL_HEIGHT))
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Replace in Files"),
                                )
                                .child(div().text_size(px(12.)).child(status)),
                        )
                        .children(buttons),
                )
                .child(
                    div()
                        .id("rif-results-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .px_3()
                        .py_1()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// Asks for a path with the in-window prompt and opens it when the user
    /// confirms.
    fn open_via_dialog(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // Opening no longer discards anything: the file lands in a new tab
        // (or replaces only a pristine untitled one), so there is nothing
        // to confirm before the prompt.
        self.dialog = Some(DialogKind::Open);
        cx.notify();
    }

    /// Opens the hash Generate prompt for `tool` with the field cleared and
    /// focused.
    fn open_hash_dialog(
        &mut self,
        tool: ToolOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hash_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::GenerateHash(tool));
        self.hash_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Confirms the hash Generate prompt: hashes the entered text and
    /// reports the digest, which is also on the clipboard.
    fn confirm_hash(&mut self, tool: ToolOperation, window: &mut Window, cx: &mut Context<Self>) {
        // Hashes are byte-exact, so the prompt value is used verbatim.
        let raw = self.hash_input.read(cx).value().to_string();
        if raw.is_empty() {
            return;
        }
        self.report_tool_result(tool, &raw, window, cx);
    }

    /// Runs `tool` over the active selection, or the whole document when
    /// nothing is selected, and reports the result.
    fn run_tool(&mut self, tool: ToolOperation, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor().read(cx);
        let selection = editor.selected_value().to_string();
        let input = if selection.is_empty() {
            editor.text().to_string()
        } else {
            selection
        };
        let _ = editor;
        if input.is_empty() {
            return;
        }
        self.report_tool_result(tool, &input, window, cx);
    }

    /// Applies `tool` to `input`, copies the result to the clipboard, and
    /// shows it in an info dialog. Decode failures are problems the user
    /// can act on, never silent rewrites.
    fn report_tool_result(
        &mut self,
        tool: ToolOperation,
        input: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match tool.apply(input) {
            Ok(result) => {
                cx.write_to_clipboard(ClipboardItem::new_string(result.clone()));
                report_info(
                    tool.label(),
                    &format!("{} — copied to the clipboard", tool_preview(&result)),
                    window,
                    cx,
                );
            }
            Err(error) => report_problem(tool.label(), &error.to_string(), window, cx),
        }
    }

    /// Opens a file from the recent list in a tab, like Open.
    fn open_recent(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(path, window, cx);
    }

    /// Saves the active document to its known path.
    ///
    /// Untitled documents fall back to the Save As prompt.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.opened().map(|document| document.path.clone()) else {
            self.start_dialog(DialogKind::SaveAs, window, cx);
            return;
        };
        let index = self.active;
        self.write_tab_document(index, &path, EndOfLinePolicy::Preserve, window, cx);
    }

    /// Opens the Save As prompt.
    fn save_as(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(DialogKind::SaveAs);
        cx.notify();
    }

    /// Closes the active tab, asking about unsaved changes first like the
    /// reference's File → Close. Closing the last tab leaves a fresh
    /// untitled buffer.
    fn close_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active;
        self.close_tab(active, window, cx);
    }

    /// Opens the Save a Copy As prompt.
    fn save_copy_as(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(DialogKind::SaveCopyAs);
        cx.notify();
    }

    /// Writes the editor buffer to `path` without switching to it.
    ///
    /// This is File → Save a Copy As: the current document keeps its path,
    /// its modified state, and the undo stack; only a new file appears on
    /// disk. The format metadata of the open document is reused so the
    /// copy saves in the same encoding, with the same BOM and line-ending
    /// policy as the original.
    fn write_document_copy(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.opened().cloned() else {
            // An untitled buffer has no metadata to copy; the command is a
            // plain Save As instead.
            let index = self.active;
            self.write_tab_document(index, path, EndOfLinePolicy::Preserve, window, cx);
            return;
        };

        let rope = self.editor().read(cx).text().clone();
        let snapshot =
            Document::from_engine_with(engine_view(&rope), document.detection, document.selected);
        match snapshot.save_to(path, document.encoding(), None) {
            Ok(()) => {
                self.record_recent(path, cx);
            }
            Err(error) => {
                report_problem(
                    "Save a Copy As",
                    &format!("could not save {}: {error}", path.display()),
                    window,
                    cx,
                );
            }
        }
    }

    /// Opens the Rename prompt, prefilled with the current path.
    fn rename_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.opened() else {
            // Renaming an untitled buffer is a Save As with a new name.
            self.dialog = Some(DialogKind::SaveAs);
            cx.notify();
            return;
        };
        let current = document.path.to_string_lossy().into_owned();
        self.path_input.update(cx, |state, cx| {
            state.set_value(current, window, cx);
        });
        self.dialog = Some(DialogKind::Rename);
        cx.notify();
    }

    /// Writes the editor buffer of the tab at `index` to `path` through the
    /// document core's atomic save protocol.
    ///
    /// The buffer lives in the tab editor's rope, so a save rebuilds a
    /// `Document` from the engine's view of that rope, carrying the format
    /// metadata recorded when the file was loaded
    /// (`Document::from_engine_with`).
    /// `save_to` then re-emits the BOM and encoding exactly as loaded, and
    /// the live buffer never holds the invisible BOM character.
    /// Copies the previous on-disk version of `path` aside per the Backup
    /// preference, the reference's doSave backup step: `<name>.bak` beside
    /// the file for Simple, `<name>.<timestamp>.bak` in an `nppBackup`
    /// subfolder for Verbose, both honoured with a custom backup directory.
    ///
    /// Returns `false` when the save must abort: only a copy failure does
    /// that. A file that does not exist yet, the large-file restriction
    /// (the reference's 200 MiB styling limit), and the preference being
    /// off are all quiet no-ops the save proceeds from.
    fn backup_previous_version(&self, path: &Path, window: &mut Window, cx: &mut App) -> bool {
        let backup = self.preferences.backup.clone();
        let Some(target) = backup_file_path(&backup, path, &backup_stamp()) else {
            return true;
        };
        // The backup copies the file about to be replaced; a file that does
        // not exist yet is a fresh Save As with nothing to keep.
        let Ok(metadata) = std::fs::metadata(path) else {
            return true;
        };
        if metadata.len() >= BACKUP_SKIP_SIZE_BYTES {
            return true;
        }
        if let Some(parent) = target.parent() {
            // The reference creates the directory (SHCreateDirectory) and
            // carries on; a copy failure below reports the real problem.
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::copy(path, &target) {
            Ok(_) => true,
            Err(error) => {
                report_problem(
                    "File Backup Failed",
                    &format!(
                        "The previous version of the file could not be saved into the backup \
                         directory at \"{}\" ({error}).\nThe save was cancelled so the \
                         previous version is not lost.",
                        target.display()
                    ),
                    window,
                    cx,
                );
                false
            }
        }
    }

    fn write_tab_document(
        &mut self,
        index: usize,
        path: &Path,
        policy: EndOfLinePolicy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The reference's doSave refuses a read-only buffer before anything
        // else, with the read-only flag seeded from the file's attribute at
        // load time. The disk is checked again here so a file made read-only
        // after it was opened fails the same way instead of deeper in the
        // write.
        if self.tabs[index].read_only || file_is_read_only(path) {
            report_problem(
                "Save Failed - File is Read-Only",
                &format!(
                    "\"{}\"\nThe file is read-only and cannot be saved.\n\
                     Please remove read-only then save your file.",
                    path.display()
                ),
                window,
                cx,
            );
            return;
        }
        // The reference's doSave copies the previous version aside before
        // the new content lands; a copy failure aborts the save (the
        // reference asks yes/no first) so nothing is lost either way.
        if !self.backup_previous_version(path, window, cx) {
            return;
        }
        let tab = &self.tabs[index];
        let (encoding, detection, selected, was_untitled) = match &tab.document {
            Some(document) => (
                document.encoding(),
                document.detection,
                document.selected,
                false,
            ),
            None => tab.pending_encoding.map_or(
                // Untitled documents save as UTF-8 unless the user converted
                // them first; the pending choice then becomes the saved
                // document's format metadata.
                (
                    Encoding::Utf8,
                    Detection {
                        encoding: Encoding::Utf8,
                        had_bom: false,
                        confident: true,
                    },
                    None,
                    true,
                ),
                |choice| {
                    (
                        choice.encoding(),
                        Detection {
                            encoding: choice.encoding(),
                            had_bom: choice.had_bom(),
                            confident: true,
                        },
                        Some(choice.encoding()),
                        true,
                    )
                },
            ),
        };

        let rope = tab.editor.read(cx).text().clone();
        let document = Document::from_engine_with(engine_view(&rope), detection, selected);

        let normalize = match policy {
            EndOfLinePolicy::Preserve => None,
            EndOfLinePolicy::Normalize(style) => Some(style),
        };

        match document.save_to(path, encoding, normalize) {
            Ok(()) => {
                // The pending conversion is now the saved document's format.
                self.tabs[index].pending_encoding = None;
                self.tabs[index].document = Some(OpenedDocument {
                    path: path.to_path_buf(),
                    detection,
                    selected,
                });
                self.tabs[index].modified = false;
                // The saved content is what Git will diff against; the
                // gutter indicators re-derive on the flush debounce.
                self.mark_git_gutters_dirty(cx);
                if was_untitled {
                    let language = language_for_path(path);
                    if let Some(language) = language {
                        self.tabs[index].editor.update(cx, |state, cx| {
                            state.set_highlighter(language.highlighter(), cx);
                        });
                    }
                }
                let census_rope = self.tabs[index].editor.read(cx).text().clone();
                self.tabs[index].census = census_for(&census_rope);
                self.tabs[index].stats = document_stats(&engine_view(&census_rope));
                self.record_recent(path, cx);
                self.refresh_watch_stamp(path);
                // The buffer is saved now, so its crash snapshot retires.
                self.remove_tab_snapshot(index);
                cx.notify();
            }
            Err(error) => {
                report_problem(
                    "Save failed",
                    &format!("could not save {}: {error}", path.display()),
                    window,
                    cx,
                );
            }
        }
    }

    /// Adds `path` to the recent list and refreshes the session snapshot
    /// (recent files plus every open tab path), persisting both atomically
    /// when a session store is available.
    fn record_recent(&mut self, path: &Path, cx: &mut Context<Self>) {
        let limit = self.preferences.general.recent_files_limit;
        self.session.remember_file(path.to_path_buf(), limit);
        self.sync_session(cx);
        // The recent list the File menu shows comes from the session; a
        // change must rebuild the menus before the next time the user looks.
        self.refresh_menus(cx);
    }

    /// Reopens the most recent entry of the recent list (the reference's
    /// Restore Recent Closed File, Ctrl+Shift+T). The recent list keeps
    /// every closed file because opening one records it, so the first
    /// entry is the file the reference's getFirstItem would return, and an
    /// entry that is already open simply comes to the front.
    fn restore_recent_closed_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.session.recent_files.first().cloned() else {
            return;
        };
        self.open_path(path, window, cx);
    }

    /// Opens every recent file that still exists, oldest first, like the
    /// reference's Open All Recent Files. The walk ends on the most recent
    /// entry, and a file that is already open just comes to the front.
    /// Entries whose file is gone are skipped: the reference reports each
    /// missing file with its own dialog, which would stack here.
    fn open_all_recent_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let oldest_first: Vec<PathBuf> = self.session.recent_files.iter().rev().cloned().collect();
        for path in oldest_first {
            if !path.exists() {
                continue;
            }
            self.open_path(path, window, cx);
        }
    }

    /// Clears the recent list and refreshes the File menu (the reference's
    /// Empty Recent Files List). The list stays empty until a file opens
    /// again; the session store records the cleared list immediately.
    fn empty_recent_files_list(&mut self, cx: &mut Context<Self>) {
        if self.session.recent_files.is_empty() {
            return;
        }
        self.session.recent_files.clear();
        self.sync_session(cx);
        self.refresh_menus(cx);
    }

    /// Opens the Preferences dialog, seeding every field from the current
    /// persisted preferences. Edits collect into a copy; OK applies them,
    /// Cancel drops them.
    fn open_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_preferences = Some(self.preferences.clone());
        let tab_size = self.preferences.editor.tab_size.to_string();
        let recent_limit = self.preferences.general.recent_files_limit.to_string();
        let interval = self
            .preferences
            .general
            .snapshot_interval_seconds
            .to_string();
        let backup_directory = self.preferences.backup.custom_directory.clone();
        let autoc_from = self.preferences.completion.from_char.to_string();
        let font_family = self.preferences.editor.font_family.clone();
        let font_size = self.preferences.editor.font_size.to_string();
        self.prefs_tab_input
            .update(cx, |state, cx| state.set_value(tab_size, window, cx));
        self.prefs_recent_input
            .update(cx, |state, cx| state.set_value(recent_limit, window, cx));
        self.prefs_interval_input
            .update(cx, |state, cx| state.set_value(interval, window, cx));
        self.prefs_backup_dir_input.update(cx, |state, cx| {
            state.set_value(backup_directory, window, cx)
        });
        self.prefs_autoc_from_input
            .update(cx, |state, cx| state.set_value(autoc_from, window, cx));
        self.prefs_font_family_input
            .update(cx, |state, cx| state.set_value(font_family, window, cx));
        self.prefs_font_size_input
            .update(cx, |state, cx| state.set_value(font_size, window, cx));
        self.dialog = Some(DialogKind::Preferences);
        cx.notify();
    }

    /// Applies the Preferences dialog's edits: every numeric field is
    /// validated before anything changes, and an invalid value reopens the
    /// dialog with the edits kept instead of applying a partial set. The
    /// editor-visible settings then reach every open tab.
    fn confirm_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut pending) = self.pending_preferences.take() else {
            return;
        };
        let tab_size = match self.prefs_tab_input.read(cx).value().trim().parse::<u8>() {
            Ok(size) if (1..=16).contains(&size) => size,
            _ => {
                self.pending_preferences = Some(pending);
                self.dialog = Some(DialogKind::Preferences);
                report_problem(
                    "Preferences",
                    "the tab size must be a number between 1 and 16",
                    window,
                    cx,
                );
                return;
            }
        };
        let recent_limit = match self
            .prefs_recent_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
        {
            Ok(limit) => limit,
            _ => {
                self.pending_preferences = Some(pending);
                self.dialog = Some(DialogKind::Preferences);
                report_problem(
                    "Preferences",
                    "the recent files limit must be a non-negative number",
                    window,
                    cx,
                );
                return;
            }
        };
        let interval = match self
            .prefs_interval_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
        {
            // Zero would spin the snapshot pass with no pause.
            Ok(seconds) if seconds >= 1 => seconds,
            _ => {
                self.pending_preferences = Some(pending);
                self.dialog = Some(DialogKind::Preferences);
                report_problem(
                    "Preferences",
                    "the snapshot interval must be at least one second",
                    window,
                    cx,
                );
                return;
            }
        };

        let backup_directory = self
            .prefs_backup_dir_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        // The Auto-Completion pane's threshold, validated like the other
        // numeric fields before anything is applied.
        let autoc_from = match self
            .prefs_autoc_from_input
            .read(cx)
            .value()
            .trim()
            .parse::<u8>()
        {
            Ok(from) if (AUTOC_FROM_CHAR_MIN..=AUTOC_FROM_CHAR_MAX).contains(&from) => from,
            _ => {
                self.pending_preferences = Some(pending);
                self.dialog = Some(DialogKind::Preferences);
                report_problem(
                    "Preferences",
                    "the auto-completion threshold must be a number between 1 and 16",
                    window,
                    cx,
                );
                return;
            }
        };
        if pending.backup.use_custom_directory && backup_directory.is_empty() {
            self.pending_preferences = Some(pending);
            self.dialog = Some(DialogKind::Preferences);
            report_problem(
                "Preferences",
                "the custom backup directory cannot be empty while it is enabled",
                window,
                cx,
            );
            return;
        }
        // The Editor section's font: the family may be any installed name
        // (or the logical `monospace`), the size must parse into the
        // settings' validated range.
        let font_family = self
            .prefs_font_family_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let font_size = match self
            .prefs_font_size_input
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
        {
            Ok(size) if (5.0..=72.0).contains(&size) => size,
            _ => {
                self.pending_preferences = Some(pending);
                self.dialog = Some(DialogKind::Preferences);
                report_problem(
                    "Preferences",
                    "the font size must be a number between 5 and 72",
                    window,
                    cx,
                );
                return;
            }
        };
        if font_family.is_empty() {
            self.pending_preferences = Some(pending);
            self.dialog = Some(DialogKind::Preferences);
            report_problem(
                "Preferences",
                "the font family cannot be empty; use monospace for the platform default",
                window,
                cx,
            );
            return;
        }
        pending.editor.tab_size = tab_size;
        pending.general.recent_files_limit = recent_limit;
        pending.general.snapshot_interval_seconds = interval;
        pending.backup.custom_directory = backup_directory;
        pending.completion.from_char = autoc_from;
        pending.editor.font_family = font_family.clone();
        pending.editor.font_size = font_size;
        let show_line_numbers = pending.editor.show_line_numbers;
        let word_wrap = pending.editor.word_wrap;
        let show_whitespace = pending.editor.show_whitespace;
        let indent_guides = pending.editor.indent_guides;
        let smart_indent = pending.editor.smart_indent;
        let tab_size_setting = TabSize {
            tab_size: usize::from(pending.editor.tab_size),
            hard_tabs: !pending.editor.insert_spaces,
        };
        self.preferences = pending;
        self.persist_preferences();

        // The editor-visible settings reach every open tab, not just the
        // active one; the snapshot loop picks up its interval on the next
        // pass by reading the preferences each tick. A split pane over the
        // active tab picks them up too. The font lands on the toolkit's
        // global theme, which every editor renders with.
        crate::themes::apply_editor_font(&font_family, font_size, cx);
        for tab in &self.tabs {
            tab.editor.update(cx, |state, cx| {
                state.set_line_number(show_line_numbers, window, cx);
                state.set_soft_wrap(word_wrap, window, cx);
                state.set_show_whitespaces(show_whitespace, window, cx);
                state.set_indent_guides(indent_guides, window, cx);
                state.set_smart_indent(smart_indent, window, cx);
                state.set_tab_size(tab_size_setting, cx);
            });
        }
        if let Some(clone) = &self.split_view {
            clone.update(cx, |state, cx| {
                state.set_line_number(show_line_numbers, window, cx);
                state.set_soft_wrap(word_wrap, window, cx);
                state.set_show_whitespaces(show_whitespace, window, cx);
                state.set_indent_guides(indent_guides, window, cx);
                state.set_smart_indent(smart_indent, window, cx);
                state.set_tab_size(tab_size_setting, cx);
            });
        }
        cx.notify();
    }

    /// Reveals the current file's folder in the platform file manager (the
    /// reference's Open Containing Folder): Explorer selects the file,
    /// Finder reveals it, and other desktops open the folder. Untitled
    /// documents have no folder to open.
    fn open_containing_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.opened() else {
            return;
        };
        let path = document.path.clone();
        self.reveal_path_in_file_manager(&path, window, cx);
    }

    /// Toggles Post-it mode, the reference's F12 surface: the menu bar,
    /// tab strip, panels, and status bar hide until the next toggle, and
    /// everything that was open comes back exactly as it was. The
    /// reference also raises the window above everything and drops its
    /// border; the platform layer exposes neither an always-on-top level
    /// nor runtime borderless decorations, so the chromeless editing
    /// surface is the part that ports.
    fn toggle_post_it(&mut self, cx: &mut Context<Self>) {
        self.post_it = !self.post_it;
        cx.notify();
    }

    /// Opens the Help menu's About box.
    fn open_about_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_dialog(DialogKind::About, window, cx);
    }

    /// Opens the project's home page in the platform browser, the Help
    /// menu's one source of truth for documentation links.
    fn open_project_home(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.open_url(env!("CARGO_PKG_REPOSITORY"));
    }

    /// Opens the Shortcut Mapper with the filter cleared: the table of
    /// every shell binding, straight from the entries startup registers,
    /// so what it lists is what the keys do.
    fn start_shortcut_mapper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcut_filter_input.update(cx, |state, cx| {
            state.set_value(String::new(), window, cx);
        });
        self.mapper_tab = MapperTab::Menu;
        self.mapper_selection = None;
        self.shortcut_edit = None;
        self.dialog = Some(DialogKind::ShortcutMapper);
        cx.notify();
    }

    /// Switches the Shortcut Mapper's tab, dropping the selection (the
    /// indices belong to one list) and any edit card.
    fn mapper_select_tab(&mut self, tab: MapperTab, cx: &mut Context<Self>) {
        self.mapper_tab = tab;
        self.mapper_selection = None;
        self.shortcut_edit = None;
        cx.notify();
    }

    /// Selects one row of the mapper's active tab.
    fn mapper_select_row(&mut self, row: MapperRow, cx: &mut Context<Self>) {
        self.mapper_selection = Some(row);
        cx.notify();
    }

    /// The selected row's display name, for the edit card's name field.
    fn mapper_row_name(&self, row: MapperRow) -> String {
        match row.tab {
            MapperTab::Menu => SHELL_SHORTCUTS
                .get(row.index)
                .map(|entry| entry.label.to_string())
                .unwrap_or_default(),
            MapperTab::Macros => self
                .preferences
                .automation
                .macros
                .get(row.index)
                .map(|entry| entry.name.clone())
                .unwrap_or_default(),
            MapperTab::UserCommands => self
                .preferences
                .automation
                .run_commands
                .get(row.index)
                .map(|entry| entry.name.clone())
                .unwrap_or_default(),
        }
    }

    /// Opens the edit card over the selected row, the reference's
    /// ShortcutMapperSubDlg: the current chord decomposes into the
    /// modifier checkboxes and the named key.
    fn mapper_start_modify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.mapper_selection else {
            return;
        };
        let current = row_chord(
            row,
            &self.preferences.shortcuts,
            &self.preferences.automation.macros,
            &self.preferences.automation.run_commands,
        );
        let (ctrl, alt, shift, key) = decompose_chord(current.as_deref().unwrap_or_default());
        let name_editable = !matches!(row.tab, MapperTab::Menu);
        let name = self.mapper_row_name(row);
        self.shortcut_name_input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
        });
        self.shortcut_edit = Some(ShortcutEdit {
            target: row,
            name_editable,
            ctrl,
            alt,
            shift,
            key,
        });
        cx.notify();
    }

    /// Toggles one modifier checkbox of the open edit card, live-updating
    /// the conflict warning like the reference's dialog.
    fn mapper_toggle_modifier(&mut self, modifier: ModifierKind, cx: &mut Context<Self>) {
        let Some(edit) = self.shortcut_edit.as_mut() else {
            return;
        };
        match modifier {
            ModifierKind::Ctrl => edit.ctrl = !edit.ctrl,
            ModifierKind::Alt => edit.alt = !edit.alt,
            ModifierKind::Shift => edit.shift = !edit.shift,
        }
        cx.notify();
    }

    /// Picks one named key of the open edit card.
    fn mapper_pick_key(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(edit) = self.shortcut_edit.as_mut() else {
            return;
        };
        edit.key = key;
        cx.notify();
    }

    /// Cancels the edit card without applying anything.
    fn mapper_cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.shortcut_edit = None;
        cx.notify();
    }

    /// Applies the open edit card: the composed chord binds immediately (a
    /// later binding wins, so no restart is needed), the old chord unbinds
    /// through the keymap's shadow marker, and the override persists —
    /// the reference's accelerator refresh on OK.
    fn mapper_apply_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.shortcut_edit.clone() else {
            return;
        };
        // The reference's isValid: a text-typing key without Ctrl or Alt
        // cannot be a shortcut.
        if !edit_is_valid(&edit.key, edit.ctrl, edit.alt) {
            report_problem(
                "Shortcut",
                "This key needs the Ctrl or Alt modifier to be a shortcut.",
                window,
                cx,
            );
            return;
        }
        let new_chord = edit.chord();
        let old_chord = row_chord(
            edit.target,
            &self.preferences.shortcuts,
            &self.preferences.automation.macros,
            &self.preferences.automation.run_commands,
        );
        if new_chord == old_chord && !edit.name_editable {
            // Nothing changed; the reference's dialog closes the same way.
            self.shortcut_edit = None;
            cx.notify();
            return;
        }
        let name_field: String = self
            .shortcut_name_input
            .read(cx)
            .value()
            .as_ref()
            .to_string();
        let trimmed_name = name_field.trim();
        match edit.target.tab {
            MapperTab::Menu => {
                let Some(entry) = SHELL_SHORTCUTS.get(edit.target.index) else {
                    return;
                };
                let identity = entry.identity();
                // The old chord must stop working: a later binding of the
                // keymap's shadow marker suppresses the earlier one.
                if old_chord != new_chord
                    && let Some(old) = &old_chord
                {
                    unbind_chord(old, identity, cx);
                }
                match &new_chord {
                    Some(chord) => {
                        if entry.install(chord, cx) {
                            let _ = self.preferences.shortcuts.set(identity, chord);
                        } else {
                            report_problem(
                                "Shortcut",
                                "That key combination is not understood on this platform.",
                                window,
                                cx,
                            );
                            return;
                        }
                    }
                    // The None key clears the shortcut, the reference's
                    // disabled accelerator.
                    None => self.preferences.shortcuts.clear_command(identity),
                }
            }
            MapperTab::Macros => {
                let Some(macro_entry) = self
                    .preferences
                    .automation
                    .macros
                    .get_mut(edit.target.index)
                else {
                    return;
                };
                if trimmed_name.is_empty() {
                    report_problem("Shortcut", "The macro name must not be empty.", window, cx);
                    return;
                }
                macro_entry.name = trimmed_name.to_string();
                if old_chord != new_chord
                    && let Some(old) = &old_chord
                {
                    unbind_chord(old, <PlaybackNamedMacro as Action>::name_for_type(), cx);
                }
                match &new_chord {
                    Some(chord) => install_named_chord(
                        chord,
                        PlaybackNamedMacro {
                            name: trimmed_name.to_string(),
                        },
                        cx,
                    ),
                    None => macro_entry.shortcut = None,
                }
                macro_entry.shortcut = new_chord.clone();
                self.refresh_menus(cx);
            }
            MapperTab::UserCommands => {
                let Some(command) = self
                    .preferences
                    .automation
                    .run_commands
                    .get_mut(edit.target.index)
                else {
                    return;
                };
                if trimmed_name.is_empty() {
                    report_problem(
                        "Shortcut",
                        "The command name must not be empty.",
                        window,
                        cx,
                    );
                    return;
                }
                command.name = trimmed_name.to_string();
                if old_chord != new_chord
                    && let Some(old) = &old_chord
                {
                    unbind_chord(old, <ExecuteRunCommand as Action>::name_for_type(), cx);
                }
                match &new_chord {
                    Some(chord) => install_named_chord(
                        chord,
                        ExecuteRunCommand {
                            name: trimmed_name.to_string(),
                        },
                        cx,
                    ),
                    None => command.shortcut = None,
                }
                command.shortcut = new_chord.clone();
                self.refresh_menus(cx);
            }
        }
        self.persist_preferences();
        self.shortcut_edit = None;
        cx.notify();
    }

    /// Clears the selected row's shortcut, the reference's Clear button:
    /// the chord unbinds immediately and the empty override persists, so
    /// startup does not install it again.
    fn mapper_clear_row(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.mapper_selection else {
            return;
        };
        let old_chord = row_chord(
            row,
            &self.preferences.shortcuts,
            &self.preferences.automation.macros,
            &self.preferences.automation.run_commands,
        );
        match row.tab {
            MapperTab::Menu => {
                let Some(entry) = SHELL_SHORTCUTS.get(row.index) else {
                    return;
                };
                let identity = entry.identity();
                if let Some(old) = &old_chord {
                    unbind_chord(old, identity, cx);
                }
                self.preferences.shortcuts.clear_command(identity);
            }
            MapperTab::Macros => {
                let Some(macro_entry) = self.preferences.automation.macros.get_mut(row.index)
                else {
                    return;
                };
                if let Some(old) = &old_chord {
                    unbind_chord(old, <PlaybackNamedMacro as Action>::name_for_type(), cx);
                }
                macro_entry.shortcut = None;
            }
            MapperTab::UserCommands => {
                let Some(command) = self.preferences.automation.run_commands.get_mut(row.index)
                else {
                    return;
                };
                if let Some(old) = &old_chord {
                    unbind_chord(old, <ExecuteRunCommand as Action>::name_for_type(), cx);
                }
                command.shortcut = None;
            }
        }
        self.persist_preferences();
        cx.notify();
    }

    // ----- Word completion, the reference's IDM_EDIT_AUTOCOMPLETE -----

    /// Shows the completion popup at the caret: the candidates the typed
    /// prefix collects from the document. `auto` is the reference's
    /// autoInsert flag — the command path (Ctrl+Space) always shows the
    /// list, the typing path also accepts a single candidate on its own,
    /// exactly `showAutoComplete(autocWord, autoInsert)`.
    fn show_word_completion(&mut self, auto: bool, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor().clone();
        let entity_id = editor.entity_id();
        let (caret, text) = {
            let state = editor.read(cx);
            (state.selected_range().end, state.text().clone())
        };
        let engine = engine_view(&text);
        let (start, end) = word_range(&engine, caret);
        if start >= caret {
            self.close_word_completion(cx);
            return;
        }
        let prefix = text.slice(start..caret).to_string();
        let exclude = text.slice(start..end).to_string();
        let ignore_numbers = self.preferences.completion.ignore_numbers;
        let candidates = collect_word_candidates(
            &engine,
            prefix.as_bytes(),
            exclude.as_bytes(),
            ignore_numbers,
        );
        match candidates.len() {
            0 => self.close_word_completion(cx),
            1 if auto => {
                // The reference inserts the lone candidate straight away
                // when the trigger is the typed character.
                self.completion = Some(CompletionState {
                    editor: entity_id,
                    candidates,
                    selected: 0,
                    prefix: start..caret,
                });
                self.accept_completion(0, window, cx);
            }
            _ => {
                if self.completion.is_none() && !self.completion_keys_installed {
                    install_completion_keys(cx);
                    self.completion_keys_installed = true;
                }
                self.completion = Some(CompletionState {
                    editor: entity_id,
                    candidates,
                    selected: 0,
                    prefix: start..caret,
                });
                cx.notify();
            }
        }
    }

    /// Closes the popup and gives its keys back to the editor.
    fn close_word_completion(&mut self, cx: &mut Context<Self>) {
        if self.completion.take().is_some() {
            if self.completion_keys_installed {
                release_completion_keys(cx);
                self.completion_keys_installed = false;
            }
            cx.notify();
        }
    }

    /// Inserts `index`'s candidate over the popup's prefix range: the
    /// prefix is selected, the candidate replaces the selection (the
    /// editor's SCI_REPLACESEL semantics), and the popup closes.
    fn accept_completion(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.completion.clone() else {
            return;
        };
        if state.editor != self.editor().entity_id() {
            // The popup's tab is no longer the active one; take the popup
            // down rather than write into a background document.
            self.close_word_completion(cx);
            return;
        }
        let candidate = state.candidates.get(index).cloned().unwrap_or_default();
        // The accepted candidate inserts through the typed-edit path, so
        // the auto-trigger must not immediately re-open the popup for the
        // word the insert just completed.
        self.completion_inserted = true;
        let prefix = state.prefix.clone();
        self.editor().update(cx, |editor, cx| {
            editor.set_selected_range(prefix.clone(), cx);
        });
        // The prefix is selected; the candidate replaces the selection
        // through the same path typing uses.
        self.insert_at_cursor(&candidate, window, cx);
        self.close_word_completion(cx);
    }

    /// Whether one edit batch looks like a single typed character — one
    /// insertion, no deletion, at most one character's bytes, no line
    /// terminator — the trigger the reference's SCN_CHARADDED provides.
    fn is_typed_character_edit(edits: &[(InputEdit, Rope)]) -> bool {
        if edits.len() != 1 {
            return false;
        }
        let (edit, _) = &edits[0];
        edit.start_byte == edit.old_end_byte
            && edit.new_end_byte > edit.start_byte
            && edit.new_end_byte - edit.start_byte <= 8
    }

    /// The edit-event side of auto-completion: while the popup is open,
    /// every edit in its tab narrows the list (Scintilla's active list);
    /// while it is closed and the preference is on, a typed character
    /// opens it once the prefix reaches the preference's length.
    fn observe_completion_edits(
        &mut self,
        editor: &Entity<EditorState>,
        event: &InputEditsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.completion_inserted {
            self.completion_inserted = false;
            return;
        }
        if self.restoring || self.playing_back || self.dialog.is_some() {
            return;
        }
        if editor.entity_id() != self.editor().entity_id() {
            return;
        }
        let open = self.completion.is_some();
        let typed = Self::is_typed_character_edit(event.edits());
        let auto = self.preferences.completion.auto_enabled && typed;
        if open || auto {
            self.show_word_completion(open, window, cx);
        }
    }

    /// Walks the popup's highlight one row, wrapping around like the
    /// reference's list.
    fn completion_move(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(state) = self.completion.as_mut() else {
            return;
        };
        if state.candidates.is_empty() {
            return;
        }
        let len = state.candidates.len();
        state.selected = if forward {
            (state.selected + 1) % len
        } else {
            (state.selected + len - 1) % len
        };
        cx.notify();
    }

    /// The Enter/Tab insert path, gated by the reference's two insert
    /// preferences. With the preference off the key only takes the popup
    /// down — the editor's own behavior for the key resumes with the next
    /// press, the same give-the-keys-back step the reference performs.
    fn completion_confirm(&mut self, tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        let preference = if tab {
            self.preferences.completion.insert_selected_with_tab
        } else {
            self.preferences.completion.insert_selected_with_enter
        };
        if !preference {
            self.close_word_completion(cx);
            return;
        }
        let selected = self
            .completion
            .as_ref()
            .map(|state| state.selected)
            .unwrap_or(0);
        self.accept_completion(selected, window, cx);
    }

    /// Opens the Settings menu's export prompt with the field cleared.
    fn start_export_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.path_input.update(cx, |state, cx| {
            state.set_value(String::new(), window, cx);
        });
        self.dialog = Some(DialogKind::ExportSettings);
        cx.notify();
    }

    /// Opens the Settings menu's import prompt with the field cleared.
    fn start_import_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.path_input.update(cx, |state, cx| {
            state.set_value(String::new(), window, cx);
        });
        self.dialog = Some(DialogKind::ImportSettings);
        cx.notify();
    }

    /// Writes the current settings to the chosen file, the reference's
    /// export: a plain copy of the settings store's own format, so the
    /// file imports into any installation.
    fn confirm_export_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.path_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let path = PathBuf::from(raw);
        match PreferencesStore::at(&path).save(&self.preferences) {
            Ok(()) => report_info(
                "Export Settings",
                &format!("settings exported to {}", path.display()),
                window,
                cx,
            ),
            Err(error) => report_problem(
                "Export Settings",
                &format!("could not write {}: {error}", path.display()),
                window,
                cx,
            ),
        }
    }

    /// Adopts the chosen file's settings, the reference's import: the file
    /// loads through the same store that reads the user's own settings —
    /// validated, never guessed at — and the imported values apply to every
    /// open tab and persist, exactly like the Preferences dialog's OK.
    fn confirm_import_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.path_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let path = PathBuf::from(raw);
        let imported = match PreferencesStore::at(&path).load() {
            Ok(LoadedPreferences::Restored { preferences, .. }) => *preferences,
            Ok(LoadedPreferences::Defaults) => {
                report_problem(
                    "Import Settings",
                    &format!("the file {} holds no settings to import", path.display()),
                    window,
                    cx,
                );
                return;
            }
            Err(error) => {
                report_problem(
                    "Import Settings",
                    &format!("could not read {}: {error}", path.display()),
                    window,
                    cx,
                );
                return;
            }
        };

        let show_line_numbers = imported.editor.show_line_numbers;
        let word_wrap = imported.editor.word_wrap;
        let show_whitespace = imported.editor.show_whitespace;
        let indent_guides = imported.editor.indent_guides;
        let smart_indent = imported.editor.smart_indent;
        let tab_size_setting = TabSize {
            tab_size: usize::from(imported.editor.tab_size),
            hard_tabs: !imported.editor.insert_spaces,
        };
        self.preferences = imported;
        self.persist_preferences();
        for tab in &self.tabs {
            tab.editor.update(cx, |state, cx| {
                state.set_line_number(show_line_numbers, window, cx);
                state.set_soft_wrap(word_wrap, window, cx);
                state.set_show_whitespaces(show_whitespace, window, cx);
                state.set_indent_guides(indent_guides, window, cx);
                state.set_smart_indent(smart_indent, window, cx);
                state.set_tab_size(tab_size_setting, cx);
            });
        }
        report_info(
            "Import Settings",
            &format!("settings imported from {}", path.display()),
            window,
            cx,
        );
        cx.notify();
    }

    /// Shows the reference's View → Summary dialog: the file's identity
    /// and timestamps when it has been saved, then the document counts and
    /// the selection totals.
    ///
    /// Characters count the reference's "without line endings" figure, the
    /// line count follows the editor's raw line model (a trailing
    /// terminator ends a final empty line), and the selection section sums
    /// every selection the editor holds.
    fn show_summary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rope = self.editor().read(cx).text().clone();
        let selections = self.editor().read(cx).selections();
        let stats = self.tab().stats;
        let census = self.tab().census;
        let path = self
            .tab()
            .document
            .as_ref()
            .map(|document| document.path.clone());

        let mut summary = String::new();
        if let Some(path) = &path {
            summary.push_str(&format!("Full file path: {}\n", path.display()));
            if let Ok(metadata) = std::fs::metadata(path) {
                if let Ok(created) = metadata.created() {
                    summary.push_str(&format!("Created: {}\n", describe_file_time(created)));
                }
                if let Ok(modified) = metadata.modified() {
                    summary.push_str(&format!("Modified: {}\n", describe_file_time(modified)));
                }
            }
        }

        // The reference counts characters without line endings; the census
        // already totalled the terminators this document carries.
        let terminators = census.lf + census.crlf + census.cr;
        let terminators = usize::try_from(terminators).unwrap_or(usize::MAX);
        let characters = stats.chars.saturating_sub(terminators);
        summary.push_str(&format!(
            "Characters (without line endings): {}\n",
            with_thousands_separators(characters)
        ));
        summary.push_str(&format!(
            "Words: {}\n",
            with_thousands_separators(stats.words)
        ));
        // The reference's SCI_GETLINECOUNT always reports at least one
        // line and counts a trailing terminator's empty final line.
        summary.push_str(&format!(
            "Lines: {}\n",
            with_thousands_separators(rope.lines_len())
        ));
        summary.push_str(&format!(
            "Document length: {}\n",
            with_thousands_separators(rope.len())
        ));

        // Selection totals across every selection region.
        let (selected_chars, selected_bytes) = selections
            .iter()
            .map(|(range, _)| {
                let chars =
                    rope.offset_to_char_index(range.end) - rope.offset_to_char_index(range.start);
                let bytes = range.end - range.start;
                (chars, bytes)
            })
            .fold((0, 0), |(chars, bytes), (more_chars, more_bytes)| {
                (chars + more_chars, bytes + more_bytes)
            });
        summary.push_str(&format!(
            "{} selected characters ({} bytes) in {} range{}",
            with_thousands_separators(selected_chars),
            with_thousands_separators(selected_bytes),
            with_thousands_separators(selections.len()),
            if selections.len() == 1 { "" } else { "s" },
        ));

        report_info("Summary", &summary, window, cx);
    }

    /// Toggles line numbers and persists the choice.
    fn toggle_line_numbers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = !self.preferences.editor.show_line_numbers;
        self.preferences.editor.show_line_numbers = enabled;
        self.editor().update(cx, |state, cx| {
            state.set_line_number(enabled, window, cx);
        });
        self.persist_preferences();
        cx.notify();
    }

    /// Toggles soft wrap and persists the choice.
    fn toggle_word_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = !self.preferences.editor.word_wrap;
        self.preferences.editor.word_wrap = enabled;
        self.editor().update(cx, |state, cx| {
            state.set_soft_wrap(enabled, window, cx);
        });
        self.persist_preferences();
        cx.notify();
    }

    /// Toggles whitespace glyph rendering and persists the choice.
    fn toggle_show_whitespace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = !self.preferences.editor.show_whitespace;
        self.preferences.editor.show_whitespace = enabled;
        self.editor().update(cx, |state, cx| {
            state.set_show_whitespaces(enabled, window, cx);
        });
        self.persist_preferences();
        cx.notify();
    }

    /// Toggles the indentation guides and persists the choice.
    fn toggle_indent_guides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = !self.preferences.editor.indent_guides;
        self.preferences.editor.indent_guides = enabled;
        self.editor().update(cx, |state, cx| {
            state.set_indent_guides(enabled, window, cx);
        });
        self.persist_preferences();
        cx.notify();
    }

    /// Updates the bracket-pair fill for one editor, from the caret the
    /// editor currently reports.
    ///
    /// Both brackets get a soft fill while the caret sits next to a bracket
    /// pair it can match, and the fill disappears when it does not. The scan
    /// is skipped on documents past the per-keystroke census limit, so a
    /// huge generated file pays nothing for the feature. A caret move that
    /// leaves the pair unchanged touches nothing, which also stops the
    /// observe/update cycle this runs in from repeating.
    fn update_brace_highlight(&mut self, entity_id: EntityId, cx: &mut Context<Self>) {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.editor.entity_id() == entity_id)
        else {
            return;
        };
        let rope = self.tabs[index].editor.read(cx).text().clone();
        // The editor rope's byte length is matching_brace's own unit; the
        // engine view's is the same text's byte length.
        if rope.len() > CENSUS_INLINE_LIMIT {
            return;
        }
        let caret = self.tabs[index].editor.read(cx).cursor();
        let pair = matching_brace(&engine_view(&rope), caret);
        if self.tabs[index].brace_pair == pair {
            return;
        }

        let decorations = pair
            .map(|(at, opposite)| {
                vec![
                    RangeDecoration::new(at..at + 1)
                        .with_style(RangeDecorationStyle::Fill)
                        .with_color(BRACE_COLOR),
                    RangeDecoration::new(opposite..opposite + 1)
                        .with_style(RangeDecorationStyle::Fill)
                        .with_color(BRACE_COLOR),
                ]
            })
            .unwrap_or_default();

        let editor = self.tabs[index].editor.clone();
        editor.update(cx, |state, cx| {
            let tab = &mut self.tabs[index];
            tab.brace_pair = pair;
            match &tab.brace_decorations {
                Some(handle) => handle.set(decorations, cx),
                None => {
                    tab.brace_decorations =
                        Some(state.create_range_decorations_collection(decorations, cx));
                }
            }
        });
        cx.notify();
    }

    /// Switches the active document between editable and read-only modes.
    ///
    /// The flag lives on the tab (and on the editor buffer) for the running
    /// session, like the reference's Edit → Set Read-Only command; it is
    /// not persisted to disk or to the saved session.
    fn toggle_read_only(&mut self, cx: &mut Context<Self>) {
        let read_only = !self.tab().read_only;
        self.tab_mut().read_only = read_only;
        self.editor().update(cx, |state, cx| {
            state.set_readonly(read_only, cx);
        });
        // A split pane follows the read-only pick.
        if let Some(clone) = &self.split_view {
            clone.update(cx, |state, cx| {
                state.set_readonly(read_only, cx);
            });
        }
        cx.notify();
    }

    /// Switches between the dark and light colour schemes and persists the
    /// choice. Like the reference's dark-mode toolbar toggle, an explicit
    /// switch replaces the startup System preference until the user picks
    /// System again through the settings file.
    fn toggle_dark_mode(&mut self, cx: &mut Context<Self>) {
        use gpui_kit::component::theme::{Theme as UiTheme, ThemeMode};

        let going_dark = !UiTheme::global(cx).mode.is_dark();
        self.preferences.editor.theme = if going_dark {
            npp_settings::Theme::Dark
        } else {
            npp_settings::Theme::Light
        };
        self.persist_preferences();
        UiTheme::change(
            if going_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
        cx.notify();
    }

    /// Switches the window between its normal size and filling the screen
    /// (the reference's Toggle Full Screen, F11).
    fn toggle_full_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.toggle_fullscreen();
        cx.notify();
    }

    /// Toggles the Document Map, the zoomed-out overview column beside the
    /// editor (View → Document Map). The choice persists like the other
    /// view toggles.
    fn toggle_document_map(&mut self, cx: &mut Context<Self>) {
        self.preferences.editor.show_document_map = !self.preferences.editor.show_document_map;
        self.persist_preferences();
        cx.notify();
    }

    /// Opens the Theme Gallery card picker (View → Theme Gallery…).
    fn open_theme_gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_dialog(DialogKind::ThemeGallery, window, cx);
    }

    /// Applies a Theme Gallery pick immediately and persists it, the
    /// reference's Theme Gallery behaviour.
    fn apply_gallery_theme(&mut self, theme: npp_settings::Theme, cx: &mut Context<Self>) {
        self.preferences.editor.theme = theme;
        self.persist_preferences();
        crate::themes::apply_theme(theme, cx);
        cx.notify();
    }

    /// One Theme Gallery card: a miniature of the scheme — title bar,
    /// tab strip, editor with syntax bars — above its name and a
    /// one-line description. A click applies the scheme.
    #[allow(clippy::too_many_arguments)]
    fn theme_gallery_card(
        &self,
        settings: npp_settings::Theme,
        name: &str,
        description: &str,
        background: Hsla,
        chrome: Hsla,
        tab: Hsla,
        editor: Hsla,
        accent: Hsla,
        selected: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut border = cx.theme().border;
        if selected {
            border = cx.theme().accent;
        }
        let syntax = crate::themes::gallery()
            .iter()
            .find(|entry| entry.settings == settings)
            .map(|entry| entry.syntax)
            .unwrap_or([
                cx.theme().link,
                cx.theme().foreground.opacity(0.55),
                cx.theme().muted_foreground,
            ]);
        let card = div()
            .id(name.to_string())
            .w(px(148.))
            .flex()
            .flex_col()
            .rounded_md()
            .border_1()
            .border_color(border)
            .overflow_hidden();
        let card = if selected { card.shadow_sm() } else { card };
        card.hover(|card| card.opacity(0.85))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.apply_gallery_theme(settings, cx);
            }))
            .child(
                div()
                    .h(px(78.))
                    .flex()
                    .flex_col()
                    .bg(background)
                    .child(
                        div()
                            .h(px(12.))
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_1()
                            .bg(chrome)
                            .child(div().size(px(4.)).rounded_sm().bg(accent))
                            .child(div().flex_1())
                            .child(div().w(px(3.)).h(px(3.)).rounded_sm().bg(border)),
                    )
                    .child(
                        div()
                            .h(px(10.))
                            .flex()
                            .items_end()
                            .gap_1()
                            .px_1()
                            .bg(chrome)
                            .child(div().w(px(34.)).h(px(7.)).rounded_t_sm().bg(tab))
                            .child(div().w(px(24.)).h(px(5.)).rounded_t_sm().bg(background)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .p_2()
                            .bg(editor)
                            .child(div().w(px(76.)).h(px(2.)).rounded_sm().bg(syntax[0]))
                            .child(div().w(px(52.)).h(px(2.)).rounded_sm().bg(syntax[1]))
                            .child(div().w(px(64.)).h(px(2.)).rounded_sm().bg(syntax[2]))
                            .child(
                                div()
                                    .w(px(30.))
                                    .h(px(2.))
                                    .rounded_sm()
                                    .bg(accent.opacity(0.5)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .px_2()
                    .py(px(5.))
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if selected {
                                cx.theme().accent
                            } else {
                                cx.theme().foreground
                            })
                            .child(name.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(cx.theme().muted_foreground)
                            .child(description.to_string()),
                    ),
            )
            .into_any_element()
    }

    /// The split view's clone pane: a bordered second editor beside the
    /// primary, with its own scroll and caret over the same document.
    fn split_pane(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let clone = self.split_view.clone()?;
        Some(
            div()
                .id("split-pane")
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .border_l_1()
                .border_color(cx.theme().border)
                .child(Editor::new(&clone))
                .into_any_element(),
        )
    }

    /// The Document Map column beside the editor: one bar per line — its
    /// width follows the line's own length, the caret's line carries the
    /// accent — and the editor's viewport as a translucent rectangle over
    /// the region it shows. Clicking or dragging a spot scrolls the
    /// document so that spot reaches the viewport's centre.
    ///
    /// The bars and the rectangle are painted from the live editor state
    /// in the canvas's paint closure, so they track scrolling without
    /// waiting for a shell redraw; the painted bounds are shared with the
    /// mouse handlers through the cell the prepaint closure fills.
    fn document_map(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.preferences.editor.show_document_map || self.post_it {
            return None;
        }
        let editor = self.editor().clone();
        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let click_bounds = bounds_cell.clone();
        let drag_bounds = bounds_cell.clone();
        let prepaint_bounds = bounds_cell.clone();
        let map_width = px(DOCUMENT_MAP_WIDTH);
        Some(
            div()
                .id("document-map")
                .w(map_width)
                .h_full()
                .flex_none()
                .overflow_hidden()
                .bg(cx.theme().input)
                .border_l_1()
                .border_color(cx.theme().border)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.document_map_scroll_to(event.position, click_bounds.get(), cx);
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    // A drag only scrolls while the button stays down;
                    // releasing outside the map simply stops.
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.document_map_scroll_to(event.position, drag_bounds.get(), cx);
                    }
                }))
                .child(canvas(
                    move |bounds, _window, _cx| {
                        prepaint_bounds.set(bounds);
                    },
                    move |bounds, _state, window, cx| {
                        let state = editor.read(cx);
                        let theme = cx.theme();
                        let bar_color = theme.muted;
                        let caret_color = theme.accent;
                        let mut viewport_color = theme.accent;
                        viewport_color.a = DOCUMENT_MAP_VIEWPORT_ALPHA;
                        let height = bounds.size.height;
                        let total_rows = state.display_map().display_row_count().max(1);
                        let row_y =
                            |row: usize| bounds.top() + height * (row as f32 / total_rows as f32);
                        // One bar per line, sampled when the document is
                        // huge so the paint stays bounded.
                        let rope = state.text();
                        let line_count = rope.lines_len();
                        let stride = line_count.div_ceil(DOCUMENT_MAP_MAX_LINES);
                        let row_height = height / total_rows as f32;
                        let bar_height = (row_height * 0.6).max(px(1.5));
                        let caret_line = state.cursor_position().line as usize;
                        let mut widths: Vec<(usize, f32, bool)> = Vec::new();
                        let mut max_len = 1usize;
                        for line in (0..line_count).step_by(stride) {
                            let len = rope.slice_line(line).len_chars();
                            if len == 0 {
                                continue;
                            }
                            max_len = max_len.max(len);
                            widths.push((line, len as f32, line == caret_line));
                        }
                        let usable = (map_width - px(DOCUMENT_MAP_BAR_MARGIN * 2.0)).max(px(2.0));
                        for (line, len, is_caret) in widths {
                            let map = state.display_map();
                            if map.is_buffer_line_hidden(line) {
                                continue;
                            }
                            let row = map.buffer_line_to_display_row(line);
                            let top = row_y(row) + (row_height - bar_height) * 0.5;
                            let bar = (usable * (len / max_len as f32)).max(px(1.0));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(DOCUMENT_MAP_BAR_MARGIN), top),
                                    size(bar, bar_height),
                                ),
                                if is_caret { caret_color } else { bar_color },
                            ));
                        }
                        // The viewport rectangle over the visible rows.
                        if let Some(visible) = state.visible_row_range() {
                            let top = row_y(visible.start.min(total_rows));
                            let bottom = row_y(visible.end.min(total_rows));
                            let rect_height = (bottom - top).max(px(DOCUMENT_MAP_VIEWPORT_MIN));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(1.0), top),
                                    size(map_width - px(2.0), rect_height),
                                ),
                                viewport_color,
                            ));
                        }
                    },
                ))
                .size_full()
                .into_any_element(),
        )
    }

    /// Scrolls the active editor so the document position at `ratio` of
    /// the content reaches the viewport's centre, the Document Map's
    /// click and drag target.
    fn document_map_scroll_to(
        &mut self,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let height = f32::from(bounds.size.height);
        if height <= 0.0 {
            return;
        }
        let ratio = f64::from((f32::from(position.y - bounds.top()) / height).clamp(0.0, 1.0));
        self.editor().update(cx, |state, cx| {
            let content = state.content_height_f64();
            let viewport = f64::from(f32::from(state.input_bounds().size.height));
            state.set_scroll_y_f64(document_map_target_scroll(ratio, content, viewport), cx);
        });
    }

    /// Splits the editor into two panes over the active tab's document,
    /// or merges them back (View → Clone to Other View). The clone pane
    /// keeps its own scroll and caret; edits in either pane reach the
    /// other.
    fn toggle_split_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.split_view.is_some() {
            self.split_view = None;
        } else {
            self.open_split_view(window, cx);
        }
        cx.notify();
    }

    /// Builds the clone pane: the active tab's text, language, editor
    /// settings, and read-only state, with the caret at the primary's
    /// caret so the split opens on the reader's position.
    fn open_split_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preferences = self.preferences.clone();
        let tab = self.tab();
        let text = tab.editor.read(cx).text().to_string();
        let caret = tab.editor.read(cx).cursor_position();
        let highlighter = tab
            .language()
            .map(|language| language.highlighter().to_string())
            .unwrap_or_else(|| "plaintext".to_string());
        let read_only = tab.read_only;
        let clone = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .line_number(preferences.editor.show_line_numbers)
                .soft_wrap(preferences.editor.word_wrap)
                .show_whitespaces(preferences.editor.show_whitespace)
                .indent_guides(preferences.editor.indent_guides)
                .smart_indent(preferences.editor.smart_indent)
                .tab_size(TabSize {
                    tab_size: usize::from(preferences.editor.tab_size),
                    hard_tabs: !preferences.editor.insert_spaces,
                })
                .folding(true)
                .searchable(true);
            state.set_highlighter(&highlighter, cx);
            state.set_value(text, window, cx);
            state.set_highlighter_factory(crate::syntax_bridge::highlighter_factory(), cx);
            if read_only {
                state.set_readonly(true, cx);
            } else {
                state.set_cursor_position(caret, window, cx);
            }
            state
        });
        // The clone's edits flow back into the primary tab; the primary's
        // own edits arrive through the tab editors' shared subscription.
        cx.subscribe_in(
            &clone,
            window,
            |this: &mut Self, editor, event: &InputEditsEvent, window, cx| {
                this.sync_split_from_clone(editor, event, window, cx);
            },
        )
        .detach();
        self.split_view = Some(clone);
        // Positioning the clone's caret focuses its pane; the reader stays
        // in the primary, where the command came from.
        self.editor().update(cx, |state, cx| {
            state.focus(window, cx);
        });
    }

    /// Refreshes the clone pane from the active tab: its text, language,
    /// and read-only state. Called whenever the active tab's buffer is
    /// swapped or the active tab itself changes.
    fn refresh_split_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(clone) = self.split_view.clone() else {
            return;
        };
        let tab = self.tab();
        let text = tab.editor.read(cx).text().to_string();
        let highlighter = tab
            .language()
            .map(|language| language.highlighter().to_string())
            .unwrap_or_else(|| "plaintext".to_string());
        let read_only = tab.read_only;
        clone.update(cx, |state, cx| {
            state.set_highlighter(&highlighter, cx);
            state.set_value(text, window, cx);
            state.set_readonly(read_only, cx);
        });
        cx.notify();
    }

    /// Scrolls an editor just enough to bring its caret row into view.
    ///
    /// A plugin's caret move (and any future programmatic navigation)
    /// shares this path: the visible row range comes from the last
    /// layout, and the scroll moves by the offscreen rows' average
    /// height — the same estimate the Document Map's targeting uses.
    /// Before the first layout there is nothing to reveal.
    fn reveal_caret(&self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        editor.update(cx, |state, cx| {
            let Some(visible) = state.visible_row_range() else {
                return;
            };
            let map = state.display_map();
            let total_rows = map.display_row_count().max(1);
            let caret_row = map.buffer_line_to_display_row(state.cursor_position().line as usize);
            if visible.start <= caret_row && caret_row < visible.end {
                return;
            }
            let content_height = state.content_height_f64();
            let viewport_height = f64::from(f32::from(state.input_bounds().size.height));
            if viewport_height <= 0.0 {
                return;
            }
            let row_height = content_height / total_rows as f64;
            let scroll = state.scroll_y_f64();
            let target = if caret_row < visible.start {
                // The caret sits above the viewport: scroll up by the gap.
                scroll + (visible.start - caret_row) as f64 * row_height
            } else {
                // Below the viewport: scroll down, leaving the caret at
                // the bottom edge.
                scroll - ((caret_row + 1) - visible.end) as f64 * row_height
            };
            state.set_scroll_y_f64(target.clamp(-content_height, 0.0), cx);
        });
    }

    /// Swaps an editor's whole text for new content through one undoable
    /// transaction, restoring the reader's scroll and selection
    /// afterwards.
    ///
    /// This is the one write-back path for whole-document replacements —
    /// the split view's merge, the plugin bridge's drain, and the
    /// whole-scope transforms all go through it — so the swap's shape
    /// (a single undo step, the reader's position preserved, clamped
    /// into the new text) cannot drift between callers.
    fn swap_document_text(
        &mut self,
        editor: &Entity<EditorState>,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = editor.read(cx).selected_range();
        let scroll = editor.read(cx).scroll_y_f64();
        editor.update(cx, |state, cx| {
            state.replace_all(text, window, cx);
            restore_reader_position(state, scroll, selection, cx);
        });
    }

    /// Mirrors the active tab's latest text into the clone pane. The swap
    /// emits no events (no loop back), and the clone's scroll and
    /// selection return after it so the pane stays where the reader left
    /// it.
    fn sync_split_from_primary(
        &mut self,
        editor: &Entity<EditorState>,
        event: &InputEditsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(clone) = self.split_view.clone() else {
            return;
        };
        if self.tabs[self.active].editor.entity_id() != editor.entity_id() {
            // The edit came from a tab the clone is not showing.
            return;
        }
        let Some((_, rope)) = event.edits().last() else {
            return;
        };
        if *clone.read(cx).text() == *rope {
            return;
        }
        let text = rope.to_string();
        // The clone's mirror is not an undoable edit (the primary's own
        // transaction already covers the content), but the reader's
        // position in the pane survives the swap through the same
        // restore path every whole-buffer swap takes.
        let scroll = clone.read(cx).scroll_y_f64();
        let selection = clone.read(cx).selected_range();
        clone.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            restore_reader_position(state, scroll, selection, cx);
        });
        cx.notify();
    }

    /// Writes the clone pane's edits back into the active tab. The clone's
    /// final text becomes the tab's buffer through a single undoable
    /// whole-document replacement, with the tab's scroll and selection
    /// restored; the Change this triggers marks the tab modified and
    /// refreshes its census, and the clone already holds the same text, so
    /// the primary's mirror pass is a no-op.
    fn sync_split_from_clone(
        &mut self,
        clone: &Entity<EditorState>,
        event: &InputEditsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(split) = self.split_view.clone() else {
            return;
        };
        if split.entity_id() != clone.entity_id() {
            // An edit from a clone pane that was closed since.
            return;
        }
        let tab_editor = self.tabs[self.active].editor.clone();
        let Some((_, rope)) = event.edits().last() else {
            return;
        };
        if *tab_editor.read(cx).text() == *rope {
            return;
        }
        let text = rope.to_string();
        self.swap_document_text(&tab_editor, text, window, cx);
        cx.notify();
    }

    /// Applies a multiplicative zoom step, clamped to the allowed range.
    fn zoom_by(&mut self, factor: f32, window: &mut Window, cx: &mut Context<Self>) {
        let next = (self.zoom_level * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        if next != self.zoom_level {
            self.zoom_level = next;
            self.preferences.editor.zoom_level = f64::from(next);
            self.persist_preferences();
            window.set_rem_size(px(BASE_REM * next));
            cx.notify();
        }
    }

    /// Zooms in one step.
    fn zoom_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(ZOOM_STEP, window, cx);
    }

    /// Zooms out one step.
    fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(1.0 / ZOOM_STEP, window, cx);
    }

    /// Restores 100% zoom.
    fn zoom_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_level = 1.0;
        self.preferences.editor.zoom_level = 1.0;
        self.persist_preferences();
        window.set_rem_size(px(BASE_REM));
        cx.notify();
    }

    /// The current zoom level as a whole percentage.
    fn zoom_percent(&self) -> u32 {
        (self.zoom_level * 100.0).round() as u32
    }

    /// Runs a whole-buffer text operation, replacing the editor content
    /// through the undoable replacement path.
    ///
    /// The comparison against the current text keeps a transform that would
    /// not change anything (sorting an already-sorted block, uppercasing
    /// already-uppercase text) from dirtying the document and from pushing a
    /// no-op onto the undo stack. The engine document has no equality with
    /// the editor's rope, so the comparison goes through the write-back
    /// materialization.
    fn run_text_operation(
        &mut self,
        operation: TextOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_command_step(text_operation_into_macro(operation), window, cx);
        let rope = self.editor().read(cx).text().clone();
        let next = operation.apply(&engine_view(&rope));
        let next_text = npp_core::to_string(&next);
        if next_text == rope {
            return;
        }
        self.editor().update(cx, |state, cx| {
            state.replace_all(next_text, window, cx);
        });
        cx.notify();
    }

    /// The region a selection-scoped operation works on.
    ///
    /// With a selection this is the selection's line range, resolved the way
    /// the reference's `getSelectionLinesRange` does: a selection that ends
    /// exactly at the start of a line does not include that line. Without a
    /// selection the whole document is in scope, like Notepad++'s sort and
    /// line commands.
    fn operation_scope(&self, cx: &Context<Self>) -> Scope {
        let editor = self.editor().read(cx);
        let rope = editor.text();
        let range = editor.selected_range();
        if range.is_empty() {
            return Scope::Whole;
        }

        let lines = line_count(&engine_view(rope));
        if lines == 0 {
            return Scope::Whole;
        }
        let last = lines - 1;

        let from_line = rope.offset_to_point(range.start).row;
        let mut to_line = rope.offset_to_point(range.end).row;
        // A selection ending at a line start belongs to the previous line.
        if from_line != to_line && rope.line_start_offset(to_line) == range.end {
            to_line -= 1;
        }
        let from_line = from_line.min(last);
        let to_line = to_line.min(last).max(from_line);
        if from_line == to_line {
            // One single line selection is not allowed, exactly like the
            // reference: the command would have nothing to order.
            return Scope::Whole;
        }

        Scope::Lines {
            start: rope.line_start_offset(from_line),
            end: rope.line_end_offset(to_line),
            from_line,
            to_line,
        }
    }

    /// Applies `transform` to the scoped region and splices the result back
    /// into the document through the undoable replacement path.
    ///
    /// Returns the new byte range of the transformed region so callers can
    /// restore the selection, and `None` when the transform would not
    /// change anything (the document stays unmodified and the undo stack
    /// clean, the same contract as `run_text_operation`).
    fn apply_scoped<R>(
        &mut self,
        scope: &Scope,
        transform: impl FnOnce(&EngineDocument) -> R,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>>
    where
        R: Into<EngineDocument>,
    {
        let rope = self.editor().read(cx).text().clone();
        let (start, end) = match scope {
            Scope::Whole => (0, rope.len()),
            Scope::Lines { start, end, .. } => (*start, *end),
        };

        let region: EngineDocument = match scope {
            Scope::Whole => transform(&engine_view(&rope)).into(),
            Scope::Lines { .. } => {
                transform(&npp_core::from_str(&rope.slice(start..end).to_string())).into()
            }
        };
        let region_text = npp_core::to_string(&region);
        if region_text == rope.slice(start..end) {
            return None;
        }
        let new_end = start + region_text.len();

        match scope {
            // A whole-document transform goes through the one write-back
            // path: one undoable swap, the reader's position preserved.
            Scope::Whole => {
                let editor = self.editor().clone();
                self.swap_document_text(&editor, region_text, window, cx);
            }
            // A line-scoped transform replaces just the selected range:
            // one undo step over the transformed lines, O(region) work
            // instead of an O(document) swap, and the reader's scroll
            // never moves.
            Scope::Lines { .. } => {
                self.editor().update(cx, |state, cx| {
                    state.set_selected_range(start..end, cx);
                    state.replace(region_text.clone(), window, cx);
                });
            }
        }
        Some(start..new_end)
    }

    /// Runs a case conversion over the active selection.
    ///
    /// The reference converts the selected text and nothing else — with no
    /// selection the command does nothing — so this scope is stricter than
    /// the line commands: an empty selection is a no-op. The selection is
    /// restored over the converted region afterwards, as the reference
    /// keeps the converted text selected.
    fn run_case_operation(&mut self, kind: CaseKind, window: &mut Window, cx: &mut Context<Self>) {
        self.record_command_step(
            MacroCommand::Case {
                case: case_kind_into_macro(kind),
            },
            window,
            cx,
        );
        let editor = self.editor().read(cx);
        let range = editor.selected_range();
        if range.is_empty() {
            return;
        }
        // End the read guard before the mutable updates below.
        let _ = editor;

        let scope = Scope::Lines {
            start: range.start,
            end: range.end,
            from_line: 0,
            to_line: 0,
        };
        if let Some(new_range) = self.apply_scoped(&scope, |text| kind.apply(text), window, cx) {
            self.editor().update(cx, |state, cx| {
                state.set_selected_range(new_range, cx);
            });
            cx.notify();
        }
    }

    /// Runs a sort or order command (lexicographic, integer, length,
    /// reverse, shuffle) over the scoped line range.
    fn run_sort(&mut self, options: SortOptions, window: &mut Window, cx: &mut Context<Self>) {
        self.record_command_step(sort_options_into_macro(&options), window, cx);
        let scope = self.operation_scope(cx);
        let restore = self.apply_scoped(&scope, |text| sort_lines(text, &options), window, cx);
        if let Some(new_range) = restore {
            // The reference restores the selection over the sorted region
            // so another command can run on it immediately.
            self.editor().update(cx, |state, cx| {
                state.set_selected_range(new_range, cx);
            });
            cx.notify();
        }
    }

    /// Runs a decimal sort, reporting an unparsable line in a dialog the
    /// way the reference does: "Unable to perform numeric sorting due to
    /// line N", counted from the first line of the scoped region.
    fn run_decimal_sort(
        &mut self,
        order: SortOrder,
        separator: DecimalSeparator,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_command_step(
            MacroCommand::DecimalSort {
                order: sort_order_into_macro(order),
                separator: match separator {
                    DecimalSeparator::Dot => DecimalSeparatorKind::Dot,
                    DecimalSeparator::Comma => DecimalSeparatorKind::Comma,
                },
            },
            window,
            cx,
        );
        let rope = self.editor().read(cx).text().clone();
        let scope = self.operation_scope(cx);
        let (start, end, from_line) = match &scope {
            Scope::Whole => (0, rope.len(), 0),
            Scope::Lines {
                start,
                end,
                from_line,
                ..
            } => (*start, *end, *from_line),
        };

        let sorted = match sort_lines_decimal(
            &npp_core::from_str(&rope.slice(start..end).to_string()),
            order,
            separator,
        ) {
            Ok(sorted) => sorted,
            Err(index) => {
                report_problem(
                    "Sorting Error",
                    &format!(
                        "Unable to perform numeric sorting due to line {}.",
                        from_line + index + 1
                    ),
                    window,
                    cx,
                );
                return;
            }
        };
        let sorted_text = npp_core::to_string(&sorted);
        if sorted_text == rope.slice(start..end) {
            return;
        }

        let mut next =
            String::with_capacity(rope.len() + sorted_text.len().saturating_sub(end - start));
        next.push_str(&rope.slice(0..start).to_string());
        next.push_str(&sorted_text);
        next.push_str(&rope.slice(end..rope.len()).to_string());
        let new_end = start + sorted_text.len();
        self.editor().update(cx, |state, cx| {
            state.replace_all(next, window, cx);
            state.set_selected_range(start..new_end, cx);
        });
        cx.notify();
    }

    /// Runs a line operation over the selection's lines and moves the
    /// cursor or selection to the result, following the reference's
    /// caret behaviour for each command.
    fn run_line_operation(
        &mut self,
        operation: LineOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_command_step(line_operation_into_macro(&operation), window, cx);
        let scope = self.operation_scope(cx);
        let (from_line, to_line) = match &scope {
            Scope::Whole => {
                // Without a selection, line commands act on the current
                // line — except Join, which the reference restricts to a
                // line-spanning selection, and Split, which acts on the
                // current line.
                let line = self.cursor_line(cx);
                match operation {
                    LineOperation::Join => return,
                    _ => (line, line),
                }
            }
            Scope::Lines {
                from_line, to_line, ..
            } => (*from_line, *to_line),
        };

        // Split carries the dialog-provided column count; everything else
        // maps one core function.
        let rope = self.editor().read(cx).text().clone();
        let text = engine_view(&rope);
        let next: EngineDocument = match operation {
            LineOperation::Duplicate => duplicate_lines(&text, from_line, to_line),
            LineOperation::Delete => delete_lines(&text, from_line, to_line),
            LineOperation::MoveUp => move_lines_up(&text, from_line, to_line),
            LineOperation::MoveDown => move_lines_down(&text, from_line, to_line),
            LineOperation::Join => join_lines(&text, from_line, to_line),
            LineOperation::Split { columns } => split_lines(&text, from_line, to_line, columns),
            LineOperation::InsertBlankAbove => insert_blank_line_above(&text, from_line),
            LineOperation::InsertBlankBelow => insert_blank_line_below(&text, from_line),
        };
        let next_text = npp_core::to_string(&next);
        if next_text == rope {
            return;
        }

        // Where the caret belongs afterwards: the start of the first
        // duplicated line, the start of the line that replaced a deleted
        // block, the moved block's new start, the end of the joined line,
        // or the blank line an insertion created.
        // Where the caret belongs afterwards: the start of the first
        // duplicated line, the start of the line that replaced a deleted
        // block, the moved block's new range, the end of the joined line,
        // or the blank line an insertion created.
        let (caret_line, select_range) = match operation {
            LineOperation::Duplicate => (to_line + 1, None),
            LineOperation::Delete => (from_line.min(line_count(&next).saturating_sub(1)), None),
            LineOperation::MoveUp => (from_line - 1, Some(from_line - 1..to_line - 1)),
            LineOperation::MoveDown => (from_line + 1, Some(from_line + 1..to_line + 1)),
            LineOperation::Join => (from_line, None),
            LineOperation::Split { .. } => (from_line, None),
            LineOperation::InsertBlankAbove => (from_line, None),
            LineOperation::InsertBlankBelow => (from_line + 1, None),
        };

        self.editor().update(cx, |state, cx| {
            state.replace_all(next_text, window, cx);
            let lines = line_count(&engine_view(state.text()));
            if lines > 0 {
                let line = caret_line.min(lines - 1);
                if let Some(range) = &select_range {
                    let start = state.text().line_start_offset(range.start.min(lines - 1));
                    let end = state.text().line_end_offset(range.end.min(lines - 1));
                    state.set_selected_range(start..end, cx);
                } else if matches!(operation, LineOperation::Join) {
                    // The reference joins with the caret at the end of the
                    // last absorbed line's content.
                    let joined = state.text().slice_line(line);
                    state.set_cursor_position(
                        Position {
                            line: line as u32,
                            character: joined.len_chars() as u32,
                        },
                        window,
                        cx,
                    );
                } else {
                    state.set_cursor_position(
                        Position {
                            line: line as u32,
                            character: 0,
                        },
                        window,
                        cx,
                    );
                }
            }
        });
        cx.notify();
    }

    /// Removes duplicate lines from the scoped region (whole document
    /// without a selection, the selection's lines with one).
    fn run_remove_duplicates(
        &mut self,
        consecutive_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_command_step(
            if consecutive_only {
                MacroCommand::RemoveConsecutiveDuplicateLines
            } else {
                MacroCommand::RemoveDuplicateLines
            },
            window,
            cx,
        );
        let scope = self.operation_scope(cx);
        if let Some(new_range) = self.apply_scoped(
            &scope,
            |text| remove_duplicate_lines(text, consecutive_only),
            window,
            cx,
        ) {
            self.editor().update(cx, |state, cx| {
                state.set_selected_range(new_range, cx);
            });
            cx.notify();
        }
    }

    /// Increases or decreases the indentation of the selection's lines (or
    /// the current line without a selection) by one level.
    ///
    /// The indent unit follows the saved preferences: real tabs unless the
    /// user chose space indentation, with the width from the tab-size
    /// preference. The selection covers the indented region afterwards, so
    /// another indent command can run on the same block immediately.
    fn run_indent(&mut self, increase: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.record_command_step(MacroCommand::Indent { increase }, window, cx);
        let scope = self.operation_scope(cx);
        let (from_line, to_line) = match &scope {
            Scope::Whole => {
                let line = self.cursor_line(cx);
                (line, line)
            }
            Scope::Lines {
                from_line, to_line, ..
            } => (*from_line, *to_line),
        };

        let unit = if self.preferences.editor.insert_spaces {
            IndentUnit::Spaces(self.preferences.editor.tab_size)
        } else {
            IndentUnit::Tab
        };

        let rope = self.editor().read(cx).text().clone();
        let next = if increase {
            increase_indent(&engine_view(&rope), from_line, to_line, unit)
        } else {
            decrease_indent(&engine_view(&rope), from_line, to_line, unit)
        };
        let next_text = npp_core::to_string(&next);
        if next_text == rope {
            return;
        }

        // The line count never changes, so the indented block keeps its
        // start line and the selection lands over its full content. The
        // engine's line offsets are the same byte offsets the editor rope
        // uses; an out-of-range line cannot occur with the scoped lines.
        let start = next.line_start(from_line).unwrap_or(0);
        let end = next.line_end_position(to_line).unwrap_or(next.len());
        self.editor().update(cx, |state, cx| {
            state.replace_all(next_text, window, cx);
            state.set_selected_range(start..end, cx);
        });
        cx.notify();
    }

    /// Applies the picked language to the active tab: the highlighter
    /// switches now and the pick persists for this document (comment
    /// toggling, status bar) until another pick or a document swap.
    fn set_language(&mut self, language: LanguageChoice, cx: &mut Context<Self>) {
        let highlighter = language.highlighter();
        self.tab_mut().language = Some(language);
        self.editor().update(cx, |state, cx| {
            state.set_highlighter(highlighter, cx);
        });
        // A split pane follows the language pick.
        if let Some(clone) = &self.split_view {
            clone.update(cx, |state, cx| {
                state.set_highlighter(highlighter, cx);
            });
        }
        // The reference reloads the Function List panel when the
        // buffer's language changes; the panel's rows follow the pick.
        if self.function_list_visible {
            self.refresh_function_list(cx);
        }
        cx.notify();
    }

    /// Toggles the line comment over the selection's lines (or the current
    /// line without a selection), using the document language's token.
    ///
    /// A document without a language has no token to insert, so the
    /// command reports that instead of guessing.
    fn run_comment_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_command_step(MacroCommand::ToggleLineComment, window, cx);
        let Some(language) = self.tab().language() else {
            report_info(
                "Toggle Line Comment",
                "Set a language first (Language menu); the comment token depends on it.",
                window,
                cx,
            );
            return;
        };
        let token = language.comment_token();
        let scope = self.operation_scope(cx);
        let (from_line, to_line) = match &scope {
            Scope::Whole => {
                let line = self.cursor_line(cx);
                (line, line)
            }
            Scope::Lines {
                from_line, to_line, ..
            } => (*from_line, *to_line),
        };

        let rope = self.editor().read(cx).text().clone();
        let next = toggle_line_comments(&engine_view(&rope), from_line, to_line, token);
        let next_text = npp_core::to_string(&next);
        if next_text == rope {
            return;
        }
        self.editor().update(cx, |state, cx| {
            state.replace_all(next_text, window, cx);
        });
        cx.notify();
    }

    /// Stream-comments the selection — or the line's content without one —
    /// wrapping it in the language's stream tokens with a space on each
    /// side, the reference's doStreamComment (Ctrl+Shift+Q). A language
    /// without stream tokens falls back to the line-comment toggle, like
    /// the reference's BlockToStreamComment path.
    fn run_stream_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(language) = self.tab().language() else {
            report_info(
                "Stream Comment",
                "Set a language first (Language menu); the comment tokens depend on it.",
                window,
                cx,
            );
            return;
        };
        let Some((start_token, end_token)) = language.stream_comment_tokens() else {
            // The BlockToStreamComment fallback: the command still comments
            // the region, per line.
            self.run_comment_toggle(window, cx);
            return;
        };
        self.record_command_step(MacroCommand::StreamComment, window, cx);
        let rope = self.editor().read(cx).text().clone();
        let (selection_start, selection_end) = {
            let range = self.editor().read(cx).selected_range();
            (range.start, range.end)
        };
        let Some(edit) = stream_comment(
            &engine_view(&rope),
            start_token,
            end_token,
            selection_start,
            selection_end,
        ) else {
            return;
        };
        let editor = self.editor().clone();
        editor.update(cx, |state, cx| {
            state.replace_all(edit.text.clone(), window, cx);
            state.set_selected_range(edit.selection.0..edit.selection.1, cx);
        });
        cx.notify();
    }

    /// Stream-uncomments around the selection, the reference's
    /// undoStreamComment: the surrounding token pair goes — the end token
    /// alone, the start token with one following space — and the selection
    /// keeps covering the same content. Pairs contained in the selection
    /// unwrap too; nothing happens when no pair surrounds or lies within
    /// it.
    fn run_stream_uncomment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(language) = self.tab().language() else {
            report_info(
                "Stream Uncomment",
                "Set a language first (Language menu); the comment tokens depend on it.",
                window,
                cx,
            );
            return;
        };
        let Some((start_token, end_token)) = language.stream_comment_tokens() else {
            report_info(
                "Stream Uncomment",
                "The document's language has no stream comment to remove.",
                window,
                cx,
            );
            return;
        };
        self.record_command_step(MacroCommand::StreamUncomment, window, cx);
        let rope = self.editor().read(cx).text().clone();
        let (selection_start, selection_end) = {
            let range = self.editor().read(cx).selected_range();
            (range.start, range.end)
        };
        let Some(edit) = stream_uncomment(
            &engine_view(&rope),
            start_token,
            end_token,
            selection_start,
            selection_end,
        ) else {
            return;
        };
        let editor = self.editor().clone();
        editor.update(cx, |state, cx| {
            state.replace_all(edit.text.clone(), window, cx);
            state.set_selected_range(edit.selection.0..edit.selection.1, cx);
        });
        cx.notify();
    }

    /// Runs a tab/space conversion over the whole buffer through the
    /// undoable replacement path, using the saved tab width.
    fn run_tab_conversion(
        &mut self,
        leading_only: bool,
        to_spaces: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_command_step(
            MacroCommand::TabSpace {
                conversion: if to_spaces {
                    TabSpaceOp::TabToSpace
                } else if leading_only {
                    TabSpaceOp::SpaceToTabLeading
                } else {
                    TabSpaceOp::SpaceToTabAll
                },
            },
            window,
            cx,
        );
        let width = usize::from(self.preferences.editor.tab_size);
        let rope = self.editor().read(cx).text().clone();
        let next = if to_spaces {
            tabs_to_spaces(&engine_view(&rope), width)
        } else {
            spaces_to_tabs(&engine_view(&rope), width, leading_only)
        };
        let next_text = npp_core::to_string(&next);
        if next_text == rope {
            return;
        }
        self.editor().update(cx, |state, cx| {
            state.replace_all(next_text, window, cx);
        });
        cx.notify();
    }

    /// Opens the Column Editor prompt with both fields cleared.
    fn open_column_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.column_text_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.column_number_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::ColumnEditor);
        self.column_text_input.update(cx, |state, cx| {
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Confirms the Column Editor prompt.
    ///
    /// The text field wins when both are filled; the number field parses
    /// "start step" (whitespace or comma separated, step defaulting to 1).
    /// The insertion column is the selection's start column with a
    /// selection and the caret column without one, and the line range is
    /// the selection's lines (or the current line alone).
    fn confirm_column_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.column_text_input.read(cx).value().trim().to_string();
        let number = self.column_number_input.read(cx).value().trim().to_string();

        let value = if !text.is_empty() {
            ColumnValue::Text(text)
        } else if !number.is_empty() {
            let mut parts = number
                .split([',', ' '])
                .filter(|part| !part.is_empty())
                .map(|part| part.parse::<i128>());
            let start = match parts.next() {
                Some(Ok(start)) => start,
                _ => return,
            };
            let step = match parts.next() {
                Some(Ok(step)) => step,
                Some(Err(_)) => return,
                None => 1,
            };
            ColumnValue::Numbers { start, step }
        } else {
            return;
        };

        let rope = self.editor().read(cx).text().clone();
        let scope = self.operation_scope(cx);
        let (from_line, to_line, column) = match &scope {
            Scope::Whole => {
                let line = self.cursor_line(cx);
                let column = self.editor().read(cx).cursor_position().character as usize;
                (line, line, column)
            }
            Scope::Lines {
                start,
                from_line,
                to_line,
                ..
            } => {
                let line_start = rope.line_start_offset(*from_line);
                let column = rope.slice(line_start..*start).len_chars();
                (*from_line, *to_line, column)
            }
        };

        let next = insert_column_at(&engine_view(&rope), from_line, to_line, column, &value);
        let next_text = npp_core::to_string(&next);
        if next_text == rope {
            return;
        }
        self.editor().update(cx, |state, cx| {
            state.replace_all(next_text, window, cx);
        });
        cx.notify();
    }

    /// Inserts `text` at the cursor as one undoable edit.
    ///
    /// The edit is flagged for the macro recorder: insert commands record
    /// themselves as command steps, so their produced text must not also
    /// record as a typed step.
    fn insert_at_cursor(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        // Only a live recording needs the skip: the command records itself
        // as a step, so its text edit must not also record as typed. During
        // playback the recorder is off anyway, and a stale counter would
        // otherwise swallow the first typed edit after recording starts.
        if self.recording.is_some() {
            self.suppress_typed_recording += 1;
        }
        self.editor().update(cx, |state, cx| {
            state.insert(text, window, cx);
        });
        cx.notify();
    }

    /// Inserts the current local time and date at the cursor.
    ///
    /// `short` follows the reference's time-first default (and Microsoft
    /// Notepad's F5 result); `long` spells out the weekday, month, and day.
    fn insert_date_time(&mut self, long: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.record_command_step(
            MacroCommand::InsertDateTime {
                long,
                customized: false,
            },
            window,
            cx,
        );
        let now = Local::now();
        let text = if long {
            long_date_time(&now)
        } else {
            short_date_time(&now)
        };
        self.insert_at_cursor(&text, window, cx);
    }

    /// Inserts the current local time and date expanded from the saved
    /// strftime-style pattern.
    fn insert_custom_date_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_command_step(
            MacroCommand::InsertDateTime {
                long: false,
                customized: true,
            },
            window,
            cx,
        );
        let pattern = self.preferences.general.date_time_format.clone();
        if pattern.trim().is_empty() {
            return;
        }
        self.insert_at_cursor(&customized_date_time(&Local::now(), &pattern), window, cx);
    }

    /// Inserts the current document's path (or, with `name_only`, just the
    /// file name) at the cursor. An untitled document has nothing to
    /// insert, so the command does nothing.
    fn insert_document_path(
        &mut self,
        name_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.record_command_step(MacroCommand::InsertFilePath { name_only }, window, cx);
        let Some(path) = self.opened().map(|document| document.path.clone()) else {
            return;
        };
        let text = if name_only {
            file_name_of(&path)
        } else {
            path.to_string_lossy().into_owned()
        };
        self.insert_at_cursor(&text, window, cx);
    }

    /// Copies the current document's full path, file name, or containing
    /// directory to the clipboard. An untitled document has nothing to
    /// copy, so the command does nothing.
    fn copy_document_path(
        &mut self,
        what: ClipboardCopyKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.opened().map(|document| document.path.clone()) else {
            return;
        };
        let text = match what {
            ClipboardCopyKind::FullPath => path.to_string_lossy().into_owned(),
            ClipboardCopyKind::FileName => file_name_of(&path),
            ClipboardCopyKind::DirPath => match path.parent() {
                Some(dir) if !dir.as_os_str().is_empty() => dir.to_string_lossy().into_owned(),
                // A single-component path has no real directory to speak of.
                _ => ".".to_string(),
            },
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        report_info("Copy to Clipboard", &text, window, cx);
    }

    /// The 0-based line the cursor sits on, clamped to the document's real
    /// lines (the editor's line count includes a phantom line after a
    /// trailing terminator; the core's does not).
    fn cursor_line(&self, cx: &Context<Self>) -> usize {
        let line = self.editor().read(cx).cursor_position().line as usize;
        let lines = line_count(&engine_view(self.editor().read(cx).text()));
        if lines == 0 { 0 } else { line.min(lines - 1) }
    }

    /// Opens the Split Lines prompt with a sensible column count prefilled.
    fn open_split_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split_input.update(cx, |state, cx| {
            state.set_value("80", window, cx);
        });
        self.dialog = Some(DialogKind::SplitLines);
        self.split_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Splits the scoped lines at the confirmed column count.
    fn confirm_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.split_input.read(cx).value().trim().to_string();
        let Ok(columns) = raw.parse::<usize>() else {
            return;
        };
        if columns == 0 {
            return;
        }
        self.run_line_operation(LineOperation::Split { columns }, window, cx);
    }

    /// Persists the preferences file, reporting failures to the terminal
    /// (no transient notification system exists yet).
    fn persist_preferences(&self) {
        let Ok(store) = PreferencesStore::user_default() else {
            return;
        };
        if let Err(error) = store.save(&self.preferences) {
            eprintln!("could not save preferences: {error}");
        }
    }

    /// Writes the Find in Files dialog's flags back into the persisted
    /// search preferences: the settings file's search section is the one
    /// place the dialog's state lives across runs.
    fn persist_search_preferences(&mut self, cx: &mut Context<Self>) {
        let search = &mut self.preferences.search;
        let next_mode = if self.fif_regex_mode {
            npp_settings::SearchMode::Regex
        } else {
            npp_settings::SearchMode::Literal
        };
        let next_match_case = !self.fif_case_sensitive;
        let next_whole_word = self.fif_whole_word;
        let changed = search.mode != next_mode
            || search.match_case != next_match_case
            || search.whole_word != next_whole_word;
        search.mode = next_mode;
        search.match_case = next_match_case;
        search.whole_word = next_whole_word;
        if changed {
            self.persist_preferences();
            cx.notify();
        }
    }

    /// Rebuilds the menu bar from the shell's dynamic state: the recent
    /// list, the macro recording state, the saved macros, the saved Run
    /// commands, and the loaded plugin submenus.
    fn refresh_menus(&mut self, cx: &mut Context<Self>) {
        let state = MenuBarState {
            recent_files: self.session.recent_files.clone(),
            recording_macro: self.recording.is_some(),
            has_recorded_macro: self
                .recorded_macro
                .as_ref()
                .is_some_and(|steps| !steps.is_empty()),
            macros: self.preferences.automation.macros.clone(),
            run_commands: self.preferences.automation.run_commands.clone(),
            plugin_menus: self
                .plugin_bridge
                .as_ref()
                .map(|bridge| bridge.menu())
                .unwrap_or_default(),
        };
        install_menus(state, cx);
        self.menu_bar.update(cx, |bar, cx| bar.reload(cx));
        cx.notify();
    }

    // ---- The plugin bridge's live editor surface (M2) ------------

    /// Refreshes the bridge host adapter's snapshot from the active
    /// tab. Called whenever a GPUI context exists and the tab's state
    /// may have moved: every editor change notification, tab
    /// switches, and saves. The window procedures serve their
    /// queries from this snapshot (they run without a context).
    fn refresh_plugin_bridge_snapshot(&mut self, cx: &mut Context<Self>) {
        let Some(bridge) = self.plugin_bridge.as_mut() else {
            return;
        };
        let tab = &self.tabs[self.active];
        let key = Some(npp_plugin_bridge::interop::DocKey(
            tab.editor.entity_id().as_u64(),
        ));
        let rope = Some(tab.editor.read(cx).text().clone());
        let range = tab.editor.read(cx).selected_range();
        let selection = npp_plugin_bridge::interop::SelectionSnapshot {
            caret: range.end,
            anchor: range.start,
        };
        let dirty = tab.modified;
        bridge.refresh_host_snapshot(key, rope, selection, dirty);
    }

    /// The edit-event side of the bridge: one widget edit batch from
    /// the active tab's editor is pushed into the gateway (the
    /// forward mirror and the notification pump — plugins observe
    /// the user's typing). Skipped while restoring: content the
    /// bridge itself pushed (the drain's whole-buffer replacement)
    /// must not mirror back into the engine that just produced it.
    fn observe_bridge_edits(&mut self, editor: &Entity<EditorState>, event: &InputEditsEvent) {
        if self.restoring {
            return;
        }
        let Some(bridge) = self.plugin_bridge.as_mut() else {
            return;
        };
        // Only the active tab's editor feeds view 0.
        if editor.entity_id() != self.tabs[self.active].editor.entity_id() {
            return;
        }
        let edits = event
            .edits()
            .iter()
            .map(|(edit, rope)| {
                WidgetEdit::new(
                    edit.start_byte,
                    edit.old_end_byte,
                    rope.slice(edit.start_byte..edit.new_end_byte)
                        .to_string()
                        .into_bytes(),
                )
            })
            .collect();
        // The typed-character classification (the same rule the
        // completion and macro observers use) drives SCN_CHARADDED.
        let typed = Self::is_typed_character_edit(event.edits()).then(|| {
            let (edit, rope) = &event.edits()[0];
            let bytes = rope
                .slice(edit.start_byte..edit.new_end_byte)
                .to_string()
                .into_bytes();
            core::str::from_utf8(&bytes)
                .ok()
                .and_then(|text| text.chars().next())
                .map_or(0, |ch| ch as u32)
        });
        let batch = npp_plugin_bridge::interop::WidgetEditBatch {
            edits,
            performed: npp_plugin_bridge::interop::performed::USER,
            typed,
        };
        bridge.observe_widget_edits(ViewId::Main, &batch);
    }

    /// Applies the bridge host adapter's queued operations (plugin
    /// edits, plugin-moved selections) to the active tab. Runs with a
    /// window and context — after a plugin menu command returns, and
    /// on every render — because the window procedures that queued
    /// them run without a GPUI context (the design's §4.4 snapshot
    /// discipline).
    fn drain_plugin_bridge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bridge) = self.plugin_bridge.as_mut() else {
            return;
        };
        let ops = bridge.take_host_ops();
        if ops.is_empty() {
            return;
        }
        let editor = self.tabs[self.active].editor.clone();
        let has_text = ops
            .iter()
            .any(|op| matches!(op, crate::plugin_bridge::HostOp::Patch));
        let mut applied = false;
        if has_text {
            // The engine is the authority: the queued widget edits are
            // flushed into it, then its text lands as one whole-buffer
            // transaction — the same single-undoable replacement path
            // the split view's sync uses, so the widget's undo emits
            // exactly the shape the bridge's pairing ledger expects.
            let text = bridge.engine_text_after_flush(ViewId::Main);
            let text = String::from_utf8_lossy(&text).into_owned();
            self.restoring = true;
            self.swap_document_text(&editor, text, window, cx);
            self.restoring = false;
            // A plugin edit marks the tab modified, like any edit —
            // the restoring guard suppressed the editor's own flag.
            let was_clean = !self.tabs[self.active].modified;
            self.tabs[self.active].modified = true;
            if was_clean && let Some(bridge) = self.plugin_bridge.as_mut() {
                bridge.observe_savepoint(ViewId::Main, true);
            }
            self.refresh_plugin_bridge_snapshot(cx);
            applied = true;
        }
        for op in ops {
            match op {
                crate::plugin_bridge::HostOp::Patch => {}
                crate::plugin_bridge::HostOp::SetSelection(sel) => {
                    let range = sel.anchor.min(sel.caret)..sel.anchor.max(sel.caret);
                    editor.update(cx, |state, cx| {
                        if range.end <= state.text().len() {
                            state.set_selected_range(range, cx);
                        }
                    });
                    applied = true;
                }
                // A plugin's caret move brings its position into view
                // through the same reveal path the editor's own
                // navigation uses.
                crate::plugin_bridge::HostOp::ScrollCaret => {
                    self.reveal_caret(&editor, cx);
                    applied = true;
                }
            }
        }
        if applied {
            self.refresh_plugin_bridge_snapshot(cx);
            cx.notify();
        }
    }

    /// Completes the plugin startup on the UI thread: loads the
    /// scanned candidates (each failure aborts only its own plugin and
    /// is reported to stderr), rebuilds the Plugins menu, and delivers
    /// `NPPN_READY` — the reference's "after the UI is up" moment.
    fn finish_plugin_load(
        &mut self,
        candidates: Vec<npp_plugin_bridge::discovery::PluginCandidate>,
        cx: &mut Context<Self>,
    ) {
        let Some(bridge) = self.plugin_bridge.as_mut() else {
            return;
        };
        let _reports = bridge.load_candidates(&candidates);
        // M1 failure reporting is the terminal; the dialog with the
        // remove-offer (the reference's failure UX) is a later
        // tranche.
        self.refresh_menus(cx);
        if let Some(bridge) = self.plugin_bridge.as_mut() {
            bridge.notify_ready();
        }
    }

    /// Starts the plugin bridge, called from the window-open callback
    /// after the shell entity exists. The ordering matters: the
    /// bridge state is placed at its final address (the entity's
    /// field) *before* the sinks attach, because the sinks hold the
    /// plugin set's address. Then the plugin tree scan runs
    /// off-thread and the load finishes on this thread.
    pub fn start_plugin_bridge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bridge) = PluginBridge::create() else {
            return;
        };
        self.plugin_bridge = Some(bridge);
        let Some(bridge) = self.plugin_bridge.as_mut() else {
            return;
        };
        if !bridge.attach_sinks(window) {
            // Attach failed and was reported; the shell works without
            // plugins. Drop the unattached bridge.
            self.plugin_bridge = None;
            return;
        }
        // The host adapter's snapshot starts fresh from the active
        // tab (the gateway binds lazily on the first plugin message);
        // this bridge borrow ends before the snapshot refresh needs
        // the shell.
        bridge.notify_toolbar_modification();
        self.refresh_plugin_bridge_snapshot(cx);
        let roots = PluginBridge::scan_roots();
        cx.spawn_in(window, async move |this, cx| {
            let candidates = cx
                .background_executor()
                .spawn(async move { npp_plugin_bridge::discovery::scan_roots(&roots) })
                .await;
            this.update_in(cx, |shell, _window, cx| {
                shell.finish_plugin_load(candidates, cx);
            })
            .ok();
        })
        .detach();
    }

    // ---- Macro recording and playback ---------------------------------

    /// Starts or stops macro recording, the reference's single toggle slot:
    /// starting clears the recording buffer, stopping keeps the recorded
    /// steps for Playback and the Run a Macro dialog.
    fn toggle_macro_recording(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(finished) = self.recording.take() {
            self.recorded_macro = Some(finished);
        } else {
            self.recording = Some(Vec::new());
        }
        self.refresh_menus(cx);
    }

    /// Records one menu command step while a recording is active. The
    /// reference records the command id and re-executes it at playback, so
    /// effects like date-time insertion expand at playback time; this does
    /// the same by identity.
    fn record_command_step(
        &mut self,
        command: MacroCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(steps) = self.recording.as_mut() else {
            return;
        };
        if steps.len() < MACRO_STEPS_MAX {
            steps.push(MacroStep::Command { command });
            return;
        }
        self.recording = None;
        report_info(
            "Macro Recording",
            "The recording reached its step limit and stopped.",
            window,
            cx,
        );
        self.refresh_menus(cx);
    }

    /// Updates the per-tab recorder bookkeeping and classifies the event's
    /// edits into typed macro steps.
    ///
    /// Recording skips: replayed edits (`playing_back`), programmatic
    /// content swaps (`restoring`), suppressed command effects (the insert
    /// commands record themselves as command steps), and full-document
    /// replacements (every command-driven edit goes through the undoable
    /// whole-buffer path).
    fn observe_macro_edits(
        &mut self,
        editor: &Entity<EditorState>,
        event: &InputEditsEvent,
        cx: &mut Context<Self>,
    ) {
        let edited_entity = editor.entity_id();
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.editor.entity_id() == edited_entity)
        else {
            return;
        };

        // Bookkeeping runs whether or not a recording is active, so the
        // diff baseline stays correct across suppressed edits.
        let selection = editor.read(cx).selected_range();
        let final_rope = editor.read(cx).text().clone();
        let previous_rope =
            std::mem::replace(&mut self.tabs[index].macro_snapshot_rope, final_rope);
        let previous_selection =
            std::mem::replace(&mut self.tabs[index].macro_snapshot_selection, selection);

        if self.recording.is_none() || self.playing_back || self.restoring {
            return;
        }
        if self.suppress_typed_recording > 0 {
            self.suppress_typed_recording -= 1;
            return;
        }

        let mut before = previous_rope;
        let mut steps: Vec<MacroStep> = Vec::new();
        for (edit, after) in event.edits() {
            // Full-document replacements come from the command paths and
            // programmatic content swaps; on an empty buffer a command edit
            // is indistinguishable from typing and may record — a known,
            // harmless edge (commands on empty documents are mostly no-ops).
            if edit.start_byte == 0 && edit.old_end_byte == before.len() && before.len() > 0 {
                before = after.clone();
                continue;
            }
            let removed = if edit.old_end_byte > edit.start_byte {
                before.slice(edit.start_byte..edit.old_end_byte).to_string()
            } else {
                String::new()
            };
            let inserted = if edit.new_end_byte > edit.start_byte {
                after.slice(edit.start_byte..edit.new_end_byte).to_string()
            } else {
                String::new()
            };
            if let Some(step) = classify_typed_step(&previous_selection, edit, &removed, &inserted)
            {
                steps.push(step);
            }
            before = after.clone();
        }
        if steps.is_empty() {
            return;
        }
        if let Some(recording) = self.recording.as_mut() {
            let room = MACRO_STEPS_MAX.saturating_sub(recording.len());
            recording.extend(steps.into_iter().take(room));
        }
    }

    /// Plays the most recent completed recording once (Macro → Playback).
    /// Like the reference's IDM_MACRO_PLAYBACKRECORDEDMACRO, playback only
    /// runs when a recording is not in progress.
    fn playback_recorded_macro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }
        let Some(steps) = self.recorded_macro.clone() else {
            return;
        };
        self.playback_with_plan(&steps, PlaybackPlan::Times(1), window, cx);
    }

    /// Plays a macro saved by name, chosen from the Macro menu.
    fn playback_named_macro(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }
        let Some(entry) = self
            .preferences
            .automation
            .macros
            .iter()
            .find(|macro_entry| macro_entry.name == name)
        else {
            return;
        };
        let steps = entry.steps.clone();
        self.playback_with_plan(&steps, PlaybackPlan::Times(1), window, cx);
    }

    /// The selectable entries of the Run a Macro dialog, in order: the
    /// current recorded macro first (when one is waiting), then the saved
    /// macros. Mirrors the reference's macro combo, which prepends
    /// "Current recorded macro" when a stopped recording exists.
    fn run_macro_entries(&self) -> Vec<(String, Vec<MacroStep>)> {
        let mut entries = Vec::new();
        if let Some(steps) = &self.recorded_macro
            && !steps.is_empty()
        {
            entries.push(("Current recorded macro".to_string(), steps.clone()));
        }
        for macro_entry in &self.preferences.automation.macros {
            entries.push((macro_entry.name.clone(), macro_entry.steps.clone()));
        }
        entries
    }

    /// Opens the Run a Macro Multiple Times dialog. Like the reference's
    /// IDM_MACRO_RUNMULTIMACRODLG, the dialog only opens while a recording
    /// is not running.
    fn open_run_macro_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }
        self.run_macro_selection = 0;
        self.run_macro_until_eof = false;
        self.run_macro_times_input.update(cx, |state, cx| {
            state.set_value("1", window, cx);
        });
        self.dialog = Some(DialogKind::RunMacroDialog);
        cx.notify();
    }

    /// Runs the dialog-selected macro with the dialog-selected plan.
    fn confirm_run_macro_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries = self.run_macro_entries();
        if entries.is_empty() {
            return;
        }
        let selection = self.run_macro_selection.min(entries.len() - 1);
        let (_, steps) = entries.remove(selection);
        let plan = if self.run_macro_until_eof {
            PlaybackPlan::UntilEndOfFile
        } else {
            let raw = self
                .run_macro_times_input
                .read(cx)
                .value()
                .trim()
                .to_string();
            let times = raw
                .parse::<u32>()
                .ok()
                .filter(|times| *times >= 1)
                .unwrap_or(1);
            PlaybackPlan::Times(times)
        };
        self.playback_with_plan(&steps, plan, window, cx);
    }

    /// Opens the Save Currently Recorded Macro prompt.
    fn open_save_macro_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            report_info(
                "Save Currently Recorded Macro",
                "Stop recording before saving the macro.",
                window,
                cx,
            );
            return;
        }
        let has_recording = self
            .recorded_macro
            .as_ref()
            .is_some_and(|steps| !steps.is_empty());
        if !has_recording {
            report_info(
                "Save Currently Recorded Macro",
                "Record a macro first (Macro → Start Recording).",
                window,
                cx,
            );
            return;
        }
        self.save_macro_name_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::SaveMacroDialog);
        self.save_macro_name_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Saves the recorded macro under the prompt's name and rebuilds the
    /// Macro menu. Re-saving a name replaces the older macro, like editing
    /// an entry in the reference's macro list.
    fn confirm_save_macro_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .save_macro_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() {
            return;
        }
        let Some(steps) = self.recorded_macro.clone() else {
            return;
        };
        if steps.is_empty() {
            return;
        }
        if self.preferences.automation.macros.len() >= MACROS_MAX {
            report_problem(
                "Save Currently Recorded Macro",
                "The saved-macro list is full.",
                window,
                cx,
            );
            return;
        }
        self.preferences
            .automation
            .macros
            .retain(|macro_entry| macro_entry.name != name);
        self.preferences.automation.macros.push(MacroEntry {
            name,
            steps,
            shortcut: None,
        });
        self.persist_preferences();
        self.refresh_menus(cx);
    }

    /// Deletes every saved macro, the reference's Clear Recorded Macros
    /// command (which also deletes without a confirmation prompt).
    fn clear_recorded_macros(&mut self, cx: &mut Context<Self>) {
        if self.preferences.automation.macros.is_empty() {
            return;
        }
        self.preferences.automation.macros.clear();
        self.persist_preferences();
        self.refresh_menus(cx);
    }

    /// Plays `steps` back under `plan`.
    fn playback_with_plan(
        &mut self,
        steps: &[MacroStep],
        plan: PlaybackPlan,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if steps.is_empty() {
            return;
        }
        match plan {
            PlaybackPlan::Times(times) => {
                for _ in 0..times {
                    self.playback_steps(steps, window, cx);
                }
            }
            PlaybackPlan::UntilEndOfFile => {
                self.playback_until_eof(steps, window, cx);
            }
        }
    }

    /// One pass of the macro's steps over the active document.
    fn playback_steps(&mut self, steps: &[MacroStep], window: &mut Window, cx: &mut Context<Self>) {
        self.playing_back = true;
        for step in steps {
            self.playback_step(step, window, cx);
        }
        self.playing_back = false;
    }

    /// Runs the macro repeatedly until it stops advancing the caret through
    /// the document, porting the reference's WM_MACRODLGRUNMACRO loop: the
    /// loop ends when the current line stops moving (with no lines removed)
    /// or when the movement direction flips on a document that is not
    /// shrinking. The iteration backstop is this port's addition; the
    /// reference relies on its heuristics alone.
    fn playback_until_eof(
        &mut self,
        steps: &[MacroStep],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const MAX_ITERATIONS: u64 = 100_000;
        let mut counter: u64 = 0;
        let mut last_line = self.document_last_line(cx) as i64;
        let mut curr_line = self.cursor_line(cx) as i64;
        let mut delta_last_line: i64 = 0;
        let mut delta_curr_line: i64 = 0;
        let mut cursor_moved_up = false;
        loop {
            self.playback_steps(steps, window, cx);
            counter += 1;
            if counter > 2 && cursor_moved_up != (delta_curr_line < 0) && delta_last_line >= 0 {
                break;
            }
            cursor_moved_up = delta_curr_line < 0;
            let new_last_line = self.document_last_line(cx) as i64;
            let new_curr_line = self.cursor_line(cx) as i64;
            delta_last_line = new_last_line - last_line;
            delta_curr_line = new_curr_line - curr_line;
            if delta_curr_line == 0 && delta_last_line >= 0 {
                break;
            }
            // Update the line count only while the document is shrinking;
            // otherwise a growing document could loop forever.
            if delta_last_line < delta_curr_line {
                last_line += delta_last_line;
            }
            curr_line += delta_curr_line;
            if curr_line > last_line
                || curr_line < 0
                || (delta_curr_line == 0
                    && curr_line == 0
                    && (delta_last_line >= 0 || cursor_moved_up))
            {
                break;
            }
            if counter >= MAX_ITERATIONS {
                break;
            }
        }
    }

    /// The active document's last line index, the core's real line count
    /// minus one (0 for an empty document, matching a one-line buffer).
    fn document_last_line(&self, cx: &Context<Self>) -> usize {
        let lines = line_count(&engine_view(self.editor().read(cx).text()));
        lines.saturating_sub(1)
    }

    /// Replays one macro step against the active document.
    fn playback_step(&mut self, step: &MacroStep, window: &mut Window, cx: &mut Context<Self>) {
        match step {
            MacroStep::ReplaceSelection { text } => {
                // `replace` deletes the current selection when there is
                // one, or inserts at the caret when there is not — the
                // SCI_REPLACESEL semantics the step records.
                self.editor().update(cx, |state, cx| {
                    state.replace(text.clone(), window, cx);
                });
                cx.notify();
            }
            MacroStep::Backspace { count } => self.delete_relative(*count, true, window, cx),
            MacroStep::DeleteForward { count } => self.delete_relative(*count, false, window, cx),
            MacroStep::DeleteSelection => self.delete_current_selection(window, cx),
            MacroStep::Command { command } => self.playback_command(*command, window, cx),
        }
    }

    /// Deletes `count` characters before (Backspace) or after (Delete) the
    /// caret. A selection deletes the selection instead, the way the
    /// reference's SCI_DELETEBACK and SCI_CLEAR do.
    fn delete_relative(
        &mut self,
        count: u32,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.editor().read(cx).selected_range();
        if selection.start != selection.end {
            self.delete_current_selection(window, cx);
            return;
        }
        let rope = self.editor().read(cx).text().clone();
        let caret = selection.start;
        let (start, end) = if backward {
            let caret_char = rope.byte_to_char_idx(caret);
            let target = caret_char.saturating_sub(count as usize);
            (rope.char_to_byte_idx(target), caret)
        } else {
            let caret_char = rope.byte_to_char_idx(caret);
            let target = (caret_char + count as usize).min(rope.len_chars());
            (caret, rope.char_to_byte_idx(target))
        };
        if start == end {
            return;
        }
        // One undoable ranged deletion: the range is selected and
        // replaced with nothing — O(count) work instead of rebuilding the
        // whole buffer, the undo step covers only the deleted characters,
        // and the reader's scroll never moves (a whole-buffer swap would
        // have scrolled to the top).
        self.editor().update(cx, |state, cx| {
            state.set_selected_range(start..end, cx);
            state.replace("", window, cx);
            state.set_selected_range(start..start, cx);
        });
        cx.notify();
    }

    /// Deletes the current selection; a no-op when the selection is empty.
    fn delete_current_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.editor().read(cx).selected_range();
        if selection.start == selection.end {
            return;
        }
        let rope = self.editor().read(cx).text().clone();
        let mut next = String::with_capacity(rope.len() - (selection.end - selection.start));
        next.push_str(&rope.slice(0..selection.start).to_string());
        next.push_str(&rope.slice(selection.end..rope.len()).to_string());
        self.editor().update(cx, |state, cx| {
            state.replace_all(next, window, cx);
            state.set_selected_range(selection.start..selection.start, cx);
        });
        cx.notify();
    }

    /// Re-runs a recorded menu command. The commands replay through the
    /// same handlers the menu actions use, so their behaviour — including
    /// re-expanding date-time strings and applying the current
    /// preferences — matches a fresh invocation.
    fn playback_command(
        &mut self,
        command: MacroCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            MacroCommand::Case { case } => {
                self.run_case_operation(case_kind_from_macro(case), window, cx);
            }
            MacroCommand::Text { text } => {
                self.run_text_operation(text_operation_from_macro(text), window, cx);
            }
            MacroCommand::ConvertEndings { line_ending } => {
                let ending = match line_ending {
                    LineEndingKind::Lf => LineEnding::Lf,
                    LineEndingKind::Crlf => LineEnding::Crlf,
                    LineEndingKind::Cr => LineEnding::Cr,
                };
                self.run_text_operation(TextOperation::ConvertEndings(ending), window, cx);
            }
            MacroCommand::Sort {
                order,
                mode,
                case_insensitive,
            } => {
                self.run_sort(
                    sort_options_from_macro(order, mode, case_insensitive),
                    window,
                    cx,
                );
            }
            MacroCommand::DecimalSort { order, separator } => {
                self.run_decimal_sort(
                    sort_order_from_macro(order),
                    match separator {
                        DecimalSeparatorKind::Dot => DecimalSeparator::Dot,
                        DecimalSeparatorKind::Comma => DecimalSeparator::Comma,
                    },
                    window,
                    cx,
                );
            }
            MacroCommand::ReverseLineOrder => {
                self.run_sort(
                    SortOptions {
                        mode: SortMode::Reverse,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                );
            }
            MacroCommand::ShuffleLines => {
                self.run_sort(
                    SortOptions {
                        mode: SortMode::Random,
                        seed: random_seed(),
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                );
            }
            MacroCommand::RemoveDuplicateLines => self.run_remove_duplicates(false, window, cx),
            MacroCommand::RemoveConsecutiveDuplicateLines => {
                self.run_remove_duplicates(true, window, cx);
            }
            MacroCommand::Line { line } => {
                self.run_line_operation(line_operation_from_macro(line), window, cx);
            }
            MacroCommand::Indent { increase } => self.run_indent(increase, window, cx),
            MacroCommand::ToggleLineComment => self.run_comment_toggle(window, cx),
            MacroCommand::StreamComment => self.run_stream_comment(window, cx),
            MacroCommand::StreamUncomment => self.run_stream_uncomment(window, cx),
            MacroCommand::TabSpace { conversion } => {
                let (leading_only, to_spaces) = match conversion {
                    TabSpaceOp::TabToSpace => (false, true),
                    TabSpaceOp::SpaceToTabAll => (false, false),
                    TabSpaceOp::SpaceToTabLeading => (true, false),
                };
                self.run_tab_conversion(leading_only, to_spaces, window, cx);
            }
            MacroCommand::InsertDateTime { long, customized } => {
                if customized {
                    self.insert_custom_date_time(window, cx);
                } else {
                    self.insert_date_time(long, window, cx);
                }
            }
            MacroCommand::InsertFilePath { name_only } => {
                self.insert_document_path(name_only, window, cx);
            }
            MacroCommand::GoToLine { line } => self.playback_goto_line(line, window, cx),
        }
    }

    /// Jumps the caret to the recorded 1-based line, clamped like Go to
    /// Line.
    fn playback_goto_line(&mut self, line: u32, window: &mut Window, cx: &mut Context<Self>) {
        let line_count = self.editor().read(cx).text().lines_len();
        let line = (line.max(1) as usize - 1).min(line_count.saturating_sub(1)) as u32;
        self.editor().update(cx, |state, cx| {
            state.set_cursor_position(Position { line, character: 0 }, window, cx);
        });
        cx.notify();
    }

    // ---- Run menu ------------------------------------------------------

    /// Opens the Run prompt (F5), prefilled with the most recent command
    /// like the reference's combo opens on the last run.
    fn open_run_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self
            .preferences
            .automation
            .run_history
            .first()
            .cloned()
            .unwrap_or_default();
        self.run_command_input.update(cx, |state, cx| {
            state.set_value(last, window, cx);
        });
        self.dialog = Some(DialogKind::Run);
        self.run_command_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Runs the prompt's command line.
    fn confirm_run_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = self.run_command_input.read(cx).value().trim().to_string();
        if command.is_empty() {
            return;
        }
        self.execute_run_command_line(&command, window, cx);
    }

    /// The Run prompt's "Save…" button: switches to the Save Command
    /// prompt with the typed command still in place.
    fn switch_to_save_run_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = self.run_command_input.read(cx).value().trim().to_string();
        if command.is_empty() {
            report_info("Save Command", "Type the command to run first.", window, cx);
            return;
        }
        self.run_command_name_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::SaveRunCommand);
        self.run_command_name_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Saves the Run prompt's command under the prompt's name and rebuilds
    /// the Run menu. Re-saving a name replaces the older command.
    fn confirm_save_run_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .run_command_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let command = self.run_command_input.read(cx).value().trim().to_string();
        if name.is_empty() || command.is_empty() {
            return;
        }
        if self.preferences.automation.run_commands.len() >= RUN_COMMANDS_MAX {
            report_problem(
                "Save Command",
                "The saved-command list is full.",
                window,
                cx,
            );
            return;
        }
        self.preferences
            .automation
            .run_commands
            .retain(|entry| entry.name != name);
        self.preferences
            .automation
            .run_commands
            .push(RunCommandEntry {
                name,
                command,
                shortcut: None,
            });
        self.persist_preferences();
        self.refresh_menus(cx);
    }

    /// Runs a command saved by name, chosen from the Run menu.
    fn execute_named_run_command(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self
            .preferences
            .automation
            .run_commands
            .iter()
            .find(|entry| entry.name == name)
        else {
            return;
        };
        let command = entry.command.clone();
        self.execute_run_command_line(&command, window, cx);
    }

    /// Expands the command's `$(...)` variables, remembers it in the run
    /// history, splits it into program and arguments, and launches it.
    /// Launch failures report the command and the reason, the way the
    /// reference's ShellExecute error box does.
    fn execute_run_command_line(
        &mut self,
        command_line: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preferences
            .automation
            .remember_run(command_line.to_string());
        self.persist_preferences();

        let context = self.run_variable_context(cx);
        let expanded = expand_run_variables(command_line, &context);
        let (program, arguments) = split_run_command(&expanded);
        let mut command = build_run_command(&program, &arguments);
        match command.spawn() {
            Ok(_) => {}
            Err(error) => {
                report_problem(
                    "Run Command",
                    &format!(
                        "The command could not be executed.\n----------\nCommand: {program}\nArguments: {arguments}\n{error}"
                    ),
                    window,
                    cx,
                );
            }
        }
    }

    /// Deletes every saved Run command. The reference deletes commands
    /// through the Shortcut Mapper; this management command stands in
    /// until that dialog exists.
    fn clear_run_commands(&mut self, cx: &mut Context<Self>) {
        if self.preferences.automation.run_commands.is_empty() {
            return;
        }
        self.preferences.automation.run_commands.clear();
        self.persist_preferences();
        self.refresh_menus(cx);
    }

    // ---- Sessions ------------------------------------------------------

    /// Opens the Save Session prompt.
    fn open_save_session_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_dialog(DialogKind::SaveSession, window, cx);
    }

    /// Writes the session to the prompt's path: every open file that still
    /// exists on disk, the recent list, and the per-file bookmarks. Only
    /// existing files enter the session, like the reference's
    /// doesFileExist filter.
    fn confirm_save_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.path_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let path = PathBuf::from(raw);
        let files: Vec<PathBuf> = self
            .open_paths()
            .into_iter()
            .filter(|file| file.is_file())
            .collect();
        let session = SessionState {
            recent_files: self.session.recent_files.clone(),
            last_open_files: files.clone(),
            bookmarks: self.session.bookmarks.clone(),
            bookmark_ranges: self.session.bookmark_ranges.clone(),
            view_state: self.session.view_state.clone(),
            workspace_roots: self.session.workspace_roots.clone(),
            workspace_expanded: self.session.workspace_expanded.clone(),
            workspace_selected: self.session.workspace_selected.clone(),
            function_list_visible: self.function_list_visible,
            function_list_sort: self.function_list_sort,
            window_bounds: self.session.window_bounds,
        };
        let limit = self.preferences.general.recent_files_limit;
        match SessionStore::at(&path).save(&session, limit) {
            Ok(()) => report_info(
                "Save Session",
                &format!("{} file(s) saved to {}.", files.len(), path.display()),
                window,
                cx,
            ),
            Err(error) => report_problem(
                "Save Session",
                &format!("could not write {}: {error}", path.display()),
                window,
                cx,
            ),
        }
    }

    /// Opens the Load Session prompt.
    fn open_load_session_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_dialog(DialogKind::LoadSession, window, cx);
    }

    /// Opens every file the prompt's session file lists, replacing the
    /// current tab set after a discard confirmation, the way the
    /// reference's loadSession swaps the window's documents.
    fn confirm_load_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.path_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let path = PathBuf::from(raw);
        let limit = self.preferences.general.recent_files_limit;
        let loaded = SessionStore::at(&path).load(limit);
        let files = match loaded {
            Ok(LoadedSession::Restored { session }) => session
                .last_open_files
                .into_iter()
                .filter(|file| file.is_file())
                .collect::<Vec<PathBuf>>(),
            Ok(LoadedSession::Defaults) => {
                report_problem(
                    "Load Session",
                    &format!("{} does not exist.", path.display()),
                    window,
                    cx,
                );
                return;
            }
            Err(error) => {
                report_problem(
                    "Load Session",
                    &format!("could not read {}: {error}", path.display()),
                    window,
                    cx,
                );
                return;
            }
        };
        if files.is_empty() {
            report_problem(
                "Load Session",
                &format!("{} lists no readable files.", path.display()),
                window,
                cx,
            );
            return;
        }
        self.confirm_discard_any(
            move |shell, window, cx| {
                let count = shell.tabs.len();
                for index in (0..count).rev() {
                    shell.tabs[index].dispose_decorations(&mut *cx);
                    shell.remove_tab_snapshot(index);
                }
                shell.tabs.clear();
                shell.reset_tab(0, window, cx);
                shell.active = 0;
                for file in &files {
                    shell.open_path(file.clone(), window, cx);
                }
                shell.sync_session(cx);
                cx.notify();
            },
            window,
            cx,
        );
    }

    /// The document state the Run variables expand from, gathered once per
    /// execution.
    fn run_variable_context(&self, cx: &Context<Self>) -> RunVariableContext {
        let editor = self.editor().read(cx);
        let rope = editor.text();
        let path = self.opened().map(|document| document.path.clone());
        let full_path = path
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let current_dir = path
            .as_ref()
            .and_then(|path| path.parent())
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file_name = path
            .as_ref()
            .map(|path| file_name_of(path))
            .unwrap_or_default();
        let name_part = path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext_part = path
            .as_ref()
            .and_then(|path| path.extension())
            .map(|extension| extension.to_string_lossy().into_owned())
            .unwrap_or_default();
        let selection = editor.selected_range();
        let current_word = if selection.start != selection.end && selection.end <= rope.len() {
            rope.slice(selection.start..selection.end).to_string()
        } else {
            rope.word_at(selection.start.min(rope.len()))
        };
        let npp_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let line = self.cursor_line(cx);
        let current_line = line + 1;
        let current_column = editor.cursor_position().character as usize + 1;
        let current_linestr = rope.slice_line(line).to_string();
        RunVariableContext {
            full_path,
            current_dir,
            file_name,
            name_part,
            ext_part,
            current_word,
            npp_dir,
            current_line,
            current_column,
            current_linestr,
        }
    }

    /// Shows the path prompt for `kind`, pre-filling Save As with the
    /// active tab's current path when there is one.
    fn start_dialog(&mut self, kind: DialogKind, window: &mut Window, cx: &mut Context<Self>) {
        if kind == DialogKind::SaveAs
            && let Some(document) = self.opened()
        {
            let current = document.path.to_string_lossy().into_owned();
            self.path_input.update(cx, |state, cx| {
                state.set_value(current, window, cx);
            });
        }
        self.dialog = Some(kind);
        cx.notify();
    }

    /// Confirms the path prompt and runs the pending operation.
    fn confirm_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.dialog.take() else {
            return;
        };
        cx.notify();
        match kind {
            DialogKind::GoToLine => self.goto_line(window, cx),
            DialogKind::SplitLines => self.confirm_split(window, cx),
            DialogKind::CountAll => self.count_all(window, cx),
            DialogKind::MarkAll => self.mark_all(window, cx),
            DialogKind::GenerateHash(tool) => self.confirm_hash(tool, window, cx),
            DialogKind::ColumnEditor => self.confirm_column_editor(window, cx),
            DialogKind::Preferences => self.confirm_preferences(window, cx),
            DialogKind::FindInFiles => self.confirm_find_in_files(window, cx),
            DialogKind::ReplaceInFiles => self.confirm_replace_in_files(window, cx),
            DialogKind::RunMacroDialog => self.confirm_run_macro_dialog(window, cx),
            DialogKind::SaveMacroDialog => self.confirm_save_macro_dialog(window, cx),
            DialogKind::Run => self.confirm_run_dialog(window, cx),
            DialogKind::SaveRunCommand => self.confirm_save_run_command(window, cx),
            DialogKind::SaveSession => self.confirm_save_session(window, cx),
            DialogKind::LoadSession => self.confirm_load_session(window, cx),
            DialogKind::OpenWorkspaceRoot => {
                let raw = self.path_input.read(cx).value().trim().to_string();
                if !raw.is_empty() {
                    self.add_workspace_root(PathBuf::from(raw), window, cx);
                }
            }
            DialogKind::ExportSettings => self.confirm_export_settings(window, cx),
            DialogKind::ImportSettings => self.confirm_import_settings(window, cx),
            // The About box's confirm button just closes the dialog; the
            // Character Panel inserts happen on row click, and the
            // Clipboard History pastes on row click with Clear History on
            // its own button. The Theme Gallery applies on card click.
            DialogKind::About
            | DialogKind::CharacterPanel
            | DialogKind::ClipboardHistory
            | DialogKind::ShortcutMapper
            | DialogKind::ThemeGallery
            | DialogKind::Update
            | DialogKind::WhatIsNew => {}
            DialogKind::DocumentSwitcher => {
                self.switcher_confirm(window, cx);
            }
            DialogKind::GitCommit => self.git_commit(window, cx),
            DialogKind::GitClone => self.git_start_clone(window, cx),
            DialogKind::Open => {
                let raw = self.path_input.read(cx).value().trim().to_string();
                if !raw.is_empty() {
                    self.open_path(PathBuf::from(raw), window, cx);
                }
            }
            DialogKind::SaveAs => {
                let raw = self.path_input.read(cx).value().trim().to_string();
                if raw.is_empty() {
                    return;
                }
                let policy = if self.opened().is_some() {
                    EndOfLinePolicy::Preserve
                } else {
                    EndOfLinePolicy::Normalize(preferred_line_ending(&self.preferences))
                };
                let index = self.active;
                self.write_tab_document(index, &PathBuf::from(raw), policy, window, cx);
            }
            DialogKind::SaveCopyAs => {
                let raw = self.path_input.read(cx).value().trim().to_string();
                if !raw.is_empty() {
                    self.write_document_copy(&PathBuf::from(raw), window, cx);
                }
            }
            DialogKind::Rename => {
                let raw = self.path_input.read(cx).value().trim().to_string();
                if raw.is_empty() {
                    return;
                }
                let new_path = PathBuf::from(raw);
                let old_path = self.opened().map(|document| document.path.clone());
                // An in-place "rename" is just a save; only a real move to
                // another path retires the old file, and only after the
                // save actually landed (write_tab_document reports its own
                // failures and leaves the document untouched then).
                let index = self.active;
                self.write_tab_document(index, &new_path, EndOfLinePolicy::Preserve, window, cx);
                let switched = self
                    .opened()
                    .is_some_and(|document| document.path == new_path);
                if let Some(old_path) = old_path
                    && switched
                    && old_path != new_path
                    && let Err(error) = std::fs::remove_file(&old_path)
                {
                    report_problem(
                        "Rename",
                        &format!(
                            "the document was saved to {} but the old file could not be \
                             removed: {error}",
                            new_path.display()
                        ),
                        window,
                        cx,
                    );
                }
            }
        }
    }

    /// The input the active dialog edits: paths go to the path prompt,
    /// the line-number, split, count, mark, and hash prompts have their
    /// own fields so they all keep their values.
    fn dialog_input(&self) -> Input {
        match self.dialog {
            Some(DialogKind::GoToLine) => Input::new(&self.goto_input),
            Some(DialogKind::SplitLines) => Input::new(&self.split_input),
            Some(DialogKind::CountAll) => Input::new(&self.count_input),
            Some(DialogKind::MarkAll) => Input::new(&self.mark_input),
            Some(DialogKind::GenerateHash(_)) => Input::new(&self.hash_input),
            Some(DialogKind::RunMacroDialog) => Input::new(&self.run_macro_times_input),
            Some(DialogKind::SaveMacroDialog) => Input::new(&self.save_macro_name_input),
            Some(DialogKind::Run) => Input::new(&self.run_command_input),
            Some(DialogKind::SaveRunCommand) => Input::new(&self.run_command_name_input),
            _ => Input::new(&self.path_input),
        }
    }

    /// Opens the Count All prompt with the field cleared and focused.
    fn open_count_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::CountAll);
        self.count_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Opens the line-number prompt with the field cleared and focused.
    fn open_goto_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goto_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        self.dialog = Some(DialogKind::GoToLine);
        self.goto_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Jumps the cursor to the requested 1-based line, clamped to the
    /// document. Column 0 keeps Notepad++'s go-to-line behaviour.
    fn goto_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.goto_input.read(cx).value().trim().to_string();
        let Ok(line_number) = raw.parse::<u32>() else {
            self.dialog = None;
            cx.notify();
            return;
        };
        self.dialog = None;
        self.record_command_step(MacroCommand::GoToLine { line: line_number }, window, cx);
        let line_count = self.editor().read(cx).text().lines_len();
        let line = (line_number.max(1) as usize - 1).min(line_count.saturating_sub(1)) as u32;
        self.editor().update(cx, |state, cx| {
            state.set_cursor_position(Position { line, character: 0 }, window, cx);
        });
        cx.notify();
    }

    // ------------------------------------------------------------------
    // The update system
    // ------------------------------------------------------------------

    /// Forwards update-service events into the shell until the
    /// service stops, the same bridge pattern the search events use.
    fn bridge_update_events(
        &mut self,
        events: std::sync::mpsc::Receiver<npp_updater::UpdateEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                match events.try_recv() {
                    Ok(event) => {
                        let finished = matches!(
                            event.phase,
                            npp_updater::Phase::UpToDate
                                | npp_updater::Phase::Available(_)
                                | npp_updater::Phase::Ready(_)
                                | npp_updater::Phase::Failed { .. }
                        );
                        let delivered = this
                            .update_in(cx, |shell, window, cx| {
                                shell.apply_update_event(event, window, cx);
                            })
                            .is_ok();
                        if finished && !delivered {
                            return;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                }
                cx.background_executor().timer(BRIDGE_POLL_INTERVAL).await;
            }
        })
        .detach();
    }

    /// Applies one service event: mirrors the phase, notifies once
    /// per ready version, auto-downloads, and surfaces manual
    /// failures.
    fn apply_update_event(
        &mut self,
        event: npp_updater::UpdateEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let auto_download = self.preferences.updates.download_automatically;
        let is_available = matches!(event.phase, npp_updater::Phase::Available(_));
        self.update.apply_event(event);
        if is_available && auto_download {
            self.update.send_download();
        }
        // The in-app notice of an update offer, once per version in
        // either phase: an offer is announced once, whichever state it
        // is found in, a ready installer worth more words than a
        // merely available one (the status-bar indicator stays until
        // the update is installed or dismissed).
        let offered = match &self.update.phase {
            update::HostPhase::Ready(update) => Some((update.detail.version.clone(), true)),
            update::HostPhase::Available(detail) => Some((detail.version.clone(), false)),
            _ => None,
        };
        if let Some((version, ready)) = offered
            && !self.preferences.updates.was_notified(&version)
        {
            if self.preferences.updates.notify_when_ready {
                let message = if ready {
                    format!(
                        "Notepad {version} is ready to install. Click the version in the status bar to see what it brings."
                    )
                } else {
                    format!(
                        "Notepad {version} is available. Click the version in the status bar to read the changes."
                    )
                };
                window.push_notification(Notification::success(message), cx);
            }
            self.preferences.updates.mark_notified(&version);
            self.persist_preferences();
        }
        if let update::HostPhase::Failed {
            error,
            manual: true,
        } = &self.update.phase
        {
            window.push_notification(
                Notification::error(format!("The update check failed: {error}")),
                cx,
            );
        }
        cx.notify();
    }

    /// Schedules the automatic checks: the first about a minute
    /// after startup, then daily, and every six hours after a
    /// failure. Development builds and disabled settings never
    /// schedule anything; the tick itself is cheap.
    fn schedule_update_checks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(update::UpdateHost::first_check_delay())
                .await;
            loop {
                let Ok(()) = this.update(cx, |shell, cx| {
                    let enabled = shell.preferences.updates.check_automatically
                        && npp_updater::current_build_identity().allows_scheduled_checks();
                    let busy = matches!(
                        shell.update.phase,
                        update::HostPhase::Checking
                            | update::HostPhase::Downloading { .. }
                            | update::HostPhase::Verifying { .. }
                    );
                    if enabled && !busy && shell.update.scheduled_check_due() {
                        shell.update.send_check(false, &shell.preferences.updates);
                    }
                    cx.notify();
                }) else {
                    return;
                };
                cx.background_executor()
                    .timer(update::UpdateHost::schedule_tick())
                    .await;
            }
        })
        .detach();
    }

    /// Presents the What's New dialog once per new version, or the
    /// subtle notice when the setting is off. Runs only for official
    /// builds; a development build has no applicable notes.
    fn present_whats_new_if_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let identity = npp_updater::current_build_identity();
        let current = identity.version.to_string();
        if !whats_new_due(
            &identity,
            self.preferences.updates.last_whats_new_version.as_deref(),
        ) {
            return;
        }
        // Record the version now so the presentation cannot repeat,
        // whatever happens next.
        self.preferences.updates.last_whats_new_version = Some(current.clone());
        self.persist_preferences();
        if self.preferences.updates.show_whats_new {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(update::UpdateHost::whats_new_delay())
                    .await;
                this.update_in(cx, |shell, window, cx| {
                    // Only when nothing else took the dialog stage:
                    // onboarding and prompts win over the notes.
                    if shell.dialog.is_none() {
                        shell.open_whats_new_dialog(window, cx);
                    }
                })
                .ok();
            })
            .detach();
        } else {
            window.push_notification(
                Notification::success(format!(
                    "Notepad updated to {current}. See Help, What's New any time."
                )),
                cx,
            );
        }
    }

    /// Starts a manual check and opens the update dialog, so the
    /// result is visible where it lands.
    fn start_manual_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.update.is_running() {
            window.push_notification(
                Notification::error(
                    "The update cache directory is unavailable on this system, so updates cannot be checked.",
                ),
                cx,
            );
            return;
        }
        self.update.phase = update::HostPhase::Checking;
        if !self.update.send_check(true, &self.preferences.updates) {
            self.update.phase = update::HostPhase::Idle;
            return;
        }
        self.open_update_dialog(window, cx);
    }

    /// Opens the update dialog.
    fn open_update_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.update.is_running() {
            self.start_manual_update_check(window, cx);
            return;
        }
        self.dialog = Some(DialogKind::Update);
        cx.notify();
    }

    /// Opens the What's New presentation: the pending update's
    /// notes, or the cached notes of the running version, or a
    /// pointer to the releases page when neither exists.
    fn open_whats_new_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A pending update's notes describe what installing brings.
        let pending: Option<Vec<npp_updater::ReleaseNotes>> = match &self.update.phase {
            update::HostPhase::Ready(update) => Some(update.detail.notes.clone()),
            update::HostPhase::Available(detail) => Some(detail.notes.clone()),
            _ => None,
        };
        if let Some(notes) = pending {
            self.whats_new_notes = Some(notes.clone());
            self.whats_new_expanded = notes.iter().map(|each| each.version.clone()).collect();
            self.dialog = Some(DialogKind::WhatIsNew);
            cx.notify();
            return;
        }
        // Otherwise the running version's cached notes; loading them
        // is a small disk read on a background thread.
        let version = npp_updater::current_build_identity().version.to_string();
        let cache_dir = npp_settings::user_updates_dir().ok();
        cx.spawn_in(window, async move |this, cx| {
            let notes = cx
                .background_executor()
                .spawn(async move {
                    let dir = cache_dir?;
                    let cache = npp_updater::UpdateCache::new(
                        dir,
                        npp_updater::manifest::TARGET_ARCHITECTURE,
                    );
                    cache
                        .load_installed_notes(
                            &version,
                            &npp_updater::VerificationKeyset::embedded(),
                        )
                        .map(|verified| verified.notes)
                })
                .await;
            this.update_in(cx, |shell, window, cx| match notes {
                Some(notes) => {
                    shell.whats_new_expanded = std::iter::once(notes.version.clone()).collect();
                    shell.whats_new_notes = Some(vec![notes]);
                    shell.dialog = Some(DialogKind::WhatIsNew);
                    cx.notify();
                }
                None => {
                    window.push_notification(
                        Notification::warning(
                            "The release notes for this version are not available offline.",
                        ),
                        cx,
                    );
                    cx.open_url("https://github.com/notepadrust/notepadrust/releases");
                }
            })
            .ok();
        })
        .detach();
    }

    /// Dismisses the update of `version`: the indicator quiets down
    /// and the version is never offered again, but checking stays on.
    fn dismiss_update(&mut self, version: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.preferences.updates.dismiss(version);
        self.persist_preferences();
        self.update.send_cancel();
        if let update::HostPhase::Ready(_) | update::HostPhase::Downloading { .. } =
            &self.update.phase
        {
            self.update.phase = update::HostPhase::UpToDate;
        }
        self.dialog = None;
        window.push_notification(
            Notification::success(format!(
                "Notepad {version} will not be offered again. Update checks stay enabled."
            )),
            cx,
        );
        cx.notify();
    }

    /// The Restart and Update action: asks once about unsaved work
    /// (the crash-recovery snapshot preserves it either way), then
    /// hands the installation to the updater process.
    fn restart_and_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(update) = self.update.ready().cloned() else {
            return;
        };
        if self.tabs.iter().any(|tab| tab.modified) {
            let receiver = window.prompt(
                PromptLevel::Info,
                "Some documents have unsaved changes. They are preserved through the crash-recovery snapshot and offered back after the update.",
                None,
                &["Cancel", "Restart and Update"],
                cx,
            );
            cx.spawn_in(window, async move |this, cx| {
                if receiver.await == Ok(1) {
                    this.update_in(cx, |shell, window, cx| {
                        shell.launch_update_installer(update, window, cx);
                    })
                    .ok();
                }
            })
            .detach();
        } else {
            self.launch_update_installer(update, window, cx);
        }
    }

    /// Saves session state like a normal exit, spawns the updater
    /// process with the verified package, and quits. The updater
    /// waits for this process to exit before replacing anything.
    fn launch_update_installer(
        &mut self,
        update: npp_updater::ReadyUpdate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Installed editions install through the signed Windows
        // installer: it runs with its own elevation, updates in
        // place, and relaunches Notepad. The exit-state capture runs
        // first, exactly like a normal quit.
        if update.package_kind == npp_updater::PackageKind::Installer {
            self.prepare_exit(window, cx);
            let setup = update.package.clone();
            cx.spawn_in(window, async move |this, cx| {
                // The elevation prompt must not hold the UI thread.
                let outcome = cx
                    .background_executor()
                    .spawn(async move { npp_updater::platform::launch_installer(&setup) })
                    .await;
                this.update_in(cx, |shell, window, cx| match outcome {
                    Ok(true) => {
                        shell.update.send_shutdown();
                        cx.quit();
                    }
                    Ok(false) => {
                        // The elevation prompt was declined; the
                        // previous installation stays untouched.
                        shell.dialog = None;
                        window.push_notification(
                            Notification::info(
                                "The update was cancelled; Notepad stays on the current version.",
                            ),
                            cx,
                        );
                        cx.notify();
                    }
                    Err(problem) => {
                        shell.dialog = None;
                        window.push_notification(
                            Notification::error(format!(
                                "The update installer could not start: {problem}"
                            )),
                            cx,
                        );
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
            return;
        }
        let Some(install_dir) = npp_updater::install::InstallRequest::current_install_dir() else {
            window.push_notification(
                Notification::error(
                    "The installation folder is unknown, so the update cannot be installed.",
                ),
                cx,
            );
            return;
        };
        let updater_name = if cfg!(windows) {
            "notepad-updater.exe"
        } else {
            "notepad-updater"
        };
        let updater = install_dir.join(updater_name);
        if !updater.exists() {
            window.push_notification(
                Notification::error(
                    "The update installer notepad-updater.exe is missing from the installation folder; update manually from the releases page.",
                ),
                cx,
            );
            cx.open_url("https://github.com/notepadrust/notepadrust/releases");
            return;
        }
        let Some(cache_dir) = npp_settings::user_updates_dir().ok() else {
            window.push_notification(
                Notification::error("The update cache directory is unavailable on this system."),
                cx,
            );
            return;
        };
        // The exit state capture a normal quit performs.
        self.prepare_exit(window, cx);
        let mut command = std::process::Command::new(&updater);
        command
            .arg("--manifest")
            .arg(cache_dir.join("update-manifest.json"))
            .arg("--signature")
            .arg(cache_dir.join("update-manifest.sig"))
            .arg("--package")
            .arg(&update.package)
            .arg("--install-dir")
            .arg(&install_dir)
            .arg("--restart")
            .arg(if cfg!(windows) {
                "notepad.exe"
            } else {
                "notepad"
            })
            .arg("--wait-pid")
            .arg(std::process::id().to_string())
            .arg("--log")
            .arg(cache_dir.join("updater.log"));
        match command.spawn() {
            Ok(_child) => {
                self.update.send_shutdown();
                cx.quit();
            }
            Err(error) => {
                window.push_notification(
                    Notification::error(format!("The update installer could not start: {error}")),
                    cx,
                );
                self.dialog = None;
                cx.notify();
            }
        }
    }

    /// Closes the path prompt without doing anything.
    fn cancel_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog == Some(DialogKind::DocumentSwitcher) {
            // The switcher's own close path restores the tab the dialog
            // opened over and releases its keys.
            self.close_document_switcher(window, cx);
            return;
        }
        self.dialog = None;
        cx.notify();
    }

    /// The menu bar row.
    fn menu_bar(&self) -> impl IntoElement {
        div().child(self.menu_bar.clone())
    }

    /// The status bar row: position on the left, document facts on the right.
    ///
    /// Every segment is one size, and the document-state segments carry
    /// their own color so "Modified" reads as a state rather than as
    /// another quiet fact.
    fn status_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let cursor = self.editor().read(cx).cursor_position();
        let position = format!("Ln {}, Col {}", cursor.line + 1, cursor.character + 1);
        // The selection's extent, the reference's "Sel" fact.
        let selection = self.editor().read(cx).selected_range();
        let sel = format!("Sel {}", selection.end - selection.start);
        let tab = self.tab();
        let theme = cx.theme().clone();

        let mut left = div()
            .flex()
            .items_center()
            .gap_4()
            .text_size(px(STATUS_BAR_TEXT))
            .child(position)
            .child(sel);
        if tab.modified {
            left = left.child(div().text_color(theme.warning).child("Modified"));
        }
        if tab.read_only {
            left = left.child(div().text_color(theme.muted_foreground).child("Read-Only"));
        }
        left = left.child(format!(
            "{} lines · {} words · {} chars",
            tab.stats.lines, tab.stats.words, tab.stats.chars
        ));

        let mut right = div()
            .flex()
            .items_center()
            .gap_4()
            .text_size(px(STATUS_BAR_TEXT))
            .child(format!("{}%", self.zoom_percent()))
            .child(describe_endings(&tab.census))
            .child(describe_encoding(tab.document.as_ref()));
        if let Some(language) = tab.language() {
            right = right.child(language.label().to_string());
        }
        // The Git branch segment: the repository in scope's branch,
        // when the Git panel has one to report.
        if let Some(branch) = self.git_status_branch(cx) {
            right = right.child(branch);
        }
        // The update indicator: the current version while nothing is
        // happening, the progress while downloading, and an
        // actionable "Install x.y.z" once a verified package waits.
        // Clicking opens the update dialog.
        let version = npp_updater::current_build_identity().version.to_string();
        let indicator = indicator_label(&self.update.phase, &version);
        let accented = indicator_accented(&self.update.phase);
        let mut color = cx.theme().muted_foreground;
        if accented {
            color = cx.theme().accent;
        }
        let clickable = div()
            .id("update-indicator")
            .text_color(color)
            .hover(|style| style.text_color(cx.theme().accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.open_update_dialog(window, cx);
                }),
            )
            .child(indicator);
        right = right.child(clickable);

        StatusBar::new().left(left).right(right)
    }

    /// The toolbar row under the menu bar: the reference's
    /// file/clipboard/search/zoom strip. Every control runs what its
    /// menu entry runs — shell operations call the shell methods
    /// directly, editor operations dispatch the editor's own actions so
    /// the focused editor handles them exactly like the keystrokes do.
    fn toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let zoom = self.zoom_percent();

        let group = |buttons: Vec<AnyElement>| -> AnyElement {
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .children(buttons)
                .into_any_element()
        };
        let separator = || {
            div()
                .h(px(16.))
                .w(px(1.))
                .mx_1()
                .flex_none()
                .bg(theme.border)
                .into_any_element()
        };

        let file_buttons = vec![
            Button::new("tb-new")
                .ghost()
                .compact()
                .icon(IconName::FilePlus)
                .tooltip("New")
                .on_click(cx.listener(|this, _, window, cx| this.new_file(window, cx)))
                .into_any_element(),
            Button::new("tb-open")
                .ghost()
                .compact()
                .icon(IconName::FolderOpen)
                .tooltip("Open")
                .on_click(cx.listener(|this, _, window, cx| this.open_via_dialog(window, cx)))
                .into_any_element(),
            Button::new("tb-save")
                .ghost()
                .compact()
                .icon(IconName::Save)
                .tooltip("Save")
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
                .into_any_element(),
            Button::new("tb-save-all")
                .ghost()
                .compact()
                .icon(IconName::SaveAll)
                .tooltip("Save All")
                .on_click(cx.listener(|this, _, window, cx| this.save_all(window, cx)))
                .into_any_element(),
        ];

        let editor_buttons = vec![
            Button::new("tb-undo")
                .ghost()
                .compact()
                .icon(IconName::Undo2)
                .tooltip("Undo")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Undo), cx);
                }))
                .into_any_element(),
            Button::new("tb-redo")
                .ghost()
                .compact()
                .icon(IconName::Redo2)
                .tooltip("Redo")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Redo), cx);
                }))
                .into_any_element(),
            Button::new("tb-cut")
                .ghost()
                .compact()
                .icon(IconName::Scissors)
                .tooltip("Cut")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Cut), cx);
                }))
                .into_any_element(),
            Button::new("tb-copy")
                .ghost()
                .compact()
                .icon(IconName::Copy)
                .tooltip("Copy")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Copy), cx);
                }))
                .into_any_element(),
            Button::new("tb-paste")
                .ghost()
                .compact()
                .icon(IconName::Clipboard)
                .tooltip("Paste")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Paste), cx);
                }))
                .into_any_element(),
            Button::new("tb-find")
                .ghost()
                .compact()
                .icon(IconName::Search)
                .tooltip("Find")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Search), cx);
                }))
                .into_any_element(),
            Button::new("tb-replace")
                .ghost()
                .compact()
                .icon(IconName::Replace)
                .tooltip("Replace")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(Replace), cx);
                }))
                .into_any_element(),
        ];

        let zoom_buttons = vec![
            Button::new("tb-zoom-out")
                .ghost()
                .compact()
                .icon(IconName::ZoomOut)
                .tooltip("Zoom Out")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(ZoomOut), cx);
                }))
                .into_any_element(),
            div()
                .min_w(px(40.))
                .flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(theme.muted_foreground)
                .child(format!("{zoom}%"))
                .into_any_element(),
            Button::new("tb-zoom-in")
                .ghost()
                .compact()
                .icon(IconName::ZoomIn)
                .tooltip("Zoom In")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(ZoomIn), cx);
                }))
                .into_any_element(),
            Button::new("tb-zoom-reset")
                .ghost()
                .compact()
                .icon(IconName::ALargeSmall)
                .tooltip("Reset Zoom")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(ZoomReset), cx);
                }))
                .into_any_element(),
        ];

        // The reference's right-hand search chip: the visual affordance
        // for the editor's find bar, with the binding spelled out like
        // the prototype does.
        let search_chip = div()
            .id("tb-search-chip")
            .flex()
            .items_center()
            .gap(px(6.))
            .px_2()
            .py(px(4.))
            .rounded_sm()
            .text_size(px(12.))
            .text_color(theme.muted_foreground)
            .bg(theme.secondary)
            .hover(|style| style.text_color(theme.foreground))
            .on_click(cx.listener(|_this, _, window, cx| {
                window.dispatch_action(Box::new(Search), cx);
            }))
            .child(IconName::Search)
            .child("Search")
            .child(div().text_color(theme.muted_foreground).child("Ctrl+F"));

        let layout_buttons = vec![
            Button::new("tb-split")
                .ghost()
                .compact()
                .icon(IconName::Columns2)
                .tooltip("Clone to Other View")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(CloneToOtherView), cx);
                }))
                .into_any_element(),
            Button::new("tb-document-map")
                .ghost()
                .compact()
                .icon(IconName::PanelRight)
                .tooltip("Document Map")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(ToggleDocumentMap), cx);
                }))
                .into_any_element(),
            Button::new("tb-sidebar")
                .ghost()
                .compact()
                .icon(IconName::PanelLeft)
                .tooltip("Sidebar")
                .on_click(cx.listener(|_this, _, window, cx| {
                    window.dispatch_action(Box::new(ToggleSidebar), cx);
                }))
                .into_any_element(),
        ];

        div()
            .id("toolbar")
            .flex()
            .items_center()
            .gap(px(6.))
            .px_2()
            .py(px(3.))
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(group(file_buttons))
            .child(separator())
            .child(group(editor_buttons))
            .child(separator())
            .child(group(zoom_buttons))
            .child(div().flex_1())
            .child(search_chip)
            .child(group(layout_buttons))
    }

    /// The activity rail, the reference's leftmost icon column: the
    /// three sidebar panels switch from here, the entry highlights
    /// while its panel is on screen, and clicking the highlighted one
    /// hides the sidebar. The bottom entry opens Preferences.
    fn activity_rail(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();

        let entries: Vec<AnyElement> = SidebarPanel::ALL
            .iter()
            .map(|candidate| {
                let active = self.sidebar_visible && *candidate == self.sidebar_panel;
                let icon = match candidate {
                    SidebarPanel::Explorer => IconName::Folder,
                    SidebarPanel::Documents => IconName::FileText,
                    SidebarPanel::Bookmarks => IconName::Bookmark,
                    SidebarPanel::Git => IconName::Save,
                };
                Button::new(format!("rail-{candidate:?}"))
                    .ghost()
                    .compact()
                    .icon(icon)
                    .tooltip(candidate.label())
                    .selected(active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.sidebar_visible && this.sidebar_panel == *candidate {
                            this.sidebar_visible = false;
                            cx.notify();
                        } else {
                            this.show_sidebar_panel(*candidate, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .id("activity-rail")
            .w(px(44.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .px(px(4.))
            .py_2()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.background)
            .children(entries)
            .child(div().flex_1())
            .child(
                Button::new("rail-preferences")
                    .ghost()
                    .compact()
                    .icon(IconName::Settings)
                    .tooltip("Preferences")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_preferences(window, cx);
                    })),
            )
            .child(
                Button::new("rail-about")
                    .ghost()
                    .compact()
                    .icon(IconName::Info)
                    .tooltip("About")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_about_dialog(window, cx);
                    })),
            )
    }

    /// The in-window path prompt, rendered above everything when open.
    fn dialog_overlay(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let kind = self.dialog?;
        let confirm = kind.confirm_label();
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(cx.theme().overlay)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.cancel_dialog(window, cx);
                    }),
                )
                .child(
                    div()
                        .id("path-dialog")
                        .w(px(560.))
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded_md()
                        .shadow_lg()
                        // Clicks inside the panel must not close the dialog.
                        .on_mouse_down(MouseButton::Left, |_, _, cx: &mut App| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(kind.title()),
                        )
                        .children(self.dialog_fields(cx))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap_2()
                                .child(Button::new("cancel").label("Cancel").on_click(cx.listener(
                                    |this, _, window, cx| this.cancel_dialog(window, cx),
                                )))
                                .child(Button::new("confirm").label(confirm).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.confirm_dialog(window, cx)
                                    }),
                                )),
                        ),
                ),
        )
    }

    /// The input rows the open dialog shows: one bordered field for every
    /// dialog except the Column Editor, which offers text and number rows
    /// like the reference's prompt.
    /// The update dialog's body: current and new version, the
    /// package facts, the signature status, the structured notes, and
    /// the actions of the current phase.
    fn update_dialog_fields(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let identity = npp_updater::current_build_identity();
        let current = identity.version.to_string();
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let fact = |label: &str, value: String| {
            div()
                .flex()
                .gap_2()
                .child(div().text_color(muted).child(label.to_string()))
                .child(div().child(value))
        };
        // A fact chip: a rounded pill in the fact's colour, so the
        // update's provenance reads at a glance.
        let chip = |text: String, color: Hsla| -> AnyElement {
            div()
                .h(px(22.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(11.))
                .bg(color.opacity(0.12))
                .text_size(px(12.))
                .text_color(color)
                .child(text)
                .into_any_element()
        };
        // The colour a kind of change is marked with: features green,
        // improvements blue, performance amber, fixes teal, breaking
        // changes red — hues a reader can track between the summary
        // tags and the grouped lists.
        let kind_color = |category: &str| -> Hsla {
            match category {
                npp_updater::notes::CATEGORY_FEATURES => theme.success,
                npp_updater::notes::CATEGORY_IMPROVEMENTS => theme.accent,
                npp_updater::notes::CATEGORY_PERFORMANCE => theme.warning,
                npp_updater::notes::CATEGORY_FIXES => theme.info,
                npp_updater::notes::CATEGORY_BREAKING => theme.danger,
                npp_updater::notes::CATEGORY_UPGRADE => theme.cyan,
                _ => muted,
            }
        };
        // A kind tag: the dot, the heading and the number of changes,
        // summarising the release notes' groups above them.
        let kind_tag = |category: &str, count: usize| -> AnyElement {
            let color = kind_color(category);
            div()
                .h(px(22.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(11.))
                .bg(color.opacity(0.12))
                .text_size(px(12.))
                .child(div().size(px(6.)).rounded_full().bg(color))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(note_category_label(category).to_string()),
                )
                .child(div().text_color(muted).child(count.to_string()))
                .into_any_element()
        };
        let mut rows = vec![fact("Installed:", current.clone())];
        let mut facts: Vec<AnyElement> = Vec::new();
        let mut summary: Vec<AnyElement> = Vec::new();
        let mut actions: Vec<AnyElement> = Vec::new();
        let mut notes: Vec<npp_updater::ReleaseNotes> = Vec::new();
        let mut release_url: Option<String> = None;
        let mut offered: Option<String> = None;
        match &self.update.phase {
            update::HostPhase::Idle | update::HostPhase::Checking => {
                rows.push(fact("Status:", "Checking for updates…".to_string()));
            }
            update::HostPhase::UpToDate => {
                rows.push(fact("Status:", "Notepad is up to date.".to_string()));
            }
            update::HostPhase::Failed {
                error,
                manual: true,
            } => {
                rows.push(fact("Status:", format!("The check failed: {error}")));
            }
            update::HostPhase::Failed { .. } => {
                rows.push(fact(
                    "Status:",
                    "No update information is available right now.".to_string(),
                ));
            }
            update::HostPhase::Available(detail) => {
                offered = Some(detail.version.clone());
                notes = detail.notes.clone();
                release_url = Some(detail.release_url.clone());
                facts.push(chip(format!("Released {}", detail.date), muted));
                facts.push(chip(describe_bytes(detail.size), muted));
                if self.preferences.updates.download_automatically {
                    actions.push(
                        Button::new("update-download")
                            .label("Download")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.update.send_download();
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                }
            }
            update::HostPhase::Downloading { version, percent } => {
                offered = Some(version.clone());
                facts.push(chip(format!("Downloading… {percent}%"), theme.accent));
            }
            update::HostPhase::Verifying { version } => {
                offered = Some(version.clone());
                facts.push(chip("Verifying the signature…".to_string(), theme.accent));
            }
            update::HostPhase::Ready(update) => {
                offered = Some(update.detail.version.clone());
                notes = update.detail.notes.clone();
                release_url = Some(update.detail.release_url.clone());
                let channel = match update.manifest.channel {
                    npp_updater::ManifestChannel::Stable => "Stable channel",
                    npp_updater::ManifestChannel::Beta => "Beta channel",
                };
                facts.push(chip(channel.to_string(), muted));
                facts.push(chip(format!("Released {}", update.detail.date), muted));
                facts.push(chip(describe_bytes(update.detail.size), muted));
                facts.push(chip(
                    "Signature verified · Ed25519".to_string(),
                    theme.success,
                ));
            }
        }
        // The offered update's kind summary: every change the update
        // brings, counted under its kind, newest release first.
        if !notes.is_empty() {
            let mut counts: Vec<(&str, usize)> = Vec::new();
            for release in &notes {
                for (category, entries) in release.grouped() {
                    if let Some((_, count)) =
                        counts.iter_mut().find(|(known, _)| *known == category)
                    {
                        *count += entries.len();
                    } else {
                        counts.push((category, entries.len()));
                    }
                }
            }
            for (category, count) in &counts {
                summary.push(kind_tag(category, *count));
            }
        }
        let mut fields: Vec<AnyElement> = Vec::new();
        // The version jump as the dialog's headline: the running
        // version beside the offered one, the offered one accented.
        if let Some(to) = &offered {
            fields.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        div()
                            .text_color(theme.foreground)
                            .child(format!("Notepad {current}")),
                    )
                    .child(div().text_color(muted).child("→"))
                    .child(
                        div()
                            .text_color(theme.accent)
                            .child(format!("Notepad {to}")),
                    )
                    .into_any_element(),
            );
        }
        fields.push(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .text_size(px(13.))
                .children(rows)
                .into_any_element(),
        );
        if !facts.is_empty() {
            fields.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(facts)
                    .into_any_element(),
            );
        }
        if !summary.is_empty() {
            fields.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(summary)
                    .into_any_element(),
            );
        }
        // The release notes of every release in the update range.
        if !notes.is_empty() {
            fields.push(self.release_notes_element(&notes, true, cx));
        } else if let Some(url) = release_url.clone() {
            fields.push(
                div()
                    .text_size(px(12.))
                    .text_color(muted)
                    .child("The release notes for this update are unavailable; see the GitHub release page.")
                    .child(
                        Button::new("update-open-release")
                            .label("Open the release page")
                            .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                                app.open_url(url.as_str());
                            }),
                    )
                    .into_any_element(),
            );
        }
        // A ghost action to the GitHub release beside the phase's own
        // actions, so the source of an update stays one click away
        // while its notes are on display.
        if let Some(url) = release_url
            && !notes.is_empty()
            && !url.is_empty()
            && offered.is_some()
        {
            actions.push(
                Button::new("update-release-page")
                    .label("Release page")
                    .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                        app.open_url(url.as_str());
                    })
                    .into_any_element(),
            );
        }
        if let update::HostPhase::Ready(update) = &self.update.phase {
            let version = update.detail.version.clone();
            actions.push(
                Button::new("update-install")
                    .label(format!("Restart and Update to {}", update.detail.version))
                    .primary()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        let _ = version.clone();
                        this.restart_and_update(window, cx);
                    }))
                    .into_any_element(),
            );
            let dismiss_version = update.detail.version.clone();
            actions.push(
                Button::new("update-dismiss")
                    .label("Don't remind me about this version")
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.dismiss_update(&dismiss_version, window, cx);
                    }))
                    .into_any_element(),
            );
        } else if matches!(
            self.update.phase,
            update::HostPhase::Idle
                | update::HostPhase::UpToDate
                | update::HostPhase::Failed { .. }
        ) {
            actions.push(
                Button::new("update-recheck")
                    .label("Check for updates")
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                        this.start_manual_update_check(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        if !actions.is_empty() {
            fields.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(actions)
                    .into_any_element(),
            );
        }
        fields
    }

    /// The What's New dialog's body: the notes of every release
    /// between the previous and the current version, all expanded.
    fn whats_new_dialog_fields(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        match &self.whats_new_notes {
            Some(notes) if !notes.is_empty() => {
                vec![self.release_notes_element_with(notes, self.whats_new_expanded.clone(), cx)]
            }
            _ => vec![div()
                .text_size(px(13.))
                .child(
                    "The release notes for this version are unavailable. See the GitHub releases page.",
                )
                .child(
                    div().text_size(px(12.)).text_color(gpui::rgb(0x888888)).child(
                        "https://github.com/notepadrust/notepadrust/releases",
                    ),
                )
                .into_any_element()],
        }
    }

    /// Renders the structured release notes: one section per release,
    /// newest first, each with its categorized entries; the latest
    /// release starts expanded, and every release can fold.
    fn release_notes_element(
        &self,
        notes: &[npp_updater::ReleaseNotes],
        latest_expanded: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let expanded = &self.whats_new_expanded;
        // A fresh dialog: the latest release expanded.
        if expanded.is_empty()
            && latest_expanded
            && let Some(newest) = notes.first()
        {
            let mut set = std::collections::BTreeSet::new();
            set.insert(newest.version.clone());
            return self.release_notes_element_with(notes, set, cx);
        }
        self.release_notes_element_with(notes, expanded.clone(), cx)
    }

    /// The renderer core shared by both dialogs.
    fn release_notes_element_with(
        &self,
        notes: &[npp_updater::ReleaseNotes],
        expanded: std::collections::BTreeSet<String>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut rows: Vec<AnyElement> = Vec::new();
        for (release_index, release) in notes.iter().enumerate() {
            let version = release.version.clone();
            let open = expanded.contains(&version);
            let toggle_version = version.clone();
            rows.push(
                div()
                    .id(("notes-head", release_index))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().font_weight(FontWeight::MEDIUM).child(
                        if !release.title.is_empty() {
                            release.title.clone()
                        } else {
                            format!("Notepad {version}")
                        },
                    ))
                    .child(div().text_size(px(11.)).text_color(muted).child(format!(
                        "{}{}",
                        release.date,
                        if open { "  v" } else { "" }
                    )))
                    .on_click({
                        let version = toggle_version.clone();
                        cx.listener(move |this, _, _window, cx| {
                            if this.whats_new_expanded.contains(&version) {
                                this.whats_new_expanded.remove(&version);
                            } else {
                                this.whats_new_expanded.insert(version.clone());
                            }
                            cx.notify();
                        })
                    })
                    .into_any_element(),
            );
            if open {
                for (category, entries) in release.grouped() {
                    rows.push(
                        div()
                            .pl_3()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!(
                                "{} ({})",
                                note_category_label(category),
                                entries.len()
                            ))
                            .into_any_element(),
                    );
                    for entry in entries {
                        let mut line = div()
                            .pl_6()
                            .text_size(px(12.))
                            .child(format!("· {}", entry.title));
                        if !entry.description.is_empty() {
                            line = line.child(
                                div()
                                    .pl_6()
                                    .text_color(muted)
                                    .child(entry.description.clone()),
                            );
                        }
                        rows.push(line.into_any_element());
                    }
                }
            }
        }
        div()
            .id("update-notes")
            .flex()
            .flex_col()
            .gap_1()
            .min_h_0()
            .max_h(px(320.))
            .overflow_y_scroll()
            .child(div().flex().flex_col().children(rows))
            .into_any_element()
    }

    fn dialog_fields(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let bordered = |element: AnyElement| {
            div()
                .border_1()
                .border_color(cx.theme().border)
                .rounded_sm()
                .px_2()
                .py_1()
                .child(element)
                .into_any_element()
        };
        match self.dialog {
            Some(DialogKind::GitCommit) => self.git_dialog_fields(cx),
            Some(DialogKind::GitClone) => self.git_dialog_fields(cx),
            Some(DialogKind::ThemeGallery) => {
                // The card grid: the three built-in modes plus the
                // embedded named schemes, each card a miniature of the
                // scheme's own colours. A click applies immediately, like
                // the reference's Theme Gallery, and the choice persists.
                let current = self.preferences.editor.theme;
                let theme = cx.theme();
                // The built-in modes' card colours; System previews the
                // scheme the operating system picks, the other two use
                // the default schemes' own surfaces.
                let system = [
                    theme.background,
                    theme.title_bar,
                    theme.secondary,
                    theme.input,
                    theme.accent,
                ];
                let light = [
                    rgba(0xfafafaff).into(),
                    rgba(0xf0f0f0ff).into(),
                    rgba(0xffffffff).into(),
                    rgba(0xffffffff).into(),
                    rgba(0x0a0a0aff).into(),
                ];
                let dark = [
                    rgba(0x0a0a0aff).into(),
                    rgba(0x171717ff).into(),
                    rgba(0x262626ff).into(),
                    rgba(0x000000ff).into(),
                    rgba(0xfafafaff).into(),
                ];
                let mut cards: Vec<AnyElement> = Vec::new();
                let built_ins = [
                    (
                        npp_settings::Theme::System,
                        "System",
                        "Follow the operating system",
                        system,
                    ),
                    (
                        npp_settings::Theme::Light,
                        "Light",
                        "The default light scheme",
                        light,
                    ),
                    (
                        npp_settings::Theme::Dark,
                        "Dark",
                        "The default dark scheme",
                        dark,
                    ),
                ];
                for (settings, name, description, colors) in built_ins {
                    cards.push(self.theme_gallery_card(
                        settings,
                        name,
                        description,
                        colors[0],
                        colors[1],
                        colors[2],
                        colors[3],
                        colors[4],
                        settings == current,
                        cx,
                    ));
                }
                for entry in crate::themes::gallery() {
                    cards.push(self.theme_gallery_card(
                        entry.settings,
                        entry.name,
                        entry.description,
                        entry.background,
                        entry.chrome,
                        entry.tab,
                        entry.editor,
                        entry.accent,
                        entry.settings == current,
                        cx,
                    ));
                }
                vec![
                    div()
                        .id("theme-gallery")
                        .flex()
                        .flex_wrap()
                        .gap_3()
                        .children(cards)
                        .into_any_element(),
                ]
            }
            Some(DialogKind::ColumnEditor) => vec![
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(12.)).child("Text to insert"))
                    .child(bordered(
                        Input::new(&self.column_text_input).into_any_element(),
                    ))
                    .into_any_element(),
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(12.))
                            .child("Number to insert (start, then step)"),
                    )
                    .child(bordered(
                        Input::new(&self.column_number_input).into_any_element(),
                    ))
                    .into_any_element(),
            ],
            Some(DialogKind::FindInFiles | DialogKind::ReplaceInFiles) => {
                let labeled = |label: &str, input: Input| -> AnyElement {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(12.)).child(label.to_owned()))
                        .child(bordered(input.into_any_element()))
                        .into_any_element()
                };
                let mut fields = vec![labeled("Find what", Input::new(&self.fif_pattern_input))];
                if matches!(self.dialog, Some(DialogKind::ReplaceInFiles)) {
                    fields.push(labeled(
                        "Replace with",
                        Input::new(&self.fif_replacement_input),
                    ));
                }
                fields.push(labeled("Directory", Input::new(&self.fif_directory_input)));
                fields.push(labeled("Filters", Input::new(&self.fif_filters_input)));
                fields.push(labeled(
                    "Excluded filters",
                    Input::new(&self.fif_excluded_input),
                ));
                fields.push(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .child(
                            Checkbox::new("fif-regex")
                                .label("Regular expression")
                                .checked(self.fif_regex_mode)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.fif_regex_mode = *checked;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Checkbox::new("fif-case")
                                .label("Match case")
                                .checked(self.fif_case_sensitive)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.fif_case_sensitive = *checked;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Checkbox::new("fif-word")
                                .label("Whole word only")
                                .checked(self.fif_whole_word)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.fif_whole_word = *checked;
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                );
                fields
            }
            Some(DialogKind::Preferences) => {
                let Some(pending) = self.pending_preferences.as_ref() else {
                    return vec![];
                };
                let section = |title: &'static str| {
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title)
                        .into_any_element()
                };
                let check = |id: &'static str,
                             label: &'static str,
                             checked: bool,
                             set: fn(&mut Preferences, bool)|
                 -> AnyElement {
                    Checkbox::new(id)
                        .label(label)
                        .checked(checked)
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            if let Some(pending) = this.pending_preferences.as_mut() {
                                set(pending, *checked);
                                cx.notify();
                            }
                        }))
                        .into_any_element()
                };
                let backup_choice = |id: &'static str,
                                     label: &'static str,
                                     choice: BackupOnSave,
                                     checked: bool|
                 -> AnyElement {
                    Checkbox::new(id)
                        .label(label)
                        .checked(checked)
                        .on_click(cx.listener(move |this, picked: &bool, _, cx| {
                            // The three modes are exclusive like the
                            // reference's radio group.
                            if *picked && let Some(pending) = this.pending_preferences.as_mut() {
                                pending.backup.on_save = choice;
                                cx.notify();
                            }
                        }))
                        .into_any_element()
                };
                let line_ending_choice = |id: &'static str,
                                          label: &'static str,
                                          choice: LineEndingPreference,
                                          checked: bool|
                 -> AnyElement {
                    Checkbox::new(id)
                        .label(label)
                        .checked(checked)
                        .on_click(cx.listener(move |this, picked: &bool, _, cx| {
                            // The four choices are exclusive: picking one
                            // clears the others, like a radio group.
                            if *picked && let Some(pending) = this.pending_preferences.as_mut() {
                                pending.files.default_line_ending = choice;
                                cx.notify();
                            }
                        }))
                        .into_any_element()
                };
                vec![
                    section("Editor"),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            check(
                                "prefs-tabs",
                                "Insert spaces",
                                pending.editor.insert_spaces,
                                |prefs, value| prefs.editor.insert_spaces = value,
                            ),
                            check(
                                "prefs-linenum",
                                "Show line numbers",
                                pending.editor.show_line_numbers,
                                |prefs, value| prefs.editor.show_line_numbers = value,
                            ),
                            check(
                                "prefs-wrap",
                                "Word wrap",
                                pending.editor.word_wrap,
                                |prefs, value| prefs.editor.word_wrap = value,
                            ),
                            check(
                                "prefs-ws",
                                "Show whitespace",
                                pending.editor.show_whitespace,
                                |prefs, value| prefs.editor.show_whitespace = value,
                            ),
                            check(
                                "prefs-guides",
                                "Show indent guides",
                                pending.editor.indent_guides,
                                |prefs, value| prefs.editor.indent_guides = value,
                            ),
                            check(
                                "prefs-docmap",
                                "Show Document Map",
                                pending.editor.show_document_map,
                                |prefs, value| prefs.editor.show_document_map = value,
                            ),
                            check(
                                "prefs-smart-indent",
                                "Auto-indent on Enter",
                                pending.editor.smart_indent,
                                |prefs, value| prefs.editor.smart_indent = value,
                            ),
                        ])
                        .into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(12.)).child("Tab size"))
                        .child(bordered(
                            Input::new(&self.prefs_tab_input).into_any_element(),
                        ))
                        .into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(12.)).child("Font family"))
                        .child(bordered(
                            Input::new(&self.prefs_font_family_input).into_any_element(),
                        ))
                        .child(div().text_size(px(12.)).child("Font size"))
                        .child(bordered(
                            Input::new(&self.prefs_font_size_input).into_any_element(),
                        ))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child("monospace = the platform default"),
                        )
                        .into_any_element(),
                    section("General"),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            check(
                                "prefs-restore",
                                "Restore last session on start",
                                pending.general.restore_last_session,
                                |prefs, value| prefs.general.restore_last_session = value,
                            ),
                            check(
                                "prefs-snapshot",
                                "Keep crash-recovery snapshots",
                                pending.general.snapshot_enabled,
                                |prefs, value| prefs.general.snapshot_enabled = value,
                            ),
                        ])
                        .into_any_element(),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().text_size(px(12.)).child("Recent files limit"))
                                .child(bordered(
                                    Input::new(&self.prefs_recent_input).into_any_element(),
                                )),
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .child("Snapshot interval (seconds)"),
                                )
                                .child(bordered(
                                    Input::new(&self.prefs_interval_input).into_any_element(),
                                )),
                        ])
                        .into_any_element(),
                    section("Auto-Completion"),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            check(
                                "prefs-autoc-on",
                                "Enable auto-completion on each input",
                                pending.completion.auto_enabled,
                                |prefs, value| prefs.completion.auto_enabled = value,
                            ),
                            check(
                                "prefs-autoc-ign",
                                "Ignore numbers",
                                pending.completion.ignore_numbers,
                                |prefs, value| prefs.completion.ignore_numbers = value,
                            ),
                            check(
                                "prefs-autoc-enter",
                                "Insert the selection with Enter",
                                pending.completion.insert_selected_with_enter,
                                |prefs, value| {
                                    prefs.completion.insert_selected_with_enter = value
                                },
                            ),
                            check(
                                "prefs-autoc-tab",
                                "Insert the selection with Tab",
                                pending.completion.insert_selected_with_tab,
                                |prefs, value| {
                                    prefs.completion.insert_selected_with_tab = value
                                },
                            ),
                        ])
                        .into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.))
                                .child("Show the list from the Nth character"),
                        )
                        .child(bordered(
                            Input::new(&self.prefs_autoc_from_input).into_any_element(),
                        ))
                        .into_any_element(),
                                        section("Updates"),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            check(
                                "prefs-update-check",
                                "Check for updates automatically",
                                pending.updates.check_automatically,
                                |prefs, value| prefs.updates.check_automatically = value,
                            ),
                            check(
                                "prefs-update-notify",
                                "Notify me about update offers",
                                pending.updates.notify_when_ready,
                                |prefs, value| prefs.updates.notify_when_ready = value,
                            ),
                            check(
                                "prefs-update-whatsnew",
                                "Show What's New after updating",
                                pending.updates.show_whats_new,
                                |prefs, value| prefs.updates.show_whats_new = value,
                            ),
                            check(
                                "prefs-update-download",
                                "Download updates automatically",
                                pending.updates.download_automatically,
                                |prefs, value| prefs.updates.download_automatically = value,
                            ),
                        ])
                        .into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(12.)).child("Update channel"))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    if pending.updates.channel
                                        == UpdateChannelPreference::Stable
                                    {
                                        Button::new("prefs-channel-stable")
                                            .label("Stable")
                                            .primary()
                                    } else {
                                        Button::new("prefs-channel-stable").label("Stable")
                                    }
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(pending) = this.pending_preferences.as_mut() {
                                            pending.updates.channel =
                                                UpdateChannelPreference::Stable;
                                        }
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    if pending.updates.channel == UpdateChannelPreference::Beta {
                                        Button::new("prefs-channel-beta")
                                            .label("Beta")
                                            .primary()
                                    } else {
                                        Button::new("prefs-channel-beta").label("Beta")
                                    }
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(pending) = this.pending_preferences.as_mut() {
                                            pending.updates.channel =
                                                UpdateChannelPreference::Beta;
                                        }
                                        cx.notify();
                                    })),
                                ),
                        )
                        .into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "Installed: {} · x64",
                                    update::installed_version_description(),
                                )),
                        )
                        .into_any_element(),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("prefs-update-check-now")
                                .label("Check for updates")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_manual_update_check(window, cx);
                                })),
                        )
                        .child(
                            Button::new("prefs-update-whats-new")
                                .label("See what's new")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_whats_new_dialog(window, cx);
                                })),
                        )
                        .child(
                            Button::new("prefs-update-releases")
                                .label("Open GitHub Releases")
                                .on_click(|_: &ClickEvent, _, app: &mut App| {
                                    app.open_url(
                                        "https://github.com/notepadrust/notepadrust/releases",
                                    );
                                }),
                        )
                        .into_any_element(),
section("Backup"),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            backup_choice(
                                "prefs-backup-none",
                                "None",
                                BackupOnSave::None,
                                pending.backup.on_save == BackupOnSave::None,
                            ),
                            backup_choice(
                                "prefs-backup-simple",
                                "Simple: <name>.bak beside the file",
                                BackupOnSave::Simple,
                                pending.backup.on_save == BackupOnSave::Simple,
                            ),
                            backup_choice(
                                "prefs-backup-verbose",
                                "Verbose: <name>.<timestamp>.bak in an nppBackup folder",
                                BackupOnSave::Verbose,
                                pending.backup.on_save == BackupOnSave::Verbose,
                            ),
                        ])
                        .into_any_element(),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            check(
                                "prefs-backup-custom",
                                "Custom backup directory",
                                pending.backup.use_custom_directory,
                                |prefs, value| prefs.backup.use_custom_directory = value,
                            ),
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(bordered(
                                    Input::new(&self.prefs_backup_dir_input).into_any_element(),
                                ))
                                .into_any_element(),
                        ])
                        .into_any_element(),
                    section("New documents"),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .children(vec![
                            line_ending_choice(
                                "prefs-eol-auto",
                                "Auto (platform)",
                                LineEndingPreference::Auto,
                                pending.files.default_line_ending == LineEndingPreference::Auto,
                            ),
                            line_ending_choice(
                                "prefs-eol-crlf",
                                "Windows (CRLF)",
                                LineEndingPreference::Crlf,
                                pending.files.default_line_ending == LineEndingPreference::Crlf,
                            ),
                            line_ending_choice(
                                "prefs-eol-lf",
                                "Unix (LF)",
                                LineEndingPreference::Lf,
                                pending.files.default_line_ending == LineEndingPreference::Lf,
                            ),
                            line_ending_choice(
                                "prefs-eol-cr",
                                "classic Mac (CR)",
                                LineEndingPreference::Cr,
                                pending.files.default_line_ending == LineEndingPreference::Cr,
                            ),
                        ])
                        .into_any_element(),
                ]
            }
            Some(DialogKind::DocumentSwitcher) => {
                // The query field leads: typing narrows the ranked rows
                // live; up/down walk them with preview, enter opens.
                let query_field = bordered(
                    Input::new(&self.switcher_query).into_any_element(),
                )
                .into_any_element();
                let rows: Vec<AnyElement> = self
                    .switcher_matches
                    .iter()
                    .take(SWITCHER_ROW_CAP)
                    .enumerate()
                    .map(|(index, row)| {
                        let selected = index == self.switcher_selection;
                        // Matched characters carry the accent color so
                        // the query's footprint is visible in every row.
                        let label = if row.label_hits.is_empty() {
                            StyledText::new(row.label.clone())
                        } else {
                            let highlights = row.label_hits.iter().filter_map(|&hit| {
                                let character = row.label[hit..].chars().next()?;
                                Some((
                                    hit..(hit + character.len_utf8()),
                                    HighlightStyle {
                                        color: Some(cx.theme().accent),
                                        font_weight: Some(FontWeight::MEDIUM),
                                        ..HighlightStyle::default()
                                    },
                                ))
                            }).collect::<Vec<_>>();
                            StyledText::new(row.label.clone()).with_highlights(highlights)
                        };
                        let marker = if selected { "▸ " } else { "  " };
                        let detail = if row.detail.is_empty() || row.detail == row.label {
                            String::new()
                        } else {
                            format!(" — {}", row.detail)
                        };
                        let row_element = div()
                            .id(SharedString::from(format!("switcher-{index}")))
                            .px_2()
                            .py_1()
                            .text_size(px(13.))
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .child(div().flex().items_baseline().gap_1()
                                .child(marker)
                                .child(label)
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(detail),
                                ));
                        let row_element = if selected {
                            row_element.font_weight(FontWeight::MEDIUM)
                        } else {
                            row_element
                        };
                        row_element
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.switcher_selection = index;
                                if let Some(SwitcherTarget::Tab(tab)) =
                                    this.switcher_matches.get(index).map(|row| row.target.clone())
                                {
                                    this.preview_tab(tab, window, cx);
                                }
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect();
                let empty = self.switcher_matches.is_empty();
                vec![
                    query_field,
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(12.)).child("Open documents and recent files"))
                        .child(if empty {
                            div()
                                .px_2()
                                .py_1()
                                .text_size(px(13.))
                                .text_color(cx.theme().muted_foreground)
                                .child("No matching documents")
                                .into_any_element()
                        } else {
                            div()
                                .id("switcher-list")
                                .max_h(px(320.))
                                .overflow_y_scroll()
                                .children(rows)
                                .into_any_element()
                        })
                        .into_any_element(),
                ]
            }
            Some(DialogKind::RunMacroDialog) => {
                let entries = self.run_macro_entries();
                let selected = self
                    .run_macro_selection
                    .min(entries.len().saturating_sub(1));
                let rows: Vec<AnyElement> = entries
                    .iter()
                    .enumerate()
                    .map(|(index, (label, _))| {
                        let chosen = index == selected;
                        let row = div()
                            .id(SharedString::from(format!("run-macro-{index}")))
                            .px_2()
                            .py_1()
                            .text_size(px(13.))
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .child(if chosen {
                                format!("▸ {label}")
                            } else {
                                format!("  {label}")
                            });
                        let row = if chosen {
                            row.font_weight(FontWeight::MEDIUM)
                        } else {
                            row
                        };
                        row.on_click(cx.listener(move |this, _, _, cx| {
                            this.run_macro_selection = index;
                            cx.notify();
                        }))
                        .into_any_element()
                    })
                    .collect();

                let mut fields = vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(12.)).child("Macro to run"))
                        .child(
                            div()
                                .id("run-macro-list")
                                .max_h(px(220.))
                                .overflow_y_scroll()
                                .children(rows),
                        )
                        .into_any_element(),
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_4()
                        .child(
                            Checkbox::new("run-macro-times")
                                .label("Run multiple times")
                                .checked(!self.run_macro_until_eof)
                                .on_click(cx.listener(|this, picked: &bool, _, cx| {
                                    // The two choices are exclusive, like a
                                    // radio group.
                                    if *picked {
                                        this.run_macro_until_eof = false;
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            Checkbox::new("run-macro-eof")
                                .label("Run until end of file")
                                .checked(self.run_macro_until_eof)
                                .on_click(cx.listener(|this, picked: &bool, _, cx| {
                                    if *picked {
                                        this.run_macro_until_eof = true;
                                        cx.notify();
                                    }
                                })),
                        )
                        .into_any_element(),
                ];
                if !self.run_macro_until_eof {
                    fields.push(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_size(px(12.)).child("Times"))
                            .child(bordered(
                                Input::new(&self.run_macro_times_input).into_any_element(),
                            ))
                            .into_any_element(),
                    );
                }
                fields
            }
            Some(DialogKind::SaveMacroDialog) => vec![bordered(
                Input::new(&self.save_macro_name_input).into_any_element(),
            )],
            Some(DialogKind::Run) => {
                vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(12.)).child("The Program to Run"))
                        .child(bordered(
                            Input::new(&self.run_command_input).into_any_element(),
                        ))
                        .into_any_element(),
                    div()
                        .text_size(px(11.))
                        .opacity(0.7)
                        .child(
                            "Variables: $(FULL_CURRENT_PATH) $(CURRENT_DIRECTORY) $(FILE_NAME) \
                             $(NAME_PART) $(EXT_PART) $(CURRENT_WORD) $(NPP_DIRECTORY) \
                             $(CURRENT_LINE) $(CURRENT_COLUMN) $(CURRENT_LINESTR)",
                        )
                        .into_any_element(),
                    div()
                        .child(Button::new("run-save").label("Save…").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.switch_to_save_run_command(window, cx);
                            },
                        )))
                        .into_any_element(),
                ]
            }
            Some(DialogKind::SaveRunCommand) => {
                let command = self.run_command_input.read(cx).value().trim().to_string();
                vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(12.)).child("Command name"))
                        .child(bordered(
                            Input::new(&self.run_command_name_input).into_any_element(),
                        ))
                        .into_any_element(),
                    div()
                        .text_size(px(12.))
                        .opacity(0.7)
                        .child(format!("Command: {command}"))
                        .into_any_element(),
                ]
            }
            Some(DialogKind::ClipboardHistory) => {
                // The ring, newest first: a row click pastes like the
                // reference panel's double-click, and Clear History has
                // its own button under the list.
                let rows = uniform_list(
                    "clipboard-history-rows",
                    self.clipboard_history.entries().len(),
                    cx.processor(
                        move |shell: &mut AppShell,
                              range: Range<usize>,
                              _window: &mut Window,
                              cx: &mut Context<Self>| {
                            range
                                .map(|index| {
                                    let preview = shell
                                        .clipboard_history
                                        .entry(index)
                                        .map(clipboard_preview)
                                        .unwrap_or_default();
                                    let weak = cx.entity().downgrade();
                                    div()
                                        .id(format!("clipboard-history-row-{index}"))
                                        .h(px(22.))
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_size(px(11.))
                                        .pl_2()
                                        .hover(|style| style.bg(cx.theme().accent))
                                        .on_click(
                                            move |_: &ClickEvent,
                                                  window: &mut Window,
                                                  app: &mut App| {
                                                weak.update(app, |shell, cx| {
                                                    shell.paste_clipboard_entry(
                                                        index, window, cx,
                                                    );
                                                })
                                                .ok();
                                            },
                                        )
                                        .child(
                                            div()
                                                .w(px(28.))
                                                .opacity(0.7)
                                                .child(index.to_string()),
                                        )
                                        .child(preview)
                                })
                                .collect::<Vec<_>>()
                        },
                    ),
                )
                .h(px(360.))
                .w_full();
                let empty = self.clipboard_history.entries().is_empty();
                let header = if empty {
                    "The clipboard history is empty; text copied anywhere on the \
                     system appears here."
                        .to_string()
                } else {
                    format!(
                        "{} entr{} in the history (newest first)",
                        self.clipboard_history.entries().len(),
                        if self.clipboard_history.entries().len() == 1 {
                            "y"
                        } else {
                            "ies"
                        }
                    )
                };
                vec![
                    div()
                        .text_size(px(12.))
                        .opacity(0.7)
                        .child(header)
                        .into_any_element(),
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(rows)
                        .into_any_element(),
                    div()
                        .flex()
                        .justify_end()
                        .child(
                            Button::new("clipboard-history-clear")
                                .label("Clear History")
                                .on_click(cx.listener(|this, _, _window, cx| {
                                    this.clear_clipboard_history(cx);
                                })),
                        )
                        .into_any_element(),
                ]
            }
            Some(DialogKind::CharacterPanel) => {
                // The 256-row grid: each row inserts its byte on click,
                // decoded through the active document's code page like the
                // reference panel, and the rows re-render every frame so an
                // encoding change while the dialog is open shows through.
                let rows = uniform_list(
                    "character-panel-rows",
                    256,
                    cx.processor(
                        move |shell: &mut AppShell,
                              range: Range<usize>,
                              _window: &mut Window,
                              cx: &mut Context<Self>| {
                            let encoding = shell.active_encoding();
                            range
                                .map(|index| {
                                    let byte = index as u8;
                                    let name_or_char = char_panel::ascii_name(byte)
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| char_panel::byte_char(encoding, byte));
                                    let html_name = char_panel::html_name(byte);
                                    let html_number = char_panel::html_number(byte);
                                    let html_hex = char_panel::html_hex_number(byte);
                                    let weak = cx.entity().downgrade();
                                    let insert = move |_: &ClickEvent,
                                                       window: &mut Window,
                                                       app: &mut App| {
                                        weak.update(app, |shell, cx| {
                                            shell.insert_character(byte, window, cx);
                                        })
                                        .ok();
                                    };
                                    div()
                                        .id(format!("character-row-{index}"))
                                        .h(px(22.))
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_size(px(11.))
                                        .pl_2()
                                        .hover(|style| style.bg(cx.theme().accent))
                                        .on_click(insert)
                                        .child(div().w(px(30.)).child(index.to_string()))
                                        .child(div().w(px(36.)).child(format!("{byte:02X}")))
                                        .child(div().w(px(46.)).child(name_or_char))
                                        .child(div().w(px(110.)).child(html_name.unwrap_or("")))
                                        .child(
                                            div().w(px(70.)).child(html_number.unwrap_or_default()),
                                        )
                                        .child(div().w(px(70.)).child(html_hex.unwrap_or_default()))
                                })
                                .collect::<Vec<_>>()
                        },
                    ),
                )
                .h(px(420.))
                .w_full();
                vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(rows)
                        .into_any_element(),
                ]
            }
            Some(DialogKind::Update) => self.update_dialog_fields(cx),
            Some(DialogKind::WhatIsNew) => self.whats_new_dialog_fields(cx),
            Some(DialogKind::About) => vec![div()
                .flex()
                .flex_col()
                .gap_2()
                .text_size(px(13.))
                .child(div().font_weight(FontWeight::MEDIUM).child(format!(
                    "{APP_NAME} {} ({})",
                    env!("CARGO_PKG_VERSION"),
                    match npp_updater::current_build_identity().kind {
                        npp_updater::BuildKind::Official => "official build",
                        npp_updater::BuildKind::Development => "development build",
                    }
                )))
                .child(div().child("An independent, native Rust text editor."))
                .child(div().child(format!(
                    "Project home: {}",
                    env!("CARGO_PKG_REPOSITORY")
                )))
                .child(div().text_color(cx.theme().muted_foreground).child(
                    "A Rust-native text editor from the notepadrust project; see the repository's README for the feature checklist.",
                ))
                .into_any_element()],
            Some(DialogKind::ShortcutMapper) => {
                // The reference's tabs: Menu commands, Macro commands,
                // User commands — the Scintilla-keys and plugin tabs own
                // engine-internal and plugin bindings this application
                // does not control.
                if let Some(edit) = self.shortcut_edit.clone() {
                    // The ShortcutMapperSubDlg card: the reference's
                    // Ctrl/Alt/Shift checkboxes, the named-key picker, the
                    // live conflict warning, OK and Cancel.
                    let conflict = match edit.chord() {
                        Some(chord) => chord_conflict(
                            chord.as_str(),
                            Some(edit.target),
                            &self.preferences.shortcuts,
                            &self.preferences.automation.macros,
                            &self.preferences.automation.run_commands,
                        ),
                        None => None,
                    };
                    let modifier = |id: &'static str,
                                    label: &'static str,
                                    kind: ModifierKind,
                                    checked: bool|
                     -> AnyElement {
                        Checkbox::new(id)
                            .label(label)
                            .checked(checked)
                            .on_click(cx.listener(move |this, picked: &bool, _, cx| {
                                if *picked {
                                    this.mapper_toggle_modifier(kind, cx);
                                }
                            }))
                            .into_any_element()
                    };
                    let keys: Vec<AnyElement> = NAMED_KEYS
                        .iter()
                        .map(|(name, segment)| {
                            let selected = *segment == edit.key;
                            let picked = segment.to_string();
                            div()
                                .id(format!("edit-key-{name}"))
                                .px_2()
                                .py_1()
                                .text_size(px(12.))
                                .rounded_md()
                                .bg(if selected {
                                    cx.theme().accent
                                } else {
                                    cx.theme().button_secondary
                                })
                                .hover(|style| style.opacity(0.8))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.mapper_pick_key(picked.clone(), cx);
                                }))
                                .child(*name)
                                .into_any_element()
                        })
                        .collect();
                    let name_row = div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.))
                                .child(if edit.name_editable {
                                    "Name".to_string()
                                } else {
                                    format!("Name: {}", self.mapper_row_name(edit.target))
                                }),
                        );
                    let name_row = if edit.name_editable {
                        name_row.child(bordered(
                            Input::new(&self.shortcut_name_input).into_any_element(),
                        ))
                    } else {
                        name_row
                    };
                    vec![
                        name_row.into_any_element(),
                        div()
                            .flex()
                            .gap_4()
                            .children(vec![
                                modifier("edit-ctrl", "Ctrl", ModifierKind::Ctrl, edit.ctrl),
                                modifier("edit-alt", "Alt", ModifierKind::Alt, edit.alt),
                                modifier(
                                    "edit-shift",
                                    "Shift",
                                    ModifierKind::Shift,
                                    edit.shift,
                                ),
                            ])
                            .into_any_element(),
                        div()
                            .id("edit-key-grid")
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .max_h(px(140.))
                            .overflow_y_scroll()
                            .children(keys)
                            .into_any_element(),
                        div()
                            .text_size(px(12.))
                            .child(match (&conflict, edit.chord()) {
                                // The reference's two status lines: the
                                // conflict warning and the disabled-
                                // accelerator notice.
                                (Some(owner), Some(_)) => format!("CONFLICT FOUND! ({owner})"),
                                (None, None) => {
                                    "This will remove shortcut from this command".to_string()
                                }
                                _ => String::new(),
                            })
                            .into_any_element(),
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("edit-ok")
                                    .label("OK")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.mapper_apply_edit(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("edit-cancel")
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.mapper_cancel_edit(cx);
                                    })),
                            )
                            .into_any_element(),
                    ]
                } else {
                    let shortcuts = &self.preferences.shortcuts;
                    let tabs: Vec<AnyElement> = [
                        MapperTab::Menu,
                        MapperTab::Macros,
                        MapperTab::UserCommands,
                    ]
                    .iter()
                    .map(|tab| {
                        let active = *tab == self.mapper_tab;
                        div()
                            .id(format!("mapper-tab-{:?}", tab))
                            .px_3()
                            .py_1()
                            .text_size(px(12.))
                            .rounded_md()
                            .bg(if active {
                                cx.theme().accent
                            } else {
                                cx.theme().button_secondary
                            })
                            .hover(|style| style.opacity(0.8))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mapper_select_tab(*tab, cx);
                            }))
                            .child(tab.label())
                            .into_any_element()
                    })
                    .collect();
                    let row = |id: String,
                               row: MapperRow,
                               label: String,
                               chord: Option<String>|
                     -> AnyElement {
                        let selected = self.mapper_selection == Some(row);
                        div()
                            .id(id)
                            .flex()
                            .justify_between()
                            .gap_4()
                            .px_2()
                            .py_1()
                            .text_size(px(13.))
                            .bg(if selected {
                                cx.theme().accent
                            } else {
                                // Transparent keeps the rows invisible on
                                // the panel background like the old rows.
                                gpui::transparent_black()
                            })
                            .hover(|style| style.opacity(0.8))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mapper_select_row(row, cx);
                            }))
                            .child(label)
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(
                                        chord
                                            .as_deref()
                                            .map(pretty_binding)
                                            .unwrap_or_default(),
                                    ),
                            )
                            .into_any_element()
                    };
                    let rows: Vec<AnyElement> = match self.mapper_tab {
                        MapperTab::Menu => filtered_shortcut_rows(
                            self.shortcut_filter_input.read(cx).value().as_ref(),
                        )
                        .into_iter()
                        .map(|(index, entry)| {
                            let chord = effective_chord(entry, shortcuts);
                            row(
                                format!("sm-row-{index}"),
                                MapperRow {
                                    tab: MapperTab::Menu,
                                    index,
                                },
                                entry.label.to_string(),
                                chord,
                            )
                        })
                        .collect(),
                        MapperTab::Macros => self
                            .preferences
                            .automation
                            .macros
                            .iter()
                            .enumerate()
                            .map(|(index, entry)| {
                                row(
                                    format!("sm-macro-{index}"),
                                    MapperRow {
                                        tab: MapperTab::Macros,
                                        index,
                                    },
                                    entry.name.clone(),
                                    entry.shortcut.clone().filter(|c| !c.is_empty()),
                                )
                            })
                            .collect(),
                        MapperTab::UserCommands => self
                            .preferences
                            .automation
                            .run_commands
                            .iter()
                            .enumerate()
                            .map(|(index, entry)| {
                                row(
                                    format!("sm-user-{index}"),
                                    MapperRow {
                                        tab: MapperTab::UserCommands,
                                        index,
                                    },
                                    entry.name.clone(),
                                    entry.shortcut.clone().filter(|c| !c.is_empty()),
                                )
                            })
                            .collect(),
                    };
                    let has_selection = self.mapper_selection.is_some();
                    vec![
                        div().flex().gap_1().children(tabs).into_any_element(),
                        bordered(Input::new(&self.shortcut_filter_input).into_any_element()),
                        div()
                            .id("shortcut-list")
                            .max_h(px(360.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(rows)
                            .into_any_element(),
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("sm-modify")
                                    .label("Modify")
                                    .disabled(!has_selection)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.mapper_start_modify(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("sm-clear")
                                    .label("Clear")
                                    .disabled(!has_selection)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.mapper_clear_row(cx);
                                    })),
                            )
                            .into_any_element(),
                    ]
                }
            }
            Some(DialogKind::ExportSettings | DialogKind::ImportSettings) => {
                let hint = match self.dialog {
                    Some(DialogKind::ExportSettings) => {
                        "Write the current settings to this settings file."
                    }
                    _ => "Read the settings from this file, validate them, and apply them.",
                };
                vec![
                    div().text_size(px(12.)).child(hint).into_any_element(),
                    bordered(self.dialog_input().into_any_element()),
                ]
            }
            _ => vec![bordered(self.dialog_input().into_any_element())],
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The plugin bridge's drain: queued host operations (plugin
        // edits, selections) land here when they were raised outside
        // a menu command — the render runs with a context, the
        // window procedures do not.
        self.drain_plugin_bridge(_window, cx);
        // The chrome Post-it mode hides, collected once: the menu bar and
        // tab strip above the editor, the side panels around it, and the
        // status bar plus results docks below it. Every collection is
        // empty while Post-it mode is on, so the editor is all that is
        // left.
        struct Chrome {
            top: Vec<AnyElement>,
            side_panels: Vec<AnyElement>,
            bottom: Vec<AnyElement>,
        }
        let chrome = if self.post_it {
            Chrome {
                top: Vec::new(),
                side_panels: Vec::new(),
                bottom: Vec::new(),
            }
        } else {
            let mut side_panels = Vec::new();
            // The activity rail leads the middle row: the panel
            // switcher lives leftmost, exactly like the reference.
            side_panels.push(self.activity_rail(cx).into_any_element());
            side_panels.extend(self.sidebar(cx));
            side_panels.extend(self.function_list_panel(cx));
            let mut bottom = vec![self.status_bar(cx).into_any_element()];
            bottom.extend(self.find_results_panel(cx));
            bottom.extend(self.document_find_results_panel(cx));
            bottom.extend(self.replace_results_panel(cx));
            // The Git dock: the selected file's diff with its per-hunk
            // actions, then the clone progress card while one runs.
            bottom.extend(self.git_diff_panel(cx));
            bottom.extend(self.git_clone_panel(cx));
            Chrome {
                top: vec![
                    self.menu_bar().into_any_element(),
                    self.toolbar(cx).into_any_element(),
                    self.tab_strip(cx).into_any_element(),
                ],
                side_panels,
                bottom,
            }
        };
        // The Function List panel re-parses when the active tab moves
        // (switch, cycle, close — every path that changes `active` lands
        // here once); content edits wait for the panel's Refresh button,
        // the reference's reload model.
        if self.function_list_visible && self.function_list_tab != self.active {
            self.refresh_function_list(cx);
        }
        div()
            .key_context("Main")
            .on_action(cx.listener(|this, _: &NewFile, window, cx| this.new_file(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenFile, window, cx| this.open_via_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ReloadFile, window, cx| this.reload_file(window, cx)))
            .on_action(cx.listener(|this, action: &GenerateHash, window, cx| {
                this.open_hash_dialog(action.tool, window, cx)
            }))
            .on_action(cx.listener(|this, action: &HashSelection, window, cx| {
                this.run_tool(action.tool, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolUrlEncode, window, cx| {
                this.run_tool(ToolOperation::UrlEncode, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolUrlDecode, window, cx| {
                this.run_tool(ToolOperation::UrlDecode, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolBase64Encode, window, cx| {
                this.run_tool(ToolOperation::Base64Encode, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolBase64Decode, window, cx| {
                this.run_tool(ToolOperation::Base64Decode, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolAsciiToHex, window, cx| {
                this.run_tool(ToolOperation::AsciiToHex, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolHexToAscii, window, cx| {
                this.run_tool(ToolOperation::HexToAscii, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolIpv4ToHex, window, cx| {
                this.run_tool(ToolOperation::Ipv4ToHex, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolIpv4ToDec, window, cx| {
                this.run_tool(ToolOperation::Ipv4ToDec, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolDecToIpv4, window, cx| {
                this.run_tool(ToolOperation::DecToIpv4, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolHexToIpv4, window, cx| {
                this.run_tool(ToolOperation::HexToIpv4, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolIpv6Expand, window, cx| {
                this.run_tool(ToolOperation::Ipv6Expand, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolIpv6Compress, window, cx| {
                this.run_tool(ToolOperation::Ipv6Compress, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolIpv6ToHex, window, cx| {
                this.run_tool(ToolOperation::Ipv6ToHex, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolHexToIpv6, window, cx| {
                this.run_tool(ToolOperation::HexToIpv6, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolHexColorToRgb, window, cx| {
                this.run_tool(ToolOperation::HexColorToRgb, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolRgbColorToHex, window, cx| {
                this.run_tool(ToolOperation::RgbColorToHex, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolRgbColorToHsl, window, cx| {
                this.run_tool(ToolOperation::RgbColorToHsl, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToolHslColorToRgb, window, cx| {
                this.run_tool(ToolOperation::HslColorToRgb, window, cx)
            }))
            .on_action(cx.listener(|this, _: &IncreaseLineIndent, window, cx| {
                this.run_indent(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &DecreaseLineIndent, window, cx| {
                this.run_indent(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &TabToSpace, window, cx| {
                this.run_tab_conversion(false, true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SpaceToTabAll, window, cx| {
                this.run_tab_conversion(false, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SpaceToTabLeading, window, cx| {
                this.run_tab_conversion(true, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleLineComment, window, cx| {
                this.run_comment_toggle(window, cx)
            }))
            .on_action(cx.listener(|this, _: &StreamComment, window, cx| {
                this.run_stream_comment(window, cx)
            }))
            .on_action(cx.listener(|this, _: &StreamUncomment, window, cx| {
                this.run_stream_uncomment(window, cx)
            }))
            .on_action(cx.listener(|this, action: &SetLanguage, _, cx| {
                this.set_language(action.language, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenColumnEditor, window, cx| {
                this.open_column_editor(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleMacroRecording, window, cx| {
                this.toggle_macro_recording(window, cx)
            }))
            .on_action(cx.listener(|this, _: &PlaybackRecordedMacro, window, cx| {
                this.playback_recorded_macro(window, cx)
            }))
            .on_action(cx.listener(|this, _: &RunAMacroDialog, window, cx| {
                this.open_run_macro_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &SaveCurrentMacroDialog, window, cx| {
                this.open_save_macro_dialog(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ClearRecordedMacros, _, cx| this.clear_recorded_macros(cx)),
            )
            .on_action(
                cx.listener(|this, action: &PlaybackNamedMacro, window, cx| {
                    this.playback_named_macro(&action.name, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &OpenRunDialog, window, cx| this.open_run_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, action: &ExecuteRunCommand, window, cx| {
                this.execute_named_run_command(&action.name, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ClearRunCommands, _, cx| this.clear_run_commands(cx)))
            .on_action(cx.listener(|this, _: &SaveSession, window, cx| {
                this.open_save_session_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &LoadSession, window, cx| {
                this.open_load_session_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &InsertDateTimeShort, window, cx| {
                this.insert_date_time(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &InsertDateTimeLong, window, cx| {
                this.insert_date_time(true, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &InsertDateTimeCustomized, window, cx| {
                    this.insert_custom_date_time(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &InsertFilePath, window, cx| {
                this.insert_document_path(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &InsertFileName, window, cx| {
                this.insert_document_path(true, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CopyFullPathToClipboard, window, cx| {
                    this.copy_document_path(ClipboardCopyKind::FullPath, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &CopyFileNameToClipboard, window, cx| {
                    this.copy_document_path(ClipboardCopyKind::FileName, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &CopyDirPathToClipboard, window, cx| {
                this.copy_document_path(ClipboardCopyKind::DirPath, window, cx)
            }))
            .on_action(cx.listener(|this, _: &GoToMatchingBrace, _, cx| {
                this.go_to_matching_brace(false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectMatchingBraces, _, cx| {
                this.go_to_matching_brace(true, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CountAll, window, cx| this.open_count_dialog(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MarkAll, window, cx| this.open_mark_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &FindNext, window, cx| this.find_next(window, cx)))
            .on_action(cx.listener(|this, _: &FindAllCurrentDocument, window, cx| {
                this.find_all_current_document(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CutMarkedLines, window, cx| {
                    this.cut_marked_lines(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &CopyMarkedLines, _, cx| this.copy_marked_lines(cx)))
            .on_action(cx.listener(|this, _: &RemoveMarkedLines, window, cx| {
                this.remove_marked_lines(window, cx)
            }))
            .on_action(cx.listener(|this, _: &RemoveUnmarkedLines, window, cx| {
                this.remove_unmarked_lines(window, cx)
            }))
            .on_action(cx.listener(|this, _: &InverseBookmark, _, cx| this.inverse_bookmarks(cx)))
            .on_action(
                cx.listener(|this, _: &FindPrevious, window, cx| this.find_previous(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FindInFiles, window, cx| {
                    this.open_find_in_files(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ReplaceInFiles, window, cx| {
                this.open_replace_in_files(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenDocumentSwitcher, window, cx| {
                this.open_document_switcher(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ClearAllMarks, _, cx| this.clear_marks(cx)))
            .on_action(
                cx.listener(|this, _: &StyleAllOccurrences, _, cx| this.style_all_occurrences(cx)),
            )
            .on_action(cx.listener(|this, _: &RemoveStyledOccurrences, _, cx| {
                this.remove_styled_occurrences(cx)
            }))
            .on_action(cx.listener(|this, _: &HighlightOccurrences, _, cx| {
                this.toggle_highlight_occurrences(cx)
            }))
            .on_action(cx.listener(|this, action: &MultiSelectAll, _, cx| {
                this.multi_select_all(action.case_sensitive, action.whole_word, cx)
            }))
            .on_action(cx.listener(|this, action: &MultiSelectNext, _, cx| {
                this.multi_select_next(action.case_sensitive, action.whole_word, cx)
            }))
            .on_action(cx.listener(|this, _: &MultiSelectUndo, _, cx| this.multi_select_undo(cx)))
            .on_action(cx.listener(|this, _: &MultiSelectSkip, _, cx| this.multi_select_skip(cx)))
            .on_action(cx.listener(|this, _: &ToggleBookmark, _, cx| this.toggle_bookmark(cx)))
            .on_action(cx.listener(|this, _: &NextBookmark, window, cx| {
                this.jump_bookmark(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PreviousBookmark, window, cx| {
                this.jump_bookmark(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ClearBookmarks, _, cx| this.clear_bookmarks(cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, window, cx| this.save_as(window, cx)))
            .on_action(
                cx.listener(|this, _: &SaveCopyAs, window, cx| this.save_copy_as(window, cx)),
            )
            .on_action(cx.listener(|this, _: &CloseFile, window, cx| this.close_file(window, cx)))
            .on_action(cx.listener(|this, _: &SaveAll, window, cx| this.save_all(window, cx)))
            .on_action(cx.listener(|this, _: &CloseAll, window, cx| this.close_all(window, cx)))
            .on_action(cx.listener(|this, _: &CloseAllButThis, window, cx| {
                this.close_all_but_this(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousTab, window, cx| this.cycle_tab(false, window, cx)),
            )
            .on_action(cx.listener(|this, _: &RestoreClosedFile, window, cx| {
                this.restore_recent_closed_file(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenAllRecentFiles, window, cx| {
                this.open_all_recent_files(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &EmptyRecentFilesList, _, cx| {
                    this.empty_recent_files_list(cx)
                }),
            )
            .on_action(cx.listener(|this, _: &OpenWorkspaceFolder, window, cx| {
                this.open_workspace_root_prompt(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CloseWorkspace, window, cx| {
                    this.close_workspace(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleWorkspacePanel, _window, cx| {
                this.toggle_workspace_panel(cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleFunctionList, _window, cx| {
                this.toggle_function_list(cx)
            }))
            .on_action(cx.listener(|this, _: &OpenCharacterPanel, _window, cx| {
                this.dialog = Some(DialogKind::CharacterPanel);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenClipboardHistory, _window, cx| {
                this.dialog = Some(DialogKind::ClipboardHistory);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenContainingFolder, window, cx| {
                this.open_containing_folder(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowSummary, window, cx| this.show_summary(window, cx)),
            )
            .on_action(cx.listener(|this, _: &RenameFile, window, cx| this.rename_file(window, cx)))
            .on_action(
                cx.listener(|this, action: &ReopenWithEncoding, window, cx| {
                    this.reopen_with_encoding(action.choice, window, cx)
                }),
            )
            .on_action(cx.listener(|this, action: &ConvertToEncoding, _, cx| {
                this.convert_to_encoding(action.choice, cx)
            }))
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.handle_quit(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleLineNumbers, window, cx| {
                this.toggle_line_numbers(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleWordWrap, window, cx| {
                    this.toggle_word_wrap(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.zoom_in(window, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| this.zoom_out(window, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom_reset(window, cx)))
            .on_action(
                cx.listener(|this, _: &GoToLine, window, cx| this.open_goto_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleShowWhitespace, window, cx| {
                this.toggle_show_whitespace(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleIndentGuides, window, cx| {
                this.toggle_indent_guides(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleDarkMode, _, cx| this.toggle_dark_mode(cx)))
            .on_action(
                cx.listener(|this, _: &ToggleDocumentMap, _, cx| this.toggle_document_map(cx)),
            )
            .on_action(cx.listener(|this, _: &CloneToOtherView, window, cx| {
                this.toggle_split_view(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.sidebar_visible = !this.sidebar_visible;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SidebarExplorer, _, cx| {
                this.show_sidebar_panel(SidebarPanel::Explorer, cx);
            }))
            .on_action(cx.listener(|this, _: &SidebarDocuments, _, cx| {
                this.show_sidebar_panel(SidebarPanel::Documents, cx);
            }))
            .on_action(cx.listener(|this, _: &SidebarBookmarks, _, cx| {
                this.show_sidebar_panel(SidebarPanel::Bookmarks, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenThemeGallery, window, cx| {
                this.open_theme_gallery(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleFullScreen, window, cx| {
                this.toggle_full_screen(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleGitPanel, window, cx| {
                    this.toggle_git_panel(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &GitRefresh, _, cx| this.schedule_git_refresh(cx)))
            .on_action(cx.listener(|this, _: &GitStageActiveFile, window, cx| {
                this.git_stage_active_file(window, cx)
            }))
            .on_action(cx.listener(|this, _: &GitUnstageActiveFile, window, cx| {
                this.git_unstage_active_file(window, cx)
            }))
            .on_action(cx.listener(|this, _: &GitCommitDialog, _, cx| {
                this.dialog = Some(DialogKind::GitCommit);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GitCloneDialog, _, cx| {
                this.dialog = Some(DialogKind::GitClone);
                cx.notify();
            }))
            .on_action(
                cx.listener(|this, _: &GitStageAll, window, cx| this.git_stage_all(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &GitUnstageAll, window, cx| this.git_unstage_all(window, cx)),
            )
            .on_action(cx.listener(|this, _: &TogglePostIt, _, cx| this.toggle_post_it(cx)))
            .on_action(cx.listener(|this, _: &WordCompletion, window, cx| {
                // The command path never auto-inserts: Ctrl+Space
                // always shows the list, like IDM_EDIT_AUTOCOMPLETE.
                this.show_word_completion(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CompletionUp, _, cx| this.completion_move(false, cx)))
            .on_action(
                cx.listener(|this, _: &CompletionDown, _, cx| this.completion_move(true, cx)),
            )
            .on_action(cx.listener(|this, _: &CompletionConfirm, window, cx| {
                this.completion_confirm(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CompletionTabInsert, window, cx| {
                this.completion_confirm(true, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CompletionCancel, _, cx| this.close_word_completion(cx)),
            )
            // The document switcher's keys, handled while its query field
            // has focus: up/down walk the ranked rows with live preview,
            // enter opens the selection, escape returns to the origin tab.
            .on_action(cx.listener(|this, _: &SwitcherUp, window, cx| {
                if this.dialog == Some(DialogKind::DocumentSwitcher) {
                    this.switcher_move(-1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SwitcherDown, window, cx| {
                if this.dialog == Some(DialogKind::DocumentSwitcher) {
                    this.switcher_move(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SwitcherConfirm, window, cx| {
                if this.dialog == Some(DialogKind::DocumentSwitcher) {
                    this.switcher_confirm(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SwitcherCancel, window, cx| {
                if this.dialog == Some(DialogKind::DocumentSwitcher) {
                    this.close_document_switcher(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenAboutDialog, window, cx| {
                this.open_about_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenProjectHome, window, cx| {
                this.open_project_home(window, cx)
            }))
            .on_action(cx.listener(|this, _: &CheckForUpdates, window, cx| {
                this.start_manual_update_check(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenWhatsNew, window, cx| {
                this.open_whats_new_dialog(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ExportSettings, window, cx| {
                this.start_export_settings(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenShortcutMapper, window, cx| {
                this.start_shortcut_mapper(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ImportSettings, window, cx| {
                this.start_import_settings(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenPreferences, window, cx| {
                this.open_preferences(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleReadOnly, _, cx| this.toggle_read_only(cx)))
            .on_action(cx.listener(|this, _: &FoldAll, _, cx| {
                this.editor().update(cx, |state, cx| state.fold_all(cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &UnfoldAll, _, cx| {
                this.editor().update(cx, |state, cx| state.unfold_all(cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &FoldAtLevel, _, cx| {
                let level = action.level;
                this.editor()
                    .update(cx, |state, cx| state.fold_at_level(level, cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Uppercase, window, cx| {
                this.run_case_operation(CaseKind::Upper, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Lowercase, window, cx| {
                this.run_case_operation(CaseKind::Lower, window, cx)
            }))
            .on_action(cx.listener(|this, _: &TitleCase, window, cx| {
                this.run_case_operation(CaseKind::Title { blend: false }, window, cx)
            }))
            .on_action(cx.listener(|this, _: &TitleCaseBlend, window, cx| {
                this.run_case_operation(CaseKind::Title { blend: true }, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SentenceCase, window, cx| {
                this.run_case_operation(CaseKind::Sentence { blend: false }, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SentenceCaseBlend, window, cx| {
                this.run_case_operation(CaseKind::Sentence { blend: true }, window, cx)
            }))
            .on_action(cx.listener(|this, _: &InvertCase, window, cx| {
                this.run_case_operation(CaseKind::Invert, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RandomCase, window, cx| {
                this.run_case_operation(CaseKind::Random, window, cx)
            }))
            .on_action(cx.listener(|this, _: &DuplicateLine, window, cx| {
                this.run_line_operation(LineOperation::Duplicate, window, cx)
            }))
            .on_action(cx.listener(|this, _: &DeleteCurrentLine, window, cx| {
                this.run_line_operation(LineOperation::Delete, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveLinesUp, window, cx| {
                this.run_line_operation(LineOperation::MoveUp, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveLinesDown, window, cx| {
                this.run_line_operation(LineOperation::MoveDown, window, cx)
            }))
            .on_action(cx.listener(|this, _: &JoinLines, window, cx| {
                this.run_line_operation(LineOperation::Join, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SplitLines, window, cx| this.open_split_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &InsertBlankLineAbove, window, cx| {
                this.run_line_operation(LineOperation::InsertBlankAbove, window, cx)
            }))
            .on_action(cx.listener(|this, _: &InsertBlankLineBelow, window, cx| {
                this.run_line_operation(LineOperation::InsertBlankBelow, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SortLinesAscending, window, cx| {
                this.run_sort(SortOptions::default(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &SortLinesDescending, window, cx| {
                this.run_sort(
                    SortOptions {
                        order: SortOrder::Descending,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(
                |this, _: &SortLexicographicCaseInsensitiveAscending, window, cx| {
                    this.run_sort(
                        SortOptions {
                            case_insensitive: true,
                            ..SortOptions::default()
                        },
                        window,
                        cx,
                    )
                },
            ))
            .on_action(cx.listener(
                |this, _: &SortLexicographicCaseInsensitiveDescending, window, cx| {
                    this.run_sort(
                        SortOptions {
                            order: SortOrder::Descending,
                            case_insensitive: true,
                            ..SortOptions::default()
                        },
                        window,
                        cx,
                    )
                },
            ))
            .on_action(cx.listener(|this, _: &SortIntegerAscending, window, cx| {
                this.run_sort(
                    SortOptions {
                        mode: SortMode::Integer,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &SortIntegerDescending, window, cx| {
                this.run_sort(
                    SortOptions {
                        order: SortOrder::Descending,
                        mode: SortMode::Integer,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &SortByLengthAscending, window, cx| {
                this.run_sort(
                    SortOptions {
                        mode: SortMode::ByLength,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &SortByLengthDescending, window, cx| {
                this.run_sort(
                    SortOptions {
                        order: SortOrder::Descending,
                        mode: SortMode::ByLength,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(
                cx.listener(|this, _: &SortDecimalDotAscending, window, cx| {
                    this.run_decimal_sort(SortOrder::Ascending, DecimalSeparator::Dot, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SortDecimalDotDescending, window, cx| {
                    this.run_decimal_sort(SortOrder::Descending, DecimalSeparator::Dot, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SortDecimalCommaAscending, window, cx| {
                    this.run_decimal_sort(SortOrder::Ascending, DecimalSeparator::Comma, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SortDecimalCommaDescending, window, cx| {
                    this.run_decimal_sort(
                        SortOrder::Descending,
                        DecimalSeparator::Comma,
                        window,
                        cx,
                    )
                }),
            )
            .on_action(cx.listener(|this, _: &ReverseLineOrder, window, cx| {
                this.run_sort(
                    SortOptions {
                        mode: SortMode::Reverse,
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &ShuffleLines, window, cx| {
                this.run_sort(
                    SortOptions {
                        mode: SortMode::Random,
                        seed: random_seed(),
                        ..SortOptions::default()
                    },
                    window,
                    cx,
                )
            }))
            .on_action(cx.listener(|this, _: &RemoveDuplicateLines, window, cx| {
                this.run_remove_duplicates(false, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &RemoveConsecutiveDuplicateLines, window, cx| {
                    this.run_remove_duplicates(true, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &TrimTrailingWhitespace, window, cx| {
                this.run_text_operation(TextOperation::TrimTrailingWhitespace, window, cx)
            }))
            .on_action(cx.listener(|this, _: &TrimLeadingWhitespace, window, cx| {
                this.run_text_operation(TextOperation::TrimLeadingWhitespace, window, cx)
            }))
            .on_action(cx.listener(|this, _: &TrimAllWhitespace, window, cx| {
                this.run_text_operation(TextOperation::TrimAllWhitespace, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RemoveEmptyLines, window, cx| {
                this.run_text_operation(TextOperation::RemoveEmptyLines, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RemoveBlankLines, window, cx| {
                this.run_text_operation(TextOperation::RemoveBlankLines, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CollapseBlankLines, window, cx| {
                this.run_text_operation(TextOperation::CollapseBlankLines, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ConvertEolToLf, window, cx| {
                this.run_text_operation(TextOperation::ConvertEndings(LineEnding::Lf), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ConvertEolToCrlf, window, cx| {
                this.run_text_operation(TextOperation::ConvertEndings(LineEnding::Crlf), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ConvertEolToCr, window, cx| {
                this.run_text_operation(TextOperation::ConvertEndings(LineEnding::Cr), window, cx)
            }))
            .on_action(cx.listener(|this, action: &OpenRecentFile, window, cx| {
                this.open_recent(action.path.clone(), window, cx)
            }))
            // A Plugins-menu entry runs the bridge command with the
            // same id the WM_COMMAND router in the window sinks
            // recognizes, so both traffic sources agree.
            .on_action(cx.listener(|this, action: &RunPluginCommand, window, cx| {
                if let Some(bridge) = this.plugin_bridge.as_mut() {
                    bridge.run_command(action.cmd_id);
                }
                // The plugin's command may have queued edits and
                // selections through the window procedures (no
                // GPUI context there); apply them now, while one
                // exists — same stack, after the plugin returned.
                this.drain_plugin_bridge(window, cx);
            }))
            // Files dragged from the platform file manager open in their
            // own tabs. Directories are skipped: the editor cannot host a
            // folder, and Folder as Workspace is a separate panel.
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                for path in paths.paths() {
                    if std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
                        this.open_path(path.clone(), window, cx);
                    }
                }
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().child(self.title_bar_content(cx)))
            // Post-it mode hides every piece of chrome except the editor
            // and the dialogs; the hidden pieces come back unchanged when
            // the mode clears.
            .children(chrome.top)
            .child(
                div()
                    .flex_1()
                    .flex_row()
                    .overflow_hidden()
                    .children(chrome.side_panels)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .flex_row()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(Editor::new(self.editor())),
                            )
                            .children(self.split_pane(cx))
                            .children(self.document_map(cx)),
                    ),
            )
            .children(chrome.bottom)
            .children(self.dialog_overlay(cx))
            .children(self.completion_popup(cx))
    }
}

impl AppShell {
    /// The word-completion popup, anchored at the caret like the
    /// reference's auto-completion list: the highlighted candidate row,
    /// up to nine rows visible before the list scrolls, one click
    /// accepts a row, and the list flips above the caret when the caret's
    /// line is too close to the window's bottom.
    fn completion_popup(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let state = self.completion.as_ref()?;
        if state.editor != self.tab().editor.entity_id() || state.candidates.is_empty() {
            return None;
        }
        // The caret geometry from the fresh prepaint: caret bounds, line
        // height, and the editor area's bounds, all in window space.
        let geometry = self.tab().editor.read(cx).prepaint_caret_geometry()?;
        let caret = geometry.cursor_bounds();
        let line_height = geometry.line_height();
        let editor_bottom = geometry.input_bounds().bottom();
        let caret_bottom = f32::from(caret.bottom());
        let caret_top = f32::from(caret.origin.y);
        let editor_bottom = f32::from(editor_bottom);
        let rows = state.candidates.len().min(9);
        let list_height = f32::from(line_height) * rows as f32 + 8.0;
        // Below the caret when it fits, above (flipped) when the list
        // would run past the editor area.
        let top = if caret_bottom + list_height <= editor_bottom {
            caret_bottom + 2.0
        } else {
            (caret_top - list_height - 2.0).max(0.0)
        };
        let rows: Vec<AnyElement> = state
            .candidates
            .iter()
            .enumerate()
            .map(|(index, word)| {
                let highlighted = index == state.selected;
                div()
                    .id(format!("completion-row-{index}"))
                    .flex()
                    .justify_between()
                    .px_2()
                    .py(px(1.0))
                    .text_size(px(13.0))
                    .bg(if highlighted {
                        cx.theme().accent
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|style| style.opacity(0.8))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.accept_completion(index, window, cx);
                    }))
                    .child(word.clone())
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .id("completion-popup")
                .absolute()
                .left(caret.origin.x)
                .top(px(top))
                .w(px(220.0))
                .max_h(px(list_height))
                .overflow_y_scroll()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
                .rounded_md()
                .shadow_md()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element(),
        )
    }

    /// The document tab strip between the menu bar and the editor.
    ///
    /// Every tab owns one editor state, so switching tabs only swaps which
    /// editor entity the editor area renders; buffers, undo stacks, marks,
    /// and scroll positions survive the switch untouched.
    ///
    /// Each tab carries its own close action (with the same unsaved-changes
    /// confirmation the File menu's Close runs), a colored dot when the
    /// document has unsaved changes, a right-click menu acting on the tab
    /// under the pointer, drag reordering, and an overflow menu once the
    /// documents stop fitting; long names truncate instead of pushing their
    /// neighbors out of reach.
    fn tab_strip(&self, cx: &Context<Self>) -> impl IntoElement {
        let shell = cx.entity();
        let shell_reorder = cx.entity();
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let modified = tab.modified;
                let mut suffix = div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(TAB_SUFFIX_GAP));
                if modified {
                    suffix = suffix.child(
                        div()
                            .id(SharedString::from(format!("tab-modified-{index}")))
                            .size(px(TAB_MODIFIED_DOT))
                            .rounded_full()
                            .bg(cx.theme().warning),
                    );
                }
                suffix = suffix.child(
                    Button::new(SharedString::from(format!("tab-close-{index}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .icon(IconName::Close)
                        .tooltip("Close")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_tab(index, window, cx);
                        })),
                );
                Tab::new()
                    .label(tab.display_name())
                    .selected(index == self.active)
                    .suffix(suffix)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_tab(index, window, cx);
                    }))
            })
            .collect::<Vec<_>>();

        TabBar::new("document-tabs")
            .selected_index(self.active)
            .menu(true)
            .max_width(px(TAB_MAX_WIDTH))
            .context_menu(move |index, menu, window, cx| {
                tab_context_menu(shell.clone(), index, menu, window, cx)
            })
            .on_reorder(move |from, to, window, app| {
                shell_reorder.update(app, |this, cx| this.reorder_tab(from, to, window, cx));
            })
            .children(tabs)
    }
}

/// The document tab strip's right-click menu, acting on the tab the
/// pointer is on rather than on whichever tab is active: the close
/// entries all work on `index`, and the path entries only appear for
/// documents that have one.
fn tab_context_menu(
    shell: Entity<AppShell>,
    index: usize,
    menu: PopupMenu,
    _window: &mut Window,
    _cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let weak = shell.downgrade();
    let mut menu = menu.item(PopupMenuItem::new("Close").on_click(move |_, window, app| {
        weak.update(app, |this, cx| this.close_tab(index, window, cx))
            .ok();
    }));
    let weak = shell.downgrade();
    menu = menu.item(
        PopupMenuItem::new("Close All But This").on_click(move |_, window, app| {
            weak.update(app, |this, cx| {
                this.switch_tab(index, window, cx);
                this.close_all_but_this(window, cx);
            })
            .ok();
        }),
    );
    let weak = shell.downgrade();
    menu = menu.item(
        PopupMenuItem::new("Close to the Right").on_click(move |_, window, app| {
            weak.update(app, |this, cx| this.close_to_right(index, window, cx))
                .ok();
        }),
    );
    let weak = shell.downgrade();
    menu = menu.item(
        PopupMenuItem::new("Close All").on_click(move |_, window, app| {
            weak.update(app, |this, cx| this.close_all(window, cx)).ok();
        }),
    );
    menu = menu.separator();

    // The path entries read the tab's document at click time, so they
    // describe the file the tab holds now, not the one it held when the
    // menu was built.
    let weak = shell.downgrade();
    menu = menu.item(
        PopupMenuItem::new("Copy Full Path").on_click(move |_, _window, app| {
            weak.update(app, |this, cx| {
                if let Some(path) = this
                    .tabs
                    .get(index)
                    .and_then(|tab| tab.document.as_ref().map(|document| document.path.clone()))
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        path.to_string_lossy().into_owned(),
                    ));
                }
            })
            .ok();
        }),
    );
    let weak = shell.downgrade();
    menu = menu.item(PopupMenuItem::new("Open Containing Folder").on_click(
        move |_, window, app| {
            weak.update(app, |this, cx| {
                if let Some(path) = this
                    .tabs
                    .get(index)
                    .and_then(|tab| tab.document.as_ref().map(|document| document.path.clone()))
                {
                    this.reveal_path_in_file_manager(&path, window, cx);
                }
            })
            .ok();
        },
    ));
    menu
}

/// The active-tab index after a drag reorder: the moved tab carries the
/// selection with it, and every other tab's slot shifts once for the
/// removal and once for the insertion.
fn active_after_reorder(active: usize, from: usize, to: usize) -> usize {
    if active == from {
        return to;
    }
    let mut shifted = active;
    if shifted > from {
        shifted -= 1;
    }
    if shifted >= to {
        shifted += 1;
    }
    shifted
}

/// Which part of the current document's path the Copy to Clipboard menu
/// copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipboardCopyKind {
    /// The full path of the current file.
    FullPath,
    /// The file name without its directory.
    FileName,
    /// The directory containing the file.
    DirPath,
}

/// The short date-time string: time first, the reference's default order
/// (and Microsoft Notepad's F5 behaviour), with a numeric short date.
fn short_date_time(now: &DateTime<Local>) -> String {
    now.format("%H:%M %m/%d/%Y").to_string()
}

/// The long date-time string: weekday, month and day spelled out, then the
/// time without seconds, like a long-date locale result.
fn long_date_time(now: &DateTime<Local>) -> String {
    now.format("%A, %B %d, %Y %H:%M").to_string()
}

/// Expands the user's strftime-style pattern. Unknown sequences stay
/// literal text instead of failing the insert, mirroring how a formatter
/// treats a pattern it does not recognize.
fn customized_date_time(now: &DateTime<Local>, pattern: &str) -> String {
    now.format(pattern).to_string()
}

/// The final path component of `path`, or the whole path when it has none.
fn file_name_of(path: &Path) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Reports a problem in a modal dialog. Errors a user can act on belong on
/// screen, not only on the terminal that may not exist.
/// Builds the workspace panel's row context menu, mirroring the
/// reference's FileBrowser entries: Open (files), Copy Path, Copy File
/// Name, Reveal in File Manager, Find in Files…, and Remove Root for root
/// rows. The shell handle is downgraded per item; a released shell turns
/// every entry into a no-op, like every weak listener in the shell.
/// The path the Backup-on-save copy of the previous version lands at,
/// following the reference's `doSave` backup naming: beside the file for
/// the simple mode, in an `nppBackup` subfolder (or the custom directory)
/// with a timestamp for the verbose mode.
///
/// `stamp` is the reference's `%Y-%m-%d_%H%M%S` local-time stamp, passed in
/// so the pure path logic stays testable.
fn backup_file_path(backup: &BackupPreferences, target: &Path, stamp: &str) -> Option<PathBuf> {
    if backup.on_save == BackupOnSave::None {
        return None;
    }
    let custom = backup
        .use_custom_directory
        .then(|| backup.custom_directory.trim())
        .filter(|dir| !dir.is_empty());
    let (directory, name) = match custom {
        // The custom directory replaces the file's own folder; the verbose
        // mode still nests into nppBackup inside it.
        Some(dir) => (PathBuf::from(dir), target.file_name()?),
        None => {
            let name = target.file_name()?;
            let parent = target.parent().filter(|dir| !dir.as_os_str().is_empty())?;
            (parent.to_path_buf(), name)
        }
    };
    let name = name.to_string_lossy().into_owned();
    match backup.on_save {
        BackupOnSave::None => None,
        BackupOnSave::Simple => Some(directory.join(format!("{name}.bak"))),
        BackupOnSave::Verbose => Some(
            directory
                .join("nppBackup")
                .join(format!("{name}.{stamp}.bak")),
        ),
    }
}

/// The verbose backup's local-time stamp, the reference's
/// `%Y-%m-%d_%H%M%S`.
fn backup_stamp() -> String {
    Local::now().format("%Y-%m-%d_%H%M%S").to_string()
}

/// The reference's large-file restriction disables the backup copy for
/// files past the styling limit (200 MiB): copying that much on the UI
/// thread would stall the very save the feature is meant to protect.
const BACKUP_SKIP_SIZE_BYTES: u64 = 200 * 1024 * 1024;

/// Whether the operating system marks `path` read-only: the Windows
/// read-only attribute, or a file with no write permission. Missing files
/// are writable, matching the save flow that creates them.
fn file_is_read_only(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.permissions().readonly())
        .unwrap_or(false)
}

/// One history entry's single-line preview, cut at the first line break
/// like the reference's fixed-width list view labels.
fn clipboard_preview(entry: &str) -> String {
    let first_line = entry.lines().next().unwrap_or_default();
    const MAX_PREVIEW: usize = 120;
    if first_line.len() <= MAX_PREVIEW {
        first_line.to_owned()
    } else {
        // Cut on a char boundary: the entries are valid UTF-8 and the
        // preview may start in the middle of a multibyte sequence.
        let mut end = MAX_PREVIEW;
        while !first_line.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &first_line[..end])
    }
}

fn workspace_context_menu(
    shell: Entity<AppShell>,
    root_paths: &[PathBuf],
    entry: &TreeEntry,
    menu: PopupMenu,
) -> PopupMenu {
    let path = PathBuf::from(entry.item().id.as_ref());
    let is_folder = entry.is_folder();
    let is_root = root_paths.iter().any(|root| root == &path);
    let mut menu = menu;

    if !is_folder {
        let weak = shell.downgrade();
        let target = path.clone();
        menu = menu.item(PopupMenuItem::new("Open").on_click(move |_, window, app| {
            weak.update(app, |shell, cx| {
                shell.open_workspace_item(&target, window, cx);
            })
            .ok();
        }));
        menu = menu.separator();
    }

    // Copy Path / Copy File Name: precomputed text, written to the
    // clipboard exactly like the Edit → Copy to Clipboard commands.
    let path_text = path.to_string_lossy().into_owned();
    menu = menu.item(
        PopupMenuItem::new("Copy Path").on_click(move |_, _window, app| {
            app.write_to_clipboard(ClipboardItem::new_string(path_text.clone()));
        }),
    );
    let name_text = file_name_of(&path);
    menu = menu.item(
        PopupMenuItem::new("Copy File Name").on_click(move |_, _window, app| {
            app.write_to_clipboard(ClipboardItem::new_string(name_text.clone()));
        }),
    );

    let weak = shell.downgrade();
    let target = path.clone();
    menu = menu.item(PopupMenuItem::new("Reveal in File Manager").on_click(
        move |_, window, app| {
            weak.update(app, |shell, cx| {
                shell.reveal_path_in_file_manager(&target, window, cx);
            })
            .ok();
        },
    ));

    // Find in Files… seeds the prompt with the clicked folder (or the
    // clicked file's parent folder), like the reference's entry.
    let folder = if is_folder {
        path.clone()
    } else {
        path.parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or_else(|| path.clone())
    };
    let weak = shell.downgrade();
    menu = menu.item(
        PopupMenuItem::new("Find in Files…").on_click(move |_, window, app| {
            weak.update(app, |shell, cx| {
                shell.find_in_files_in_folder(&folder, window, cx);
            })
            .ok();
        }),
    );

    if is_root {
        let weak = shell.downgrade();
        let root_path = path.clone();
        menu = menu.separator();
        menu = menu.item(
            PopupMenuItem::new("Remove Root").on_click(move |_, _window, app| {
                weak.update(app, |shell, cx| {
                    shell.remove_workspace_root_at_path(&root_path, cx);
                })
                .ok();
            }),
        );
    }

    menu
}

fn report_problem(title: &str, detail: &str, window: &mut Window, cx: &mut App) {
    // Dropping the receiver cancels the response channel; the dialog still
    // shows, and there is nothing to do with the answer.
    drop(window.prompt(PromptLevel::Critical, title, Some(detail), &["OK"], cx));
}

/// Reports a result in an informational modal dialog.
fn report_info(title: &str, detail: &str, window: &mut Window, cx: &mut App) {
    drop(window.prompt(PromptLevel::Info, title, Some(detail), &["OK"], cx));
}

/// The text a tool result dialog shows: the whole result when short,
/// otherwise a bounded preview (the full result is on the clipboard).
fn tool_preview(text: &str) -> String {
    const PREVIEW_LIMIT: usize = 600;
    let total = text.chars().count();
    if total <= PREVIEW_LIMIT {
        return text.to_string();
    }
    let head: String = text.chars().take(PREVIEW_LIMIT).collect();
    format!("{head}… ({total} characters)")
}

/// A file timestamp in local time, as the Summary dialog shows it.
fn describe_file_time(time: SystemTime) -> String {
    DateTime::<Local>::from(time)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

/// A count with the thousands separators the reference's commafyInt uses.
fn with_thousands_separators(value: usize) -> String {
    let digits = value.to_string();
    let mut separated = String::with_capacity(digits.len() + (digits.len().max(1) - 1) / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            separated.push(',');
        }
        separated.push(character);
    }
    separated
}

/// The line-ending description for the status bar.
fn describe_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

/// The display label of a release-note category.
fn note_category_label(category: &str) -> &'static str {
    match category {
        npp_updater::notes::CATEGORY_FEATURES => "Features",
        npp_updater::notes::CATEGORY_IMPROVEMENTS => "Improvements",
        npp_updater::notes::CATEGORY_PERFORMANCE => "Performance",
        npp_updater::notes::CATEGORY_FIXES => "Fixes",
        npp_updater::notes::CATEGORY_BREAKING => "Breaking Changes",
        npp_updater::notes::CATEGORY_UPGRADE => "Upgrade Notes",
        _ => "Other",
    }
}

fn describe_endings(census: &LineEndingCensus) -> &'static str {
    let lf = census.lf > 0;
    let crlf = census.crlf > 0;
    let cr = census.cr > 0;
    match (lf, crlf, cr) {
        (false, true, false) => "CRLF (Windows)",
        (true, false, false) => "LF (Unix)",
        (false, false, true) => "CR (classic Mac)",
        (false, false, false) => "No line endings",
        _ => "Mixed line endings",
    }
}

/// The encoding description for the status bar, keeping detected and
/// user-selected encodings distinguishable.
fn describe_encoding(document: Option<&OpenedDocument>) -> String {
    let Some(document) = document else {
        return "UTF-8".to_string();
    };
    let encoding = match document.detection.encoding {
        Encoding::Utf8 => "UTF-8".to_string(),
        Encoding::Utf16Le => "UTF-16 LE".to_string(),
        Encoding::Utf16Be => "UTF-16 BE".to_string(),
        Encoding::Latin1 => "Latin-1".to_string(),
        Encoding::Windows1252 => "Windows-1252".to_string(),
        Encoding::Windows1250 => "Windows-1250".to_string(),
        Encoding::Windows1251 => "Windows-1251".to_string(),
        Encoding::Koi8R => "KOI8-R".to_string(),
        Encoding::ShiftJis => "Shift-JIS".to_string(),
        Encoding::EucKr => "EUC-KR".to_string(),
        Encoding::Gbk => "GBK".to_string(),
        Encoding::Big5 => "Big5".to_string(),
    };
    let bom = if document.detection.had_bom {
        " + BOM"
    } else {
        ""
    };
    let selected = if document.selected.is_some() {
        " (selected)"
    } else if !document.detection.confident {
        " (guessed)"
    } else {
        ""
    };
    format!("{encoding}{bom}{selected}")
}

/// The line ending a new document starts with, from the saved preference.
fn preferred_line_ending(preferences: &Preferences) -> LineEnding {
    match preferences.files.default_line_ending {
        LineEndingPreference::Lf => LineEnding::Lf,
        LineEndingPreference::Crlf => LineEnding::Crlf,
        LineEndingPreference::Cr => LineEnding::Cr,
        LineEndingPreference::Auto => {
            if cfg!(windows) {
                LineEnding::Crlf
            } else {
                LineEnding::Lf
            }
        }
    }
}

/// Restores a reader's viewport and selection after a programmatic
/// whole-buffer swap.
///
/// The selection is clamped into the new text: a swap that shortened the
/// document drops a selection that would reach past the end instead of
/// panicking inside the editor. The scroll goes back verbatim; the
/// editor clamps it into the content on the next layout.
fn restore_reader_position(
    state: &mut EditorState,
    scroll: f64,
    selection: std::ops::Range<usize>,
    cx: &mut gpui_kit::Context<EditorState>,
) {
    state.set_scroll_y_f64(scroll, cx);
    if selection.end <= state.text().len() {
        state.set_selected_range(selection, cx);
    }
}

/// The first-party engine's view of an editor buffer.
///
/// The editor widget owns the live buffer as its own rope; every
/// document-level operation the core provides runs on the editing
/// engine's document. This is the single bridge between the two: the
/// rope's chunks stream straight into a fresh engine document, so the
/// text is stored once more only for the duration of the operation.
fn engine_view(rope: &Rope) -> EngineDocument {
    npp_core::from_chunks(rope.chunks())
}

/// The line-ending census of an editor buffer, without materializing the
/// text: the core walks the engine view's lines.
fn census_for(rope: &Rope) -> LineEndingCensus {
    npp_core::line_ending_census(&engine_view(rope))
}

/// The syntax language for a path, restricted to the grammars the
/// application ships (`crates/app/Cargo.toml` tree-sitter features).
fn language_for_path(path: &Path) -> Option<LanguageChoice> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())?;
    Some(match extension.as_str() {
        "rs" => LanguageChoice::Rust,
        "py" | "pyw" | "pyi" => LanguageChoice::Python,
        "js" | "cjs" | "mjs" | "jsx" => LanguageChoice::JavaScript,
        "ts" | "mts" | "cts" | "tsx" => LanguageChoice::TypeScript,
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => LanguageChoice::Cpp,
        "toml" => LanguageChoice::Toml,
        "yml" | "yaml" => LanguageChoice::Yaml,
        _ => return None,
    })
}

/// The function-list rule set for a language choice: YAML has no parser
/// (the reference ships no YAML rule set either).
fn function_list_language(choice: LanguageChoice) -> Option<FunctionLanguage> {
    Some(match choice {
        LanguageChoice::Rust => FunctionLanguage::Rust,
        LanguageChoice::Python => FunctionLanguage::Python,
        LanguageChoice::JavaScript => FunctionLanguage::JavaScript,
        LanguageChoice::TypeScript => FunctionLanguage::TypeScript,
        LanguageChoice::Cpp => FunctionLanguage::Cpp,
        LanguageChoice::Toml => FunctionLanguage::Toml,
        LanguageChoice::Yaml => return None,
    })
}

/// One rendered row of the Function List panel.
enum FunctionListRow {
    /// A class group header.
    Group(String),
    /// A symbol row with its jump position.
    Symbol { name: String, position: usize },
}

/// Arranges the parsed symbols into panel rows. Unfiltered, entries
/// arrive in document order and consecutive same-class entries form a
/// group: a group header row followed by its symbols, with top-level
/// symbols as bare rows where they appear. Filtered, matching symbols
/// (a case-insensitive substring over the row name) list flat, the
/// reference's search-result tree. Sorting reorders the symbols within
/// each group — the reference sorts leaves within their node — and the
/// filtered flat list; group order itself follows first appearance.
fn function_list_rows(
    entries: &[ParsedFunction],
    sort: bool,
    filter: &str,
) -> Vec<FunctionListRow> {
    let filter = filter.trim();
    if !filter.is_empty() {
        let needle = filter.to_lowercase();
        let mut matches: Vec<&ParsedFunction> = entries
            .iter()
            .filter(|entry| entry.name.to_lowercase().contains(&needle))
            .collect();
        if sort {
            matches.sort_by(|a, b| a.name.cmp(&b.name));
        }
        return matches
            .into_iter()
            .map(|entry| FunctionListRow::Symbol {
                name: entry.name.clone(),
                position: entry.position,
            })
            .collect();
    }

    let mut runs: Vec<(Option<String>, Vec<&ParsedFunction>)> = Vec::new();
    for entry in entries {
        match runs.last_mut() {
            Some((class, run)) if class.as_deref() == entry.class.as_deref() => run.push(entry),
            _ => runs.push((entry.class.clone(), vec![entry])),
        }
    }
    let mut rows = Vec::new();
    for (class, mut run) in runs {
        if sort {
            run.sort_by(|a, b| a.name.cmp(&b.name));
        }
        if let Some(class) = class {
            rows.push(FunctionListRow::Group(class));
        }
        rows.extend(run.into_iter().map(|entry| FunctionListRow::Symbol {
            name: entry.name.clone(),
            position: entry.position,
        }));
    }
    rows
}

// ---- Macro model conversions ------------------------------------------

/// The document-core sort settings a recorded Sort step expands to.
fn sort_options_from_macro(
    order: SortOrderKind,
    mode: SortModeKind,
    case_insensitive: bool,
) -> SortOptions {
    SortOptions {
        order: sort_order_from_macro(order),
        mode: match mode {
            SortModeKind::Lexicographic => SortMode::Lexicographic,
            SortModeKind::Integer => SortMode::Integer,
            SortModeKind::Length => SortMode::ByLength,
        },
        case_insensitive,
        ..SortOptions::default()
    }
}

fn sort_order_from_macro(order: SortOrderKind) -> SortOrder {
    match order {
        SortOrderKind::Ascending => SortOrder::Ascending,
        SortOrderKind::Descending => SortOrder::Descending,
    }
}

fn sort_order_into_macro(order: SortOrder) -> SortOrderKind {
    match order {
        SortOrder::Ascending => SortOrderKind::Ascending,
        SortOrder::Descending => SortOrderKind::Descending,
    }
}

/// The recorded Sort step a sort command produces. The reverse and shuffle
/// modes record as their own commands, like the reference records their
/// menu ids.
fn sort_options_into_macro(options: &SortOptions) -> MacroCommand {
    match options.mode {
        SortMode::Reverse => MacroCommand::ReverseLineOrder,
        SortMode::Random => MacroCommand::ShuffleLines,
        SortMode::ByLength => MacroCommand::Sort {
            order: sort_order_into_macro(options.order),
            mode: SortModeKind::Length,
            case_insensitive: false,
        },
        SortMode::Integer => MacroCommand::Sort {
            order: sort_order_into_macro(options.order),
            mode: SortModeKind::Integer,
            case_insensitive: false,
        },
        SortMode::Lexicographic => MacroCommand::Sort {
            order: sort_order_into_macro(options.order),
            mode: SortModeKind::Lexicographic,
            case_insensitive: options.case_insensitive,
        },
    }
}

fn case_kind_from_macro(case: CaseOp) -> CaseKind {
    match case {
        CaseOp::Upper => CaseKind::Upper,
        CaseOp::Lower => CaseKind::Lower,
        CaseOp::Title { blend } => CaseKind::Title { blend },
        CaseOp::Sentence { blend } => CaseKind::Sentence { blend },
        CaseOp::Invert => CaseKind::Invert,
        CaseOp::Random => CaseKind::Random,
    }
}

fn case_kind_into_macro(kind: CaseKind) -> CaseOp {
    match kind {
        CaseKind::Upper => CaseOp::Upper,
        CaseKind::Lower => CaseOp::Lower,
        CaseKind::Title { blend } => CaseOp::Title { blend },
        CaseKind::Sentence { blend } => CaseOp::Sentence { blend },
        CaseKind::Invert => CaseOp::Invert,
        CaseKind::Random => CaseOp::Random,
    }
}

fn text_operation_from_macro(text: TextOp) -> TextOperation {
    match text {
        TextOp::TrimTrailing => TextOperation::TrimTrailingWhitespace,
        TextOp::TrimLeading => TextOperation::TrimLeadingWhitespace,
        TextOp::TrimAll => TextOperation::TrimAllWhitespace,
        TextOp::RemoveBlankLines => TextOperation::RemoveBlankLines,
        TextOp::RemoveEmptyLines => TextOperation::RemoveEmptyLines,
        TextOp::CollapseBlankLines => TextOperation::CollapseBlankLines,
    }
}

fn text_operation_into_macro(operation: TextOperation) -> MacroCommand {
    match operation {
        TextOperation::TrimTrailingWhitespace => MacroCommand::Text {
            text: TextOp::TrimTrailing,
        },
        TextOperation::TrimLeadingWhitespace => MacroCommand::Text {
            text: TextOp::TrimLeading,
        },
        TextOperation::TrimAllWhitespace => MacroCommand::Text {
            text: TextOp::TrimAll,
        },
        TextOperation::RemoveBlankLines => MacroCommand::Text {
            text: TextOp::RemoveBlankLines,
        },
        TextOperation::RemoveEmptyLines => MacroCommand::Text {
            text: TextOp::RemoveEmptyLines,
        },
        TextOperation::CollapseBlankLines => MacroCommand::Text {
            text: TextOp::CollapseBlankLines,
        },
        TextOperation::ConvertEndings(style) => MacroCommand::ConvertEndings {
            line_ending: match style {
                LineEnding::Lf => LineEndingKind::Lf,
                LineEnding::Crlf => LineEndingKind::Crlf,
                LineEnding::Cr => LineEndingKind::Cr,
            },
        },
    }
}

fn line_operation_from_macro(line: LineOp) -> LineOperation {
    match line {
        LineOp::Duplicate => LineOperation::Duplicate,
        LineOp::Delete => LineOperation::Delete,
        LineOp::MoveUp => LineOperation::MoveUp,
        LineOp::MoveDown => LineOperation::MoveDown,
        LineOp::Join => LineOperation::Join,
        LineOp::Split { columns } => LineOperation::Split { columns },
        LineOp::InsertBlankAbove => LineOperation::InsertBlankAbove,
        LineOp::InsertBlankBelow => LineOperation::InsertBlankBelow,
    }
}

fn line_operation_into_macro(operation: &LineOperation) -> MacroCommand {
    MacroCommand::Line {
        line: match *operation {
            LineOperation::Duplicate => LineOp::Duplicate,
            LineOperation::Delete => LineOp::Delete,
            LineOperation::MoveUp => LineOp::MoveUp,
            LineOperation::MoveDown => LineOp::MoveDown,
            LineOperation::Join => LineOp::Join,
            LineOperation::Split { columns } => LineOp::Split { columns },
            LineOperation::InsertBlankAbove => LineOp::InsertBlankAbove,
            LineOperation::InsertBlankBelow => LineOp::InsertBlankBelow,
        },
    }
}

// ---- Macro step classification ----------------------------------------

/// Classifies one edit into the caret-relative typed step it represents,
/// using the selection the tab had before the edit arrived.
///
/// The rules follow the reference's Scintilla message semantics: an
/// insertion (with or without a removed selection) is `SCI_REPLACESEL`, a
/// removal with the caret at the removed range's end is `SCI_DELETEBACK`,
/// one with the caret at its start is a forward delete, and a removal that
/// exactly covered the selection is a cut or explicit selection delete.
/// Nothing here names a byte offset, so a step replays wherever the caret
/// happens to be.
fn classify_typed_step(
    previous_selection: &Range<usize>,
    edit: &InputEdit,
    removed: &str,
    inserted: &str,
) -> Option<MacroStep> {
    if !inserted.is_empty() {
        return Some(MacroStep::ReplaceSelection {
            text: inserted.to_string(),
        });
    }
    if removed.is_empty() {
        return None;
    }
    let removed_range = edit.start_byte..edit.old_end_byte;
    let count = u32::try_from(removed.chars().count()).unwrap_or(u32::MAX);
    if previous_selection.start != previous_selection.end && *previous_selection == removed_range {
        return Some(MacroStep::DeleteSelection);
    }
    if previous_selection.start == previous_selection.end {
        if previous_selection.end == edit.old_end_byte {
            return Some(MacroStep::Backspace { count });
        }
        if previous_selection.start == edit.start_byte {
            return Some(MacroStep::DeleteForward { count });
        }
    }
    // A selection that only partly covered the removed range: playback
    // clears whatever is selected, the closest caret-relative behaviour.
    Some(MacroStep::DeleteSelection)
}

// ---- Run command support ----------------------------------------------

/// The document state the Run variables expand from.
struct RunVariableContext {
    full_path: String,
    current_dir: String,
    file_name: String,
    name_part: String,
    ext_part: String,
    current_word: String,
    npp_dir: String,
    current_line: usize,
    current_column: usize,
    current_linestr: String,
}

/// Expands the reference's Run-menu variables: `$(FULL_CURRENT_PATH)` and
/// friends. A recognized variable expands (possibly to an empty string for
/// an untitled document); an unrecognized or unterminated one stays
/// literal, the way the reference's `expandNppEnvironmentStrs` treats it.
fn expand_run_variables(input: &str, context: &RunVariableContext) -> String {
    let mut expanded = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("$(") {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + "$(".len()..];
        match after.find(')') {
            Some(end) => {
                let name = &after[..end];
                expanded.push_str(&run_variable_value(name, context));
                rest = &after[end + 1..];
            }
            // No closing parenthesis: the marker stays literal text.
            None => {
                expanded.push_str("$(");
                rest = after;
            }
        }
    }
    expanded.push_str(rest);
    expanded
}

fn run_variable_value(name: &str, context: &RunVariableContext) -> String {
    match name {
        "FULL_CURRENT_PATH" | "NPP_FULL_FILE_PATH" => context.full_path.clone(),
        "CURRENT_DIRECTORY" => context.current_dir.clone(),
        "FILE_NAME" => context.file_name.clone(),
        "NAME_PART" => context.name_part.clone(),
        "EXT_PART" => context.ext_part.clone(),
        "CURRENT_WORD" => context.current_word.clone(),
        "NPP_DIRECTORY" => context.npp_dir.clone(),
        "CURRENT_LINE" => context.current_line.to_string(),
        "CURRENT_COLUMN" => context.current_column.to_string(),
        "CURRENT_LINESTR" => context.current_linestr.clone(),
        _ => format!("$({name})"),
    }
}

/// Splits a command line into the program and the raw arguments string,
/// the reference's `extractArgs`: the program runs to the first unquoted
/// space, with quotes consumed rather than kept.
fn split_run_command(command_line: &str) -> (String, String) {
    let trimmed = command_line.trim();
    let mut program = String::new();
    let mut quoted = false;
    for (index, character) in trimmed.char_indices() {
        match character {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                return (program, trimmed[index..].trim_start().to_string());
            }
            _ => program.push(character),
        }
    }
    (program, String::new())
}

/// Splits an arguments string into tokens with double-quote grouping, the
/// rules command-line arguments need on platforms without a shell to parse
/// for them. Backslashes stay literal; a quote toggles grouping. Windows
/// passes the raw string through instead, so this only compiles there.
#[cfg(not(windows))]
fn parse_command_arguments(arguments: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut token = String::new();
    let mut in_quotes = false;
    let mut started = false;
    for character in arguments.chars() {
        match character {
            '"' => {
                started = true;
                in_quotes = !in_quotes;
            }
            ' ' | '\t' if !in_quotes => {
                if started {
                    tokens.push(std::mem::take(&mut token));
                    started = false;
                }
            }
            _ => {
                started = true;
                token.push(character);
            }
        }
    }
    if started || !token.is_empty() {
        tokens.push(token);
    }
    tokens
}

/// Builds the launch command. Windows passes the arguments string through
/// verbatim (`raw_arg`), exactly what ShellExecute hands the system; other
/// platforms parse the tokens first because there is no system shell
/// involved.
#[cfg(windows)]
fn build_run_command(program: &str, arguments: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new(program);
    if !arguments.is_empty() {
        command.raw_arg(arguments);
    }
    command
}

#[cfg(not(windows))]
fn build_run_command(program: &str, arguments: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    for token in parse_command_arguments(arguments) {
        command.arg(token);
    }
    command
}

#[cfg(test)]
mod tests {
    // Explicit imports instead of `use super::*`: the glob would
    // transitively re-export `gpui_kit::*`, and combining that with the
    // test harness's own expansion blows past rustc's recursion limit.
    use std::path::{Path, PathBuf};

    use super::{
        BackupOnSave, BackupPreferences, CaseKind, EngineDocument, FunctionListRow, LanguageChoice,
        LaunchCursor, LineEnding, ParsedFunction, Rope, SwitcherTarget, TextOperation,
        backup_file_path, build_switcher_rows, document_map_target_scroll, file_is_read_only,
        function_list_language, function_list_rows, launch_cursor_offset, parse_filter_globs,
        restore_caret_offset,
    };

    #[test]
    fn launch_cursors_clamp_like_the_reference() {
        // An empty document keeps every placement at its single position.
        let empty = Rope::from_str("");
        assert_eq!(launch_cursor_offset(LaunchCursor::Position(99), &empty), 0);
        assert_eq!(
            launch_cursor_offset(
                LaunchCursor::LineColumn {
                    line: 4,
                    column: None
                },
                &empty
            ),
            0
        );

        let text = Rope::from_str("ab\r\ncdef\nghi");
        // Line and column are 1-based, like the -n/-c numbers.
        assert_eq!(
            launch_cursor_offset(
                LaunchCursor::LineColumn {
                    line: 1,
                    column: Some(1)
                },
                &text
            ),
            0
        );
        assert_eq!(
            launch_cursor_offset(
                LaunchCursor::LineColumn {
                    line: 2,
                    column: Some(3)
                },
                &text
            ),
            6,
            "column 3 of cdef is the e, six bytes in"
        );
        // A column beyond the line stops at its content end, in front of
        // the ending characters.
        assert_eq!(
            launch_cursor_offset(
                LaunchCursor::LineColumn {
                    line: 2,
                    column: Some(99)
                },
                &text
            ),
            8
        );
        // A CRLF ending pulls back over both bytes.
        assert_eq!(
            launch_cursor_offset(
                LaunchCursor::LineColumn {
                    line: 1,
                    column: Some(99)
                },
                &text
            ),
            2
        );
        // A line beyond the document stops at the last line's start.
        assert_eq!(
            launch_cursor_offset(
                LaunchCursor::LineColumn {
                    line: 99,
                    column: None
                },
                &text
            ),
            9
        );
        assert_eq!(
            launch_cursor_offset(LaunchCursor::Position(999), &text),
            text.len(),
            "a position past the end sits at the end"
        );
        assert_eq!(launch_cursor_offset(LaunchCursor::Position(0), &text), 0);
    }

    #[test]
    fn a_position_inside_a_multi_byte_character_moves_past_it() {
        // The euro sign occupies bytes 1..4; a position inside it lands
        // past the whole character, like SCI_POSITIONAFTER.
        let euro = Rope::from_str("a\u{20ac}b");
        assert_eq!(launch_cursor_offset(LaunchCursor::Position(2), &euro), 4);
        assert_eq!(launch_cursor_offset(LaunchCursor::Position(1), &euro), 1);
    }

    #[test]
    fn document_map_targets_centre_then_clamp() {
        // A document that fits the viewport never scrolls.
        assert_eq!(document_map_target_scroll(0.9, 500.0, 600.0), 0.0);
        // A degenerate height is treated the same way.
        assert_eq!(document_map_target_scroll(0.5, 0.0, 600.0), 0.0);
        // Clicking the very top centres the first screenful: no offset is
        // more positive than zero, the scroll's top.
        assert_eq!(document_map_target_scroll(0.0, 3000.0, 600.0), 0.0);
        // The middle click centres the middle of the content.
        assert_eq!(document_map_target_scroll(0.5, 3000.0, 600.0), -1200.0);
        // Clicking the very bottom centres the last screenful: no offset
        // is more negative than the scrollable maximum.
        assert_eq!(document_map_target_scroll(1.0, 3000.0, 600.0), -2400.0);
        // A mid-document click inside a short scrollable range centres it
        // between the clamps.
        assert_eq!(document_map_target_scroll(0.5, 1000.0, 800.0), -100.0);
    }

    #[test]
    fn window_placements_round_trip_through_the_session_copy() {
        use gpui_kit::{Bounds, WindowBounds, point, px, size};

        use super::{StoredWindowBounds, WindowMode, restored_window_bounds, stored_window_bounds};

        let windowed = WindowBounds::Windowed(Bounds {
            origin: point(px(10.), px(20.)),
            size: size(px(800.), px(600.)),
        });
        let stored = stored_window_bounds(windowed).expect("a normal rectangle is remembered");
        assert_eq!(
            stored,
            StoredWindowBounds {
                mode: WindowMode::Windowed,
                origin_x: 10,
                origin_y: 20,
                width: 800,
                height: 600
            }
        );
        assert_eq!(restored_window_bounds(stored), Some(windowed));

        // Fractional pixels round to the nearest whole pixel (half away from
        // zero, like f64::round); the session keeps the reference's
        // integer-rectangle precision.
        let fractional = WindowBounds::Windowed(Bounds {
            origin: point(px(10.5), px(20.4)),
            size: size(px(800.), px(600.)),
        });
        assert_eq!(
            stored_window_bounds(fractional),
            Some(StoredWindowBounds {
                mode: WindowMode::Windowed,
                origin_x: 11,
                origin_y: 20,
                width: 800,
                height: 600
            })
        );

        for (mode, bounds) in [
            (
                WindowMode::Maximized,
                WindowBounds::Maximized(Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(1920.), px(1040.)),
                }),
            ),
            (
                WindowMode::Fullscreen,
                WindowBounds::Fullscreen(Bounds {
                    origin: point(px(-4.), px(-4.)),
                    size: size(px(1366.), px(768.)),
                }),
            ),
        ] {
            let stored = stored_window_bounds(bounds).expect("the placement is remembered");
            assert_eq!(stored.mode, mode);
            assert_eq!(restored_window_bounds(stored), Some(bounds));
        }
    }

    #[test]
    fn degenerate_window_placements_are_forgotten() {
        use gpui_kit::{Bounds, WindowBounds, point, px, size};

        use super::{StoredWindowBounds, WindowMode, restored_window_bounds, stored_window_bounds};

        // A zero-sized window is remembered as absent, so the next start
        // centers the default window instead of opening nothing.
        assert_eq!(
            stored_window_bounds(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                size: size(px(0.), px(600.)),
            })),
            None
        );
        // A rectangle that is all edge and no area is equally unusable
        // coming back from the session file.
        assert_eq!(
            restored_window_bounds(StoredWindowBounds {
                mode: WindowMode::Windowed,
                origin_x: 0,
                origin_y: 0,
                width: 0,
                height: 800
            }),
            None
        );
    }

    #[test]
    fn multi_select_all_collects_every_occurrence_in_document_order() {
        use std::ops::Range;

        use super::{Rope, multi_select_ranges};

        let rope = Rope::from_str("one two One ONE three one");
        assert_eq!(
            multi_select_ranges(&rope, "one", false, false),
            vec![0..3, 8..11, 12..15, 22..25],
            "case-insensitive matches cover every casing"
        );
        assert_eq!(
            multi_select_ranges(&rope, "one", true, false),
            vec![0..3, 22..25],
            "case-sensitive matching leaves the other casings out"
        );
        assert_eq!(
            multi_select_ranges(&rope, "on", false, true),
            Vec::<Range<usize>>::new(),
            "whole-word matching refuses the fragment inside 'one'"
        );
        assert_eq!(
            multi_select_ranges(&rope, "one", false, true),
            vec![0..3, 8..11, 12..15, 22..25],
            "whole-word matching keeps the full words"
        );
        // An empty term selects nothing, like the reference's refusal to
        // search for the empty string.
        assert_eq!(
            multi_select_ranges(&rope, "", false, false),
            Vec::<Range<usize>>::new()
        );
    }

    #[test]
    // The one-element lists are intentional: the helper takes the full
    // selection set, and a single selection is exactly the case under test.
    #[allow(clippy::single_range_in_vec_init)]
    fn multi_select_next_wraps_and_closes_the_circle() {
        use super::multi_select_next_range;

        let matches = vec![0..2, 10..12, 20..22];
        let first = vec![0..2];
        let last = vec![20..22];
        // After the first match, the second joins.
        assert_eq!(
            multi_select_next_range(&first, &matches),
            Some(10..12),
            "the next occurrence after the first is the second"
        );
        // After the last, the search wraps to the document start.
        assert_eq!(
            multi_select_next_range(&last, &matches),
            Some(0..2),
            "the search wraps around the document's end"
        );
        // With every occurrence selected there is nothing left to add.
        assert_eq!(
            multi_select_next_range(&[0..2, 10..12, 20..22], &matches),
            None,
            "the closed circle adds nothing"
        );
        assert_eq!(
            multi_select_next_range(&[], &matches),
            None,
            "no selections means no next"
        );
    }

    #[test]
    fn the_shortcut_table_lists_every_registered_binding() {
        use super::{SHELL_SHORTCUTS, filtered_shortcut_rows};

        // The table is the single source register_keybindings installs, so
        // every binding the platform sees is a row the mapper can show.
        assert!(
            SHELL_SHORTCUTS.len() >= 40,
            "the shell binds at least forty commands; found {}",
            SHELL_SHORTCUTS.len()
        );
        assert_eq!(
            filtered_shortcut_rows("").len(),
            SHELL_SHORTCUTS.len(),
            "an empty filter shows the whole table"
        );

        // The filter matches labels case-insensitively and bindings raw,
        // and the rows carry the table index the mapper's selection uses.
        let zoomed = filtered_shortcut_rows("ZOOM");
        assert!(zoomed.iter().any(|(_, entry)| entry.label == "Zoom In"));
        assert!(zoomed.iter().any(|(_, entry)| entry.label == "Zoom Out"));
        assert!(
            zoomed
                .iter()
                .all(|(_, entry)| entry.binding.starts_with("ctrl"))
        );
        let zoom_index = zoomed
            .iter()
            .find(|(_, entry)| entry.label == "Zoom In")
            .map(|(index, _)| *index)
            .expect("Zoom In is bound");
        assert_eq!(
            SHELL_SHORTCUTS[zoom_index].label, "Zoom In",
            "the row index points at the table entry"
        );

        let shifted = filtered_shortcut_rows("shift-f");
        assert!(
            shifted
                .iter()
                .any(|(_, entry)| entry.binding == "ctrl-shift-f")
        );
    }

    #[test]
    fn marked_rows_survive_line_deletions_by_shifting_up() {
        use super::surviving_rows;

        // Deleting rows 0 and 2 removes two lines before row 3 and before
        // row 5: both shift up by the deletions in front of them.
        assert_eq!(surviving_rows(&[3, 5], &[0, 2]), vec![1, 3]);
        // Deleting rows AFTER a kept one leaves it alone.
        assert_eq!(surviving_rows(&[1], &[4, 6]), vec![1]);
    }

    #[test]
    fn unmarked_rows_complement_the_marked_ones() {
        use super::unmarked_rows;

        assert_eq!(unmarked_rows(&[1, 3], 4), vec![0, 2]);
        assert_eq!(unmarked_rows(&[], 4), vec![0, 1, 2, 3]);
        assert!(unmarked_rows(&[0, 1, 2, 3], 4).is_empty());
    }

    #[test]
    fn binding_strings_render_like_the_reference() {
        use super::pretty_binding;

        assert_eq!(pretty_binding("ctrl-n"), "Ctrl+N");
        assert_eq!(pretty_binding("ctrl-shift-tab"), "Ctrl+Shift+Tab");
        assert_eq!(pretty_binding("ctrl-alt-shift-u"), "Ctrl+Alt+Shift+U");
        assert_eq!(pretty_binding("f11"), "F11");
        assert_eq!(pretty_binding("ctrl-="), "Ctrl+=");
        assert_eq!(pretty_binding("ctrl--"), "Ctrl+-");
    }

    #[test]
    fn every_table_entry_carries_the_actions_identity() {
        use super::SHELL_SHORTCUTS;

        // The identity is the override map's key: it must be stable and
        // distinct so a stored override lands on the one command it was
        // recorded for. Most actions live in the shell's own namespace
        // (npp::Save); a few come from the component library with its
        // namespace (input::Search), which the key keeps apart just as
        // well.
        for entry in SHELL_SHORTCUTS {
            let identity = entry.identity();
            assert!(
                identity.contains("::"),
                "identities carry the actions' namespace, got {identity:?}"
            );
        }
        let mut identities: Vec<&'static str> = SHELL_SHORTCUTS
            .iter()
            .map(|entry| entry.identity())
            .collect();
        identities.sort_unstable();
        let before = identities.len();
        identities.dedup();
        assert_eq!(
            identities.len(),
            before,
            "two table rows would share one override key"
        );
    }

    #[test]
    fn chords_compose_and_decompose_round_trip() {
        use super::{compose_chord, decompose_chord};

        // The none key clears, exactly the reference's disabled shortcut.
        assert_eq!(compose_chord(true, false, false, ""), None);
        assert_eq!(
            compose_chord(false, true, false, "s").as_deref(),
            Some("alt-s")
        );
        assert_eq!(
            compose_chord(true, true, true, "p").as_deref(),
            Some("ctrl-alt-shift-p")
        );
        assert_eq!(
            compose_chord(false, false, false, "f5").as_deref(),
            Some("f5"),
            "function keys need no modifier"
        );

        let (ctrl, alt, shift, key) = decompose_chord("ctrl-alt-shift-p");
        assert!((ctrl, alt, shift) == (true, true, true));
        assert_eq!(key, "p");
        let (ctrl, alt, shift, key) = decompose_chord("f9");
        assert!((ctrl, alt, shift) == (false, false, false));
        assert_eq!(key, "f9");
        // Modifier order in a stored chord does not matter.
        let (ctrl, alt, shift, key) = decompose_chord("shift-ctrl-a");
        assert!((ctrl, alt, shift) == (true, false, true));
        assert_eq!(key, "a");
        // The minus key keeps its glyph, the zoom pair's chord.
        let (ctrl, _, _, key) = decompose_chord("ctrl--");
        assert!(ctrl);
        assert_eq!(key, "-");
    }

    #[test]
    fn text_typing_keys_need_ctrl_or_alt_like_the_reference() {
        use super::edit_is_valid;

        // The reference's isValid: letters, digits, space, backspace, and
        // enter type text, so they need Ctrl or Alt.
        assert!(!edit_is_valid("a", false, false));
        assert!(!edit_is_valid("9", false, false), "no modifier at all");
        assert!(edit_is_valid("a", true, false));
        assert!(edit_is_valid("a", false, true));
        assert!(!edit_is_valid("space", false, false));
        assert!(!edit_is_valid("backspace", false, false));
        assert!(!edit_is_valid("enter", false, false));
        // Function and navigation keys stand alone, like the reference's
        // remaining keys.
        assert!(edit_is_valid("f5", false, false));
        assert!(edit_is_valid("insert", false, false));
        assert!(edit_is_valid("pageup", false, false));
        // The None key clears the shortcut; always valid.
        assert!(edit_is_valid("", false, false));
    }

    #[test]
    fn every_named_key_chord_round_trips_through_the_table() {
        use super::{NAMED_KEYS, compose_chord};

        // A chord composed from any named key must parse for the settings
        // validation shape: lowercase segments, nothing exotic.
        for (name, segment) in NAMED_KEYS {
            let Some(chord) = compose_chord(true, false, false, segment) else {
                // The None entry.
                assert_eq!(*name, "None");
                continue;
            };
            npp_settings::validate_chord(&chord).unwrap_or_else(|error| {
                panic!("the {name} chord {chord:?} must survive settings validation: {error}")
            });
        }
    }

    #[test]
    fn conflicts_across_tabs_warn_and_own_chords_do_not() {
        use super::{MapperRow, MapperTab, ShortcutPreferences, chord_conflict, row_chord};

        // ctrl-s belongs to Save: assigning it elsewhere reports Save.
        let save_row = MapperRow {
            tab: MapperTab::Menu,
            index: menu_index_of("Save"),
        };
        let default = ShortcutPreferences::default();
        assert_eq!(
            chord_conflict("ctrl-s", None, &default, &[], &[],).as_deref(),
            Some("Save")
        );
        // The row being edited keeps its own chord without warning.
        assert_eq!(
            chord_conflict("ctrl-s", Some(save_row), &default, &[], &[]),
            None,
            "the owner's own chord is not a conflict"
        );
        assert_eq!(
            row_chord(save_row, &default, &[], &[]).as_deref(),
            Some("ctrl-s"),
            "the table position resolves the row"
        );

        // Macro and user-command shortcuts join the conflict world.
        let macros = [npp_settings::MacroEntry {
            name: "trim".to_string(),
            steps: Vec::new(),
            shortcut: Some("ctrl-shift-9".to_string()),
        }];
        let commands = [npp_settings::RunCommandEntry {
            name: "build".to_string(),
            command: "make".to_string(),
            shortcut: Some("ctrl-f6".to_string()),
        }];
        assert_eq!(
            chord_conflict("ctrl-shift-9", None, &default, &macros, &commands).as_deref(),
            Some("trim")
        );
        assert_eq!(
            chord_conflict("ctrl-f6", None, &default, &macros, &commands).as_deref(),
            Some("build")
        );
        // An unassigned chord conflicts with nothing.
        assert_eq!(
            chord_conflict("ctrl-alt-f7", None, &default, &macros, &commands),
            None
        );
    }

    /// The Shortcut Mapper's row for a menu command's label, for the
    /// conflict tests.
    fn menu_index_of(label: &str) -> usize {
        use super::SHELL_SHORTCUTS;
        SHELL_SHORTCUTS
            .iter()
            .position(|entry| entry.label == label)
            .unwrap_or_else(|| panic!("{label} is bound"))
    }

    #[test]
    fn overrides_reshape_the_effective_chord() {
        use super::{SHELL_SHORTCUTS, ShortcutPreferences, effective_chord};

        let save = SHELL_SHORTCUTS
            .iter()
            .find(|entry| entry.label == "Save")
            .expect("Save is bound");
        let default = ShortcutPreferences::default();
        assert_eq!(
            effective_chord(save, &default).as_deref(),
            Some("ctrl-s"),
            "absent override keeps the default"
        );

        let mut modified = ShortcutPreferences::default();
        modified.set(save.identity(), "ctrl-alt-s").unwrap();
        assert_eq!(
            effective_chord(save, &modified).as_deref(),
            Some("ctrl-alt-s"),
            "a modified command installs its override"
        );

        let mut cleared = ShortcutPreferences::default();
        cleared.clear_command(save.identity());
        assert_eq!(
            effective_chord(save, &cleared),
            None,
            "a cleared command installs nothing"
        );
    }

    #[test]
    fn an_override_for_an_unknown_command_is_ignored_at_startup() {
        use super::{SHELL_SHORTCUTS, ShortcutPreferences, effective_chord};

        // A stale override (a command a newer build renamed or removed)
        // must not disturb any entry; it is simply never looked up.
        let mut stale = ShortcutPreferences::default();
        stale.set("npp::NoSuchCommand", "ctrl-f9").unwrap();
        for entry in SHELL_SHORTCUTS {
            let identity = entry.identity();
            assert_ne!(identity, "npp::NoSuchCommand");
            if identity == save_identity() {
                assert_eq!(
                    effective_chord(entry, &stale).as_deref(),
                    Some(entry.binding),
                    "unknown overrides leave real commands on their defaults"
                );
            }
        }
    }

    /// The identity of the Save entry, shared by the override tests.
    fn save_identity() -> &'static str {
        use super::SHELL_SHORTCUTS;
        SHELL_SHORTCUTS
            .iter()
            .find(|entry| entry.label == "Save")
            .expect("Save is bound")
            .identity()
    }

    #[test]
    fn sorted_selections_keep_document_order_for_drop_bookkeeping() {
        use super::sorted_selections;

        assert_eq!(
            sorted_selections(&[(30..32, false), (0..2, true), (10..12, false)]),
            vec![0..2, 10..12, 30..32],
            "the last in document order is the latest selection Scintilla drops"
        );
    }

    #[test]
    fn filter_globs_split_on_spaces_and_commas() {
        assert_eq!(
            parse_filter_globs("*.rs *.toml"),
            vec!["*.rs".to_owned(), "*.toml".to_owned()]
        );
        assert_eq!(
            parse_filter_globs("*.rs,*.md ,  *.txt"),
            vec!["*.rs".to_owned(), "*.md".to_owned(), "*.txt".to_owned()]
        );
        assert!(parse_filter_globs("").is_empty());
        assert!(parse_filter_globs("   ").is_empty());
        assert_eq!(parse_filter_globs("*.c"), vec!["*.c".to_owned()]);
    }

    fn engine(text: &str) -> EngineDocument {
        npp_core::from_str(text)
    }

    #[test]
    fn case_conversion_covers_ascii_and_unicode() {
        assert_eq!(
            npp_core::to_string(&CaseKind::Upper.apply(&engine("hello wörld"))),
            "HELLO WÖRLD"
        );
        assert_eq!(
            npp_core::to_string(&CaseKind::Lower.apply(&engine("ÄRMEL"))),
            "ärmel"
        );
    }

    #[test]
    fn trim_trailing_whitespace_keeps_interior_and_leading_text() {
        let out = npp_core::to_string(
            &TextOperation::TrimTrailingWhitespace.apply(&engine("a  \n  b \n\n c\t\n")),
        );
        assert_eq!(out, "a\n  b\n\n c\n");
    }

    #[test]
    fn convert_endings_rewrites_every_terminator() {
        let out = npp_core::to_string(
            &TextOperation::ConvertEndings(LineEnding::Lf).apply(&engine("a\r\nb\rc\n")),
        );
        assert_eq!(out, "a\nb\nc\n");
    }

    #[test]
    fn trim_leading_whitespace_strips_line_starts() {
        let out =
            npp_core::to_string(&TextOperation::TrimLeadingWhitespace.apply(&engine("  a\n\tb\n")));
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn trim_all_whitespace_strips_both_ends() {
        let out =
            npp_core::to_string(&TextOperation::TrimAllWhitespace.apply(&engine("  a \n\t b\t\n")));
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn remove_blank_lines_drops_empty_and_whitespace_lines() {
        let out =
            npp_core::to_string(&TextOperation::RemoveBlankLines.apply(&engine("a\n \nb\n\nc\n")));
        assert_eq!(out, "a\nb\nc\n");
    }

    #[test]
    fn remove_empty_lines_keeps_whitespace_only_lines() {
        let out =
            npp_core::to_string(&TextOperation::RemoveEmptyLines.apply(&engine("a\n \nb\n\nc\n")));
        assert_eq!(out, "a\n \nb\nc\n");
    }

    #[test]
    fn collapse_blank_lines_merges_runs() {
        let out =
            npp_core::to_string(&TextOperation::CollapseBlankLines.apply(&engine("a\n\n\n\nb\n")));
        assert_eq!(out, "a\n\nb\n");
    }

    #[test]
    fn whole_text_equality_detects_change() {
        // The guard `run_text_operation` uses: the write-back text against
        // the editor buffer's text.
        let text = engine("same\n");
        assert_eq!(npp_core::to_string(&text), "same\n");
        assert_eq!(
            npp_core::to_string(&TextOperation::TrimTrailingWhitespace.apply(&text)),
            "same\n"
        );
        assert_ne!(
            npp_core::to_string(&TextOperation::TrimTrailingWhitespace.apply(&engine("other \n"))),
            "same\n"
        );
    }

    fn run_context() -> super::RunVariableContext {
        super::RunVariableContext {
            full_path: "/tmp/docs/example.txt".to_string(),
            current_dir: "/tmp/docs".to_string(),
            file_name: "example.txt".to_string(),
            name_part: "example".to_string(),
            ext_part: "txt".to_string(),
            current_word: "caretword".to_string(),
            npp_dir: "/opt/editor".to_string(),
            current_line: 7,
            current_column: 4,
            current_linestr: "let value = 1;".to_string(),
        }
    }

    #[test]
    fn run_variables_expand_every_documented_name() {
        let context = run_context();
        let expanded = super::expand_run_variables(
            "tool $(FULL_CURRENT_PATH) --dir $(CURRENT_DIRECTORY) -n $(NAME_PART) \
             -e $(EXT_PART) -f $(FILE_NAME)",
            &context,
        );
        assert_eq!(
            expanded,
            "tool /tmp/docs/example.txt --dir /tmp/docs -n example -e txt -f example.txt"
        );
    }

    #[test]
    fn run_variables_expand_line_and_word_names() {
        let context = run_context();
        let expanded = super::expand_run_variables(
            "$(CURRENT_LINE):$(CURRENT_COLUMN) [$(CURRENT_WORD)] in \
             '$(CURRENT_LINESTR)' from $(NPP_DIRECTORY)",
            &context,
        );
        assert_eq!(
            expanded,
            "7:4 [caretword] in 'let value = 1;' from /opt/editor"
        );
    }

    #[test]
    fn unknown_run_variables_stay_literal() {
        let context = run_context();
        assert_eq!(
            super::expand_run_variables("x $(NOT_A_VARIABLE) y", &context),
            "x $(NOT_A_VARIABLE) y"
        );
        // An unterminated marker stays literal too.
        assert_eq!(
            super::expand_run_variables("x $(BROKEN y", &context),
            "x $(BROKEN y"
        );
    }

    #[test]
    fn split_run_command_separates_program_and_arguments() {
        assert_eq!(
            super::split_run_command("notepad file.txt"),
            ("notepad".to_string(), "file.txt".to_string())
        );
        // Quotes group the program name and keep the split off its spaces.
        assert_eq!(
            super::split_run_command("\"my tools/run me.exe\" --flag value"),
            (
                "my tools/run me.exe".to_string(),
                "--flag value".to_string()
            )
        );
        assert_eq!(
            super::split_run_command("  single  "),
            ("single".to_string(), String::new())
        );
    }

    #[test]
    #[cfg(not(windows))]
    fn command_arguments_split_with_quote_grouping() {
        assert_eq!(
            super::parse_command_arguments("--dir \"my folder\" tail"),
            vec![
                "--dir".to_string(),
                "my folder".to_string(),
                "tail".to_string()
            ]
        );
        assert_eq!(super::parse_command_arguments("   "), Vec::<String>::new());
        assert_eq!(
            super::parse_command_arguments("\"quoted\""),
            vec!["quoted".to_string()]
        );
    }

    #[test]
    fn only_single_character_insertions_trigger_auto_completion() {
        use super::{AppShell, InputEdit, Rope};

        let origin = gpui_kit::component::input::Point::new(0, 0);
        let edit = |start: usize, old_end: usize, new_end: usize| InputEdit {
            start_byte: start,
            old_end_byte: old_end,
            new_end_byte: new_end,
            start_position: origin,
            old_end_position: origin,
            new_end_position: origin,
        };
        let rope = Rope::from_str("");

        // One typed character, plain or multibyte.
        assert!(AppShell::is_typed_character_edit(&[(
            edit(3, 3, 4),
            rope.clone()
        )]));
        assert!(AppShell::is_typed_character_edit(&[(
            edit(3, 3, 6),
            rope.clone()
        )]));
        // A deletion, a replacement, or a batch is not a typed character,
        // and neither is a huge insertion (a paste).
        assert!(!AppShell::is_typed_character_edit(&[(
            edit(4, 5, 5),
            rope.clone()
        )]));
        assert!(!AppShell::is_typed_character_edit(&[(
            edit(4, 4, 24),
            rope.clone()
        )]));
        assert!(!AppShell::is_typed_character_edit(&[
            (edit(0, 0, 1), rope.clone()),
            (edit(1, 1, 2), rope.clone()),
        ]));
        // Nothing edited at all is not a trigger.
        assert!(
            !AppShell::is_typed_character_edit(&[]),
            "the empty batch is not typed"
        );
    }

    #[test]
    fn typed_edits_classify_into_caret_relative_steps() {
        use super::{InputEdit, MacroStep};

        let origin = gpui_kit::component::input::Point::new(0, 0);
        let insertion = InputEdit {
            start_byte: 3,
            old_end_byte: 3,
            new_end_byte: 8,
            start_position: origin,
            old_end_position: origin,
            new_end_position: origin,
        };
        assert_eq!(
            super::classify_typed_step(&(3..3), &insertion, "", "hello"),
            Some(MacroStep::ReplaceSelection {
                text: "hello".to_string()
            })
        );

        let backspace = InputEdit {
            start_byte: 2,
            old_end_byte: 5,
            new_end_byte: 2,
            start_position: origin,
            old_end_position: origin,
            new_end_position: origin,
        };
        // Caret at the removed range's end: backspace.
        assert_eq!(
            super::classify_typed_step(&(5..5), &backspace, "abc", ""),
            Some(MacroStep::Backspace { count: 3 })
        );
        // Caret at the removed range's start: forward delete.
        assert_eq!(
            super::classify_typed_step(&(2..2), &backspace, "abc", ""),
            Some(MacroStep::DeleteForward { count: 3 })
        );
        // The removal covered the previous selection exactly: a cut or
        // selection delete.
        assert_eq!(
            super::classify_typed_step(&(2..5), &backspace, "abc", ""),
            Some(MacroStep::DeleteSelection)
        );
    }

    #[test]
    fn macro_command_conversions_round_trip() {
        use super::{LineOperation, SortMode, SortOptions};

        let sort = SortOptions {
            order: super::SortOrder::Descending,
            mode: SortMode::Lexicographic,
            case_insensitive: true,
            ..SortOptions::default()
        };
        match super::sort_options_into_macro(&sort) {
            super::MacroCommand::Sort {
                order,
                mode,
                case_insensitive,
            } => {
                assert_eq!(order, super::SortOrderKind::Descending);
                assert_eq!(mode, super::SortModeKind::Lexicographic);
                assert!(case_insensitive);
            }
            other => panic!("unexpected macro command: {other:?}"),
        }

        assert_eq!(
            super::line_operation_from_macro(super::LineOp::Split { columns: 42 }),
            LineOperation::Split { columns: 42 }
        );
        match super::line_operation_into_macro(&LineOperation::Split { columns: 42 }) {
            super::MacroCommand::Line {
                line: super::LineOp::Split { columns },
            } => assert_eq!(columns, 42),
            other => panic!("unexpected macro command: {other:?}"),
        }
    }

    #[test]
    fn a_write_protected_file_is_detected_from_its_attributes() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let path = dir.path().join("locked.txt");
        std::fs::write(&path, "contents").expect("write");

        assert!(
            !file_is_read_only(&path),
            "a normal writable file is not read-only"
        );
        assert!(
            !file_is_read_only(&dir.path().join("missing.txt")),
            "a missing file is writable, the save flow creates it"
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444))
                .expect("strip the write bits");
        }
        #[cfg(windows)]
        {
            // `Permissions::from_readonly` is nightly-only; reading the
            // current attributes and flipping the stable `set_readonly`
            // switch works on every toolchain the CI can run.
            let mut permissions = std::fs::metadata(&path)
                .expect("read the attributes")
                .permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(&path, permissions).expect("set the read-only attribute");
        }
        assert!(
            file_is_read_only(&path),
            "the operating system's read-only attribute is detected"
        );
    }

    #[test]
    fn backup_paths_follow_the_reference_naming() {
        let backup = BackupPreferences {
            on_save: BackupOnSave::Simple,
            ..BackupPreferences::default()
        };
        assert_eq!(
            backup_file_path(&backup, Path::new("/work/docs/notes.txt"), "ignored"),
            Some(PathBuf::from("/work/docs/notes.txt.bak")),
            "simple backups sit beside the file and ignore the stamp"
        );

        let backup = BackupPreferences {
            on_save: BackupOnSave::Verbose,
            ..BackupPreferences::default()
        };
        assert_eq!(
            backup_file_path(
                &backup,
                Path::new("/work/docs/notes.txt"),
                "2026-12-21_030405"
            ),
            Some(PathBuf::from(
                "/work/docs/nppBackup/notes.txt.2026-12-21_030405.bak"
            )),
            "verbose backups nest into nppBackup with the timestamp"
        );

        // The custom directory replaces the file's own folder; verbose
        // still nests into nppBackup inside it.
        let backup = BackupPreferences {
            on_save: BackupOnSave::Verbose,
            use_custom_directory: true,
            custom_directory: "/vault".to_string(),
        };
        assert_eq!(
            backup_file_path(&backup, Path::new("/work/docs/notes.txt"), "s"),
            Some(PathBuf::from("/vault/nppBackup/notes.txt.s.bak"))
        );
        let backup = BackupPreferences {
            on_save: BackupOnSave::Simple,
            use_custom_directory: true,
            custom_directory: "/vault".to_string(),
        };
        assert_eq!(
            backup_file_path(&backup, Path::new("/work/docs/notes.txt"), "s"),
            Some(PathBuf::from("/vault/notes.txt.bak"))
        );
    }

    #[test]
    fn disabled_or_unlocatable_backups_yield_no_path() {
        let backup = BackupPreferences::default();
        assert_eq!(
            backup_file_path(&backup, Path::new("/work/notes.txt"), "s"),
            None,
            "the reference's default makes no backup"
        );

        let backup = BackupPreferences {
            on_save: BackupOnSave::Simple,
            ..BackupPreferences::default()
        };
        // A bare relative file name has no directory to place the backup
        // beside; the save proceeds without one.
        assert_eq!(backup_file_path(&backup, Path::new("notes.txt"), "s"), None);
    }

    /// A test symbol: a name, an optional class, and its position.
    fn symbol(name: &str, class: Option<&str>, position: usize) -> ParsedFunction {
        ParsedFunction {
            name: name.to_owned(),
            class: class.map(str::to_owned),
            position,
        }
    }

    #[test]
    fn function_list_rows_group_consecutive_class_runs() {
        let entries = [
            symbol("main", None, 0),
            symbol("init", Some("Widget"), 10),
            symbol("refresh", Some("Widget"), 20),
            symbol("after", None, 30),
            symbol("value", Some("Gadget"), 40),
        ];
        let rows = function_list_rows(&entries, false, "");
        let plain = rows
            .iter()
            .map(|row| match row {
                FunctionListRow::Group(name) => format!("[{name}]"),
                FunctionListRow::Symbol { name, .. } => name.clone(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            plain,
            vec![
                "main".to_owned(),
                "[Widget]".to_owned(),
                "init".to_owned(),
                "refresh".to_owned(),
                "after".to_owned(),
                "[Gadget]".to_owned(),
                "value".to_owned(),
            ],
            "runs of one class become a header plus its symbols, top-level rows stay bare where they appear"
        );
    }

    #[test]
    fn function_list_sort_reorders_within_groups_only() {
        let entries = [
            symbol("zulu", Some("A"), 0),
            symbol("alpha", Some("A"), 10),
            symbol("mike", None, 20),
            symbol("bravo", Some("B"), 30),
            symbol("delta", Some("B"), 40),
        ];
        let rows = function_list_rows(&entries, true, "");
        let plain = rows
            .iter()
            .map(|row| match row {
                FunctionListRow::Group(name) => format!("[{name}]"),
                FunctionListRow::Symbol { name, .. } => name.clone(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            plain,
            vec![
                "[A]".to_owned(),
                "alpha".to_owned(),
                "zulu".to_owned(),
                "mike".to_owned(),
                "[B]".to_owned(),
                "bravo".to_owned(),
                "delta".to_owned(),
            ],
            "sorting reorders symbols within their group, keeping each group's first-appearance place"
        );
    }

    #[test]
    fn function_list_filter_lists_matches_flat_and_case_insensitively() {
        let entries = [
            symbol("refresh", Some("Widget"), 20),
            symbol("main", None, 0),
            symbol("draw_frame", Some("Widget"), 40),
        ];
        let rows = function_list_rows(&entries, false, "  REFRESH ");
        let positions = rows
            .iter()
            .map(|row| match row {
                FunctionListRow::Symbol { position, .. } => *position,
                FunctionListRow::Group(_) => panic!("filtered rows are flat"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            positions,
            vec![20],
            "the trimmed, case-insensitive filter matches"
        );

        let rows = function_list_rows(&entries, true, "f");
        let names = rows
            .iter()
            .map(|row| match row {
                FunctionListRow::Symbol { name, .. } => name.clone(),
                FunctionListRow::Group(_) => panic!("filtered rows are flat"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec!["draw_frame".to_owned(), "refresh".to_owned()],
            "a sorted filtered list orders the matches A to Z"
        );
    }

    #[test]
    fn yaml_has_no_function_list_parser_like_the_reference() {
        assert_eq!(
            function_list_language(LanguageChoice::Yaml),
            None,
            "the reference ships no YAML rule set"
        );
        for (choice, label) in [
            (LanguageChoice::Rust, "Rust"),
            (LanguageChoice::Python, "Python"),
            (LanguageChoice::JavaScript, "JavaScript"),
            (LanguageChoice::TypeScript, "TypeScript"),
            (LanguageChoice::Cpp, "C++"),
            (LanguageChoice::Toml, "TOML"),
        ] {
            assert_eq!(
                function_list_language(choice).map(|language| language.label()),
                Some(label),
                "every shipped language with highlighting maps to a rule set"
            );
        }
    }

    #[test]
    fn an_empty_switcher_query_lists_tabs_then_unopened_recents() {
        let tabs = vec![
            (
                1usize,
                "gamma.txt".to_string(),
                "/tmp/gamma.txt".to_string(),
            ),
            (0usize, "alpha.rs".to_string(), "/src/alpha.rs".to_string()),
        ];
        let recents = vec![
            PathBuf::from("/tmp/gamma.txt"),
            PathBuf::from("/docs/notes.md"),
        ];
        let rows = build_switcher_rows("", &tabs, &recents);
        // The open tabs come first in the caller's order (active first),
        // the recent file that is not open follows, and the recent file
        // that IS open does not appear twice.
        let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, vec!["gamma.txt", "alpha.rs", "notes.md"]);
        assert_eq!(rows[0].target, SwitcherTarget::Tab(1));
        assert_eq!(rows[1].target, SwitcherTarget::Tab(0));
        assert_eq!(
            rows[2].target,
            SwitcherTarget::Recent(PathBuf::from("/docs/notes.md"))
        );
    }

    #[test]
    fn a_switcher_query_ranks_matches_and_drops_the_rest() {
        let tabs = vec![
            (0usize, "main.rs".to_string(), "/src/main.rs".to_string()),
            (1usize, "notes.md".to_string(), "/docs/notes.md".to_string()),
        ];
        let recents = vec![PathBuf::from("/src/mane_parser.rs")];
        let rows = build_switcher_rows("main", &tabs, &recents);
        // All three contain the letters in order; the exact-name prefix
        // match leads, and every row keeps its target.
        assert!(!rows.is_empty());
        assert_eq!(rows[0].label, "main.rs");
        assert!(rows.iter().all(|row| {
            matches!(
                row.target,
                SwitcherTarget::Tab(_) | SwitcherTarget::Recent(_)
            )
        }));
        // The query's footprint is recorded for highlighting.
        assert!(!rows[0].label_hits.is_empty());
        // A query matching nothing keeps only the rows it matches.
        let rows = build_switcher_rows("zzzz", &tabs, &recents);
        assert!(rows.is_empty());
    }

    #[test]
    fn switcher_row_highlights_sit_on_character_boundaries() {
        let tabs = vec![(0usize, "café.rs".to_string(), "/tmp/café.rs".to_string())];
        let rows = build_switcher_rows("cf", &tabs, &[]);
        let row = &rows[0];
        // Every highlight offset names a real character boundary.
        for &hit in &row.label_hits {
            assert!(
                row.label.is_char_boundary(hit),
                "offset {hit} in {} is not a boundary",
                row.label
            );
        }
    }

    #[test]
    fn a_restored_caret_clamps_into_the_document() {
        let rope = Rope::from_str("hello");
        // A remembered offset past the (possibly shorter) file sits at
        // the end.
        assert_eq!(restore_caret_offset(999, &rope), Some(5));
        assert_eq!(restore_caret_offset(3, &rope), Some(3));
        assert_eq!(restore_caret_offset(0, &rope), Some(0));
        // An empty buffer has nowhere to land.
        assert_eq!(restore_caret_offset(0, &Rope::from_str("")), None);
        // An offset inside a multi-byte character moves to the boundary
        // at or before it.
        let euro = Rope::from_str("a\u{20ac}b");
        assert_eq!(restore_caret_offset(2, &euro), Some(1));
    }

    /// The served languages' pair openers, via the config module's pure
    /// constructors: the registrations are data, so the check needs no
    /// GPUI application.
    fn served_pair_names() -> Vec<(&'static str, Vec<String>)> {
        use crate::language_config as configs;
        vec![
            ("rust", configs::test_pair_openers(configs::rust_config())),
            (
                "python",
                configs::test_pair_openers(configs::python_config()),
            ),
            (
                "cpp",
                configs::test_pair_openers(configs::c_family_config()),
            ),
            (
                "javascript",
                configs::test_pair_openers(configs::script_config()),
            ),
            (
                "typescript",
                configs::test_pair_openers(configs::script_config()),
            ),
            ("toml", configs::test_pair_openers(configs::data_config())),
            ("yaml", configs::test_pair_openers(configs::data_config())),
        ]
    }

    #[test]
    fn language_editing_configs_refine_the_stack_defaults() {
        // The configs are pure data, so the registrations can be checked
        // without a GPUI application: rust's lifetime apostrophe never
        // pairs, python's docstring delimiter does.
        let pairs = served_pair_names();
        let openers = |name: &str| -> Vec<String> {
            pairs
                .iter()
                .find(|(served, _)| *served == name)
                .map(|(_, openers)| openers.clone())
                .expect("the language is served")
        };
        let rust = openers("rust");
        assert!(rust.contains(&"\"".to_string()), "rust pairs double quotes");
        assert!(
            !rust.contains(&"'".to_string()),
            "rust never auto-closes the lifetime apostrophe"
        );
        assert!(
            openers("python").contains(&"\"\"\"".to_string()),
            "python pairs the docstring delimiter"
        );
        assert!(
            openers("javascript").contains(&"`".to_string()),
            "the script family pairs template literals"
        );
    }

    #[test]
    fn the_reorder_keeps_the_dragged_tab_active() {
        // [A,B,C]: dragging A onto the last slot carries the selection.
        assert_eq!(active_after_reorder(0, 0, 2), 2);
        // Dragging the last tab before the middle one shifts the middle
        // tab one slot right, where the drop inserted.
        assert_eq!(active_after_reorder(1, 2, 0), 2);
        // A background tab between the endpoints slides one slot left.
        assert_eq!(active_after_reorder(1, 0, 2), 0);
        assert_eq!(active_after_reorder(1, 0, 1), 0);
        // The dragged tab is active: it follows itself to the front.
        assert_eq!(active_after_reorder(2, 2, 0), 0);
        // A same-slot move changes nothing.
        assert_eq!(active_after_reorder(1, 1, 1), 1);
        assert_eq!(active_after_reorder(2, 1, 1), 2);
    }
}
