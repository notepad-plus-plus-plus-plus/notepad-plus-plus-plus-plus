//! Hunk-level operations: precise staging, unstaging, and worktree
//! revert against real repositories, including the stale-hunk guard.

mod common;

use common::TempRepo;
use npp_git::HunkId;
use std::path::Path;

/// The content `two_files_and_three_hunks` builds.
fn layered() -> String {
    let mut lines = Vec::new();
    for index in 1..=30 {
        lines.push(format!("line {index}"));
    }
    lines.join("\n") + "\n"
}

/// Commits the layered file, then edits three separate regions so the
/// worktree diff carries three hunks.
fn two_files_and_three_hunks() -> (TempRepo, Vec<HunkId>) {
    let repo = TempRepo::new();
    repo.commit_file("data.txt", &layered(), "initial");
    let mut content = layered();
    // Hunk 1: line 3 region.
    content = content.replacen("line 3", "line 3 edited", 1);
    // Hunk 2: line 14 region (far enough to split the diff).
    content = content.replacen("line 14", "line 14 edited", 1);
    // Hunk 3: line 27 region.
    content = content.replacen("line 27", "line 27 edited", 1);
    repo.modify_file("data.txt", &content);

    let handle = repo.handle();
    let diff = npp_git::worktree_diff(&handle, Path::new("data.txt"))
        .expect("diff")
        .expect("differs");
    assert_eq!(
        diff.hunks.len(),
        3,
        "the three distant edits split into three hunks"
    );
    let ids = (0..3)
        .map(|index| npp_git::HunkId::of(&diff, index).expect("hunk id"))
        .collect();
    (repo, ids)
}

#[test]
fn staging_one_hunk_leaves_the_others_unstaged() {
    let (repo, ids) = two_files_and_three_hunks();
    let handle = repo.handle();

    npp_git::stage_hunk(&handle, Path::new("data.txt"), &ids[1]).expect("stage hunk 2");

    // The staged diff contains exactly the middle hunk's change.
    let staged = npp_git::staged_diff(&handle, Path::new("data.txt"))
        .expect("staged diff")
        .expect("one hunk staged");
    assert_eq!(staged.hunks.len(), 1, "only the selected hunk was staged");
    let staged_lines: Vec<&str> = staged.hunks[0]
        .lines
        .iter()
        .filter(|line| line.content.contains("edited"))
        .map(|line| line.content.as_str())
        .collect();
    assert_eq!(
        staged_lines,
        vec!["line 14 edited"],
        "the middle hunk's edit"
    );

    // The worktree still differs from the index by the other two hunks.
    let unstaged = npp_git::worktree_diff(&handle, Path::new("data.txt"))
        .expect("worktree diff")
        .expect("two hunks remain unstaged");
    assert_eq!(unstaged.hunks.len(), 2);
    let edits: Vec<&str> = unstaged
        .hunks
        .iter()
        .flat_map(|hunk| hunk.lines.iter())
        .filter(|line| line.content.contains("edited"))
        .map(|line| line.content.as_str())
        .collect();
    assert_eq!(edits.len(), 2, "hunks 1 and 3 are still unstaged");
}

#[test]
fn staging_every_hunk_in_turn_reaches_the_full_file() {
    let (repo, ids) = two_files_and_three_hunks();
    let handle = repo.handle();
    for id in &ids {
        npp_git::stage_hunk(&handle, Path::new("data.txt"), id).expect("stage hunk");
    }
    let unstaged = npp_git::worktree_diff(&handle, Path::new("data.txt")).expect("diff");
    assert!(unstaged.is_none(), "all hunks staged: nothing unstaged");
    let staged = npp_git::staged_diff(&handle, Path::new("data.txt"))
        .expect("staged diff")
        .expect("all changes staged");
    assert_eq!(staged.hunks.len(), 3);
}

#[test]
fn unstaging_one_hunk_keeps_the_rest_staged() {
    let (repo, ids) = two_files_and_three_hunks();
    let handle = repo.handle();

    // Stage everything, then unstage the first hunk only.
    npp_git::stage_paths(&handle, &[Path::new("data.txt")]).expect("stage all");
    let staged = npp_git::staged_diff(&handle, Path::new("data.txt"))
        .expect("staged diff")
        .expect("staged");
    assert_eq!(
        staged.hunks.len(),
        3,
        "staging the file stages all three hunks"
    );

    // The staged hunks carry the same identities as the worktree hunks
    // (same edits, same content), so ids[0] names the first staged
    // hunk.
    npp_git::unstage_hunk(&handle, Path::new("data.txt"), &ids[0]).expect("unstage hunk");

    let staged = npp_git::staged_diff(&handle, Path::new("data.txt"))
        .expect("staged diff")
        .expect("two hunks remain staged");
    assert_eq!(staged.hunks.len(), 2);
    let edits: Vec<&str> = staged
        .hunks
        .iter()
        .flat_map(|hunk| hunk.lines.iter())
        .filter(|line| line.content.contains("edited"))
        .map(|line| line.content.as_str())
        .collect();
    assert!(
        !edits.contains(&"line 3 edited"),
        "the first hunk's edit left the index"
    );
    assert!(edits.contains(&"line 14 edited"));
    assert!(edits.contains(&"line 27 edited"));
}

#[test]
fn reverting_one_hunk_discards_exactly_that_edit() {
    let (repo, ids) = two_files_and_three_hunks();
    let handle = repo.handle();

    npp_git::discard_worktree_hunk(&handle, Path::new("data.txt"), &ids[2]).expect("revert hunk 3");

    let content = std::fs::read_to_string(repo.root().join("data.txt")).expect("read");
    assert!(content.contains("line 3 edited"), "hunk 1 untouched");
    assert!(content.contains("line 14 edited"), "hunk 2 untouched");
    assert!(
        !content.contains("line 27 edited"),
        "hunk 3's edit was discarded"
    );
    assert!(
        content.contains("line 27\n") || content.contains("line 27\n"),
        "the original line 27 restored"
    );
}

#[test]
fn reverting_a_hunk_is_byte_precise_under_autocrlf() {
    let repo = TempRepo::new();
    repo.commit_file("data.txt", &layered(), "initial");
    // A worktree the way `core.autocrlf = true` machines spell it:
    // CRLF on disk, LF in the index, one edited line. The Windows
    // runner's global configuration produces exactly this repository.
    repo.repo
        .config()
        .expect("config")
        .set_str("core.autocrlf", "true")
        .expect("autocrlf");
    let crlf = layered().replace('\n', "\r\n");
    let edited = crlf.replace("line 27\r", "line 27 edited\r");
    repo.modify_file("data.txt", &edited);

    let handle = repo.handle();
    let diff = npp_git::worktree_diff(&handle, Path::new("data.txt"))
        .expect("diff")
        .expect("differs");
    let id = npp_git::HunkId::of(&diff, 0).expect("id");
    npp_git::discard_worktree_hunk(&handle, Path::new("data.txt"), &id).expect("revert");

    let bytes = std::fs::read(repo.root().join("data.txt")).expect("read");
    assert_eq!(
        String::from_utf8(bytes).expect("utf8"),
        crlf,
        "only the edited line reverted; no line's ending rewritten"
    );
}

#[test]
fn reverting_a_hunk_never_rewrites_untouched_lines() {
    let repo = TempRepo::new();
    repo.commit_file("data.txt", "one\ntwo\nthree\nfour\nfive\n", "initial");
    repo.repo
        .config()
        .expect("config")
        .set_str("core.autocrlf", "true")
        .expect("autocrlf");
    // Mixed endings in the worktree: lines one and four carry CRLF.
    // The diff compares cleaned text, but the revert must preserve the
    // raw bytes of every line outside the hunk and give the restored
    // line the region's own ending.
    repo.modify_file("data.txt", "one\r\ntwo\nthree edited\nfour\r\nfive\n");

    let handle = repo.handle();
    let diff = npp_git::worktree_diff(&handle, Path::new("data.txt"))
        .expect("diff")
        .expect("differs");
    assert_eq!(diff.hunks.len(), 1);
    let id = npp_git::HunkId::of(&diff, 0).expect("id");
    npp_git::discard_worktree_hunk(&handle, Path::new("data.txt"), &id).expect("revert");

    let bytes = std::fs::read(repo.root().join("data.txt")).expect("read");
    assert_eq!(
        bytes,
        b"one\r\ntwo\nthree\nfour\r\nfive\n".as_slice(),
        "untouched lines keep their exact bytes; the restored line takes the local style"
    );
}

#[test]
fn restaging_an_already_staged_hunk_is_refused() {
    let (repo, ids) = two_files_and_three_hunks();
    let handle = repo.handle();

    // Stage hunk 2: the live worktree diff no longer contains that
    // change, so staging it again must fail rather than guess.
    npp_git::stage_hunk(&handle, Path::new("data.txt"), &ids[1]).expect("stage hunk 2");

    let result = npp_git::stage_hunk(&handle, Path::new("data.txt"), &ids[1]);
    assert!(result.is_err(), "a stale hunk identity must be rejected");
    assert!(matches!(
        result.unwrap_err(),
        npp_git::GitError::HunkChanged
    ));

    // And the index still holds exactly what the first stage put there.
    let staged = npp_git::staged_diff(&handle, Path::new("data.txt"))
        .expect("staged diff")
        .expect("staged");
    assert_eq!(staged.hunks.len(), 1, "nothing extra was staged");
}

#[test]
fn a_stale_hunk_is_found_after_earlier_hunks_were_applied() {
    // The content fallback: after an earlier hunk changes line counts,
    // the later hunk's captured ranges no longer match the live diff —
    // but its changed lines still identify it.
    let repo = TempRepo::new();
    let mut lines: Vec<String> = (1..=30).map(|index| format!("line {index}")).collect();
    // Hunk 1: an insertion that shifts every later new-side line.
    lines.insert(4, "inserted one".to_string());
    lines.insert(5, "inserted two".to_string());
    // Hunk 2 and 3: equal-count edits further down.
    let mut content = lines.join("\n") + "\n";
    content = content.replacen("line 14", "line 14 edited", 1);
    content = content.replacen("line 27", "line 27 edited", 1);
    let original: String = (1..=30)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    repo.commit_file("data.txt", &original, "initial");
    repo.modify_file("data.txt", &content);

    let handle = repo.handle();
    let diff = npp_git::worktree_diff(&handle, Path::new("data.txt"))
        .expect("diff")
        .expect("differs");
    assert_eq!(diff.hunks.len(), 3, "three separate hunks");
    let ids: Vec<HunkId> = (0..3)
        .map(|index| npp_git::HunkId::of(&diff, index).expect("hunk id"))
        .collect();

    npp_git::stage_hunk(&handle, Path::new("data.txt"), &ids[0]).expect("stage the insertion");

    // The captured identity for the line-27 hunk has stale ranges, but
    // its content still names it in the live diff.
    let result = npp_git::stage_hunk(&handle, Path::new("data.txt"), &ids[2]);
    assert!(result.is_ok(), "a shifted-but-intact hunk still stages");

    let staged = npp_git::staged_diff(&handle, Path::new("data.txt"))
        .expect("staged diff")
        .expect("staged");
    let edits: Vec<&str> = staged
        .hunks
        .iter()
        .flat_map(|hunk| hunk.lines.iter())
        .filter(|line| line.content.contains("edited"))
        .map(|line| line.content.as_str())
        .collect();
    assert_eq!(
        edits,
        vec!["line 27 edited"],
        "exactly the selected hunk staged"
    );
}

#[test]
fn hunks_without_trailing_newline_stage_and_revert() {
    let repo = TempRepo::new();
    // The committed file does not end with a newline.
    repo.commit_file("noeol.txt", "alpha\nbeta\ngamma", "initial");
    let edit = "alpha\nbeta changed\ngamma";
    repo.modify_file("noeol.txt", edit);
    let handle = repo.handle();

    let diff = npp_git::worktree_diff(&handle, Path::new("noeol.txt"))
        .expect("diff")
        .expect("differs");
    let id = npp_git::HunkId::of(&diff, 0).expect("id");
    let patch = npp_git::hunk_patch_text(&diff, 0, false).expect("patch");
    assert!(
        patch.contains("\\ No newline at end of file"),
        "the patch preserves the no-newline marker:\n{patch}"
    );

    // Revert the worktree hunk: the file is byte-identical to HEAD
    // again, newline included in the comparison.
    npp_git::discard_worktree_hunk(&handle, Path::new("noeol.txt"), &id).expect("revert");
    let content = std::fs::read_to_string(repo.root().join("noeol.txt")).expect("read");
    assert_eq!(content, "alpha\nbeta\ngamma", "the file is back to HEAD");

    // Re-apply the edit and stage the hunk: the staged side carries
    // exactly the changed line.
    repo.modify_file("noeol.txt", edit);
    let diff = npp_git::worktree_diff(&handle, Path::new("noeol.txt"))
        .expect("diff")
        .expect("differs again");
    let id = npp_git::HunkId::of(&diff, 0).expect("id again");
    npp_git::stage_hunk(&handle, Path::new("noeol.txt"), &id).expect("stage");
    let staged = npp_git::staged_diff(&handle, Path::new("noeol.txt"))
        .expect("staged diff")
        .expect("staged");
    assert_eq!(staged.additions(), 1, "exactly the edited line staged");

    // Unstage the staged hunk through its reverse patch: the index is
    // back to HEAD.
    npp_git::unstage_hunk(&handle, Path::new("noeol.txt"), &id).expect("unstage");
    let staged = npp_git::staged_diff(&handle, Path::new("noeol.txt")).expect("staged diff");
    assert!(staged.is_none(), "the staged side is back to HEAD");
}
