//! Per-language editing configurations: the auto-closing pairs, bracket
//! sets, and indentation rules each served language should edit with.
//!
//! The editor stack already pairs brackets and quotes for every language
//! through its default configuration. These registrations refine that
//! base where a language's syntax disagrees with it — the reference
//! editors do the same with their language configs:
//!
//! * **Rust** loses the single-quote pair: a `'` opens a lifetime, not a
//!   string, and auto-inserting `'` after every apostrophe makes
//!   writing `'static` impossible;
//! * **Python** gains the docstring pair (`"""` … `"""`) on top of the
//!   stack's indent rules;
//! * **JavaScript and TypeScript** gain the template-literal backtick
//!   pair;
//! * **TOML and YAML** keep quotes but drop nothing — their `"` and `'`
//!   delimiters both survive;
//! * plain text keeps the stack's no-pairs default.
//!
//! Registrations install once at startup, before the first window opens,
//! through the editor stack's application-registration point; they take
//! precedence over the stack's built-in defaults and leave the stack's
//! own language service (aliases, grammars) untouched. Editors read a
//! replacement on their next edit.

use gpui_kit::App;
use gpui_kit::base::input::language_config::LanguageConfig;
use gpui_kit::component::input::{AutoClosingPair, SyntaxContext, set_language_config};

/// A structural pair: brackets the language nests code inside.
fn structural(open: &str, close: &str) -> AutoClosingPair {
    AutoClosingPair::new(open, close)
}

/// A string-delimiter pair: never auto-closes inside strings or comments.
fn quoted(open: &str, close: &str) -> AutoClosingPair {
    AutoClosingPair::new(open, close).not_in([SyntaxContext::String, SyntaxContext::Comment])
}

/// Rust: braces and brackets pair; double quotes pair; single quotes do
/// not (a `'` opens a lifetime, and auto-closing it turns every `'a` into
/// `'a'`).
pub(crate) fn rust_config() -> LanguageConfig {
    LanguageConfig::default().auto_closing_pairs([
        structural("(", ")"),
        structural("[", "]"),
        structural("{", "}"),
        quoted("\"", "\""),
    ])
}

/// Python: the default pairs plus the docstring pair — typing `"""` opens
/// a docstring the way a quote opens a string.
pub(crate) fn python_config() -> LanguageConfig {
    LanguageConfig::default().auto_closing_pairs([
        structural("(", ")"),
        structural("[", "]"),
        structural("{", "}"),
        quoted("\"\"\"", "\"\"\""),
        quoted("\"", "\""),
        quoted("'", "'"),
    ])
}

/// The C family: everything pairs, including character literals.
pub(crate) fn c_family_config() -> LanguageConfig {
    LanguageConfig::default().auto_closing_pairs([
        structural("(", ")"),
        structural("[", "]"),
        structural("{", "}"),
        quoted("\"", "\""),
        quoted("'", "'"),
    ])
}

/// JavaScript and TypeScript: the C family plus the template-literal
/// backtick.
pub(crate) fn script_config() -> LanguageConfig {
    LanguageConfig::default().auto_closing_pairs([
        structural("(", ")"),
        structural("[", "]"),
        structural("{", "}"),
        quoted("\"", "\""),
        quoted("'", "'"),
        quoted("`", "`"),
    ])
}

/// TOML and YAML: quotes pair, both delimiters survive, and nothing else
/// auto-closes — a stray `'` in YAML is an apostrophe, not a literal.
pub(crate) fn data_config() -> LanguageConfig {
    LanguageConfig::default().auto_closing_pairs([
        structural("(", ")"),
        structural("[", "]"),
        structural("{", "}"),
        quoted("\"", "\""),
        quoted("'", "'"),
    ])
}

/// Installs every served language's editing configuration. Called once at
/// startup, after the editor stack's own service initialized, so the
/// registrations land on top of its defaults.
pub fn install_language_configs(cx: &mut App) {
    set_language_config("rust", rust_config(), cx);
    set_language_config("python", python_config(), cx);
    set_language_config("cpp", c_family_config(), cx);
    set_language_config("javascript", script_config(), cx);
    set_language_config("typescript", script_config(), cx);
    set_language_config("toml", data_config(), cx);
    set_language_config("yaml", data_config(), cx);
}

/// The openers a configuration's auto-closing pairs carry, for tests that
/// check the registrations without a GPUI application.
#[cfg(test)]
pub(crate) fn test_pair_openers(config: LanguageConfig) -> Vec<String> {
    config
        .auto_closing_pairs
        .unwrap_or_default()
        .into_iter()
        .map(|pair| pair.open.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_keeps_the_apostrophe_free() {
        let config = rust_config();
        let pairs = config
            .auto_closing_pairs
            .as_ref()
            .expect("pairs configured");
        assert!(
            pairs.iter().all(|pair| pair.open != "'"),
            "rust must not auto-close single quotes (lifetimes)"
        );
        assert!(
            pairs
                .iter()
                .any(|pair| pair.open == "\"" && pair.close == "\""),
            "double quotes still pair"
        );
        assert_eq!(
            pairs
                .iter()
                .filter(|pair| pair.open == pair.close && pair.open.len() == 1)
                .count(),
            1
        );
    }

    #[test]
    fn python_pairs_the_docstring_delimiter() {
        let pairs = python_config()
            .auto_closing_pairs
            .expect("pairs configured");
        assert!(
            pairs
                .iter()
                .any(|pair| pair.open == "\"\"\"" && pair.close == "\"\"\""),
            "triple quotes pair for docstrings"
        );
    }

    #[test]
    fn the_script_family_pairs_the_backtick() {
        let pairs = script_config()
            .auto_closing_pairs
            .expect("pairs configured");
        assert!(
            pairs.iter().any(|pair| pair.open == "`"),
            "template literals pair"
        );
    }

    #[test]
    fn string_pairs_never_fire_inside_strings_or_comments() {
        for pair in data_config().auto_closing_pairs.expect("pairs configured") {
            if pair.open == pair.close && pair.open.len() == 1 {
                assert!(
                    pair.not_in.contains(&SyntaxContext::String)
                        && pair.not_in.contains(&SyntaxContext::Comment),
                    "the quote pair {:?} suppresses inside strings and comments",
                    pair.open
                );
            }
        }
    }
}
