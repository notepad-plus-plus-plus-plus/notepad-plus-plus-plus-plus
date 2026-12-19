//! Integration tests for the bounded results collector.
//!
//! Tests 1-5 script event sequences directly; tests 6-7 run the real engine
//! against generated temp trees and feed its events into the collector. All
//! trees are generated in tempdirs; no fixtures are committed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use npp_search::{
    CollectedResults, ResultsCollector, SearchEvent, SearchMatch, SearchMode, SearchOptions,
    SearchSummary, spawn_search,
};
use tempfile::TempDir;

/// A scripted `Match` event (submatches are irrelevant to these tests).
fn match_event(path: &str, line_number: u64, line_text: &str) -> SearchEvent {
    SearchEvent::Match(SearchMatch {
        path: PathBuf::from(path),
        line_number,
        line_text: line_text.to_owned(),
        submatches: Vec::new(),
        context_before: Vec::new(),
        context_after: Vec::new(),
    })
}

/// A scripted `Done` event (not truncated, not cancelled).
fn done_event(files_visited: u64, matches: u64) -> SearchEvent {
    SearchEvent::Done(SearchSummary {
        files_visited,
        matches,
        truncated: false,
        cancelled: false,
    })
}

/// Writes a file, creating parent directories as needed.
fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directories");
    }
    fs::write(path, content).expect("write test file");
}

/// Literal-mode options for `pattern` with all other settings default.
fn literal(pattern: &str) -> SearchOptions {
    SearchOptions {
        pattern: pattern.to_owned(),
        mode: SearchMode::Literal,
        ..SearchOptions::default()
    }
}

/// Drains a receiver into the collector until the `Done` event arrives,
/// returning a copy of the summary the engine reported.
fn feed(rx: Receiver<SearchEvent>, collector: &mut ResultsCollector) -> SearchSummary {
    let mut summary = None;
    while let Ok(event) = rx.recv() {
        collector.push(&event);
        if let SearchEvent::Done(s) = event {
            summary = Some(s);
            break;
        }
    }
    summary.expect("run must finish with a Done summary")
}

/// Field-wise comparison of two snapshots (`SearchMatch` has no `PartialEq`).
fn assert_snapshots_agree(a: &CollectedResults, b: &CollectedResults) {
    assert_eq!(a.files.len(), b.files.len());
    for (fa, fb) in a.files.iter().zip(b.files.iter()) {
        assert_eq!(fa.path, fb.path);
        assert_eq!(fa.truncated_in_file, fb.truncated_in_file);
        assert_eq!(fa.matches.len(), fb.matches.len());
        for (ma, mb) in fa.matches.iter().zip(fb.matches.iter()) {
            assert_eq!(
                (ma.path.as_path(), ma.line_number, ma.line_text.as_str()),
                (mb.path.as_path(), mb.line_number, mb.line_text.as_str())
            );
        }
    }
    assert_eq!(a.summary, b.summary);
    assert_eq!(a.dropped_files, b.dropped_files);
    assert_eq!(a.dropped_matches, b.dropped_matches);
}

// ---------------------------------------------------------------------------
// 1. Grouping, first-seen order, and the Done summary
// ---------------------------------------------------------------------------

#[test]
fn groups_by_path_in_first_seen_order_and_copies_summary() {
    let mut collector = ResultsCollector::new(None, None);
    collector.push(&match_event("src/a.rs", 1, "alpha"));
    collector.push(&match_event("src/b.rs", 1, "beta"));
    collector.push(&match_event("src/a.rs", 2, "alpha two"));
    collector.push(&match_event("src/c.rs", 1, "gamma"));
    collector.push(&match_event("src/b.rs", 2, "beta two"));
    collector.push(&done_event(3, 5));

    let snap = collector.snapshot();
    let paths: Vec<PathBuf> = snap.files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(
        paths,
        vec![
            PathBuf::from("src/a.rs"),
            PathBuf::from("src/b.rs"),
            PathBuf::from("src/c.rs")
        ],
        "files appear in first-seen order"
    );

    let a_lines: Vec<u64> = snap.files[0]
        .matches
        .iter()
        .map(|m| m.line_number)
        .collect();
    let b_lines: Vec<u64> = snap.files[1]
        .matches
        .iter()
        .map(|m| m.line_number)
        .collect();
    let c_lines: Vec<u64> = snap.files[2]
        .matches
        .iter()
        .map(|m| m.line_number)
        .collect();
    assert_eq!(a_lines, vec![1, 2], "a.rs matches in arrival order");
    assert_eq!(b_lines, vec![1, 2], "b.rs matches in arrival order");
    assert_eq!(c_lines, vec![1]);

    assert!(snap.files.iter().all(|f| !f.truncated_in_file));
    assert_eq!(
        snap.summary,
        SearchSummary {
            files_visited: 3,
            matches: 5,
            truncated: false,
            cancelled: false
        },
        "summary is copied from the Done event"
    );
    assert_eq!(snap.dropped_files, 0);
    assert_eq!(snap.dropped_matches, 0);

    // Repeated snapshots are consistent with each other.
    let again = collector.snapshot();
    assert_snapshots_agree(&snap, &again);
}

// ---------------------------------------------------------------------------
// 2. Global match cap
// ---------------------------------------------------------------------------

#[test]
fn match_cap_drops_overflow_and_flags_truncated_files() {
    let mut collector = ResultsCollector::new(None, Some(4));
    for line in 1..=3 {
        collector.push(&match_event("a.rs", line, "a"));
    }
    for line in 1..=3 {
        collector.push(&match_event("b.rs", line, "b"));
    }
    collector.push(&match_event("c.rs", 1, "c"));
    collector.push(&done_event(3, 7));

    let snap = collector.snapshot();
    assert_eq!(
        snap.files.len(),
        2,
        "c.rs arrives after the cap and is not retained"
    );

    assert_eq!(snap.files[0].path, PathBuf::from("a.rs"));
    assert_eq!(snap.files[0].matches.len(), 3);
    assert!(
        !snap.files[0].truncated_in_file,
        "a.rs lost no matches to the cap"
    );

    assert_eq!(snap.files[1].path, PathBuf::from("b.rs"));
    assert_eq!(snap.files[1].matches.len(), 1, "only the first b.rs match");
    assert_eq!(snap.files[1].matches[0].line_number, 1);
    assert!(
        snap.files[1].truncated_in_file,
        "b.rs lost matches to the cap"
    );

    assert_eq!(snap.dropped_matches, 3, "b2, b3, and the c.rs match");
    assert_eq!(snap.dropped_files, 0, "no file cap was configured");
    assert_eq!(snap.summary.matches, 7);
}

// ---------------------------------------------------------------------------
// 3. File cap
// ---------------------------------------------------------------------------

#[test]
fn file_cap_refuses_later_files_and_counts_each_once() {
    let mut collector = ResultsCollector::new(Some(2), None);
    collector.push(&match_event("a.rs", 1, "a1"));
    collector.push(&match_event("a.rs", 2, "a2"));
    collector.push(&match_event("b.rs", 1, "b1"));
    collector.push(&match_event("c.rs", 1, "c1")); // refused: counted once
    collector.push(&match_event("c.rs", 2, "c2")); // refused again: not counted twice
    collector.push(&match_event("d.rs", 1, "d1")); // refused: counted once
    collector.push(&match_event("b.rs", 2, "b2")); // retained files keep accepting
    collector.push(&done_event(4, 7));

    let snap = collector.snapshot();
    assert_eq!(snap.files.len(), 2, "c.rs and d.rs are beyond the cap");

    assert_eq!(snap.files[0].path, PathBuf::from("a.rs"));
    let a_lines: Vec<u64> = snap.files[0]
        .matches
        .iter()
        .map(|m| m.line_number)
        .collect();
    assert_eq!(a_lines, vec![1, 2]);

    assert_eq!(snap.files[1].path, PathBuf::from("b.rs"));
    let b_lines: Vec<u64> = snap.files[1]
        .matches
        .iter()
        .map(|m| m.line_number)
        .collect();
    assert_eq!(b_lines, vec![1, 2], "retained files keep accepting matches");

    assert!(
        snap.files.iter().all(|f| !f.truncated_in_file),
        "no retained file lost matches"
    );
    assert_eq!(snap.dropped_files, 2, "c.rs and d.rs, each counted once");
    assert_eq!(
        snap.dropped_matches, 0,
        "refused files' matches are not double-counted"
    );
    assert_eq!(snap.summary.files_visited, 4);
}

// ---------------------------------------------------------------------------
// 4. Unlimited collector
// ---------------------------------------------------------------------------

#[test]
fn unlimited_collector_retains_everything() {
    let mut collector = ResultsCollector::new(None, None);
    for f in 0..5 {
        for line in 1..=20 {
            collector.push(&match_event(&format!("file_{f}.txt"), line, "hit"));
        }
    }
    collector.push(&done_event(5, 100));

    let snap = collector.snapshot();
    assert_eq!(snap.files.len(), 5);
    assert!(
        snap.files
            .iter()
            .all(|f| f.matches.len() == 20 && !f.truncated_in_file)
    );
    assert_eq!(
        snap.dropped_files + snap.dropped_matches,
        0,
        "nothing is refused without caps"
    );
    assert_eq!(snap.summary.matches, 100);
}

// ---------------------------------------------------------------------------
// 5. Fresh collector before any event
// ---------------------------------------------------------------------------

#[test]
fn fresh_collector_reports_zero_summary() {
    let collector = ResultsCollector::new(None, None);
    let snap = collector.snapshot();
    assert!(snap.files.is_empty());
    assert_eq!(
        snap.summary,
        SearchSummary {
            files_visited: 0,
            matches: 0,
            truncated: false,
            cancelled: false
        },
        "no Done summary yet"
    );
    assert_eq!(snap.dropped_files, 0);
    assert_eq!(snap.dropped_matches, 0);
}

// ---------------------------------------------------------------------------
// 6. End to end: real engine run into the collector
// ---------------------------------------------------------------------------

const E2E_FILES: usize = 4;
const E2E_MATCHES_PER_FILE: usize = 5;

#[test]
fn end_to_end_snapshot_groups_engine_output() {
    let dir = TempDir::new().expect("tempdir");
    let mut names = Vec::new();
    for f in 0..E2E_FILES {
        let name = format!("file_{f}.txt");
        let mut content = String::new();
        for _ in 0..E2E_MATCHES_PER_FILE {
            content.push_str("needle hit\n");
            content.push_str("filler\n");
        }
        write_file(&dir.path().join(&name), &content);
        names.push(name);
    }

    let (rx, _handle) =
        spawn_search(dir.path().to_path_buf(), literal("needle")).expect("spawn search");
    let mut collector = ResultsCollector::new(None, None);
    let summary = feed(rx, &mut collector);
    let snap = collector.snapshot();

    assert_eq!(snap.summary, summary, "Done summary is copied verbatim");
    assert_eq!(snap.files.len(), E2E_FILES, "every file is grouped");

    // The walker visits files in sorted order, so first-seen order is the
    // sorted file order, with every match retained.
    for (file, name) in snap.files.iter().zip(names.iter()) {
        assert_eq!(file.path, dir.path().join(name));
        assert_eq!(file.matches.len(), E2E_MATCHES_PER_FILE);
        assert!(!file.truncated_in_file);
    }

    // Matching lines are 1, 3, 5, ... within each file ("needle" line then
    // filler line, repeated).
    let line_numbers: Vec<u64> = snap.files[0]
        .matches
        .iter()
        .map(|m| m.line_number)
        .collect();
    let expected: Vec<u64> = (0..E2E_MATCHES_PER_FILE as u64)
        .map(|i| i * 2 + 1)
        .collect();
    assert_eq!(line_numbers, expected);
    assert!(
        snap.files
            .iter()
            .all(|f| f.matches.iter().all(|m| m.line_text == "needle hit"))
    );

    let retained: u64 = snap.files.iter().map(|f| f.matches.len() as u64).sum();
    assert_eq!(retained, summary.matches, "nothing was dropped");
    assert_eq!(snap.dropped_files, 0);
    assert_eq!(snap.dropped_matches, 0);
}

// ---------------------------------------------------------------------------
// 7. End to end: capped run counts what was not retained
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_capped_run_counts_what_was_not_retained() {
    let dir = TempDir::new().expect("tempdir");
    for f in 0..5 {
        let content: String = (0..4).map(|i| format!("needle {i}\n")).collect();
        write_file(&dir.path().join(format!("file_{f:02}.txt")), &content);
    }

    let (rx, _handle) =
        spawn_search(dir.path().to_path_buf(), literal("needle")).expect("spawn search");
    let mut collector = ResultsCollector::new(None, Some(10));
    let summary = feed(rx, &mut collector);
    let snap = collector.snapshot();

    assert_eq!(summary.matches, 20, "the engine delivered every match");
    assert_eq!(snap.summary, summary, "Done summary is copied verbatim");

    // The global match cap is the binding constraint: the first ten events
    // are retained (two full files plus two matches of the third), the rest
    // are counted as dropped matches. No file cap was configured, so no file
    // is refused.
    assert_eq!(snap.dropped_matches, 10);
    assert_eq!(snap.dropped_files, 0);
    let retained: u64 = snap.files.iter().map(|f| f.matches.len() as u64).sum();
    assert_eq!(retained, 10);
    assert_eq!(
        retained + snap.dropped_matches,
        summary.matches,
        "retained plus dropped accounts for every event"
    );

    assert_eq!(
        snap.files.len(),
        3,
        "the fourth and fifth files never had a retained match"
    );
    assert_eq!(snap.files[0].matches.len(), 4);
    assert!(!snap.files[0].truncated_in_file);
    assert_eq!(snap.files[1].matches.len(), 4);
    assert!(!snap.files[1].truncated_in_file);
    assert_eq!(snap.files[2].matches.len(), 2);
    assert!(
        snap.files[2].truncated_in_file,
        "exactly the partially retained file is flagged"
    );
}
