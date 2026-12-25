#![forbid(unsafe_code)]

//! Git integration for Notepad: a synchronous, GUI-free engine over
//! libgit2 that owns every repository operation the application needs.
//!
//! The crate performs no scheduling of its own. The application calls it
//! from background threads and applies the results to its views, so every
//! function here is a plain blocking call with no dependency on GPUI, no
//! internal threads, and no global state. One [`GitRepo`] handle wraps one
//! `git2::Repository`; long-lived handles stay valid while the worktree
//! changes underneath them because every operation re-reads the index and
//! the worktree.
//!
//! # Capability map
//!
//! * Discovery — [`discover`] walks up from a directory to the enclosing
//!   repository; [`GitRepo::open`] opens a worktree handle.
//! * Status — [`status`] classifies every path into staged and unstaged
//!   [`ChangeKind`]s, with rename origins and conflict detection.
//! * Diffs — [`worktree_diff`] (index → worktree) and [`staged_diff`]
//!   (HEAD → index) produce [`FileDiff`]s whose [`Hunk`]s carry exact
//!   line ranges and line content, including rename detection and the
//!   binary-file marker.
//! * Staging — [`stage_paths`] / [`unstage_paths`] move whole files
//!   between the worktree, the index, and HEAD; [`stage_hunk`],
//!   [`unstage_hunk`], and [`revert_hunk`] move one hunk at a time by
//!   applying a precise patch against the current index or worktree.
//! * Commit — [`commit`] writes the current index as a commit with the
//!   repository's configured identity.
//! * Clone — [`clone_repository`] reports real phase progress
//!   ([`ClonePhase`]) straight from libgit2's transfer and checkout
//!   callbacks, never a fabricated percentage. Cancellation works
//!   through the progress callback or an explicit shared flag
//!   ([`clone_with_cancel`]), and partial directories are cleaned up.
//!
//! # Hunk operations and consistency
//!
//! A hunk identity ([`HunkId`]) names one hunk by its header and range.
//! [`stage_hunk`], [`unstage_hunk`], and [`revert_hunk`] re-derive the
//! live diff first and apply the patch only when the named hunk still
//! matches the file's current state; when the index moved since the diff
//! was captured, the operation fails with [`GitError::HunkChanged`]
//! instead of staging unrelated modifications. Binary files, empty
//! files, and files whose only change is mode are rejected for hunk
//! operations with a specific error so callers can fall back to
//! whole-file staging.
//!
//! # Errors
//!
//! [`GitError`] converts libgit2 failures into a small enumerated set
//! the application can present: not a repository, cancellation, an
//! unborn HEAD, nothing to commit, a changed hunk, and a general
//! libgit2 error carrying libgit2's own message.

pub mod clone;
pub mod commit;
pub mod diff;
pub mod error;
pub mod patch;
pub mod repo;
pub mod stage;
pub mod status;

pub use clone::{CloneOptions, ClonePhase, CloneProgress, clone_repository, clone_with_cancel};
pub use commit::{commit, commit_identity};
pub use diff::{FileDiff, Hunk, LineOrigin, staged_diff, worktree_diff, worktree_diff_all};
pub use error::{GitError, Result};
pub use patch::{HunkId, file_patch_text, find_hunk, hunk_patch_text};
pub use repo::{GitRepo, HeadInfo, discover};
pub use stage::{discard_worktree_hunk, stage_hunk, stage_paths, unstage_hunk, unstage_paths};
pub use status::{ChangeKind, FileStatus, status};
