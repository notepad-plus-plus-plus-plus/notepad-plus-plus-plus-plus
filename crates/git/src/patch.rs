//! Hunk identity and single-hunk patch assembly.
//!
//! Hunk-level staging and reverting work by turning one hunk of a real
//! diff into a precise unified patch and applying it through libgit2 to
//! the index or the worktree. The [`HunkId`] type names a hunk from a
//! previously captured diff; every operation re-derives the live diff
//! and refuses to run when the named hunk no longer matches, so a stale
//! panel can never stage modifications the user did not select.

use crate::diff::{FileDiff, Hunk, LineOrigin};
use crate::error::{GitError, Result};

/// Identifies one hunk inside one file's diff.
///
/// Identity is semantic, not positional: the hunk's changed lines (the
/// additions and deletions, in order, with content) pin the hunk down
/// wherever it now sits, while its header and ranges still select an
/// exact match when nothing moved. Any edit that removes or alters the
/// selected change makes the identity unresolvable, and the operation
/// fails with [`GitError::HunkChanged`] instead of staging a neighbor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkId {
    /// The file's path, relative to the worktree root.
    pub path: String,
    /// The hunk's `@@ ... @@` header, verbatim, as captured.
    pub header: String,
    /// The hunk's old-side start line, as captured.
    pub old_start: u32,
    /// The hunk's new-side start line, as captured.
    pub new_start: u32,
    /// The hunk's changed lines in order: origin and content for every
    /// addition and deletion (context is not identity-relevant).
    pub changes: Vec<(LineOrigin, String)>,
}

impl HunkId {
    /// Names the hunk at `hunk_index` inside `diff`.
    pub fn of(diff: &FileDiff, hunk_index: usize) -> Result<HunkId> {
        let hunk = diff.hunks.get(hunk_index).ok_or(GitError::HunkChanged)?;
        Ok(Self::from_hunk(&diff.path.to_string_lossy(), hunk))
    }

    fn from_hunk(path: &str, hunk: &Hunk) -> HunkId {
        HunkId {
            path: path.to_string(),
            header: hunk.header.clone(),
            old_start: hunk.old_start,
            new_start: hunk.new_start,
            changes: hunk
                .lines
                .iter()
                .filter(|line| line.origin != LineOrigin::Context)
                .map(|line| (line.origin, line.content.clone()))
                .collect(),
        }
    }
}

/// Finds the index of a named hunk in a freshly derived diff.
///
/// The exact match (header plus ranges) wins when nothing moved. When
/// the ranges shifted — an earlier hunk was applied and the line
/// numbers moved — the hunk's changed-lines content still identifies
/// it, so the fallback matches on content. When neither matches, the
/// caller's view is stale and [`GitError::HunkChanged`] is the honest
/// answer.
pub fn find_hunk(diff: &FileDiff, id: &HunkId) -> Result<usize> {
    let exact = diff.hunks.iter().position(|hunk| {
        hunk.header == id.header && hunk.old_start == id.old_start && hunk.new_start == id.new_start
    });
    if let Some(index) = exact {
        return Ok(index);
    }
    let by_content = diff.hunks.iter().position(|hunk| {
        let changes: Vec<(LineOrigin, &str)> = hunk
            .lines
            .iter()
            .filter(|line| line.origin != LineOrigin::Context)
            .map(|line| (line.origin, line.content.as_str()))
            .collect();
        changes.len() == id.changes.len()
            && changes.iter().zip(id.changes.iter()).all(
                |((origin, content), (id_origin, id_content))| {
                    *origin == *id_origin && content == id_content
                },
            )
    });
    by_content.ok_or(GitError::HunkChanged)
}

/// Builds the unified patch that applies exactly one hunk.
///
/// `reverse` swaps the sides: the patch removes what the hunk added and
/// restores what it deleted, which is how hunk unstage and worktree
/// revert are implemented. The patch carries the file header (paths,
/// rename origin) and the hunk's lines with correct
/// `\ No newline at end of file` markers, and its `@@` ranges are
/// self-consistent so libgit2 can parse it.
pub fn hunk_patch_text(diff: &FileDiff, hunk_index: usize, reverse: bool) -> Result<String> {
    let hunk = diff.hunks.get(hunk_index).ok_or(GitError::HunkChanged)?;
    if diff.binary {
        return Err(GitError::NotPatchable(
            "binary files have no line-level hunks",
        ));
    }
    if hunk.lines.is_empty() {
        return Err(GitError::NotPatchable("the hunk carries no lines"));
    }

    let mut patch = String::new();
    push_file_header(&mut patch, diff, reverse);
    push_hunk_header(&mut patch, hunk, reverse);
    for line in &hunk.lines {
        let marker = match line.origin {
            LineOrigin::Context => ' ',
            LineOrigin::Addition => {
                if reverse {
                    '-'
                } else {
                    '+'
                }
            }
            LineOrigin::Deletion => {
                if reverse {
                    '+'
                } else {
                    '-'
                }
            }
        };
        patch.push(marker);
        patch.push_str(&line.content);
        patch.push('\n');
        if line.no_newline {
            patch.push_str("\\ No newline at end of file\n");
        }
    }
    Ok(patch)
}

/// Builds the whole-file patch (every hunk in one patch text).
pub fn file_patch_text(diff: &FileDiff, reverse: bool) -> Result<String> {
    if diff.binary {
        return Err(GitError::NotPatchable(
            "binary files have no line-level hunks",
        ));
    }
    let mut patch = String::new();
    for index in 0..diff.hunks.len() {
        patch.push_str(&hunk_patch_text(diff, index, reverse)?);
    }
    Ok(patch)
}

fn push_file_header(patch: &mut String, diff: &FileDiff, reverse: bool) {
    // The old side of a reverse patch is the hunk's new side and vice
    // versa; for a rename the reverse patch renames back.
    let default_path = diff.path.to_string_lossy().into_owned();
    let (old_path, new_path) = if reverse {
        (
            default_path.clone(),
            diff.origin
                .as_ref()
                .map(|origin| origin.to_string_lossy().into_owned())
                .unwrap_or_else(|| default_path.clone()),
        )
    } else {
        let origin = diff
            .origin
            .as_ref()
            .map(|origin| origin.to_string_lossy().into_owned())
            .unwrap_or_else(|| default_path.clone());
        (origin, default_path)
    };
    patch.push_str("diff --git a/");
    patch.push_str(&old_path);
    patch.push_str(" b/");
    patch.push_str(&new_path);
    patch.push('\n');
    patch.push_str("--- a/");
    patch.push_str(&old_path);
    patch.push('\n');
    patch.push_str("+++ b/");
    patch.push_str(&new_path);
    patch.push('\n');
}

fn push_hunk_header(patch: &mut String, hunk: &Hunk, reverse: bool) {
    // Keep any trailing function-context text from the verbatim
    // header; git uses it for display only.
    let context = hunk
        .header
        .splitn(3, "@@")
        .nth(2)
        .map(str::to_string)
        .unwrap_or_default();
    let (old_start, old_lines, new_start, new_lines) = if reverse {
        (
            hunk.new_start,
            hunk.new_lines,
            hunk.old_start,
            hunk.old_lines,
        )
    } else {
        (
            hunk.old_start,
            hunk.old_lines,
            hunk.new_start,
            hunk.new_lines,
        )
    };
    patch.push_str(&format!(
        "@@ -{},{} +{},{} @@{}\n",
        old_start, old_lines, new_start, new_lines, context
    ));
}
