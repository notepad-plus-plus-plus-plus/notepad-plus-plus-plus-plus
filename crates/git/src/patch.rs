//! Hunk identity and single-hunk patch assembly.
//!
//! Hunk-level staging and reverting work by turning one hunk of a real
//! diff into a precise unified patch and applying it through libgit2 to
//! the index or the worktree. The [`HunkId`] type names a hunk from a
//! previously captured diff; every operation re-derives the live diff
//! and refuses to run when the named hunk no longer matches, so a stale
//! panel can never stage modifications the user did not select.

use crate::diff::{FileDiff, Hunk, LineOrigin, UnifiedLine};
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

/// Splices one hunk's reverse into raw worktree bytes.
///
/// libgit2 applies a worktree patch through its checkout path, and
/// checkout runs the CRLF filter: on a machine with
/// `core.autocrlf = true` (Git for Windows' default, and the Windows
/// CI runner's configuration) reverting one hunk rewrote every line's
/// ending in the file. The editor's contract is byte precision — the
/// revert touches exactly the hunk's lines — so the engine performs
/// the splice itself. The hunk's new side (context and additions)
/// names the lines the live diff saw in the worktree; those lines are
/// replaced by the old side (context and deletions), with untouched
/// context lines keeping their raw bytes verbatim.
pub(crate) fn revert_hunk_in_bytes(bytes: &[u8], hunk: &Hunk) -> Result<Vec<u8>> {
    let lines = split_raw_lines(bytes);
    // The new side is the worktree spelling: context plus additions.
    let new_side: Vec<&UnifiedLine> = hunk
        .lines
        .iter()
        .filter(|line| line.origin != LineOrigin::Deletion)
        .collect();
    let region_start = hunk.new_start.saturating_sub(1) as usize;
    let region_end = region_start + new_side.len();
    if region_end > lines.len() {
        // The live diff described more worktree lines than the file
        // holds; something moved between the diff and the splice.
        return Err(GitError::HunkChanged);
    }
    for (offset, line) in new_side.iter().enumerate() {
        if !same_text(
            lines[region_start + offset].content,
            line.content.as_bytes(),
        ) {
            return Err(GitError::HunkChanged);
        }
    }
    if let Some(last) = new_side.last()
        && last.no_newline
        && (region_end != lines.len() || !lines[region_end - 1].ending.is_empty())
    {
        // The diff saw the file end mid-hunk, but the file continues
        // past it; splicing would silently drop the rest.
        return Err(GitError::HunkChanged);
    }

    // Restored lines take the ending the region itself uses, so a
    // CRLF file regains CRLF lines and an LF file stays LF.
    let local_ending = lines[region_start..region_end]
        .iter()
        .rev()
        .find(|line| !line.ending.is_empty())
        .map(|line| line.ending)
        .unwrap_or(b"\n");

    let mut out = Vec::with_capacity(bytes.len());
    for line in &lines[..region_start] {
        out.extend_from_slice(line.content);
        out.extend_from_slice(line.ending);
    }
    let mut cursor = region_start;
    for line in &hunk.lines {
        match line.origin {
            LineOrigin::Context => {
                out.extend_from_slice(lines[cursor].content);
                out.extend_from_slice(lines[cursor].ending);
                cursor += 1;
            }
            LineOrigin::Addition => cursor += 1,
            LineOrigin::Deletion => {
                out.extend_from_slice(line.content.as_bytes());
                if !line.no_newline {
                    if local_ending == b"\r\n" && !line.content.ends_with('\r') {
                        out.extend_from_slice(b"\r\n");
                    } else {
                        out.extend_from_slice(b"\n");
                    }
                }
            }
        }
    }
    for line in &lines[region_end..] {
        out.extend_from_slice(line.content);
        out.extend_from_slice(line.ending);
    }
    Ok(out)
}

/// The old side of one hunk as file bytes: context and deletions with
/// plain newlines. Used when the worktree lost the file entirely and
/// the revert restores the committed form.
pub(crate) fn hunk_old_side_bytes(hunk: &Hunk) -> Vec<u8> {
    let mut out = Vec::new();
    for line in &hunk.lines {
        if line.origin == LineOrigin::Addition {
            continue;
        }
        out.extend_from_slice(line.content.as_bytes());
        if !line.no_newline {
            out.extend_from_slice(b"\n");
        }
    }
    out
}

/// One worktree line: its bytes and the exact ending that followed
/// them, so splicing can keep untouched bytes verbatim.
struct RawLine<'a> {
    content: &'a [u8],
    ending: &'a [u8],
}

fn split_raw_lines(bytes: &[u8]) -> Vec<RawLine<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            let content_end = if index > start && bytes[index - 1] == b'\r' {
                index - 1
            } else {
                index
            };
            lines.push(RawLine {
                content: &bytes[start..content_end],
                ending: &bytes[content_end..=index],
            });
            start = index + 1;
        }
    }
    if start < bytes.len() {
        lines.push(RawLine {
            content: &bytes[start..],
            ending: b"",
        });
    }
    lines
}

/// Compares a raw line's bytes with the diff's spelling of the same
/// line. The diff reports cleaned text (no trailing carriage return)
/// while the raw worktree line may carry CRLF, and a committed line
/// may itself store the carriage return; both spell one line.
fn same_text(raw: &[u8], diff: &[u8]) -> bool {
    raw == diff || raw.strip_suffix(b"\r") == Some(diff) || diff.strip_suffix(b"\r") == Some(raw)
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
