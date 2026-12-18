//! Error type for the Find in Files engine.

use std::path::PathBuf;

/// Errors that can prevent a search from starting.
///
/// The engine never surfaces per-file errors mid-run: unreadable or malformed
/// files are skipped during traversal. Only the validations performed by
/// [`crate::spawn_search`] before the worker starts produce `SearchError`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SearchError {
    /// The pattern is not a valid regular expression (only possible in
    /// [`crate::SearchMode::Regex`]; literal patterns cannot be invalid).
    #[error("invalid regular expression: {0}")]
    InvalidPattern(String),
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
