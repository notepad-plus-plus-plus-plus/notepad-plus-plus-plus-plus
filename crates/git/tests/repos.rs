//! Status, diff, staging, and commit behavior against real temporary
//! repositories.

mod common;

use common::TempRepo;
use npp_git::{ChangeKind, FileStatus};
use std::path::{Path, PathBuf};

fn find<'a>(files: &'a [FileStatus], path: &str) -> &'a FileStatus {
    files
        .iter()
        .find(|file| file.path == Path::new(path))
        .unwrap_or_else(|| panic!("no status entry for {path}"))
}

#[test]
fn a_clean_repository_reports_no_files() {
    let repo = TempRepo::new();
    repo.commit_file("src/main.rs", "fn main() {}\n", "initial");
    let handle = repo.handle();
    let files = npp_git::status(&handle).expect("status");
    assert!(
        files.is_empty(),
        "a committed-and-clean worktree has no status entries, got {files:?}"
    );
}

#[test]
fn untracked_modified_and_deleted_files_classify() {
    let repo = TempRepo::new();
    repo.commit_file("tracked.rs", "line one\nline two\n", "initial");
    repo.modify_file("tracked.rs", "line one\nline two changed\n");
    std::fs::write(repo.root().join("new.rs"), "untracked\n").expect("untracked");
    repo.remove_file("tracked.rs");
    repo.modify_file("tracked.rs", "line one\nline two changed\n");

    let handle = repo.handle();
    let files = npp_git::status(&handle).expect("status");

    let tracked = find(&files, "tracked.rs");
    assert_eq!(tracked.unstaged, Some(ChangeKind::Modified));
    assert_eq!(tracked.staged, None);

    let new = find(&files, "new.rs");
    assert_eq!(
        new.unstaged,
        Some(ChangeKind::Added),
        "untracked = unstaged Added"
    );
    assert_eq!(new.staged, None);
}

#[test]
fn staging_and_unstaging_move_files_between_sides() {
    let repo = TempRepo::new();
    repo.commit_file("base.rs", "kept\n", "initial");
    repo.modify_file("base.rs", "kept, modified\n");
    std::fs::write(repo.root().join("added.rs"), "new content\n").expect("added");

    let handle = repo.handle();
    npp_git::stage_paths(&handle, &[Path::new("base.rs"), Path::new("added.rs")]).expect("stage");

    let files = npp_git::status(&handle).expect("status after stage");
    let base = find(&files, "base.rs");
    assert_eq!(base.staged, Some(ChangeKind::Modified));
    assert_eq!(
        base.unstaged, None,
        "staging a modification clears the unstaged side"
    );
    let added = find(&files, "added.rs");
    assert_eq!(added.staged, Some(ChangeKind::Added));

    npp_git::unstage_paths(&handle, &[Path::new("added.rs")]).expect("unstage");
    let files = npp_git::status(&handle).expect("status after unstage");
    let added = find(&files, "added.rs");
    assert_eq!(
        added.staged, None,
        "unstaging a new file returns it to untracked"
    );
    assert_eq!(added.unstaged, Some(ChangeKind::Added));
}

#[test]
fn staging_a_deleted_file_records_the_deletion() {
    let repo = TempRepo::new();
    repo.commit_file("gone.rs", "content\n", "initial");
    repo.remove_file("gone.rs");

    let handle = repo.handle();
    npp_git::stage_paths(&handle, &[Path::new("gone.rs")]).expect("stage deletion");
    let files = npp_git::status(&handle).expect("status");
    let gone = find(&files, "gone.rs");
    assert_eq!(gone.staged, Some(ChangeKind::Deleted));
}

#[test]
fn staged_renames_report_their_origin() {
    let repo = TempRepo::new();
    repo.commit_file(
        "old_name.rs",
        "pub fn alpha() -> u32 { 1 }\npub fn beta() -> u32 { 2 }\n",
        "initial",
    );

    // Rename on disk, then stage both sides: libgit2 detects the rename
    // by similarity between the deleted and added entry.
    let handle = repo.handle();
    std::fs::rename(
        repo.root().join("old_name.rs"),
        repo.root().join("new_name.rs"),
    )
    .expect("rename");
    npp_git::stage_paths(
        &handle,
        &[Path::new("old_name.rs"), Path::new("new_name.rs")],
    )
    .expect("stage rename");

    let files = npp_git::status(&handle).expect("status");
    let renamed = files
        .iter()
        .find(|file| file.path == Path::new("new_name.rs"))
        .expect("renamed file is reported under its new name");
    assert_eq!(renamed.staged, Some(ChangeKind::Renamed));
    assert_eq!(
        renamed.origin,
        Some(PathBuf::from("old_name.rs")),
        "the rename origin is the old path"
    );
}

#[test]
fn worktree_diff_covers_untracked_and_tracked_changes() {
    let repo = TempRepo::new();
    repo.commit_file("app.rs", "a\nb\nc\nd\ne\n", "initial");
    repo.modify_file("app.rs", "a\nB\nc\nd\ne\nplus\n");

    std::fs::write(repo.root().join("fresh.rs"), "entirely new\n").expect("untracked");
    let handle = repo.handle();

    let diff = npp_git::worktree_diff(&handle, Path::new("app.rs"))
        .expect("diff")
        .expect("app.rs differs");
    assert_eq!(diff.hunks.len(), 1, "one contiguous change is one hunk");
    assert_eq!(diff.additions(), 2, "the edit plus the appended line");
    assert_eq!(diff.deletions(), 1);

    let fresh = npp_git::worktree_diff(&handle, Path::new("fresh.rs"))
        .expect("diff")
        .expect("untracked files diff against the empty index");
    assert_eq!(fresh.hunks.len(), 1);
    assert_eq!(fresh.additions(), 1);

    let clean = npp_git::worktree_diff(&handle, Path::new("missing.rs")).expect("diff");
    assert!(clean.is_none(), "a path with no change reports no diff");
}

#[test]
fn staged_diff_reports_index_changes() {
    let repo = TempRepo::new();
    repo.commit_file("app.rs", "a\nb\nc\n", "initial");
    repo.modify_file("app.rs", "a\nb changed\nc\n");

    let handle = repo.handle();
    assert!(
        npp_git::staged_diff(&handle, Path::new("app.rs"))
            .expect("staged diff")
            .is_none(),
        "nothing staged yet"
    );
    npp_git::stage_paths(&handle, &[Path::new("app.rs")]).expect("stage");
    let staged = npp_git::staged_diff(&handle, Path::new("app.rs"))
        .expect("staged diff")
        .expect("the staged change");
    assert_eq!(staged.hunks.len(), 1);
    assert_eq!(staged.deletions(), 1);
    assert_eq!(staged.additions(), 1);
}

#[test]
fn binary_files_flag_binary_and_reject_hunks() {
    let repo = TempRepo::new();
    // A PNG-ish header guarantees libgit2's binary detection.
    let png: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 1, 2, 3];
    let full = repo.root().join("asset.bin");
    std::fs::write(&full, png).expect("write binary");
    let handle = repo.handle();
    npp_git::stage_paths(&handle, &[Path::new("asset.bin")]).expect("stage");
    npp_git::commit(&handle, "add binary").expect("commit");

    let modified = [0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 9, 8, 7];
    std::fs::write(&full, modified).expect("modify binary");

    let diff = npp_git::worktree_diff(&handle, Path::new("asset.bin"))
        .expect("diff")
        .expect("the binary differs");
    assert!(diff.binary, "the diff reports a binary file");
    assert!(
        diff.hunks.is_empty(),
        "binary files carry no line-level hunks"
    );

    // Hunk operations refuse binaries before the identity even matters:
    // a hand-built identity against a nonexistent hunk would fail the
    // same way, so assert the binary error surfaces from the diff first.
    let id = npp_git::HunkId {
        path: "asset.bin".to_string(),
        header: "@@ -1 +1 @@".to_string(),
        old_start: 1,
        new_start: 1,
        changes: vec![(npp_git::LineOrigin::Addition, "anything".to_string())],
    };
    let error = npp_git::stage_hunk(&handle, Path::new("asset.bin"), &id)
        .expect_err("hunk staging refuses a binary");
    assert!(matches!(error, npp_git::GitError::NotPatchable(_)));
}

#[test]
fn empty_files_stage_and_commit() {
    let repo = TempRepo::new();
    let full = repo.root().join("empty.txt");
    std::fs::write(&full, b"").expect("empty file");
    let handle = repo.handle();

    let files = npp_git::status(&handle).expect("status");
    let empty = find(&files, "empty.txt");
    assert_eq!(empty.unstaged, Some(ChangeKind::Added));

    npp_git::stage_paths(&handle, &[Path::new("empty.txt")]).expect("stage empty file");
    let id = npp_git::commit(&handle, "add an empty file").expect("commit");
    assert!(!id.is_empty());
    assert!(npp_git::status(&handle).expect("status").is_empty());
}

#[test]
fn commits_advance_head_and_refuse_an_empty_index() {
    let repo = TempRepo::new();
    let handle = repo.handle();

    let first = npp_git::commit(&handle, "nothing staged yet")
        .expect_err("an empty repository has nothing to commit");
    assert!(matches!(
        first,
        npp_git::GitError::NothingToCommit | npp_git::GitError::UnbornHead
    ));

    repo.commit_file("doc.md", "# Title\n", "first commit");
    let head = handle.head().expect("head");
    assert!(!head.unborn);

    // Committing again with an unchanged index reports nothing to do.
    let error = npp_git::commit(&handle, "no changes").expect_err("nothing to commit");
    assert!(matches!(error, npp_git::GitError::NothingToCommit));

    repo.modify_file("doc.md", "# Title\n\nBody.\n");
    npp_git::stage_paths(&handle, &[Path::new("doc.md")]).expect("stage");
    let id = npp_git::commit(&handle, "body added").expect("commit");
    assert_eq!(id.len(), 7, "the abbreviated id is the 7-char short form");
}

#[test]
fn the_identity_falls_back_to_the_global_config() {
    let repo = TempRepo::new();
    repo.commit_file("a.txt", "a\n", "initial");
    let handle = repo.handle();

    // Remove the local identity: commit identity resolution now walks
    // to the global/system config. On a machine with a global identity
    // (a developer machine) the commit succeeds; on a bare environment
    // (a CI runner) it fails with the specific error naming the key —
    // either way the resolution chain is the one the application
    // presents to the user.
    {
        let mut config = repo.repo.config().expect("config");
        let _ = config.remove("user.name");
        let _ = config.remove("user.email");
    }

    repo.modify_file("a.txt", "a changed\n");
    npp_git::stage_paths(&handle, &[Path::new("a.txt")]).expect("stage");
    match npp_git::commit(&handle, "identity from the fallback chain") {
        Ok(_) => {}
        Err(npp_git::GitError::NoIdentity(key)) => {
            assert!(key == "user.name" || key == "user.email");
        }
        Err(other) => panic!("unexpected error: {other}"),
    }
}
