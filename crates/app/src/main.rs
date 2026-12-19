//! Application entry: startup content resolution, menus, keybindings, and
//! the main window.

mod shell;

use std::env;
use std::path::{Path, PathBuf};

use gpui_kit::{
    assets::Assets,
    component::TitleBar,
    component::input::{Copy, Cut, Paste, Redo, Search, SelectAll, Undo},
    *,
};

use npp_core::{Document, DocumentError};
use npp_settings::{Preferences, PreferencesStore, SessionState, SessionStore};

use shell::{
    APP_NAME, AppShell, NewFile, OpenFile, OpenedDocument, Quit, Save, SaveAs, StartupDocument,
    ToggleLineNumbers, ToggleWordWrap,
};

/// Load the file named on the command line, if any.
///
/// Decoding is strict and ambiguous files are refused, matching the document
/// core's contract: detection reports what it can prove, and a file whose
/// encoding cannot be determined confidently is not silently re-labelled.
/// The encoding picker that would let a user resolve an ambiguity
/// interactively does not exist yet, so the file is reported and skipped.
fn load_startup_document(path: &str) -> StartupDocument {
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
            StartupDocument {
                text,
                opened: Some(OpenedDocument {
                    path: PathBuf::from(path),
                    detection,
                    selected: None,
                }),
            }
        }
        Err(problem) => {
            eprintln!("{problem}");
            StartupDocument {
                text: String::new(),
                opened: None,
            }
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

/// What the window opens with: the file named on the command line wins; when
/// none is given and session restore is enabled, the first file of the last
/// session reopens. Otherwise a fresh untitled buffer starts.
fn resolve_startup_content(
    argument: Option<&str>,
    preferences: &Preferences,
    session: &SessionState,
) -> StartupDocument {
    match argument {
        Some(path) => load_startup_document(path),
        None if preferences.general.restore_last_session => session
            .last_open_files
            .first()
            .map_or_else(untitled_document, |path| {
                load_startup_document(&path.to_string_lossy())
            }),
        None => untitled_document(),
    }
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
    ]);
}

/// The application menu bar. On platforms without a native menu bar the
/// in-application `AppMenuBar` renders these definitions.
fn register_menus(cx: &mut App) {
    cx.set_menus(vec![
        Menu {
            name: "File".into(),
            disabled: false,
            items: vec![
                MenuItem::action("New", NewFile),
                MenuItem::action("Open…", OpenFile),
                MenuItem::separator(),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::separator(),
                MenuItem::action("Exit", Quit),
            ],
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
                MenuItem::separator(),
                MenuItem::action("Select All", SelectAll),
            ],
        },
        Menu {
            name: "Search".into(),
            disabled: false,
            items: vec![MenuItem::action("Search…", Search)],
        },
        Menu {
            name: "View".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Line Numbers", ToggleLineNumbers),
                MenuItem::action("Word Wrap", ToggleWordWrap),
            ],
        },
    ]);
}

fn main() {
    let argument = env::args().nth(1);
    let (preferences, problem) = load_preferences();
    if let Some(problem) = &problem {
        eprintln!("{problem}");
    }
    let (session, session_problem) = load_session(&preferences);
    if let Some(problem) = &session_problem {
        eprintln!("{problem}");
    }

    let startup = resolve_startup_content(argument.as_deref(), &preferences, &session);
    let title = initial_title(&startup);

    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        cx.activate(true);
        register_keybindings(cx);
        register_menus(cx);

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
            cx.new(|cx| AppShell::new(startup, preferences, session, session_store, window, cx))
        })
        .detach_and_log_err(cx);
    });
}
