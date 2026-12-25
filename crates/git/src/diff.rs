//! Diff generation: file-level diffs with hunk structure.

use std::path::{Path, PathBuf};

use crate::error::{GitError, Result};
use crate::repo::{GitRepo, posix_path};

/// One line's role inside a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineOrigin {
    /// Unchanged context line.
    Context,
    /// Added on the new side (`+`).
    Addition,
    /// Removed from the old side (`-`).
    Deletion,
}

/// One diff line with its exact line numbers.
///
/// Line numbers are 1-based as git reports them; the unused side is
/// `None`. `content` carries the line's text without the trailing
/// newline; the `no_newline` flag records git's "\ No newline at end of
/// file" marker so callers can reproduce the exact bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedLine {
    pub origin: LineOrigin,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub content: String,
    pub no_newline: bool,
}

/// One hunk: a contiguous block of changed and context lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// The `@@ -a,b +c,d @@` header, verbatim, including any trailing
    /// function-context text.
    pub header: String,
    /// The 1-based first line of the hunk on the old side.
    pub old_start: u32,
    /// The number of old-side lines in the hunk (context + deletions).
    pub old_lines: u32,
    /// The 1-based first line of the hunk on the new side.
    pub new_start: u32,
    /// The number of new-side lines in the hunk (context + additions).
    pub new_lines: u32,
    /// The hunk's lines in order (context, deletions, additions).
    pub lines: Vec<UnifiedLine>,
}

impl Hunk {
    /// The number of added lines in this hunk.
    pub fn additions(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| line.origin == LineOrigin::Addition)
            .count()
    }

    /// The number of deleted lines in this hunk.
    pub fn deletions(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| line.origin == LineOrigin::Deletion)
            .count()
    }
}

/// One file's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// The path the diff applies to, relative to the worktree root.
    pub path: PathBuf,
    /// For a rename, the old path; `None` otherwise.
    pub origin: Option<PathBuf>,
    /// True when the file is binary and has no line-level diff.
    pub binary: bool,
    /// True when only the file mode changed (no content hunks).
    pub mode_change: bool,
    pub hunks: Vec<Hunk>,
}

impl FileDiff {
    /// Total added lines across all hunks.
    pub fn additions(&self) -> usize {
        self.hunks.iter().map(Hunk::additions).sum()
    }

    /// Total deleted lines across all hunks.
    pub fn deletions(&self) -> usize {
        self.hunks.iter().map(Hunk::deletions).sum()
    }

    /// True when the diff carries no change at all.
    pub fn is_empty(&self) -> bool {
        !self.binary && !self.mode_change && self.hunks.is_empty()
    }
}

/// Diffs one file's worktree content against the index.
///
/// Returns `Ok(None)` when the worktree matches the index for that
/// path (nothing unstaged). Untracked files diff against the empty
/// blob, so their whole content comes back as additions.
pub fn worktree_diff(repo: &GitRepo, path: &Path) -> Result<Option<FileDiff>> {
    repo.refresh_index()?;
    let relative = repo
        .relative_path(path)
        .ok_or_else(|| GitError::NotARepository(path.to_path_buf()))?;
    let mut options = git2::DiffOptions::new();
    options.pathspec(posix_path(&relative).as_str());
    options.context_lines(3);
    // Untracked worktree files count as content against the empty
    // index entry, so their whole content comes back as additions —
    // and patch printing only emits their lines with this flag on.
    options.include_untracked(true);
    options.show_untracked_content(true);
    let diff = repo
        .inner()
        .diff_index_to_workdir(None, Some(&mut options))?;
    let mut diffs = convert(diff)?;
    Ok(diffs.pop().filter(|diff| !diff.is_empty()))
}

/// Diffs one file's index content against HEAD.
///
/// Returns `Ok(None)` when the index matches HEAD for that path
/// (nothing staged). On an unborn HEAD the whole index content counts
/// as staged additions.
pub fn staged_diff(repo: &GitRepo, path: &Path) -> Result<Option<FileDiff>> {
    repo.refresh_index()?;
    let relative = repo
        .relative_path(path)
        .ok_or_else(|| GitError::NotARepository(path.to_path_buf()))?;
    let mut options = git2::DiffOptions::new();
    options.pathspec(posix_path(&relative).as_str());
    let diff = match repo.inner().head() {
        Ok(head) => {
            let commit = head.peel_to_commit()?;
            let tree = commit.tree()?;
            repo.inner()
                .diff_tree_to_index(Some(&tree), None, Some(&mut options))?
        }
        Err(_) => {
            // Unborn HEAD: everything in the index is a staged addition.
            repo.inner()
                .diff_tree_to_index(None, None, Some(&mut options))?
        }
    };
    let mut diffs = convert(diff)?;
    Ok(diffs.pop().filter(|diff| !diff.is_empty()))
}

/// Diffs the whole worktree against the index (every unstaged file).
pub fn worktree_diff_all(repo: &GitRepo) -> Result<Vec<FileDiff>> {
    repo.refresh_index()?;
    // Untracked worktree files are content the user can stage; they
    // belong in the whole-tree diff just like tracked edits.
    let mut options = git2::DiffOptions::new();
    options.include_untracked(true);
    options.show_untracked_content(true);
    let diff = repo
        .inner()
        .diff_index_to_workdir(None, Some(&mut options))?;
    convert(diff)
}

fn convert(diff: git2::Diff) -> Result<Vec<FileDiff>> {
    let mut files: Vec<FileDiff> = Vec::new();
    diff.print(git2::DiffFormat::Patch, |delta, hunk, line| {
        // `print` walks one callback per patch line; the line's origin
        // character says which patch line it is. `F` marks the file
        // header block, `H` a hunk header (with the hunk attached), and
        // ` ` / `+` / `-` content lines. The EOFNL markers (`=`, `<`,
        // `>`) repeat the "\ No newline at end of file" note — the
        // content lines themselves already know they lack the newline
        // because their bytes end without one.
        match line.origin() {
            'F' => {
                let path = display_path(&delta);
                if files.last().is_none_or(|last| last.path != path) {
                    files.push(FileDiff {
                        path,
                        origin: rename_origin(&delta),
                        binary: delta_binary(&delta),
                        mode_change: delta_mode_change(&delta),
                        hunks: Vec::new(),
                    });
                }
            }
            'H' => {
                let Some(hunk) = hunk else {
                    return true;
                };
                if let Some(entry) = files.last_mut() {
                    entry.hunks.push(Hunk {
                        header: String::from_utf8_lossy(hunk.header())
                            .trim_end_matches('\n')
                            .to_string(),
                        old_start: hunk.old_start(),
                        old_lines: hunk.old_lines(),
                        new_start: hunk.new_start(),
                        new_lines: hunk.new_lines(),
                        lines: Vec::new(),
                    });
                }
            }
            '+' | '-' | ' ' => {
                let origin = line_origin(line.origin_value());
                let Some(origin) = origin else {
                    return true;
                };
                let bytes = line.content();
                // Only the file's last line can lack its newline; the
                // bytes end without one exactly then.
                let no_newline = !bytes.ends_with(b"\n");
                let content_bytes = if no_newline {
                    bytes
                } else {
                    &bytes[..bytes.len() - 1]
                };
                let unified = UnifiedLine {
                    origin,
                    old_line: line.old_lineno(),
                    new_line: line.new_lineno(),
                    content: String::from_utf8_lossy(content_bytes).into_owned(),
                    no_newline,
                };
                if let Some(entry) = files.last_mut()
                    && let Some(hunk) = entry.hunks.last_mut()
                {
                    hunk.lines.push(unified);
                }
            }
            _ => {}
        }
        true
    })?;
    Ok(files)
}

fn display_path(delta: &git2::DiffDelta) -> PathBuf {
    delta
        .new_file()
        .path()
        .or_else(|| delta.old_file().path())
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn rename_origin(delta: &git2::DiffDelta) -> Option<PathBuf> {
    delta
        .status()
        .eq(&git2::Delta::Renamed)
        .then(|| delta.old_file().path().map(PathBuf::from))
        .flatten()
}

fn delta_binary(delta: &git2::DiffDelta) -> bool {
    delta.flags().contains(git2::DiffFlags::BINARY)
}

fn delta_mode_change(delta: &git2::DiffDelta) -> bool {
    let old = delta.old_file().mode();
    let new = delta.new_file().mode();
    old != new && !delta_binary(delta)
}

fn line_origin(origin: git2::DiffLineType) -> Option<LineOrigin> {
    match origin {
        git2::DiffLineType::Context => Some(LineOrigin::Context),
        git2::DiffLineType::Addition => Some(LineOrigin::Addition),
        git2::DiffLineType::Deletion => Some(LineOrigin::Deletion),
        _ => None,
    }
}
