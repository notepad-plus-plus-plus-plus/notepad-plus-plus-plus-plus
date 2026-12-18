//! Public data types for the Find in Files engine.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Upper bound for `SearchOptions::context_lines`. Larger values are clamped.
pub const MAX_CONTEXT_LINES: u32 = 10;

/// Capacity of the bounded channel used to deliver [`SearchEvent`]s.
pub const CHANNEL_BOUND: usize = 1024;

/// How long the worker tolerates a full channel before assuming the consumer
/// is gone and abandoning the run.
pub const CHANNEL_FULL_TIMEOUT: Duration = Duration::from_secs(5);

/// Upper bound on raw line bytes considered for [`SearchMatch::line_text`].
/// UTF-8 characters are at most four bytes, so this can always hold at least
/// [`MAX_LINE_CHARS`] characters.
pub const MAX_LINE_BYTES: usize = MAX_LINE_CHARS * 4;

/// Upper bound for the number of individual occurrences reported per matched
/// line. Lines with more occurrences still produce one [`SearchMatch`], but
/// the excess submatches are dropped.
pub const MAX_SUBMATCHES_PER_LINE: usize = 1000;

/// Maximum number of characters kept in [`SearchMatch::line_text`]. Longer
/// lines are truncated to this many characters (not bytes) before matching
/// positions are computed, so all reported ranges refer to the truncated text.
pub const MAX_LINE_CHARS: usize = 2000;

/// Whether a pattern is interpreted as plain text or as a regular expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchMode {
    /// Match the pattern as literal text. Regex metacharacters are escaped.
    Literal,
    /// Match the pattern as a regular expression (Rust `regex` syntax).
    Regex,
}

/// Configuration for one Find in Files run.
///
/// The default configuration searches literal text, case-insensitively, in
/// every file of the given root, honouring ignore files, without hidden
/// files, without context lines and without a result cap.
#[derive(Clone, Debug)]
pub struct SearchOptions {
    /// Pattern to search for. Interpreted according to [`SearchMode`].
    pub pattern: String,
    /// How the pattern is interpreted.
    pub mode: SearchMode,
    /// Match case exactly when `true`. Default: `false`.
    pub case_sensitive: bool,
    /// Require matches at word boundaries (`\b` on both sides). Default: `false`.
    pub whole_word: bool,
    /// Whitelist globs (gitignore syntax), e.g. `["*.rs", "*.toml"]`.
    /// When non-empty, only files matching at least one glob are searched.
    pub include_globs: Vec<String>,
    /// Exclusion globs (gitignore syntax), e.g. `["target/**"]`.
    /// Matching files and directories are always skipped, even when they
    /// match `include_globs` or are listed in ignore files as allowed.
    pub exclude_globs: Vec<String>,
    /// Honour `.gitignore`, `.ignore` and `.git/info/exclude` files, including
    /// parent-directory ignore files. Default: `true`.
    pub respect_ignore_files: bool,
    /// Include hidden files and directories (dot-prefixed entries). Default: `false`.
    pub include_hidden: bool,
    /// Number of context lines reported before and after each match.
    /// Values above [`MAX_CONTEXT_LINES`] are clamped. Default: `0`.
    pub context_lines: u32,
    /// Hard cap on reported matches. When the cap is reached, traversal stops
    /// and [`SearchSummary::truncated`] is `true`. `None` means unlimited.
    pub max_results: Option<u64>,
}

impl Default for SearchOptions {
    fn default() -> Self {
        SearchOptions {
            pattern: String::new(),
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
            include_globs: Vec::new(),
            exclude_globs: Vec::new(),
            respect_ignore_files: true,
            include_hidden: false,
            context_lines: 0,
            max_results: None,
        }
    }
}

/// One reported match: the full line, the matched byte ranges inside it and
/// the surrounding context lines.
#[derive(Clone, Debug)]
pub struct SearchMatch {
    /// Path of the file that contains the match.
    pub path: PathBuf,
    /// 1-based line number of the matched line.
    pub line_number: u64,
    /// Full text of the matched line without line terminators. Lines longer
    /// than [`MAX_LINE_CHARS`] characters are truncated to that length; all
    /// other fields are consistent with the truncated text.
    pub line_text: String,
    /// Byte ranges of each occurrence of the pattern within `line_text`.
    /// The ranges are offsets into the UTF-8 bytes of `line_text`.
    pub submatches: Vec<Range<usize>>,
    /// Up to `context_lines` lines before the match, oldest first.
    pub context_before: Vec<(u64, String)>,
    /// Up to `context_lines` lines after the match, newest last.
    pub context_after: Vec<(u64, String)>,
}

/// Final statistics for a search run, delivered as the last event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchSummary {
    /// Number of files the engine attempted to search, including files that
    /// were skipped as binary or unreadable. Directories are not counted.
    pub files_visited: u64,
    /// Number of [`SearchEvent::Match`] events delivered (lines, not
    /// individual occurrences within a line).
    pub matches: u64,
    /// `true` when the run stopped early because `max_results` was reached.
    pub truncated: bool,
    /// `true` when cancellation was requested via [`SearchHandle::cancel`].
    pub cancelled: bool,
}

/// An event streamed from a search run.
#[derive(Clone, Debug)]
pub enum SearchEvent {
    /// A new match was found.
    Match(SearchMatch),
    /// The run has finished. Exactly one `Done` event is delivered per run
    /// unless the run was abandoned because no consumer kept receiving events.
    Done(SearchSummary),
}

/// Handle for observing and cancelling a running search.
///
/// The handle is cheap to clone so multiple owners (for example the UI layer
/// and a progress dialog) can share it.
#[derive(Clone, Debug)]
pub struct SearchHandle {
    cancelled: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl SearchHandle {
    pub(crate) fn with_flags(
        cancelled: Arc<AtomicBool>,
        finished: Arc<AtomicBool>,
    ) -> SearchHandle {
        SearchHandle {
            cancelled,
            finished,
        }
    }

    /// Request cancellation. The worker checks the flag between matches,
    /// between lines and between files and stops as soon as it observes it.
    /// Calling `cancel` after the run finished has no effect.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Whether cancellation was requested on this handle.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Whether the worker thread has finished (normally, cancelled, or
    /// abandoned). Useful to confirm that a search is no longer consuming
    /// resources, for example after dropping the event receiver.
    pub fn is_running(&self) -> bool {
        !self.finished.load(Ordering::SeqCst)
    }
}
