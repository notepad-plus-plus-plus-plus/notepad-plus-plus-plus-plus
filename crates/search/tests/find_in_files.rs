//! Integration tests for the Find in Files engine.
//!
//! All trees are generated in tempdirs; no fixtures are committed.

use std::fs;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use npp_search::{
    SearchError, SearchEvent, SearchHandle, SearchMatch, SearchMode, SearchOptions, SearchSummary,
    spawn_search,
};
use tempfile::TempDir;

/// Writes a file, creating parent directories as needed.
fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directories");
    }
    fs::write(path, content).expect("write test file");
}

/// Writes raw bytes, creating parent directories as needed.
fn write_bytes(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directories");
    }
    fs::write(path, content).expect("write test file");
}

/// Runs a search to completion, collecting matches and the final summary.
fn collect(root: &Path, options: SearchOptions) -> (Vec<SearchMatch>, SearchSummary) {
    let (rx, _handle) = spawn_search(root.to_path_buf(), options).expect("spawn search");
    drain(rx)
}

/// Drains a receiver until the `Done` event arrives.
fn drain(rx: Receiver<SearchEvent>) -> (Vec<SearchMatch>, SearchSummary) {
    let mut matches = Vec::new();
    let mut summary = None;
    while let Ok(event) = rx.recv() {
        match event {
            SearchEvent::Match(m) => matches.push(m),
            SearchEvent::Done(s) => {
                summary = Some(s);
                break;
            }
        }
    }
    (
        matches,
        summary.expect("run must finish with a Done summary"),
    )
}

/// Literal-mode options for `pattern` with all other settings default.
fn literal(pattern: &str) -> SearchOptions {
    SearchOptions {
        pattern: pattern.to_owned(),
        mode: SearchMode::Literal,
        ..SearchOptions::default()
    }
}

/// Regex-mode options for `pattern` with all other settings default.
fn regex(pattern: &str) -> SearchOptions {
    SearchOptions {
        pattern: pattern.to_owned(),
        mode: SearchMode::Regex,
        ..SearchOptions::default()
    }
}

/// Waits until the worker thread finished, returning `false` on timeout.
fn wait_until_finished(handle: &SearchHandle, timeout: Duration) -> bool {
    let start = Instant::now();
    while handle.is_running() {
        if start.elapsed() > timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

/// A tree with a fixed number of files spread over `dirs` directories, each
/// file holding `matches_per_file` matching lines plus filler lines.
fn generate_tree(dir: &Path, files: usize, dirs: usize, matches_per_file: usize) {
    let mut content = String::new();
    for i in 0..matches_per_file {
        content.push_str("needle hit\n");
        content.push_str(&format!("filler {i}\n"));
    }
    for f in 0..files {
        let sub = dir.join(format!("dir_{}", f % dirs));
        write_file(&sub.join(format!("file_{f:04}.txt")), &content);
    }
}

// ---------------------------------------------------------------------------
// 1. Literal vs regex mode
// ---------------------------------------------------------------------------

#[test]
fn literal_mode_treats_metacharacters_literally() {
    let dir = TempDir::new().expect("tempdir");
    write_file(&dir.path().join("data.txt"), "foo.bar\nfooXbar\nfoobar\n");

    let (matches, summary) = collect(dir.path(), literal("foo.bar"));
    assert_eq!(matches.len(), 1, "literal dot must not match other chars");
    assert_eq!(matches[0].line_text, "foo.bar");
    assert_eq!(summary.matches, 1);

    let (matches, _) = collect(dir.path(), regex("foo.bar"));
    assert_eq!(matches.len(), 2, "regex dot matches any character");

    let (matches, _) = collect(dir.path(), regex(r"foo\.bar"));
    assert_eq!(matches.len(), 1, "escaped regex dot is literal");
    assert_eq!(matches[0].line_text, "foo.bar");
}

// ---------------------------------------------------------------------------
// 2. Case sensitivity and whole-word matching
// ---------------------------------------------------------------------------

#[test]
fn case_sensitivity_flags_are_honoured() {
    let dir = TempDir::new().expect("tempdir");
    write_file(&dir.path().join("words.txt"), "Hello\nhello\nHELLO\n");

    let (matches, _) = collect(dir.path(), literal("hello"));
    assert_eq!(matches.len(), 3, "case-insensitive by default");

    let options = SearchOptions {
        case_sensitive: true,
        ..literal("hello")
    };
    let (matches, _) = collect(dir.path(), options);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].line_text, "hello");
}

#[test]
fn whole_word_only_matches_standalone_words() {
    let dir = TempDir::new().expect("tempdir");
    write_file(&dir.path().join("words.txt"), "bar\nbarbaz\nfoo bar\n");

    let (matches, _) = collect(dir.path(), literal("bar"));
    assert_eq!(matches.len(), 3, "substring match by default");

    let options = SearchOptions {
        whole_word: true,
        ..literal("bar")
    };
    let (matches, _) = collect(dir.path(), options);
    assert_eq!(matches.len(), 2, "barbaz must not match as a whole word");
    let lines: Vec<&str> = matches.iter().map(|m| m.line_text.as_str()).collect();
    assert_eq!(lines, vec!["bar", "foo bar"]);
}

// ---------------------------------------------------------------------------
// 3. Include and exclude globs
// ---------------------------------------------------------------------------

#[test]
fn include_exclude_globs_filter_files() {
    let dir = TempDir::new().expect("tempdir");
    write_file(&dir.path().join("code.rs"), "needle in rust\n");
    write_file(&dir.path().join("data.txt"), "needle in text\n");
    write_file(&dir.path().join("target/out.txt"), "needle in target\n");
    write_file(&dir.path().join("sub/inner.txt"), "needle in sub\n");

    let include_only = SearchOptions {
        include_globs: vec!["*.txt".to_owned()],
        ..literal("needle")
    };
    let (matches, _) = collect(dir.path(), include_only);
    let names = match_names(&matches);
    assert_eq!(
        names,
        vec![
            "data.txt".to_owned(),
            "inner.txt".to_owned(),
            "out.txt".to_owned()
        ],
        "only *.txt files are searched"
    );

    let exclude_only = SearchOptions {
        exclude_globs: vec!["target/**".to_owned()],
        ..literal("needle")
    };
    let (matches, _) = collect(dir.path(), exclude_only);
    assert_eq!(matches.len(), 3, "target/** is excluded");
    assert!(
        matches
            .iter()
            .all(|m| !m.path.components().any(|c| c.as_os_str() == "target"))
    );

    let both = SearchOptions {
        include_globs: vec!["*.txt".to_owned()],
        exclude_globs: vec!["target/**".to_owned()],
        ..literal("needle")
    };
    let (matches, _) = collect(dir.path(), both);
    let names = match_names(&matches);
    assert_eq!(
        names,
        vec!["data.txt".to_owned(), "inner.txt".to_owned()],
        "include and exclude combine"
    );
}

// ---------------------------------------------------------------------------
// 4. Ignore files and hidden entries
// ---------------------------------------------------------------------------

#[test]
fn ignore_files_and_hidden_dirs_follow_the_flags() {
    let dir = TempDir::new().expect("tempdir");
    write_file(&dir.path().join(".gitignore"), "secret.txt\n");
    write_file(&dir.path().join("secret.txt"), "needle secret\n");
    write_file(&dir.path().join("normal.txt"), "needle normal\n");
    write_file(&dir.path().join(".hidden/hidden.txt"), "needle hidden\n");

    // Defaults: ignore files respected, hidden skipped.
    let (matches, _) = collect(dir.path(), literal("needle"));
    let names = match_names(&matches);
    assert_eq!(names, vec!["normal.txt".to_owned()]);

    // Ignore files disabled: the gitignored file is searched, hidden still skipped.
    let options = SearchOptions {
        respect_ignore_files: false,
        ..literal("needle")
    };
    let (matches, _) = collect(dir.path(), options);
    let names = match_names(&matches);
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"secret.txt".to_owned()));
    assert!(names.contains(&"normal.txt".to_owned()));

    // Hidden included: the hidden directory is searched, gitignore still applies.
    let options = SearchOptions {
        include_hidden: true,
        ..literal("needle")
    };
    let (matches, _) = collect(dir.path(), options);
    let names = match_names(&matches);
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"hidden.txt".to_owned()));
    assert!(names.contains(&"normal.txt".to_owned()));
}

/// Extracts sorted file names from matches for assertions.
fn match_names(matches: &[SearchMatch]) -> Vec<String> {
    let mut names: Vec<String> = matches
        .iter()
        .map(|m| m.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------------------
// 5. Line numbers, line text, and submatch ranges
// ---------------------------------------------------------------------------

#[test]
fn line_numbers_and_submatch_ranges_are_correct() {
    let dir = TempDir::new().expect("tempdir");
    write_file(
        &dir.path().join("data.txt"),
        "alpha beta gamma\nxx beta yy\nno match here\nbeta\n",
    );

    let (matches, _) = collect(dir.path(), literal("beta"));
    assert_eq!(matches.len(), 3);

    assert_eq!(matches[0].line_number, 1);
    assert_eq!(matches[0].line_text, "alpha beta gamma");
    assert_eq!(matches[0].submatches, vec![6..10]);

    assert_eq!(matches[1].line_number, 2);
    assert_eq!(matches[1].line_text, "xx beta yy");
    assert_eq!(matches[1].submatches, vec![3..7]);

    assert_eq!(matches[2].line_number, 4);
    assert_eq!(matches[2].line_text, "beta");
    assert_eq!(matches[2].submatches, vec![0..4]);
}

#[test]
fn submatch_ranges_are_byte_offsets() {
    let dir = TempDir::new().expect("tempdir");
    // "αβγ βeta": α 0..2, β 2..4, γ 4..6, space 6..7, so "βeta" is 7..12.
    // "foo βeta bar": β 4..6, so "βeta" is 4..9. The ASCII "beta" line
    // contains a Latin b, not the Greek pattern, and must not match.
    write_file(
        &dir.path().join("unicode.txt"),
        "αβγ βeta\nplain beta\nfoo βeta bar\n",
    );

    let (matches, _) = collect(dir.path(), literal("βeta"));
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].line_text, "αβγ βeta");
    assert_eq!(matches[0].submatches, vec![7..12]);
    assert_eq!(matches[1].line_text, "foo βeta bar");
    assert_eq!(matches[1].submatches, vec![4..9]);

    let (matches, _) = collect(dir.path(), literal("beta"));
    assert_eq!(matches.len(), 1, "ASCII pattern does not match Greek text");
    assert_eq!(matches[0].line_text, "plain beta");
    assert_eq!(matches[0].submatches, vec![6..10]);
}

// ---------------------------------------------------------------------------
// 6. Context lines
// ---------------------------------------------------------------------------

#[test]
fn context_lines_are_reported_with_numbers() {
    let dir = TempDir::new().expect("tempdir");
    let content: String = (1..=10).map(|i| format!("line{i}\n")).collect();
    write_file(&dir.path().join("numbered.txt"), &content);

    let options = SearchOptions {
        context_lines: 2,
        ..literal("line5")
    };
    let (matches, _) = collect(dir.path(), options);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].line_number, 5);
    assert_eq!(
        matches[0].context_before,
        vec![(3, "line3".to_owned()), (4, "line4".to_owned())]
    );
    assert_eq!(
        matches[0].context_after,
        vec![(6, "line6".to_owned()), (7, "line7".to_owned())]
    );

    let (matches, _) = collect(dir.path(), literal("line5"));
    assert_eq!(matches.len(), 1);
    assert!(matches[0].context_before.is_empty(), "no context requested");
    assert!(matches[0].context_after.is_empty());
}

#[test]
fn context_lines_clamp_to_the_maximum() {
    let dir = TempDir::new().expect("tempdir");
    let content: String = (1..=30).map(|i| format!("row{i}\n")).collect();
    write_file(&dir.path().join("rows.txt"), &content);

    let options = SearchOptions {
        context_lines: 99, // clamped to 10
        ..literal("row20")
    };
    let (matches, _) = collect(dir.path(), options);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].context_before.len(), 10);
    assert_eq!(matches[0].context_after.len(), 10);
    assert_eq!(matches[0].context_before[0].0, 10);
    assert_eq!(
        matches[0].context_after.last().expect("after context").0,
        30
    );
}

// ---------------------------------------------------------------------------
// 7. Binary files are skipped
// ---------------------------------------------------------------------------

#[test]
fn binary_files_containing_nul_are_skipped() {
    let dir = TempDir::new().expect("tempdir");
    write_file(
        &dir.path().join("blob.bin"),
        "needle first\nbinary\x00data\nneedle last\n",
    );
    write_file(&dir.path().join("text.txt"), "needle text\n");

    let (matches, summary) = collect(dir.path(), literal("needle"));
    assert_eq!(
        matches.len(),
        1,
        "matches from binary files must not appear"
    );
    assert_eq!(matches[0].path.file_name().unwrap(), "text.txt");
    assert_eq!(summary.files_visited, 2, "both files were visited");
    assert_eq!(summary.matches, 1);
}

#[test]
fn utf16_files_with_bom_are_searched_as_text() {
    let dir = TempDir::new().expect("tempdir");
    let mut content: Vec<u8> = vec![0xFF, 0xFE]; // UTF-16 LE BOM
    for unit in "needle sixteen\n".encode_utf16() {
        content.extend(unit.to_le_bytes());
    }
    write_bytes(&dir.path().join("utf16.txt"), &content);
    write_file(&dir.path().join("plain.txt"), "needle plain\n");

    let (matches, _) = collect(dir.path(), literal("needle"));
    assert_eq!(
        matches.len(),
        2,
        "UTF-16 with BOM is transcoded, not binary"
    );
    let utf16 = matches
        .iter()
        .find(|m| m.path.file_name().unwrap() == "utf16.txt")
        .expect("utf16 match present");
    assert_eq!(utf16.line_number, 1);
    assert_eq!(utf16.line_text, "needle sixteen");
    assert_eq!(utf16.submatches, vec![0..6]);
}

// ---------------------------------------------------------------------------
// 8. max_results cap
// ---------------------------------------------------------------------------

#[test]
fn max_results_stops_traversal_and_reports_truncated() {
    let dir = TempDir::new().expect("tempdir");
    for f in 0..50 {
        let content: String = (0..10).map(|i| format!("needle {f} {i}\n")).collect();
        write_file(&dir.path().join(format!("file_{f:02}.txt")), &content);
    }

    let options = SearchOptions {
        max_results: Some(12),
        ..literal("needle")
    };
    let (matches, summary) = collect(dir.path(), options);
    assert_eq!(summary.matches, 12);
    assert_eq!(matches.len(), 12);
    assert!(summary.truncated, "cap reached");
    assert_eq!(summary.files_visited, 2, "sorted traversal stops early");
    assert!(matches[0].path.ends_with("file_00.txt"));
    assert!(matches[11].path.ends_with("file_01.txt"));
    assert!(!summary.cancelled);

    // Without a cap every match is reported and nothing is truncated.
    let (_, summary) = collect(dir.path(), literal("needle"));
    assert_eq!(summary.matches, 500);
    assert!(!summary.truncated);
    assert_eq!(summary.files_visited, 50);
}

// ---------------------------------------------------------------------------
// 9. Cancellation
// ---------------------------------------------------------------------------

/// Tree size for the stress tests; large enough that the worker is guaranteed
/// to still be running while the test consumes its first few events.
const STRESS_FILES: usize = 2000;
const STRESS_LINES_PER_FILE: usize = 500;
const STRESS_TOTAL_MATCHES: u64 = (STRESS_FILES * STRESS_LINES_PER_FILE) as u64;

#[test]
fn cancel_stops_the_run_and_reports_cancelled() {
    let dir = TempDir::new().expect("tempdir");
    generate_tree(dir.path(), STRESS_FILES, 10, STRESS_LINES_PER_FILE);

    let (rx, handle) =
        spawn_search(dir.path().to_path_buf(), literal("needle")).expect("spawn search");
    let mut received = 0u64;
    let mut summary = None;
    while let Ok(event) = rx.recv() {
        match event {
            SearchEvent::Match(_) => {
                received += 1;
                if received == 5 {
                    handle.cancel();
                }
            }
            SearchEvent::Done(s) => {
                summary = Some(s);
                break;
            }
        }
    }
    let summary = summary.expect("cancelled run still delivers a summary");
    assert!(handle.is_cancelled());
    assert!(summary.cancelled, "summary reports cancellation");
    assert!(summary.matches >= 5, "the matches seen before cancelling");
    assert!(summary.matches < STRESS_TOTAL_MATCHES, "run stopped early");
    assert!(!summary.truncated, "no result cap was configured");
    assert!(
        wait_until_finished(&handle, Duration::from_secs(5)),
        "worker exits"
    );
}

#[test]
fn dropping_receiver_terminates_the_worker() {
    let dir = TempDir::new().expect("tempdir");
    generate_tree(dir.path(), STRESS_FILES, 10, STRESS_LINES_PER_FILE);

    let (rx, handle) =
        spawn_search(dir.path().to_path_buf(), literal("needle")).expect("spawn search");
    for _ in 0..3 {
        match rx.recv() {
            Ok(SearchEvent::Match(_)) => {}
            Ok(_) => {}
            Err(_) => break, // worker already gone
        }
    }
    drop(rx);

    assert!(
        wait_until_finished(&handle, Duration::from_secs(10)),
        "worker thread must terminate after the receiver is dropped"
    );
    assert!(
        !handle.is_cancelled(),
        "no explicit cancellation was requested"
    );
}

#[test]
fn idle_consumer_with_full_channel_abandons_the_run() {
    // More matching lines than the channel can hold, and a consumer that
    // never receives: the worker must give up instead of blocking forever.
    let dir = TempDir::new().expect("tempdir");
    let files = 300;
    for f in 0..files {
        let content: String = (0..10).map(|i| format!("needle {f} {i}\n")).collect();
        write_file(&dir.path().join(format!("file_{f:03}.txt")), &content);
    }

    let (_rx, handle) =
        spawn_search(dir.path().to_path_buf(), literal("needle")).expect("spawn search");
    // The channel fills with CHANNEL_BOUND events; the worker retries until
    // the CHANNEL_FULL_TIMEOUT grace period elapses, then abandons the run.
    assert!(
        wait_until_finished(&handle, Duration::from_secs(15)),
        "worker must abandon a run whose channel stays full"
    );
}

// ---------------------------------------------------------------------------
// 10. Large tree correctness
// ---------------------------------------------------------------------------

#[test]
fn large_tree_reports_correct_totals() {
    let dir = TempDir::new().expect("tempdir");
    let files = 1000;
    let dirs = 10;
    let matches_per_file = 3;
    generate_tree(dir.path(), files, dirs, matches_per_file);

    let (matches, summary) = collect(dir.path(), literal("needle"));
    assert_eq!(summary.matches, (files * matches_per_file) as u64);
    assert_eq!(matches.len() as u64, summary.matches);
    assert_eq!(summary.files_visited, files as u64);
    assert!(!summary.truncated);
    assert!(!summary.cancelled);

    // Each generated matching line contains exactly one occurrence.
    assert!(matches.iter().all(|m| m.submatches.len() == 1));
}

// ---------------------------------------------------------------------------
// 11. Eager validation errors
// ---------------------------------------------------------------------------

#[test]
fn invalid_pattern_and_missing_root_fail_eagerly() {
    // Missing root.
    let dir = TempDir::new().expect("tempdir");
    let missing = dir.path().join("does-not-exist");
    match spawn_search(missing.clone(), literal("needle")) {
        Err(SearchError::RootMissing { root }) => assert_eq!(root, missing),
        Err(other) => panic!("expected RootMissing, got: {other}"),
        Ok(_) => panic!("missing root must not spawn a search"),
    }

    // Invalid regex pattern fails synchronously in regex mode...
    match spawn_search(dir.path().to_path_buf(), regex("[unclosed")) {
        Err(SearchError::InvalidPattern(_)) => {}
        Err(other) => panic!("expected InvalidPattern, got: {other}"),
        Ok(_) => panic!("invalid regex must not spawn a search"),
    }

    // ...but the same text is a valid literal pattern.
    let (rx, _handle) = spawn_search(dir.path().to_path_buf(), literal("[unclosed"))
        .expect("literal brackets are just text");
    let (matches, _) = drain(rx);
    assert!(matches.is_empty());

    // Malformed globs fail eagerly as well.
    let options = SearchOptions {
        include_globs: vec!["[".to_owned()],
        ..literal("needle")
    };
    match spawn_search(dir.path().to_path_buf(), options) {
        Err(SearchError::InvalidGlob(_)) => {}
        Err(other) => panic!("expected InvalidGlob, got: {other}"),
        Ok(_) => panic!("invalid glob must not spawn a search"),
    }
}

// ---------------------------------------------------------------------------
// Extra: the root may be a single file
// ---------------------------------------------------------------------------

#[test]
fn single_file_root_is_searched() {
    let dir = TempDir::new().expect("tempdir");
    let file = dir.path().join("only.txt");
    write_file(&file, "needle here\n");

    let (matches, summary) = collect(&file, literal("needle"));
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].path, file);
    assert_eq!(summary.files_visited, 1);
}
