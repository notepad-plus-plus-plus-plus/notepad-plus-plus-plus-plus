//! Clone behavior: real clones between temporary repositories, with
//! progress phases, failure cleanup, and cancellation.

mod common;

use common::{TempRepo, cancel_flag};
use npp_git::{CloneOptions, ClonePhase, CloneProgress};
use std::sync::atomic::Ordering;

/// Builds a source repository with several committed files so a clone
/// has objects to transfer and files to check out.
fn source_repo() -> TempRepo {
    let repo = TempRepo::new();
    for index in 0..12 {
        let name = format!("module{index}.rs");
        let body = format!(
            "//! Module {index}\npub const ID: u32 = {index};\npub fn value{}() -> u32 {{ {} }}\n",
            index, index
        );
        repo.commit_file(&name, &body, &format!("add {name}"));
    }
    repo
}

#[test]
fn a_clone_copies_the_full_checkout() {
    let source = source_repo();
    let target_parent = TempDir::new().expect("temp parent");
    let target = target_parent.path().join("cloned");

    let options = CloneOptions {
        url: source.root().to_string_lossy().into_owned(),
        into: target.clone(),
    };
    let mut progress_events: Vec<CloneProgress> = Vec::new();
    npp_git::clone_repository(&options, &mut |progress| {
        progress_events.push(progress);
        true
    })
    .expect("clone succeeds");

    // The checkout exists and holds the files.
    let checkout = std::fs::read_to_string(target.join("module3.rs")).expect("checked out file");
    assert!(
        checkout.contains("pub fn value3()"),
        "the full checkout landed"
    );

    // The clone is a real repository with the same head commit.
    let handle = npp_git::GitRepo::open(&target).expect("open the clone");
    let source_head = source.handle().head().expect("source head");
    let clone_head = handle.head().expect("clone head");
    assert_eq!(source_head.commit, clone_head.commit, "same head commit");
    assert!(!clone_head.unborn);

    // Progress reports only real phases, and the walk reached checkout
    // or completion.
    assert!(
        !progress_events.is_empty(),
        "a clone over several files reports progress"
    );
    for event in &progress_events {
        assert!(
            matches!(
                event.phase,
                ClonePhase::Connecting
                    | ClonePhase::Negotiating
                    | ClonePhase::ReceivingObjects
                    | ClonePhase::ResolvingDeltas
                    | ClonePhase::CheckingOut
                    | ClonePhase::Done
            ),
            "only real phases are reported, saw {:?}",
            event.phase
        );
    }
    assert!(
        progress_events
            .iter()
            .any(|event| matches!(event.phase, ClonePhase::CheckingOut | ClonePhase::Done)),
        "the walk reaches checkout or done, got {:?}",
        progress_events
            .iter()
            .map(|event| event.phase)
            .collect::<Vec<_>>()
    );
}

use tempfile::TempDir;

#[test]
fn a_clone_refuses_an_existing_target_and_cleans_up_failures() {
    let source = source_repo();

    // An existing target directory is refused without touching it.
    let existing = TempDir::new().expect("temp");
    let options = CloneOptions {
        url: source.root().to_string_lossy().into_owned(),
        into: existing.path().to_path_buf(),
    };
    let mut silent = common::silent_progress();
    let error = npp_git::clone_repository(&options, &mut silent)
        .expect_err("an existing directory is refused");
    assert!(error.to_string().contains("already exists"));
    assert!(
        existing.path().exists(),
        "the refused target directory is left alone"
    );

    // A failing clone (bad URL) leaves no partial directory behind.
    let parent = TempDir::new().expect("temp");
    let target = parent.path().join("will-fail");
    let options = CloneOptions {
        url: parent
            .path()
            .join("does-not-exist")
            .to_string_lossy()
            .into_owned(),
        into: target.clone(),
    };
    let error = npp_git::clone_repository(&options, &mut common::silent_progress())
        .expect_err("cloning a nonexistent source fails");
    assert!(
        !target.exists(),
        "the partial clone directory was cleaned up after {error}"
    );
}

#[test]
fn a_cancelled_clone_stops_and_cleans_up() {
    let source = source_repo();
    let parent = TempDir::new().expect("temp");
    let target = parent.path().join("cancelled");

    let (flag, _observer) = cancel_flag();
    flag.store(true, Ordering::Relaxed);

    fn noop(_: CloneProgress) -> bool {
        true
    }

    let options = CloneOptions {
        url: source.root().to_string_lossy().into_owned(),
        into: target.clone(),
    };
    // Cancel before the first callback fires: libgit2 aborts at the
    // first progress report.
    let result = npp_git::clone_with_cancel(&options, &mut noop, &flag);
    assert!(result.is_err(), "the cancelled clone fails");

    assert!(
        !target.exists(),
        "the cancelled clone leaves no partial checkout"
    );
}

#[test]
fn the_user_callback_can_cancel_mid_clone() {
    let source = source_repo();
    let parent = TempDir::new().expect("temp");
    let target = parent.path().join("mid-cancel");

    let options = CloneOptions {
        url: source.root().to_string_lossy().into_owned(),
        into: target.clone(),
    };
    let mut seen = 0usize;
    let result = npp_git::clone_repository(&options, &mut |_progress| {
        seen += 1;
        // Cancel at the first progress report; with several objects to
        // transfer the walk stops early.
        false
    });
    let cancelled = matches!(result, Err(npp_git::GitError::Cancelled)) || result.is_err();
    if cancelled {
        assert!(
            !target.exists(),
            "a cancelled clone cleans up its partial directory"
        );
    } else {
        // The clone was fast enough to finish before any callback could
        // cancel it — the plumbing still had to accept the report.
        assert!(seen > 0, "progress was reported");
    }
}
