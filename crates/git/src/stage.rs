//! Staging, unstaging, and hunk-level operations.

use std::path::Path;

use crate::diff::worktree_diff;
use crate::error::{GitError, Result};
use crate::patch::{HunkId, find_hunk, hunk_patch_text};
use crate::repo::{GitRepo, posix_path};

/// Stages whole files (worktree → index), the exact paths given.
///
/// Deleted files stage as deletions (`add` on a missing path records
/// the removal), new files stage as additions. Paths may be absolute
/// inside the worktree or worktree-relative.
pub fn stage_paths(repo: &GitRepo, paths: &[&Path]) -> Result<()> {
    repo.refresh_index()?;
    let mut index = repo.inner().index()?;
    for path in paths {
        let relative = posix_path(&relative_or_self(repo, path));
        index.add_path(Path::new(&relative)).or_else(|error| {
            // A deleted file's path no longer exists; record the
            // deletion explicitly instead of failing the whole batch.
            if path_exists_in_worktree(repo, Path::new(&relative)) {
                Err(error)
            } else {
                index.remove_path(Path::new(&relative)).map_err(|_| error)
            }
        })?;
    }
    index.write()?;
    Ok(())
}

/// Unstages whole files (index → HEAD state), the exact paths given.
///
/// A newly added file unstages to untracked; a modified file unstages
/// to its HEAD content in the index (the worktree keeps the edits).
/// On an unborn HEAD this empties the named entries from the index.
pub fn unstage_paths(repo: &GitRepo, paths: &[&Path]) -> Result<()> {
    repo.refresh_index()?;
    let relatives: Vec<String> = paths
        .iter()
        .map(|path| posix_path(&relative_or_self(repo, path)))
        .collect();
    let head_commit = head_commit(repo)?;
    match head_commit {
        // libgit2's reset-to-HEAD restores the named index entries to
        // their HEAD state — git reset HEAD <paths> semantics; entries
        // absent from HEAD drop out of the index entirely.
        Some(commit) => {
            let object = commit.as_object();
            repo.inner().reset_default(Some(object), &relatives)?;
        }
        None => {
            let mut index = repo.inner().index()?;
            for relative in &relatives {
                index.remove_path(Path::new(relative))?;
            }
            index.write()?;
        }
    }
    Ok(())
}

/// Stages exactly one hunk (worktree → index).
///
/// The hunk is named by [`HunkId`] from a diff the caller captured
/// earlier; this re-derives the live worktree diff, locates the named
/// hunk (see [`find_hunk`]), and applies only that hunk to the index.
/// When the index or the file changed since the diff was captured, the
/// call fails with [`GitError::HunkChanged`] and nothing is staged.
pub fn stage_hunk(repo: &GitRepo, path: &Path, id: &HunkId) -> Result<()> {
    repo.refresh_index()?;
    let diff = live_worktree_diff(repo, path)?;
    let index = find_hunk(&diff, id)?;
    let patch = hunk_patch_text(&diff, index, false)?;
    let parsed = git2::Diff::from_buffer(patch.as_bytes())?;
    repo.inner()
        .apply(&parsed, git2::ApplyLocation::Index, None)?;
    Ok(())
}

/// Unstages exactly one hunk (index → HEAD side).
///
/// The hunk names a staged change (HEAD → index); applying its reverse
/// patch to the index restores the HEAD side for that hunk only, so
/// the rest of the staged change survives.
pub fn unstage_hunk(repo: &GitRepo, path: &Path, id: &HunkId) -> Result<()> {
    repo.refresh_index()?;
    let relative = relative_or_self(repo, path);
    let staged = crate::diff::staged_diff(repo, &relative)?.ok_or(GitError::HunkChanged)?;
    let index = find_hunk(&staged, id)?;
    let patch = hunk_patch_text(&staged, index, true)?;
    let parsed = git2::Diff::from_buffer(patch.as_bytes())?;
    repo.inner()
        .apply(&parsed, git2::ApplyLocation::Index, None)?;
    Ok(())
}

/// Reverts exactly one hunk in the worktree (worktree → index state).
///
/// The hunk names an unstaged change; discarding it removes exactly
/// that hunk's edits and leaves every other unstaged hunk — and every
/// other byte of the file — untouched. The engine splices the hunk
/// itself instead of applying the patch through libgit2's worktree
/// path, whose writes run the checkout CRLF filter and re-encode the
/// whole file's line endings on `core.autocrlf` machines (Git for
/// Windows' default).
pub fn discard_worktree_hunk(repo: &GitRepo, path: &Path, id: &HunkId) -> Result<()> {
    repo.refresh_index()?;
    let diff = live_worktree_diff(repo, path)?;
    let index = find_hunk(&diff, id)?;
    let hunk = &diff.hunks[index];
    let file = repo.root().join(&diff.path);
    let reverted = match std::fs::read(&file) {
        Ok(bytes) => crate::patch::revert_hunk_in_bytes(&bytes, hunk)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // The worktree lost the file entirely; the revert restores
            // the hunk's old side, which is the committed form.
            crate::patch::hunk_old_side_bytes(hunk)
        }
        Err(error) => return Err(error.into()),
    };
    std::fs::write(&file, reverted)?;
    Ok(())
}

/// Re-derives the worktree diff for one path, refusing binary files.
fn live_worktree_diff(repo: &GitRepo, path: &Path) -> Result<crate::diff::FileDiff> {
    let diff = worktree_diff(repo, path)?.ok_or(GitError::HunkChanged)?;
    if diff.binary {
        return Err(GitError::NotPatchable(
            "binary files have no line-level hunks",
        ));
    }
    Ok(diff)
}

fn relative_or_self(repo: &GitRepo, path: &Path) -> std::path::PathBuf {
    repo.relative_path(path)
        .unwrap_or_else(|| path.to_path_buf())
}

fn path_exists_in_worktree(repo: &GitRepo, relative: &Path) -> bool {
    repo.root().join(relative).exists()
}

fn head_commit(repo: &GitRepo) -> Result<Option<git2::Commit<'_>>> {
    match repo.inner().head() {
        Ok(head) => Ok(Some(head.peel_to_commit()?)),
        Err(error) if error.code() == git2::ErrorCode::UnbornBranch => Ok(None),
        Err(error) if error.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}
