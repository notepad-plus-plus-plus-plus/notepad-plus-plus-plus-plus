//! Application entry: startup content resolution, menus, keybindings, and
//! the main window.

mod char_panel;
mod clipboard_history;
mod language_config;
mod plugin_bridge;
mod shell;
mod syntax_bridge;
mod themes;
pub mod update;
mod watch;
mod workspace;

use std::env;
use std::path::{Path, PathBuf};

use gpui_kit::{assets::AllAssets, component::TitleBar, *};

use npp_core::{Document, DocumentError};
use npp_settings::{LoadedSession, Preferences, PreferencesStore, SessionState, SessionStore};

use shell::{
    APP_NAME, AppShell, LaunchCursor, MenuBarState, OpenedDocument, Startup, StartupDocument,
    install_menus, restored_window_bounds,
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
            let text = npp_core::to_string(&document.into_text());
            Some(StartupDocument {
                text,
                opened: Some(OpenedDocument {
                    path: PathBuf::from(path),
                    detection,
                    selected: None,
                }),
                read_only: false,
                view: None,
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
        read_only: false,
        view: None,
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
/// `-nosession` asked to skip the last-session restore, the session file
/// `-openSession` points at, whether `-ro` opened the command-line files
/// read-only, and where `-n`/`-c`/`-p` asked the caret to start (the
/// reference's getNumberFromParam flags: attached numbers, `-p` winning
/// over the `-n`/`-c` pair, and an invalid or missing number meaning no
/// jump).
fn parse_launch_arguments(arguments: &[String]) -> LaunchArguments {
    let mut files = Vec::new();
    let mut nosession = false;
    let mut open_session: Option<String> = None;
    let mut read_only = false;
    let mut line: Option<u64> = None;
    let mut column: Option<u64> = None;
    let mut position: Option<u64> = None;
    let mut flags = arguments.iter();
    while let Some(argument) = flags.next() {
        if let Some(rest) = argument.strip_prefix("-openSession")
            && rest.is_empty()
        {
            open_session = flags.next().cloned();
            continue;
        }
        if let Some(number) = number_after_flag(argument, "-n") {
            line = line.or(Some(number));
            continue;
        }
        if let Some(number) = number_after_flag(argument, "-c") {
            column = column.or(Some(number));
            continue;
        }
        if let Some(number) = number_after_flag(argument, "-p") {
            position = position.or(Some(number));
            continue;
        }
        match argument.as_str() {
            "-nosession" => nosession = true,
            // The reference's read-only launch flag for the command-line
            // files. Its stronger `-fullReadOnly…` modes have no
            // counterpart here yet.
            "-ro" => read_only = true,
            other => files.push(other.to_string()),
        }
    }
    // `-p` wins over `-n`/`-c`; a `-c` without `-n` is no jump at all,
    // exactly the reference's lineNumber/columnNumber guards.
    let cursor = if let Some(position) = position {
        Some(LaunchCursor::Position(position as usize))
    } else {
        line.map(|line| LaunchCursor::LineColumn { line, column })
    };
    LaunchArguments {
        files,
        nosession,
        open_session,
        read_only,
        cursor,
    }
}

/// The parts of the command line the startup acts on.
struct LaunchArguments {
    files: Vec<String>,
    nosession: bool,
    open_session: Option<String>,
    read_only: bool,
    cursor: Option<LaunchCursor>,
}

/// The number attached to a `-x` flag, the reference's getNumberFromParam:
/// `-n10` carries 10, a non-number or missing digit means the flag is not
/// present.
fn number_after_flag(argument: &str, flag: &str) -> Option<u64> {
    argument.strip_prefix(flag)?.parse().ok()
}

/// Loads the session file `-openSession` names, reporting problems to the
/// terminal like the other startup diagnostics. A missing or broken file
/// leaves the normal session in charge.
fn load_session_override(path: &str) -> Option<SessionState> {
    match SessionStore::at(path).load(u32::MAX) {
        Ok(LoadedSession::Restored { session }) => Some(*session),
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
/// `-ro` marks those command-line files read-only without touching the
/// restored ones. Without arguments, `-openSession` names a session file
/// whose documents reopen; otherwise, with session restore enabled, every
/// file of the last session reopens in its own tab (unreadable files are
/// skipped); `-nosession` skips both and starts fresh. Without any of
/// that, a fresh untitled buffer starts.
fn resolve_startup_documents(
    arguments: &[String],
    read_only: bool,
    preferences: &Preferences,
    session: &SessionState,
    session_override: Option<&SessionState>,
) -> Vec<StartupDocument> {
    let documents = resolve_startup_documents_inner(
        arguments,
        read_only,
        preferences,
        session,
        session_override,
    );
    // A file the session remembers a reading position for comes back with
    // its caret and viewport, whatever path the document arrived through
    // (restored session, -openSession, or a command-line re-open of a
    // file the editor held before). Untitled buffers carry no position.
    documents
        .into_iter()
        .map(|mut document| {
            if let Some(opened) = &document.opened {
                document.view = session.view_state_for(&opened.path);
            }
            document
        })
        .collect()
}

fn resolve_startup_documents_inner(
    arguments: &[String],
    read_only: bool,
    preferences: &Preferences,
    session: &SessionState,
    session_override: Option<&SessionState>,
) -> Vec<StartupDocument> {
    if !arguments.is_empty() {
        let opened: Vec<StartupDocument> = arguments
            .iter()
            .filter_map(|path| load_startup_document(path))
            // `-ro` marks only the command-line files read-only, like the
            // reference's flag: restored session files stay editable.
            .map(|mut document| {
                document.read_only = read_only;
                document
            })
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
fn main() {
    // `-v`/`--version` prints the version and exits before anything
    // opens, like the reference's `-v`: the release pipeline runs it
    // to confirm a package's stamped version matches its tag.
    if env::args().any(|argument| argument == "-v" || argument == "--version") {
        let identity = npp_updater::current_build_identity();
        let kind = match identity.kind {
            npp_updater::BuildKind::Official => "official build",
            npp_updater::BuildKind::Development => "development build",
        };
        println!("{APP_NAME} {} ({kind})", identity.version);
        return;
    }
    // Every path after the program name opens in its own tab; `-nosession`
    // skips the last-session restore, `-openSession <file>` loads a named
    // session instead, `-ro` opens the command-line files read-only, and
    // `-n`/`-c`/`-p` place the caret, the reference's startup flags.
    let raw_arguments: Vec<String> = env::args().skip(1).collect();
    let launch = parse_launch_arguments(&raw_arguments);
    let LaunchArguments {
        files: arguments,
        nosession,
        open_session,
        read_only,
        cursor: startup_cursor,
    } = launch;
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
        // The override's window placement wins too: a named session reopens
        // with the geometry it was saved with, and `-nosession`'s empty
        // override starts centered.
        session.window_bounds = effective.window_bounds;
    }
    let startup = resolve_startup_documents(
        &arguments,
        read_only,
        &preferences,
        &session,
        session_override.as_ref(),
    );
    let title = initial_title(&startup[0]);

    gpui_kit::application()
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            // The served languages' editing configurations (auto-closing
            // pairs, brackets) register once, before the first window
            // opens: they land on top of the editor stack's defaults and
            // every editor reads them from its first edit.
            language_config::install_language_configs(cx);
            // The saved colour scheme applies from the first frame; System
            // follows the operating system's light or dark preference, and
            // the Theme Gallery's named schemes register before it applies.
            themes::install_builtin_themes(cx);
            themes::apply_theme(preferences.editor.theme, cx);
            // The saved editor font applies from the first frame too:
            // every editor renders with the theme's monospace settings,
            // so the preference lands there (Preferences applies the
            // same helper when its edits are confirmed).
            themes::apply_editor_font(
                &preferences.editor.font_family,
                preferences.editor.font_size,
                cx,
            );
            cx.activate(true);
            shell::register_keybindings(
                cx,
                &preferences.shortcuts,
                &preferences.automation.macros,
                &preferences.automation.run_commands,
            );
            install_menus(
                MenuBarState {
                    recent_files: session.recent_files.clone(),
                    recording_macro: false,
                    has_recorded_macro: false,
                    macros: preferences.automation.macros.clone(),
                    run_commands: preferences.automation.run_commands.clone(),
                    // The plugin submenus appear when the off-thread scan
                    // completes and refresh_menus rebuilds the state.
                    plugin_menus: Vec::new(),
                },
                cx,
            );

            let mut options = TitleBar::window_options();
            // The remembered placement returns exactly as the last exit left
            // it — windowed, maximized, or full screen — like the reference's
            // remembered window position; a session without geometry (or one
            // whose rectangle was unusable) centers a default-sized window.
            options.window_bounds = Some(
                session
                    .window_bounds
                    .and_then(restored_window_bounds)
                    .unwrap_or_else(|| {
                        WindowBounds::Windowed(Bounds::centered(
                            None,
                            size(px(1280.), px(800.)),
                            cx,
                        ))
                    }),
            );
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(title);
            }

            gpui_kit::open_window(options, cx, move |window, cx| {
                let session_store = SessionStore::user_default().ok();
                let backup = npp_settings::BackupStore::user_default().ok();
                let shell = cx.new(|cx| {
                    AppShell::new(
                        Startup {
                            documents: startup,
                            cursor: startup_cursor,
                        },
                        preferences,
                        session,
                        session_store,
                        backup,
                        window,
                        cx,
                    )
                });
                // The plugin bridge starts after the shell entity exists:
                // the window sinks hold the plugin set's address, which is
                // stable only at the entity's field. The bridge is inert
                // where the plugin ABI does not exist.
                shell.update(cx, |shell, cx| shell.start_plugin_bridge(window, cx));
                shell
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::{LaunchCursor, parse_launch_arguments};

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn plain_paths_open_as_documents() {
        let launch = parse_launch_arguments(&args(&["a.txt", "/tmp/b.md"]));
        assert_eq!(launch.files, args(&["a.txt", "/tmp/b.md"]));
        assert!(!launch.nosession);
        assert_eq!(launch.open_session, None);
        assert!(!launch.read_only);
        assert_eq!(launch.cursor, None);
    }

    #[test]
    fn nosession_flag_is_recognized_and_not_a_path() {
        let launch = parse_launch_arguments(&args(&["-nosession"]));
        assert!(launch.files.is_empty());
        assert!(launch.nosession);
        assert_eq!(launch.open_session, None);
    }

    #[test]
    fn open_session_consumes_the_following_path() {
        let launch = parse_launch_arguments(&args(&["-openSession", "work.session", "a.txt"]));
        assert_eq!(launch.files, args(&["a.txt"]));
        assert!(!launch.nosession);
        assert_eq!(launch.open_session.as_deref(), Some("work.session"));
    }

    #[test]
    fn open_session_without_a_path_is_dropped() {
        let launch = parse_launch_arguments(&args(&["-openSession"]));
        assert!(launch.files.is_empty());
        assert_eq!(launch.open_session, None);
    }

    #[test]
    fn read_only_flag_marks_only_launch_files() {
        let launch = parse_launch_arguments(&args(&["-ro", "a.txt"]));
        assert!(launch.read_only);
        assert_eq!(launch.files, args(&["a.txt"]));
    }

    #[test]
    fn attached_line_and_column_numbers_place_the_caret() {
        let launch = parse_launch_arguments(&args(&["-n42", "-c3", "a.txt"]));
        assert_eq!(
            launch.cursor,
            Some(LaunchCursor::LineColumn {
                line: 42,
                column: Some(3)
            })
        );
    }

    #[test]
    fn a_line_number_alone_places_the_caret_at_the_column_one() {
        let launch = parse_launch_arguments(&args(&["-n7", "a.txt"]));
        assert_eq!(
            launch.cursor,
            Some(LaunchCursor::LineColumn {
                line: 7,
                column: None
            })
        );
    }

    #[test]
    fn the_position_flag_wins_over_the_line_and_column_pair() {
        let launch = parse_launch_arguments(&args(&["-p100", "-n5", "-c3", "a.txt"]));
        assert_eq!(launch.cursor, Some(LaunchCursor::Position(100)));
    }

    #[test]
    fn a_column_without_a_line_is_no_jump() {
        // The reference reads the column only as a companion to -n;
        // a lone -c is not a caret placement.
        let launch = parse_launch_arguments(&args(&["-c9", "a.txt"]));
        assert_eq!(launch.cursor, None);
        assert_eq!(launch.files, args(&["a.txt"]));
    }

    #[test]
    fn a_flag_without_digits_is_a_path_not_a_placement() {
        // getNumberFromParam requires digits attached to the flag; anything
        // else is a plain (probably wrong) path like the reference treats it.
        let launch = parse_launch_arguments(&args(&["-n", "-cx", "a.txt"]));
        assert_eq!(launch.files, args(&["-n", "-cx", "a.txt"]));
        assert_eq!(launch.cursor, None);
    }
}
