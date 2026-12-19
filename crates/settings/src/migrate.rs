//! Schema versioning and forward migrations for the settings file.
//!
//! A settings file starts with a `schema_version` key. The current layout is
//! version [`CURRENT_SCHEMA_VERSION`]; older files are upgraded in place in
//! memory by the migration chain in [`MIGRATIONS`] before deserialization.
//! Files without a `schema_version` key predate versioning and are treated as
//! version 0: the flat, section-less layout used by pre-release builds.

use crate::error::SettingsError;

/// The schema version this crate writes and understands.
pub(crate) const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Key that stores the schema version at the top level of the file.
const SCHEMA_VERSION_KEY: &str = "schema_version";

/// The key name for the schema version, for callers that remove the key
/// before deserializing the typed preferences.
pub(crate) fn schema_version_key() -> &'static str {
    SCHEMA_VERSION_KEY
}

/// Migration steps, indexed by the schema version each step upgrades *from*:
/// `MIGRATIONS[0]` upgrades version 0 to 1, `MIGRATIONS[1]` upgrades 1 to 2,
/// and so on. New schema versions append one function here.
type MigrationStep = fn(&mut toml::Table);

const MIGRATIONS: &[MigrationStep] = &[migrate_v0_to_v1];

/// Reads the declared schema version from a parsed settings document.
///
/// A missing key means version 0 (unversioned pre-release files). Anything
/// other than a non-negative integer is a malformed file.
pub(crate) fn schema_version(document: &toml::Table) -> Result<u32, String> {
    match document.get(SCHEMA_VERSION_KEY) {
        None => Ok(0),
        Some(version) => match version.as_integer() {
            Some(value) if value >= 0 && value <= u32::MAX as i64 => Ok(value as u32),
            _ => Err(format!(
                "`{SCHEMA_VERSION_KEY}` must be a non-negative integer, found {version}"
            )),
        },
    }
}

/// Upgrades `document` from `from_version` to [`CURRENT_SCHEMA_VERSION`] by
/// running every migration step in between.
pub(crate) fn run_migrations(
    document: &mut toml::Table,
    from_version: u32,
) -> Result<(), SettingsError> {
    for (index, step) in MIGRATIONS.iter().enumerate() {
        let step_from = index as u32;
        if step_from >= from_version {
            step(document);
        }
    }
    Ok(())
}

/// Upgrades a version 0 file — flat keys, no sections, no `schema_version` —
/// to the version 1 layout.
///
/// Recognized flat keys move into their new sections (renaming where the
/// field name changed); unrecognized keys are left where they are, exactly
/// like unknown keys in any version, and deserialization ignores them. Keys
/// that are absent keep their defaults, which deserialization applies
/// afterwards.
fn migrate_v0_to_v1(document: &mut toml::Table) {
    const EDITOR_KEYS: [&str; 5] = [
        "font_family",
        "font_size",
        "tab_size",
        "insert_spaces",
        "word_wrap",
    ];

    let mut editor = take_table(document, "editor");
    let mut general = take_table(document, "general");

    for key in EDITOR_KEYS {
        if let Some(value) = document.remove(key) {
            editor.entry(key).or_insert(value);
        }
    }
    if let Some(value) = document.remove("restore_session") {
        // Renamed between version 0 and 1: restore_session -> restore_last_session.
        general.entry("restore_last_session").or_insert(value);
    }
    // Renamed between version 0 and 1: recent_files -> recent_files_limit.
    if let Some(value) = document.remove("recent_files") {
        general.entry("recent_files_limit").or_insert(value);
    }

    document.insert("editor".to_string(), toml::Value::Table(editor));
    document.insert("general".to_string(), toml::Value::Table(general));
}

/// Removes the named section table from `document`, or returns an empty table
/// when the document has none of that name (or it is not a table, in which
/// case the wrong-typed value is dropped: it would fail deserialization
/// anyway, and with a clearer message once the key is simply missing).
fn take_table(document: &mut toml::Table, name: &str) -> toml::Table {
    match document.remove(name) {
        Some(toml::Value::Table(table)) => table,
        _ => toml::Table::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> toml::Table {
        text.parse().expect("test document must be valid TOML")
    }

    #[test]
    fn missing_version_means_v0() {
        let document = parse("font_size = 14.0");
        assert_eq!(schema_version(&document), Ok(0));
    }

    #[test]
    fn integer_versions_are_read() {
        let document = parse("schema_version = 1\nfont_size = 13.0");
        assert_eq!(schema_version(&document), Ok(1));
    }

    #[test]
    fn wrong_typed_version_is_reported() {
        let document = parse("schema_version = \"one\"");
        assert!(schema_version(&document).is_err());
    }

    #[test]
    fn negative_version_is_reported() {
        let document = parse("schema_version = -3");
        assert!(schema_version(&document).is_err());
    }

    #[test]
    fn migrations_run_only_from_the_declared_version() {
        let mut document = parse("recent_files = 7\nfont_family = \"Consolas\"");
        run_migrations(&mut document, 0).expect("all steps succeed");
        // Moved and renamed.
        assert_eq!(
            document["general"]["recent_files_limit"].as_integer(),
            Some(7)
        );
        assert_eq!(document["editor"]["font_family"].as_str(), Some("Consolas"));

        // A version-1 document passes through unchanged: no step applies.
        let mut current = parse("[editor]\nfont_family = \"Fira Code\"");
        run_migrations(&mut current, 1).expect("no-op for current version");
        assert!(current.get("general").is_none());
    }

    #[test]
    fn v0_migration_keeps_existing_sections() {
        let mut document = parse("font_size = 11.0\n[editor]\nfont_family = \"Fira Code\"\n");
        run_migrations(&mut document, 0).expect("migration succeeds");
        // Flat key moved in; the existing section value is not overwritten.
        assert_eq!(document["editor"]["font_size"].as_float(), Some(11.0));
        assert_eq!(
            document["editor"]["font_family"].as_str(),
            Some("Fira Code")
        );
        // Flat keys are consumed, not left behind.
        assert!(document.get("font_size").is_none());
    }

    #[test]
    fn v0_migration_leaves_unrecognized_keys_alone() {
        let mut document = parse("remember_layout = true\nfont_size = 12.0");
        run_migrations(&mut document, 0).expect("migration succeeds");
        // Unknown keys stay in place; deserialization ignores them, and the
        // integration test `unknown_keys_are_ignored` proves that end to end.
        assert_eq!(
            document.get("remember_layout").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(document["editor"]["font_size"].as_float(), Some(12.0));
    }
}
