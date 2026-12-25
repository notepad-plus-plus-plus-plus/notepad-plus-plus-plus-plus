//! Worktree and index status.

use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::repo::GitRepo;

/// What happened to one file on one side of the status split
/// (staged = index vs HEAD, unstaged = worktree vs index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// A new file on this side (added to the index, or an untracked
    /// worktree file).
    Added,
    /// Content changed.
    Modified,
    /// The file is gone from this side.
    Deleted,
    /// The path was renamed; [`FileStatus::origin`] carries the old path.
    Renamed,
    /// Mode or type changed (symlink ↔ file) without content change.
    TypeChange,
    /// A merge conflict marker set; the file needs resolution.
    Conflicted,
}

/// One path's state across the index and the worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStatus {
    /// The path, relative to the worktree root. For a rename this is
    /// the current (new) path.
    pub path: PathBuf,
    /// For a rename, the path the file came from, relative to the root.
    pub origin: Option<PathBuf>,
    /// The staged change (index vs HEAD), if any.
    pub staged: Option<ChangeKind>,
    /// The unstaged change (worktree vs index), if any. Untracked files
    /// report [`ChangeKind::Added`].
    pub unstaged: Option<ChangeKind>,
}

impl FileStatus {
    /// True when neither side reports a change — the file is clean.
    pub fn is_clean(&self) -> bool {
        self.staged.is_none() && self.unstaged.is_none()
    }

    /// True when the file needs conflict resolution.
    pub fn is_conflicted(&self) -> bool {
        self.staged == Some(ChangeKind::Conflicted) || self.unstaged == Some(ChangeKind::Conflicted)
    }
}

/// Classifies every changed path in the repository.
///
/// The list is sorted by path for stable display, includes untracked
/// files (as unstaged `Added`), and excludes ignored files. Clean
/// repositories return an empty list.
pub fn status(repo: &GitRepo) -> Result<Vec<FileStatus>> {
    repo.refresh_index()?;
    let mut options = git2::StatusOptions::new();
    options.show(git2::StatusShow::IndexAndWorkdir);
    options.include_untracked(true);
    options.recurse_untracked_dirs(false);
    options.renames_head_to_index(true);
    options.include_ignored(false);
    options.exclude_submodules(true);
    options.no_refresh(false);

    let entries = repo.inner().statuses(Some(&mut options))?;
    let mut files = Vec::with_capacity(entries.len());
    for entry in entries.iter() {
        let bits = entry.status();
        // `CURRENT` is git's zero value (an unchanged path) — the empty
        // set, which every other status already covers, so only an
        // empty bit set skips the entry.
        if bits.is_empty() {
            continue;
        }
        // Conflicted files: libgit2 reports them through CONFLICTED and
        // does not double-report index/worktree bits for them.
        #[cfg(feature = "status_debug_print")]
        eprintln!("entry bits={bits:?} path={:?}", entry.path());
        let (staged, unstaged) = if bits.contains(git2::Status::CONFLICTED) {
            (Some(ChangeKind::Conflicted), Some(ChangeKind::Conflicted))
        } else {
            (
                index_change(bits, entry.head_to_index().as_ref()),
                worktree_change(bits, entry.index_to_workdir().as_ref()),
            )
        };
        if staged.is_none() && unstaged.is_none() {
            continue;
        }
        // The reported path: the new path for renames (head_to_index's
        // destination), otherwise the status entry's path.
        let path = entry
            .head_to_index()
            .and_then(|delta| delta.new_file().path().map(Path::to_path_buf))
            .or_else(|| entry.path().map(PathBuf::from))
            .unwrap_or_default();
        let origin = rename_origin(entry.head_to_index().as_ref())
            .or_else(|| rename_origin(entry.index_to_workdir().as_ref()));
        files.push(FileStatus {
            path,
            origin,
            staged,
            unstaged,
        });
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

fn rename_origin(delta: Option<&git2::DiffDelta>) -> Option<PathBuf> {
    delta
        .filter(|d| matches!(d.status(), git2::Delta::Renamed))
        .and_then(|d| d.old_file().path().map(PathBuf::from))
}

fn index_change(bits: git2::Status, delta: Option<&git2::DiffDelta>) -> Option<ChangeKind> {
    if bits.contains(git2::Status::INDEX_NEW) {
        return Some(ChangeKind::Added);
    }
    if bits.contains(git2::Status::INDEX_MODIFIED) {
        return Some(ChangeKind::Modified);
    }
    if bits.contains(git2::Status::INDEX_DELETED) {
        return Some(ChangeKind::Deleted);
    }
    if bits.contains(git2::Status::INDEX_RENAMED) {
        return Some(ChangeKind::Renamed);
    }
    if bits.contains(git2::Status::INDEX_TYPECHANGE) {
        return Some(ChangeKind::TypeChange);
    }
    let _ = delta;
    None
}

fn worktree_change(bits: git2::Status, delta: Option<&git2::DiffDelta>) -> Option<ChangeKind> {
    if bits.contains(git2::Status::WT_NEW) {
        return Some(ChangeKind::Added);
    }
    if bits.contains(git2::Status::WT_MODIFIED) {
        return Some(ChangeKind::Modified);
    }
    if bits.contains(git2::Status::WT_DELETED) {
        return Some(ChangeKind::Deleted);
    }
    if bits.contains(git2::Status::WT_RENAMED) {
        return Some(ChangeKind::Renamed);
    }
    if bits.contains(git2::Status::WT_TYPECHANGE) {
        return Some(ChangeKind::TypeChange);
    }
    let _ = delta;
    None
}
