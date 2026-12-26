//! Clone operations with phase-aware progress and cancellation.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::error::{GitError, Result};

/// Where a clone is, in libgit2's own terms.
///
/// Phases report what the underlying operation actually reports — no
/// percentage is invented anywhere. Counts ride along only when
/// libgit2 supplies them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClonePhase {
    /// Contacting the remote; the window before the first sideband or
    /// transfer report.
    Connecting,
    /// The remote is enumerating, counting, and compressing objects to
    /// send (the negotiation window).
    Negotiating,
    /// Objects are being received; counts carry the received/total
    /// object pair when the remote reported a total.
    ReceivingObjects,
    /// Received objects are being indexed and deltas resolved; counts
    /// carry indexed/total deltas when the remote reported them.
    ResolvingDeltas,
    /// Files are being written into the working tree; the count is the
    /// completed checkout progress pair.
    CheckingOut,
    /// The clone finished; the target directory holds a full checkout.
    Done,
}

/// One progress report from a running clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneProgress {
    pub phase: ClonePhase,
    /// Objects received so far (during [`ClonePhase::ReceivingObjects`]).
    pub received_objects: Option<usize>,
    /// Total objects the remote advertised, when it advertised any.
    pub total_objects: Option<usize>,
    /// Deltas resolved so far (during [`ClonePhase::ResolvingDeltas`]).
    pub indexed_deltas: Option<usize>,
    /// Total deltas the remote reported, when it reported any.
    pub total_deltas: Option<usize>,
    /// Files written so far (during [`ClonePhase::CheckingOut`]).
    pub checked_out: Option<usize>,
    /// Total files to check out, when the checkout provides the count.
    pub total_checkouts: Option<usize>,
    /// The latest remote sideband message, verbatim, for display in a
    /// status line.
    pub message: String,
}

/// How a clone is configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneOptions {
    /// The URL to clone from (`https://…`, `ssh://…`, or a local path).
    pub url: String,
    /// The directory to create the clone in. The final path component
    /// must not exist; the clone creates it.
    pub into: PathBuf,
}

/// Clones `url` into the configured directory, reporting real progress.
///
/// Progress reports flow through `on_progress` as the operation runs;
/// returning `false` from the callback cancels the clone at the next
/// network callback point (libgit2 aborts the transfer from inside the
/// callback; a checkout already under way runs to completion). When the
/// clone fails or is cancelled and this call created the target
/// directory, the partial directory is removed, so a cancelled clone
/// leaves nothing behind for the user to trip over.
pub fn clone_repository(
    options: &CloneOptions,
    on_progress: &mut (dyn FnMut(CloneProgress) -> bool + Send),
) -> Result<()> {
    let cancel = Arc::new(AtomicBool::new(false));
    clone_with_cancel(options, on_progress, &cancel)
}

/// The internal clone: a separate cancellation flag tests can set from
/// outside, mid-transfer.
pub fn clone_with_cancel(
    options: &CloneOptions,
    on_progress: &mut (dyn FnMut(CloneProgress) -> bool + Send),
    cancel: &Arc<AtomicBool>,
) -> Result<()> {
    // A cancel that arrived before the clone started fails fast,
    // before anything is created.
    if cancel.load(Ordering::Relaxed) {
        return Err(GitError::Cancelled);
    }
    let target = options.into.as_path();
    if target.exists() {
        return Err(GitError::Git(format!(
            "the target directory {} already exists",
            target.display()
        )));
    }
    // Create every parent so the only directory this call makes is the
    // clone target itself — and the only one it removes on failure.
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // The three libgit2 callbacks run during one blocking clone call
    // and all funnel into one reporter; the mutex shares the user's
    // callback between them (the callbacks are `Send`, so the shared
    // state is an `Arc<Mutex<_>>`).
    let reporter = Arc::new(Mutex::new(&mut *on_progress));
    let shared = Arc::new(Mutex::new(SharedState {
        phase: ClonePhase::Connecting,
        message: String::new(),
    }));
    let cancel = Arc::clone(cancel);

    let mut callbacks = git2::RemoteCallbacks::new();
    {
        let reporter = Arc::clone(&reporter);
        let shared = Arc::clone(&shared);
        let cancel = Arc::clone(&cancel);
        callbacks.sideband_progress(move |data| {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            let text = String::from_utf8_lossy(data).trim().to_string();
            let lower = text.to_lowercase();
            let mut state = shared.lock().expect("clone state lock");
            state.message = text.clone();
            // libgit2 names the negotiation steps in its sideband
            // output: enumerating, counting, compressing — everything
            // before the object stream starts.
            if lower.contains("enumerating")
                || lower.contains("counting")
                || lower.contains("compressing")
            {
                state.phase = ClonePhase::Negotiating;
            }
            let progress = CloneProgress {
                phase: state.phase,
                received_objects: None,
                total_objects: None,
                indexed_deltas: None,
                total_deltas: None,
                checked_out: None,
                total_checkouts: None,
                message: text,
            };
            drop(state);
            let mut report = reporter.lock().expect("reporter lock");
            report(progress)
        });
    }
    {
        let reporter = Arc::clone(&reporter);
        let shared = Arc::clone(&shared);
        let cancel = Arc::clone(&cancel);
        callbacks.transfer_progress(move |stats: git2::Progress| {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            let mut state = shared.lock().expect("clone state lock");
            // Deltas are resolved once everything is received; before
            // that the counters describe the object stream.
            let resolving =
                stats.total_objects() > 0 && stats.received_objects() >= stats.total_objects();
            state.phase = if resolving && stats.total_deltas() > 0 {
                ClonePhase::ResolvingDeltas
            } else {
                ClonePhase::ReceivingObjects
            };
            let progress = CloneProgress {
                phase: state.phase,
                received_objects: Some(stats.received_objects()),
                total_objects: Some(stats.total_objects()),
                indexed_deltas: Some(stats.indexed_deltas()),
                total_deltas: Some(stats.total_deltas()),
                checked_out: None,
                total_checkouts: None,
                message: state.message.clone(),
            };
            drop(state);
            let mut report = reporter.lock().expect("reporter lock");
            report(progress)
        });
    }

    let mut fetch_options = git2::FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);

    let mut checkout_builder = git2::build::CheckoutBuilder::new();
    {
        let reporter = Arc::clone(&reporter);
        let shared = Arc::clone(&shared);
        checkout_builder.progress(move |_, completed, total| {
            let mut state = shared.lock().expect("clone state lock");
            state.phase = ClonePhase::CheckingOut;
            let progress = CloneProgress {
                phase: state.phase,
                received_objects: None,
                total_objects: None,
                indexed_deltas: None,
                total_deltas: None,
                checked_out: Some(completed),
                total_checkouts: Some(total),
                message: state.message.clone(),
            };
            drop(state);
            let mut report = reporter.lock().expect("reporter lock");
            let _ = report(progress);
        });
    }

    let mut builder = git2::build::RepoBuilder::new();
    builder.fetch_options(fetch_options);
    builder.with_checkout(checkout_builder);

    let result = builder
        .clone(&options.url, target)
        .map(|_| ())
        .map_err(GitError::from);

    if let Ok(()) = result {
        let mut state = shared.lock().expect("clone state lock");
        state.phase = ClonePhase::Done;
        drop(state);
        let mut report = reporter.lock().expect("reporter lock");
        let _ = report(CloneProgress {
            phase: ClonePhase::Done,
            received_objects: None,
            total_objects: None,
            indexed_deltas: None,
            total_deltas: None,
            checked_out: None,
            total_checkouts: None,
            message: String::new(),
        });
        return Ok(());
    }

    let error = result.expect_err("checked above");
    // Leave nothing behind: a cancelled or failed clone cleans up its
    // own partial checkout.
    if target.exists() {
        let _ = std::fs::remove_dir_all(target);
    }
    Err(error)
}

struct SharedState {
    phase: ClonePhase,
    message: String,
}
