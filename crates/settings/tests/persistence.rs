//! End-to-end persistence behaviour through the public store API.

use std::fs;

use npp_settings::{
    EditorPreferences, LoadedPreferences, Preferences, PreferencesStore, SearchMode, SettingsError,
};
use tempfile::TempDir;

/// Builds a store for `name` inside a fresh temporary directory.
struct TestEnv {
    _dir: TempDir,
    store: PreferencesStore,
}

impl TestEnv {
    fn new(name: &str) -> Self {
        let dir = TempDir::new().expect("temporary directory");
        let store = PreferencesStore::at(dir.path().join(name));
        TestEnv { _dir: dir, store }
    }

    fn write(&self, contents: &str) {
        if let Some(parent) = self.store.path().parent() {
            fs::create_dir_all(parent).expect("test fixture directory");
        }
        fs::write(self.store.path(), contents).expect("test fixture file");
    }

    fn contents(&self) -> Vec<u8> {
        fs::read(self.store.path()).expect("settings file exists")
    }
}

#[test]
fn missing_file_yields_defaults_and_is_not_created() {
    let env = TestEnv::new("settings.toml");

    let outcome = env.store.load().expect("a missing file is not an error");
    assert!(outcome.is_defaults());
    assert_eq!(outcome.migrated_from(), None);
    assert_eq!(outcome.into_preferences(), Preferences::default());

    // Loading never creates the file.
    assert!(!env.store.path().exists());
}

#[test]
fn defaults_round_trip() {
    let env = TestEnv::new("settings.toml");

    env.store
        .save(&Preferences::default())
        .expect("defaults must save");
    let outcome = env.store.load().expect("saved defaults must load");
    assert!(!outcome.is_defaults());
    assert_eq!(
        outcome.migrated_from(),
        None,
        "current schema, no migration"
    );
    assert_eq!(outcome.into_preferences(), Preferences::default());

    // The file identifies its schema version.
    let raw = String::from_utf8(env.contents()).expect("settings are UTF-8");
    assert!(raw.contains("schema_version = 1"), "raw file: {raw}");
}

#[test]
fn modified_preferences_round_trip() {
    let env = TestEnv::new("settings.toml");

    let mut preferences = Preferences::default();
    preferences.general.recent_files_limit = 25;
    preferences.editor.font_family = "Fira Code".to_string();
    preferences.editor.font_size = 15.5;
    preferences.editor.insert_spaces = true;
    preferences.editor.theme = npp_settings::Theme::Dark;
    preferences.files.default_line_ending = npp_settings::LineEndingPreference::Crlf;
    preferences.search.mode = SearchMode::Regex;
    preferences.search.match_case = true;
    preferences.search.max_results = 500;

    env.store.save(&preferences).expect("save succeeds");
    let restored = env.store.load().expect("load succeeds");
    assert_eq!(restored.into_preferences(), preferences);
}

#[test]
fn missing_fields_and_sections_fall_back_to_defaults() {
    let env = TestEnv::new("settings.toml");

    // Only a handful of keys: everything else defaults, at field and at
    // section granularity.
    env.write("[editor]\nfont_size = 16.0\n");
    let outcome = env.store.load().expect("partial file loads");
    let preferences = outcome.into_preferences();
    assert_eq!(preferences.editor.font_size, 16.0);
    assert_eq!(preferences.editor.tab_size, 4);
    assert_eq!(preferences.files, npp_settings::FilePreferences::default());
    assert_eq!(
        preferences.general,
        npp_settings::GeneralPreferences::default()
    );
}

#[test]
fn unknown_keys_are_ignored() {
    let env = TestEnv::new("settings.toml");

    env.write("future_setting = true\n[editor]\nfont_size = 14.0\nmystery = 3\n");
    let outcome = env.store.load().expect("unknown keys do not break loading");
    assert_eq!(outcome.into_preferences().editor.font_size, 14.0);
}

#[test]
fn malformed_toml_is_reported_and_preserved() {
    let env = TestEnv::new("settings.toml");
    env.write("[editor\nfont_size = 12.0\n");
    let original = env.contents();

    let error = env.store.load().expect_err("garbage must not load");
    assert!(
        matches!(error, SettingsError::Malformed { .. }),
        "unexpected error: {error}"
    );
    assert!(
        error.to_string().contains("settings.toml"),
        "error should name the file, got: {error}"
    );

    // The broken file survives untouched, so the user can still recover it.
    assert_eq!(env.contents(), original);

    let (preferences, error) = env.store.load_or_default();
    assert_eq!(preferences, Preferences::default());
    assert!(error.is_some(), "load_or_default must surface the failure");
}

#[test]
fn file_that_is_not_utf8_is_malformed() {
    let env = TestEnv::new("settings.toml");
    if let Some(parent) = env.store.path().parent() {
        fs::create_dir_all(parent).expect("fixture dir");
    }
    // 0xFF never appears in valid UTF-8; this is not decodable text.
    fs::write(env.store.path(), [0xff, 0xfe, 0x00, 0x62]).expect("binary fixture");
    let original = env.contents();

    let error = env.store.load().expect_err("invalid UTF-8 must not load");
    assert!(
        matches!(error, SettingsError::Malformed { .. }),
        "unexpected error: {error}"
    );
    assert_eq!(env.contents(), original);
}

#[test]
fn wrong_typed_value_is_malformed() {
    let env = TestEnv::new("settings.toml");
    env.write("[editor]\nfont_size = \"big\"\n");

    let error = env.store.load().expect_err("wrong type must not load");
    assert!(
        matches!(error, SettingsError::Malformed { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn out_of_range_value_is_invalid() {
    let env = TestEnv::new("settings.toml");
    env.write("[editor]\ntab_size = 99\n");

    let error = env.store.load().expect_err("tab_size 99 must not load");
    assert!(
        matches!(
            error,
            SettingsError::InvalidValue {
                field: "editor.tab_size",
                ..
            }
        ),
        "unexpected error: {error}"
    );

    // Semantic invalidity is surfaced through load_or_default too, and the
    // file stays on disk for the user to inspect.
    let (_, error) = env.store.load_or_default();
    assert!(error.is_some());
    assert!(env.store.path().exists());
}

#[test]
fn nan_font_size_is_invalid() {
    let env = TestEnv::new("settings.toml");
    env.write("[editor]\nfont_size = nan\n");

    let error = env.store.load().expect_err("NaN must not load");
    assert!(
        matches!(
            error,
            SettingsError::InvalidValue {
                field: "editor.font_size",
                ..
            }
        ),
        "unexpected error: {error}"
    );
}

#[test]
fn newer_schema_is_refused_and_preserved() {
    let env = TestEnv::new("settings.toml");
    let future = "schema_version = 2\n[editor]\nfont_size = 99.0\n[brand_new_section]\n\
                  magic = \"data this build cannot model\"\n";
    env.write(future);
    let original = env.contents();

    let error = env
        .store
        .load()
        .expect_err("a newer schema must be refused");
    assert!(
        matches!(
            error,
            SettingsError::NewerSchema {
                found: 2,
                supported: 1,
                ..
            }
        ),
        "unexpected error: {error}"
    );
    assert_eq!(
        env.contents(),
        original,
        "the newer file must not be touched"
    );
}

#[test]
fn legacy_v0_file_migrates_to_current_schema() {
    let env = TestEnv::new("settings.toml");
    // Pre-release flat layout: no schema_version, no sections, old field
    // name `recent_files`.
    env.write(
        "font_family = \"Consolas\"\nfont_size = 14.0\ntab_size = 2\n\
         insert_spaces = true\nrestore_session = false\nrecent_files = 20\n",
    );

    let outcome = env.store.load().expect("a v0 file loads after migration");
    assert_eq!(outcome.migrated_from(), Some(0));
    let preferences = outcome.into_preferences();

    assert_eq!(preferences.editor.font_family, "Consolas");
    assert_eq!(preferences.editor.font_size, 14.0);
    assert_eq!(preferences.editor.tab_size, 2);
    assert!(preferences.editor.insert_spaces);
    assert!(!preferences.general.restore_last_session);
    assert_eq!(preferences.general.recent_files_limit, 20);
    // Sections absent from v0 fall back to defaults.
    assert_eq!(
        preferences.search,
        npp_settings::SearchPreferences::default()
    );

    // Saving rewrites the migrated file in the current schema; reloading it
    // then reports no migration.
    env.store.save(&preferences).expect("save succeeds");
    let outcome = env.store.load().expect("reload succeeds");
    assert_eq!(outcome.migrated_from(), None);
    assert_eq!(outcome.into_preferences(), preferences);
}

#[test]
fn save_creates_missing_directories() {
    let dir = TempDir::new().expect("temporary directory");
    let store = PreferencesStore::at(dir.path().join("deeply/nested/config/settings.toml"));

    store
        .save(&Preferences::default())
        .expect("save creates the directory chain");
    assert!(store.path().is_file());
}

#[test]
fn repeated_saves_all_succeed() {
    let env = TestEnv::new("settings.toml");
    for round in 1..=3u32 {
        let mut preferences = Preferences::default();
        preferences.general.recent_files_limit = round;
        env.store.save(&preferences).expect("each save succeeds");
        let outcome = env.store.load().expect("each load succeeds");
        assert_eq!(outcome.into_preferences().general.recent_files_limit, round);
    }
}

#[test]
fn failed_write_reports_and_leaves_no_temporary_files() {
    let dir = TempDir::new().expect("temporary directory");
    // The parent of the settings path is a regular file, so creating the
    // settings directory must fail on every platform.
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, b"not a directory").expect("fixture");
    let store = PreferencesStore::at(blocker.join("settings.toml"));

    let error = store
        .save(&Preferences::default())
        .expect_err("saving under a file must fail");
    assert!(
        matches!(error, SettingsError::Io { .. }),
        "unexpected error: {error}"
    );
    assert!(!store.path().exists());
}

#[cfg(unix)]
#[test]
fn failed_write_preserves_the_previous_file() {
    use std::os::unix::fs::PermissionsExt;

    if nix_uid_is_root() {
        // Root ignores directory permissions, so the failure cannot be
        // simulated this way.
        return;
    }

    let env = TestEnv::new("settings.toml");
    env.store
        .save(&Preferences::default())
        .expect("initial save");
    let original = env.contents();

    // Make the directory read-only so creating the temporary file fails
    // while the old file already exists.
    let dir = env
        .store
        .path()
        .parent()
        .expect("settings dir")
        .to_path_buf();
    let mut permissions = fs::metadata(&dir).expect("dir metadata").permissions();
    permissions.set_mode(0o500);
    fs::set_permissions(&dir, permissions).expect("chmod");

    let result = env.store.save(&Preferences::default());

    // Restore write access so the TempDir can clean itself up.
    let mut permissions = fs::metadata(&dir).expect("dir metadata").permissions();
    permissions.set_mode(0o700);
    fs::set_permissions(&dir, permissions).expect("chmod back");

    result.expect_err("a read-only directory must fail the save");
    assert_eq!(
        env.contents(),
        original,
        "a failed save must leave the previous file byte-identical"
    );

    // No partial temporary files are left behind.
    let leftovers: Vec<_> = fs::read_dir(&dir)
        .expect("dir readable again")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temporary files leaked: {leftovers:?}"
    );
}

#[cfg(unix)]
fn nix_uid_is_root() -> bool {
    // No libc dependency: read the uid from procfs. Root can write to
    // read-only directories, so the test would not fail for the right
    // reason; outside Linux (or without procfs) this returns false, which
    // only means the test runs where it is still meaningful.
    std::fs::read_to_string("/proc/self/status")
        .map(|status| {
            status
                .lines()
                .any(|line| line.starts_with("Uid:") && line.split_whitespace().nth(1) == Some("0"))
        })
        .unwrap_or(false)
}

#[test]
fn store_helpers_report_their_path() {
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("custom.toml");
    let store = PreferencesStore::at(&path);
    assert_eq!(store.path(), path.as_path());
}

#[test]
fn user_default_points_at_the_platform_settings_file() {
    match PreferencesStore::user_default() {
        Ok(store) => {
            assert_eq!(
                store.path().file_name(),
                Some(std::ffi::OsStr::new("settings.toml"))
            );
        }
        // Without a platform config directory there is nothing to assert.
        Err(SettingsError::ConfigDirUnknown) => {}
        Err(error) => panic!("unexpected error: {error}"),
    }
}

#[test]
fn loaded_preferences_helpers_agree() {
    let defaults = LoadedPreferences::Defaults;
    assert!(defaults.is_defaults());
    assert_eq!(defaults.migrated_from(), None);
    assert_eq!(defaults.into_preferences(), Preferences::default());

    let restored = LoadedPreferences::Restored {
        preferences: Box::new(Preferences::default()),
        migrated_from: Some(0),
    };
    assert!(!restored.is_defaults());
    assert_eq!(restored.migrated_from(), Some(0));
}

#[test]
fn editor_default_font_family_is_a_logical_name() {
    let preferences = Preferences::default();
    assert_eq!(preferences.editor.font_family, "monospace");
    // The default must be overridable with any non-empty family.
    let mut overriden = preferences.clone();
    overriden.editor.font_family = "Consolas".to_string();
    overriden.validate().expect("a plain family name validates");
    assert_eq!(
        overriden.editor,
        EditorPreferences {
            font_family: "Consolas".to_string(),
            ..EditorPreferences::default()
        }
    );
}
