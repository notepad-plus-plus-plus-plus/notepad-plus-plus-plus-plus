//! Bounded, UI-ready collection layer for Find in Files results.
//!
//! The engine streams [`SearchEvent`]s through a bounded channel; a user
//! interface needs grouped, capped results and an honest count of everything
//! that was not retained. [`ResultsCollector`] sits between the two: events
//! are pushed in as they arrive, and [`ResultsCollector::snapshot`] returns
//! a [`CollectedResults`] that clones only the retained, bounded data.
//!
//! # Caps and refusal counting
//!
//! * Global match cap (`max_matches`): once the cap is reached, no further
//!   match is retained. Every further match event increments
//!   `dropped_matches`, and retained files that lose matches this way are
//!   flagged [`CollectedFile::truncated_in_file`] so the UI can mark them as
//!   incomplete.
//! * File cap (`max_files`): while the match cap is not the binding
//!   constraint, matches from files beyond the limit are refused. Each
//!   refused file is counted exactly once in `dropped_files`, and its match
//!   events are not also counted as dropped matches. Files that were already
//!   retained keep accepting matches.
//! * `None` means unlimited. That is sensible when the upstream run already
//!   applies a document-level cap (`SearchOptions::max_results`).
//!
//! # Grouping and the summary
//!
//! Matches are grouped per file in first-seen order. The grouping index is
//! built incrementally, so [`ResultsCollector::push`] is cheap: known files
//! are located by a hash lookup, and only a genuinely new file allocates a
//! new entry. The `Done` event's [`SearchSummary`] is copied verbatim;
//! before `Done` arrives, snapshots report an all-zero summary. Cancellation
//! is surfaced through `SearchSummary::cancelled` — presented as reported by
//! the engine, not reimplemented.
//!
//! # Example
//!
//! ```
//! use npp_search::{ResultsCollector, SearchEvent, SearchMatch, SearchSummary};
//! use std::path::PathBuf;
//!
//! let mut collector = ResultsCollector::new(Some(10), Some(1000));
//!
//! let m = SearchMatch {
//!     path: PathBuf::from("src/lib.rs"),
//!     line_number: 42,
//!     line_text: "TODO tighten this invariant".to_owned(),
//!     submatches: vec![0..4],
//!     context_before: Vec::new(),
//!     context_after: Vec::new(),
//! };
//! collector.push(&SearchEvent::Match(m));
//! collector.push(&SearchEvent::Done(SearchSummary {
//!     files_visited: 7,
//!     matches: 1,
//!     truncated: false,
//!     cancelled: false,
//! }));
//!
//! let results = collector.snapshot();
//! assert_eq!(results.files.len(), 1);
//! assert_eq!(results.files[0].matches.len(), 1);
//! assert_eq!(results.summary.files_visited, 7);
//! assert_eq!(results.dropped_matches, 0);
//! ```

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::model::{SearchEvent, SearchMatch, SearchSummary};

/// Summary reported before a `Done` event arrives: all zeros.
const ZERO_SUMMARY: SearchSummary = SearchSummary {
    files_visited: 0,
    matches: 0,
    truncated: false,
    cancelled: false,
};

/// One file's retained results, ready for UI presentation.
#[derive(Clone, Debug)]
pub struct CollectedFile {
    /// Path of the file, as reported by the engine.
    pub path: PathBuf,
    /// Retained matches, in arrival order.
    pub matches: Vec<SearchMatch>,
    /// `true` when matches for this file were refused because the global
    /// match cap was reached. The UI can mark the file as incomplete and
    /// point at `dropped_matches` for the "N more" line.
    pub truncated_in_file: bool,
}

/// A bounded snapshot of collected results, safe to hand to the UI.
#[derive(Clone, Debug)]
pub struct CollectedResults {
    /// Retained files in first-seen order.
    pub files: Vec<CollectedFile>,
    /// The run's final summary, copied from the `Done` event. All zeros
    /// before `Done` has arrived.
    pub summary: SearchSummary,
    /// Number of files refused by the file cap; each refused file is counted
    /// exactly once.
    pub dropped_files: u64,
    /// Number of match events refused by the global match cap.
    pub dropped_matches: u64,
}

/// Collects bounded, UI-ready results from a stream of search events.
///
/// Feed it the events from [`spawn_search`](crate::spawn_search) with
/// [`ResultsCollector::push`], and read [`ResultsCollector::snapshot`]
/// whenever the UI needs to redraw. Snapshots are cheap because only the
/// retained, bounded data is cloned.
#[derive(Debug)]
pub struct ResultsCollector {
    max_files: Option<usize>,
    max_matches: Option<u64>,
    /// Retained files in first-seen order.
    files: Vec<CollectedFile>,
    /// Incremental grouping index: file path -> position in `files`.
    index: HashMap<PathBuf, usize>,
    /// Paths refused by the file cap, so each file is counted exactly once.
    refused: HashSet<PathBuf>,
    /// Number of retained match events.
    retained_matches: u64,
    /// Number of files refused by the file cap.
    dropped_files: u64,
    /// Number of match events refused by the match cap.
    dropped_matches: u64,
    /// The `Done` summary of the run, if it has arrived yet.
    summary: Option<SearchSummary>,
}

impl ResultsCollector {
    /// Creates a collector with optional file and match caps.
    ///
    /// `None` means unlimited. Pass `None` for both when the upstream run
    /// already applies a document-level cap (`SearchOptions::max_results`);
    /// the collector then retains everything the engine reports.
    pub fn new(max_files: Option<usize>, max_matches: Option<u64>) -> Self {
        ResultsCollector {
            max_files,
            max_matches,
            files: Vec::new(),
            index: HashMap::new(),
            refused: HashSet::new(),
            retained_matches: 0,
            dropped_files: 0,
            dropped_matches: 0,
            summary: None,
        }
    }

    /// Consumes one event.
    ///
    /// [`SearchEvent::Match`] events are retained subject to the caps or
    /// counted as refusals; [`SearchEvent::Done`] copies the summary. Pushing
    /// is cheap: allocations happen only when a genuinely new file is
    /// retained.
    pub fn push(&mut self, event: &SearchEvent) {
        match event {
            SearchEvent::Match(m) => self.push_match(m),
            SearchEvent::Done(summary) => self.summary = Some(*summary),
        }
    }

    /// Returns the current results.
    ///
    /// Clones only the retained, bounded data, so repeated calls are cheap.
    /// Call as often as the UI needs to redraw.
    pub fn snapshot(&self) -> CollectedResults {
        CollectedResults {
            files: self.files.clone(),
            summary: self.summary.unwrap_or(ZERO_SUMMARY),
            dropped_files: self.dropped_files,
            dropped_matches: self.dropped_matches,
        }
    }

    /// Retains or refuses one match event.
    fn push_match(&mut self, m: &SearchMatch) {
        // Global match cap: retention is closed. Every further match event is
        // counted so the UI can show how much was not retained; files that
        // are already retained are flagged as incomplete.
        if let Some(cap) = self.max_matches
            && self.retained_matches >= cap
        {
            self.dropped_matches += 1;
            if let Some(pos) = self.index.get(&m.path).copied() {
                self.files[pos].truncated_in_file = true;
            }
            return;
        }

        // File cap: matches from files beyond the limit are refused. Each
        // refused file is counted exactly once and its matches are not also
        // counted as dropped matches. Retained files keep accepting matches.
        if let Some(cap) = self.max_files
            && self.files.len() >= cap
            && !self.index.contains_key(&m.path)
        {
            if !self.refused.contains(&m.path) {
                self.refused.insert(m.path.clone());
                self.dropped_files += 1;
            }
            return;
        }

        // Retain: group by path in first-seen order. Known files are located
        // by hash lookup; only a genuinely new file allocates an entry.
        let pos = match self.index.get(&m.path).copied() {
            Some(pos) => pos,
            None => {
                let pos = self.files.len();
                self.files.push(CollectedFile {
                    path: m.path.clone(),
                    matches: Vec::new(),
                    truncated_in_file: false,
                });
                self.index.insert(m.path.clone(), pos);
                pos
            }
        };
        self.files[pos].matches.push(m.clone());
        self.retained_matches += 1;
    }
}
