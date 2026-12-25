//! The crate's error surface.

use std::path::PathBuf;

/// Every failure the Git engine reports.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    /// `start_dir` sits outside any Git worktree.
    #[error("no Git repository found above {}", .0.display())]
    NotARepository(PathBuf),
    /// The repository has no commits yet, so HEAD-based diffs and
    /// unstage operations have no baseline.
    #[error("the repository has no commits yet")]
    UnbornHead,
    /// The caller cancelled the operation (a clone's progress callback
    /// or an explicit cancellation flag).
    #[error("the operation was cancelled")]
    Cancelled,
    /// A commit was requested but the index matches HEAD, so there is
    /// nothing to write.
    #[error("there is nothing to commit")]
    NothingToCommit,
    /// The configured author identity is missing or incomplete.
    #[error("no commit identity configured: {0}")]
    NoIdentity(String),
    /// The hunk a caller named no longer matches the file's live diff —
    /// the index or the worktree moved after the diff was captured.
    #[error("the hunk changed before it could be applied")]
    HunkChanged,
    /// The operation is not representable as a patch, e.g. staging a
    /// hunk of a binary file.
    #[error("{0}")]
    NotPatchable(&'static str),
    /// A filesystem error outside libgit2.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A libgit2 error, carrying libgit2's own message.
    #[error("Git error: {0}")]
    Git(String),
}

/// The crate's result alias.
pub type Result<T> = std::result::Result<T, GitError>;

impl From<git2::Error> for GitError {
    fn from(error: git2::Error) -> Self {
        // libgit2 reports a cancelled callback with its own code; map it
        // onto the crate's cancellation error so callers can distinguish
        // "the user stopped this" from "this failed".
        if error.code() == git2::ErrorCode::GenericError
            && error
                .message()
                .contains("the operation was cancelled by the user")
        {
            return GitError::Cancelled;
        }
        GitError::Git(error.message().to_string())
    }
}
