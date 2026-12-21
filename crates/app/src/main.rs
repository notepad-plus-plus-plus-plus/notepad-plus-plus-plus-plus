//! Application entry: startup content resolution, menus, keybindings, and
//! the main window.

mod char_panel;
mod clipboard_history;
mod shell;
mod watch;
mod workspace;

use std::env;
use std::path::{Path, PathBuf};

use gpui_kit::component::input::{Replace, Search};
use gpui_kit::component::theme::{Theme as UiTheme, ThemeMode};
use gpui_kit::{assets::Assets, component::TitleBar, *};

use npp_core::{Document, DocumentError};
use npp_settings::{
    LoadedSession, Preferences, PreferencesStore, SessionState, SessionStore, Theme,
};

use shell::{
    APP_NAME, AppShell, DeleteCurrentLine, DuplicateLine, FindInFiles, FindNext, FindPrevious,
    GoToLine, GoToMatchingBrace, JoinLines, Lowercase, MenuBarState, MoveLinesDown, MoveLinesUp,
    NewFile, NextBookmark, NextTab, OpenDocumentSwitcher, OpenFile, OpenRunDialog, OpenedDocument,
    PlaybackRecordedMacro, PreviousBookmark, PreviousTab, ReloadFile, ReplaceInFiles,
    RestoreClosedFile, Save, SaveAs, SelectMatchingBraces, SentenceCase, SentenceCaseBlend,
    SplitLines, StartupDocument, TitleCase, TitleCaseBlend, ToggleBookmark, ToggleFullScreen,
    ToggleLineComment, ToggleMacroRecording, Uppercase, ZoomIn, ZoomOut, ZoomReset, install_menus,
};

/// Decodes `path` strictly. A file that cannot be read or decoded yields
/// `None` and is skipped by session restore (already reported to stderr),
/// and a command-line path the shell cannot open is skipped the same way.
fn load_startup_document(path: &str) -> Option<StartupDocument> {
    let loaded = std::fs::read(path)
        .map_err(|error| format!("could not read {path}: {error}"))
        .and_then(|bytes| {
            Document::from_bytes(&bytes)
                .map_err(|error: DocumentError| format!("could not open {path}: {error}"))
        });

    match loaded {
        Ok(document) => {
            let detection = document.detection();
            let text = document.into_rope().to_string();
            Some(StartupDocument {
                text,
                opened: Some(OpenedDocument {
                    path: PathBuf::from(path),
                    detection,
                    selected: None,
                }),
            })
        }
        Err(problem) => {
            eprintln!("{problem}");
            None
        }
    }
}

/// The empty startup document: a fresh untitled buffer.
fn untitled_document() -> StartupDocument {
    StartupDocument {
        text: String::new(),
        opened: None,
    }
}

/// Load the user's saved preferences.
///
/// A missing settings file is the normal first run and yields the built-in
/// defaults. A malformed file must not take the editor down: the defaults
/// apply and the problem is reported, while the file on disk is left for the
/// user to fix or replace. A file written by a newer application version is
/// reported the same way instead of being silently overwritten.
fn load_preferences() -> (Preferences, Option<String>) {
    let Ok(store) = PreferencesStore::user_default() else {
        // No platform configuration directory; defaults still work.
        return (Preferences::default(), None);
    };
    let (preferences, problem) = store.load_or_default();
    let problem = problem.map(|error| {
        format!(
            "could not read settings from {}: {error}",
            store.path().display()
        )
    });
    (preferences, problem)
}

/// Load the saved session state (recent files, last open files).
///
/// Same recovery contract as the preferences file: missing means empty,
/// malformed is reported and left untouched, and the application continues
/// with an empty session either way.
fn load_session(preferences: &Preferences) -> (SessionState, Option<String>) {
    let Ok(store) = SessionStore::user_default() else {
        return (SessionState::default(), None);
    };
    let (session, problem) = store.load_or_default(preferences.general.recent_files_limit);
    let problem = problem.map(|error| {
        format!(
            "could not read session state from {}: {error}",
            store.path().display()
        )
    });
    (session, problem)
}

/// The command line split into its parts: the file paths to open, whether
/// `-nosession` asked to skip the last-session restore, and the session
/// file `-openSession` points at.
fn parse_launch_arguments(arguments: &[String]) -> (Vec<String>, bool, Option<String>) {
    let mut files = Vec::new();
    let mut nosession = false;
    let mut open_session: Option<String> = None;
    let mut flags = arguments.iter();
    while let Some(argument) = flags.next() {
        match argument.as_str() {
            "-nosession" => nosession = true,
            "-openSession" => open_session = flags.next().cloned(),
            other => files.push(other.to_string()),
        }
    }
    (files, nosession, open_session)
}

/// Loads the session file `-openSession` names, reporting problems to the
/// terminal like the other startup diagnostics. A missing or broken file
/// leaves the normal session in charge.
fn load_session_override(path: &str) -> Option<SessionState> {
    match SessionStore::at(path).load(u32::MAX) {
        Ok(LoadedSession::Restored { session }) => Some(session),
        Ok(LoadedSession::Defaults) => {
            eprintln!("could not open session {path}: the file does not exist");
            None
        }
        Err(error) => {
            eprintln!("could not open session {path}: {error}");
            None
        }
    }
}

/// What the window opens with.
///
/// Every path named on the command line opens in its own tab, like the
/// reference's command line; unreadable paths are reported and skipped, and
/// only when every requested path fails does a fresh untitled buffer start.
/// Without arguments, `-openSession` names a session file whose documents
/// reopen; otherwise, with session restore enabled, every file of the last
/// session reopens in its own tab (unreadable files are skipped);
/// `-nosession` skips both and starts fresh. Without any of that, a fresh
/// untitled buffer starts.
fn resolve_startup_documents(
    arguments: &[String],
    preferences: &Preferences,
    session: &SessionState,
    session_override: Option<&SessionState>,
) -> Vec<StartupDocument> {
    if !arguments.is_empty() {
        let opened: Vec<StartupDocument> = arguments
            .iter()
            .filter_map(|path| load_startup_document(path))
            .collect();
        return if opened.is_empty() {
            vec![untitled_document()]
        } else {
            opened
        };
    }
    if let Some(override_session) = session_override
        && !override_session.last_open_files.is_empty()
    {
        let restored: Vec<StartupDocument> = override_session
            .last_open_files
            .iter()
            .filter_map(|path| load_startup_document(&path.to_string_lossy()))
            .collect();
        if !restored.is_empty() {
            return restored;
        }
    }
    if !nosession_requested(session_override)
        && preferences.general.restore_last_session
        && !session.last_open_files.is_empty()
    {
        let restored: Vec<StartupDocument> = session
            .last_open_files
            .iter()
            .filter_map(|path| load_startup_document(&path.to_string_lossy()))
            .collect();
        if !restored.is_empty() {
            return restored;
        }
    }
    vec![untitled_document()]
}

/// Whether the session restore must be skipped: an explicit `-nosession`
/// arrives as an empty override session, `-openSession` replaces the last
/// session rather than adding to it.
fn nosession_requested(session_override: Option<&SessionState>) -> bool {
    session_override
        .map(|override_session| override_session.last_open_files.is_empty())
        .unwrap_or(false)
}

/// The taskbar/window title before the shell renders.
fn initial_title(startup: &StartupDocument) -> SharedString {
    let name = startup.opened.as_ref().map_or_else(
        || "Untitled".to_string(),
        |document| {
            Path::new(&document.path).file_name().map_or_else(
                || document.path.to_string_lossy().into_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
        },
    );
    format!("{name} — {APP_NAME}").into()
}

/// Global keybindings for the shell actions. The editor keeps its own
/// bindings in the `Input` context; these are context-free so they work
/// while the editor has focus.
fn register_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewFile, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-shift-s", SaveAs, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-g", GoToLine, None),
        KeyBinding::new("ctrl-f", Search, None),
        KeyBinding::new("ctrl-h", Replace, None),
        // Find Next / Find Previous repeat the last search, the reference's
        // F3 and Shift+F3.
        KeyBinding::new("f3", FindNext, None),
        KeyBinding::new("shift-f3", FindPrevious, None),
        // Find in Files and Replace in Files, the reference's defaults.
        KeyBinding::new("ctrl-shift-f", FindInFiles, None),
        KeyBinding::new("ctrl-shift-h", ReplaceInFiles, None),
        KeyBinding::new("ctrl-r", ReloadFile, None),
        // Toggle Full Screen, the reference's F11.
        KeyBinding::new("f11", ToggleFullScreen, None),
        // Search commands with reference defaults: Ctrl+B goes to the
        // matching brace, Ctrl+Alt+B selects both braces.
        KeyBinding::new("ctrl-b", GoToMatchingBrace, None),
        // Toggle Line Comment, the reference's Ctrl+Q default.
        KeyBinding::new("ctrl-q", ToggleLineComment, None),
        KeyBinding::new("ctrl-alt-b", SelectMatchingBraces, None),
        // Tab-cycling defaults; the editor keeps its own Ctrl+Tab uses, so
        // these sit on the bare ctrl pair the reference leaves free.
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        // Restore Recent Closed File, the reference's Ctrl+Shift+T.
        KeyBinding::new("ctrl-shift-t", RestoreClosedFile, None),
        // The Windows dialog, the reference's Alt+W.
        KeyBinding::new("alt-w", OpenDocumentSwitcher, None),
        // Bookmark defaults from the reference's shortcut table.
        KeyBinding::new("ctrl-f2", ToggleBookmark, None),
        KeyBinding::new("f2", NextBookmark, None),
        KeyBinding::new("shift-f2", PreviousBookmark, None),
        // Case conversion defaults, matching the reference's shortcut table.
        KeyBinding::new("ctrl-shift-u", Uppercase, None),
        KeyBinding::new("ctrl-u", Lowercase, None),
        KeyBinding::new("alt-u", TitleCase, None),
        KeyBinding::new("alt-shift-u", TitleCaseBlend, None),
        KeyBinding::new("ctrl-alt-u", SentenceCase, None),
        KeyBinding::new("ctrl-alt-shift-u", SentenceCaseBlend, None),
        // Line operation defaults from the reference's shortcut table:
        // Ctrl+D duplicate, Ctrl+J join, Ctrl+I split, Ctrl+Shift+Up/Down
        // move, Ctrl+Shift+L delete the current line.
        KeyBinding::new("ctrl-d", DuplicateLine, None),
        KeyBinding::new("ctrl-j", JoinLines, None),
        KeyBinding::new("ctrl-i", SplitLines, None),
        KeyBinding::new("ctrl-shift-up", MoveLinesUp, None),
        KeyBinding::new("ctrl-shift-down", MoveLinesDown, None),
        KeyBinding::new("ctrl-shift-l", DeleteCurrentLine, None),
        // Macro recording and playback defaults from the reference's
        // shortcut table: Ctrl+Shift+R toggles recording, Ctrl+Shift+P
        // plays the recorded macro back.
        KeyBinding::new("ctrl-shift-r", ToggleMacroRecording, None),
        KeyBinding::new("ctrl-shift-p", PlaybackRecordedMacro, None),
        // The Run prompt, the reference's F5.
        KeyBinding::new("f5", OpenRunDialog, None),
    ]);
}

fn main() {
    // Every path after the program name opens in its own tab; `-nosession`
    // skips the last-session restore and `-openSession <file>` loads a
    // named session instead, the reference's startup flags.
    let raw_arguments: Vec<String> = env::args().skip(1).collect();
    let (arguments, nosession, open_session) = parse_launch_arguments(&raw_arguments);
    let (preferences, problem) = load_preferences();
    if let Some(problem) = &problem {
        eprintln!("{problem}");
    }
    let (session, session_problem) = load_session(&preferences);
    if let Some(problem) = &session_problem {
        eprintln!("{problem}");
    }

    let session_override = open_session
        .and_then(|path| load_session_override(&path))
        .or_else(|| nosession.then(SessionState::new));
    // The Folder as Workspace panel follows the effective session, like the
    // reference: a named session restores its own workspace roots, and
    // `-nosession` starts with none, while the recent-files history stays
    // with the saved session either way.
    let mut session = session;
    if let Some(effective) = &session_override {
        session.workspace_roots = effective.workspace_roots.clone();
        session.workspace_expanded = effective.workspace_expanded.clone();
        session.workspace_selected = effective.workspace_selected.clone();
    }
    let startup = resolve_startup_documents(
        &arguments,
        &preferences,
        &session,
        session_override.as_ref(),
    );
    let title = initial_title(&startup[0]);

    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        // The saved colour scheme applies from the first frame; System
        // follows the operating system's light or dark preference.
        match preferences.editor.theme {
            Theme::Dark => UiTheme::change(ThemeMode::Dark, None, cx),
            Theme::Light => UiTheme::change(ThemeMode::Light, None, cx),
            Theme::System => UiTheme::sync_system_appearance(None, cx),
        }
        cx.activate(true);
        register_keybindings(cx);
        install_menus(
            MenuBarState {
                recent_files: session.recent_files.clone(),
                recording_macro: false,
                has_recorded_macro: false,
                macros: preferences.automation.macros.clone(),
                run_commands: preferences.automation.run_commands.clone(),
            },
            cx,
        );

        let mut options = TitleBar::window_options();
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.), px(800.)),
            cx,
        )));
        if let Some(titlebar) = options.titlebar.as_mut() {
            titlebar.title = Some(title);
        }

        gpui_kit::open_window(options, cx, move |window, cx| {
            let session_store = SessionStore::user_default().ok();
            let backup = npp_settings::BackupStore::user_default().ok();
            cx.new(|cx| {
                AppShell::new(
                    startup,
                    preferences,
                    session,
                    session_store,
                    backup,
                    window,
                    cx,
                )
            })
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::parse_launch_arguments;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn plain_paths_open_as_documents() {
        let (files, nosession, open_session) =
            parse_launch_arguments(&args(&["a.txt", "/tmp/b.md"]));
        assert_eq!(files, args(&["a.txt", "/tmp/b.md"]));
        assert!(!nosession);
        assert_eq!(open_session, None);
    }

    #[test]
    fn nosession_flag_is_recognized_and_not_a_path() {
        let (files, nosession, open_session) = parse_launch_arguments(&args(&["-nosession"]));
        assert!(files.is_empty());
        assert!(nosession);
        assert_eq!(open_session, None);
    }

    #[test]
    fn open_session_consumes_the_following_path() {
        let (files, nosession, open_session) =
            parse_launch_arguments(&args(&["-openSession", "work.session", "a.txt"]));
        assert_eq!(files, args(&["a.txt"]));
        assert!(!nosession);
        assert_eq!(open_session.as_deref(), Some("work.session"));
    }

    #[test]
    fn open_session_without_a_path_is_dropped() {
        let (files, _, open_session) = parse_launch_arguments(&args(&["-openSession"]));
        assert!(files.is_empty());
        assert_eq!(open_session, None);
    }
}
