//! Error type for the Find in Files engine.

use std::path::PathBuf;

/// Errors that can prevent a search from starting.
///
/// The engine never surfaces per-file errors mid-run: unreadable or malformed
/// files are skipped during traversal (Replace in Files reports them as
/// [`crate::ReplaceOutcome::Failed`] outcomes instead). Only the validations
/// performed by [`crate::spawn_search`] and [`crate::spawn_replace_in_files`]
/// before the worker starts, and the validations performed by
/// [`crate::find_in_buffer`] / [`crate::replace_in_buffer`] before scanning,
/// produce `SearchError`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SearchError {
    /// The pattern is not a valid regular expression (only possible in
    /// [`crate::SearchMode::Regex`]; literal patterns cannot be invalid).
    #[error("invalid regular expression: {0}")]
    InvalidPattern(String),
    /// The pattern is empty. In-buffer search and replace require a
    /// non-empty pattern.
    #[error("empty search pattern")]
    EmptyPattern,
    /// A glob in `include_globs` or `exclude_globs` is malformed.
    #[error("invalid glob filter: {0}")]
    InvalidGlob(String),
    /// The search root does not exist.
    #[error("search root does not exist: {}", root.display())]
    RootMissing {
        /// The missing root path.
        root: PathBuf,
    },
    /// An I/O error occurred while validating the search root.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
