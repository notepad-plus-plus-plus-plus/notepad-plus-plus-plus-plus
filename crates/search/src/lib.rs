#![forbid(unsafe_code)]

//! Platform-independent search and Find in Files engine for Notepad.
//!
//! This crate performs file-content searches over a directory tree using the
//! ripgrep ecosystem (`grep-regex`, `grep-searcher`, `ignore`). It contains no
//! UI code and does not depend on GPUI; the application layer owns the event
//! loop and consumes the streaming API from a background-friendly context.
//!
//! # Streaming and bounded delivery
//!
//! [`spawn_search`] starts a worker thread and returns a bounded
//! [`std::sync::mpsc::sync_channel`] receiver plus a [`SearchHandle`]. Matches
//! are streamed to the consumer as they are found; the channel capacity is
//! [`CHANNEL_BOUND`] events. The worker never blocks indefinitely: if the
//! consumer stops receiving and the channel stays full, the worker retries for
//! a short grace period ([`CHANNEL_FULL_TIMEOUT`], five seconds) and then
//! abandons the run, terminating its thread. Dropping the receiver stops the
//! worker immediately. Consumers that keep the channel drained get every
//! event; consumers that stall or vanish cannot leak the worker thread.
//!
//! # Cancellation
//!
//! [`SearchHandle::cancel`] sets an atomic flag that the worker checks between
//! files, between lines, and between occurrences within a line. A cancelled
//! run stops traversal promptly and reports `cancelled: true` in its final
//! [`SearchSummary`]. [`SearchHandle::is_running`] reports whether the worker
//! thread has finished, which is useful after dropping the receiver.
//!
//! # Matching semantics
//!
//! * [`SearchMode::Literal`] escapes the pattern so every metacharacter
//!   matches itself; [`SearchMode::Regex`] compiles the pattern with the
//!   Rust `regex` syntax. Both are validated eagerly in [`spawn_search`].
//! * Case handling and whole-word matching (`\b(?:pattern)\b`) are applied
//!   through the pattern or builder flags.
//! * Line text is decoded lossily from bytes, capped at [`MAX_LINE_CHARS`]
//!   characters (raw input is capped at [`MAX_LINE_BYTES`] bytes first, so
//!   pathological single-line files cannot inflate memory). Submatch ranges
//!   are byte offsets into the reported `line_text`.
//! * `max_results` caps the number of reported lines; reaching the cap stops
//!   traversal and sets `truncated: true`.
//!
//! # Collecting results for the UI
//!
//! [`ResultsCollector`] turns the event stream into bounded, grouped results
//! that a UI can present. Events are pushed in as they arrive and
//! [`CollectedResults`] snapshots are read on demand: matches are grouped per
//! file in first-seen order, optional file and match caps are enforced, and
//! everything beyond a cap is counted (not retained) so the UI can show
//! "N more" lines. Repeated snapshots are cheap because only retained,
//! bounded data is cloned.
//!
//! # In-buffer search and replace
//!
//! [`find_in_buffer`] and [`replace_in_buffer`] search and replace inside a
//! single document rope (the type the editor's buffer owns) without
//! materializing the document. Matches are reported as 1-based line numbers
//! plus rope char ranges, never span line breaks, and never include line
//! terminators. Replacement returns a new rope and expands capture groups
//! in regex mode; the input rope is never modified.
//!
//! # In-buffer navigation and counting
//!
//! [`find_next`] and [`find_previous`] step through matches the way an
//! editor does: the first match at or after an offset, and the last match
//! strictly before one, each with optional wrap-around at the document
//! boundaries. [`count_matches`] totals the matches with the same matching
//! semantics as an unlimited [`find_in_buffer`] run. None of the three
//! applies a match cap — every candidate is considered, ignoring any
//! `max_matches` limit used elsewhere — and out-of-range offsets are
//! clamped instead of panicking. [`SearchDirection`] names the two
//! directions for callers that model next/previous commands.
//!
//! # Replace in Files
//!
//! [`spawn_replace_in_files`] applies an in-file replacement across a whole
//! directory tree with the same matching semantics and traversal rules as
//! Find in Files. Every rewritten file is saved atomically (temporary file
//! in the destination directory, flush, then rename over the original), and
//! files that cannot be decoded exactly (invalid UTF-8, BOM-less UTF-16,
//! legacy encodings) are skipped and counted instead of lossily
//! transcoded. Per-file results stream through the same bounded-channel
//! design; files without matches are never touched. See the
//! [`replace_files`] module for the full contract.
//!
//! # Traversal, ignore files, and binary files
//!
//! Traversal streams the tree with `ignore::WalkBuilder`; no full file list is
//! built in memory. `respect_ignore_files` controls `.gitignore`, `.ignore`,
//! and `.git/info/exclude` handling (including parent directories; `.gitignore`
//! is honoured even outside git repositories, while the machine-global
//! gitignore is not applied). `include_hidden` independently controls
//! hidden files and directories. Include globs act as a whitelist and exclude
//! globs always exclude, taking precedence over ignore files. Include/exclude
//! glob syntax follows gitignore rules via `ignore::overrides::OverrideBuilder`.
//!
//! Files containing NUL bytes are treated as binary and skipped entirely
//! (UTF-16 text with a BOM is exempt because it is transcoded back to text by
//! the searcher). `files_visited` counts every regular file the run attempts
//! to search, including skipped binary files; directories are not counted.
//!
//! # Errors
//!
//! [`spawn_search`] returns [`SearchError`] synchronously for a missing root,
//! an invalid regex pattern, a malformed glob, or I/O problems with the root.
//! Per-file errors during traversal (unreadable or malformed files) do not
//! abort the run; those files are skipped.
//!
//! # Example
//!
//! ```no_run
//! use npp_search::{spawn_search, SearchEvent, SearchMode, SearchOptions};
//! use std::path::PathBuf;
//!
//! let options = SearchOptions {
//!     pattern: "TODO".to_owned(),
//!     mode: SearchMode::Literal,
//!     include_globs: vec!["*.rs".to_owned()],
//!     ..SearchOptions::default()
//! };
//! let (rx, handle) = spawn_search(PathBuf::from("."), options).expect("valid search");
//! for event in rx {
//!     match event {
//!         SearchEvent::Match(m) => {
//!             println!("{}:{}: {}", m.path.display(), m.line_number, m.line_text);
//!         }
//!         SearchEvent::Done(summary) => {
//!             println!("{} files, {} matches", summary.files_visited, summary.matches);
//!         }
//!     }
//! }
//! ```

mod buffer;
mod collector;
mod engine;
mod error;
pub mod fuzzy;
mod model;
mod replace_files;

pub use buffer::{
    BufferMatch, BufferQuery, ReplaceResult, SearchDirection, count_matches, find_in_buffer,
    find_next, find_previous, replace_in_buffer,
};
pub use collector::{CollectedFile, CollectedResults, ResultsCollector};
pub use engine::spawn_search;
pub use error::SearchError;
pub use fuzzy::{FuzzyMatch, RankItem, Ranked, fuzzy_match, rank};
pub use model::{
    CHANNEL_BOUND, CHANNEL_FULL_TIMEOUT, MAX_CONTEXT_LINES, MAX_LINE_BYTES, MAX_LINE_CHARS,
    MAX_SUBMATCHES_PER_LINE, SearchEvent, SearchHandle, SearchMatch, SearchMode, SearchOptions,
    SearchSummary,
};
pub use replace_files::{
    MAX_REPLACE_FILE_BYTES, ReplaceEvent, ReplaceFileResult, ReplaceInFilesOptions, ReplaceOutcome,
    ReplaceSkip, ReplaceSummary, spawn_replace_in_files,
};
