use std::env;
use std::path::Path;

use gpui_kit::{
    assets::Assets,
    component::input::{Editor, EditorState},
    *,
};
use npp_core::{Document, DocumentError};
use npp_settings::{Preferences, PreferencesStore};

const APP_NAME: &str = "Notepad++++";

struct EditorWindow {
    editor: Entity<EditorState>,
}

impl Render for EditorWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Editor::new(&self.editor))
    }
}

/// Load the file named on the command line, if any.
///
/// Decoding is strict and ambiguous files are refused, matching the document
/// core's contract: detection reports what it can prove, and a file whose
/// encoding cannot be determined confidently is not silently re-labelled.
/// The encoding picker that would let a user resolve an ambiguity
/// interactively does not exist yet, so the file is reported and skipped.
fn load_startup_file(argument: Option<&str>) -> (String, Option<String>) {
    let Some(path) = argument else {
        return (String::new(), None);
    };

    let loaded = std::fs::read(path)
        .map_err(|err| format!("could not read {path}: {err}"))
        .and_then(|bytes| {
            Document::from_bytes(&bytes)
                .map(|document| document.into_rope().to_string())
                .map_err(|err: DocumentError| format!("could not open {path}: {err}"))
        });

    match loaded {
        Ok(text) => (text, None),
        Err(problem) => (String::new(), Some(problem)),
    }
}

/// The window title for the file being edited, if any.
fn window_title(argument: Option<&str>) -> SharedString {
    match argument {
        Some(path) => {
            let name = Path::new(path).file_name().map_or_else(
                || path.to_owned(),
                |name| name.to_string_lossy().into_owned(),
            );
            format!("{name} — {APP_NAME}").into()
        }
        None => format!("Untitled — {APP_NAME}").into(),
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

fn main() {
    let path = env::args().nth(1);
    let (initial_text, problem) = load_startup_file(path.as_deref());
    if let Some(problem) = &problem {
        // No dialog system exists yet; report to the terminal that started
        // the editor and continue with an empty document.
        eprintln!("{problem}");
    }

    let (preferences, settings_problem) = load_preferences();
    if let Some(problem) = &settings_problem {
        eprintln!("{problem}");
    }

    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        cx.activate(true);

        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(window_title(path.as_deref())),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::open_window(options, cx, move |window, cx| {
            let editor = cx.new(|cx| {
                let mut state = EditorState::new(window, cx)
                    .line_number(preferences.editor.show_line_numbers)
                    .soft_wrap(preferences.editor.word_wrap);
                // gpui-kit 1.0.0 exposes no public API that adopts a Rope
                // directly, so opening a file materializes its text once here.
                // After this the editor's own rope is the single live buffer;
                // the document core never keeps a second copy.
                state.set_value(initial_text, window, cx);
                state
            });
            cx.new(|_| EditorWindow { editor })
        })
        .detach_and_log_err(cx);
    });
}
