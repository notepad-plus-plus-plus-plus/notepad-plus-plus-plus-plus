//! The Git integration's application side: actions, panel state, and
//! the background operations that keep it true.
//!
//! The repository work lives in `npp-git`. This module schedules it on
//! the background executor, guards every result against newer
//! application state (a status generation plus the per-tab revision the
//! gutter decorations honor), and flips the panel's staging status
//! optimistically before each operation — a failed operation rolls the
//! snapshot back and reports, a successful one schedules the
//! authoritative refresh. The render half lives in `git_ui.rs`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use gpui_kit::Priority;
use gpui_kit::component::input::{GutterDecoration, Rope, RopeExt};
use gpui_kit::*;

use npp_git::{ChangeKind, ClonePhase, CloneProgress, FileStatus, GitError, HunkId};

use super::{
    AppShell, GIT_ADDED_COLOR, GIT_GUTTER_FLUSH_DEBOUNCE, GIT_MODIFIED_COLOR, GIT_REFRESH_DEBOUNCE,
    SidebarPanel, report_info, report_problem,
};

actions!(
    npp,
    [
        // The Git panel (View → Sidebar → Git).
        ToggleGitPanel,
        // Re-derive the repository status and the open files' gutter
        // indicators from disk.
        GitRefresh,
        // Move the active document between the worktree, the index, and
        // HEAD.
        GitStageActiveFile,
        GitUnstageActiveFile,
        // The commit and clone entry points (dialogs).
        GitCommitDialog,
        GitCloneDialog,
        // The panel's bulk actions.
        GitStageAll,
        GitUnstageAll,
    ]
);

/// Which side of the status split a diff view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitDiffSide {
    /// HEAD → index: what staging would commit.
    Staged,
    /// Index → worktree: what the working tree changed.
    Unstaged,
}

impl GitDiffSide {
    pub(crate) fn label(self) -> &'static str {
        match self {
            GitDiffSide::Staged => "staged",
            GitDiffSide::Unstaged => "unstaged",
        }
    }
}

/// Whether the panel is idle, mid-refresh (with the delayed-indicator
/// anchor), or showing the last failure.
#[derive(Debug)]
pub(crate) enum GitRefreshState {
    /// A refresh is running; the panel shows "Refreshing…" only after
    /// [`GIT_INDICATOR_DELAY`] so short refreshes never flash one.
    Refreshing {
        started: Instant,
    },
    Failed {
        error: String,
    },
}

/// One status snapshot: the repository the panel currently describes.
#[derive(Debug, Default)]
pub(crate) struct GitStatusSnapshot {
    pub root: Option<PathBuf>,
    pub branch: Option<String>,
    pub head_commit: Option<String>,
    pub files: Vec<FileStatus>,
    /// Which refresh produced this snapshot; stale responses apply
    /// nothing.
    pub generation: u64,
}

/// One file's diff shown in the bottom dock, with the status generation
/// it was captured against.
#[derive(Debug)]
pub(crate) struct GitDiffView {
    pub path: PathBuf,
    pub side: GitDiffSide,
    pub diff: npp_git::FileDiff,
    pub generation: u64,
}

/// A clone run's live progress state.
#[derive(Debug)]
pub(crate) struct GitCloneRun {
    pub url: String,
    pub target: PathBuf,
    pub phase: ClonePhase,
    pub received_objects: Option<usize>,
    pub total_objects: Option<usize>,
    pub indexed_deltas: Option<usize>,
    pub total_deltas: Option<usize>,
    pub checked_out: Option<usize>,
    pub total_checkouts: Option<usize>,
    pub message: String,
    pub error: Option<String>,
    pub finished: bool,
    pub cancel: Arc<AtomicBool>,
}

impl GitCloneRun {
    /// The progress line the dialog shows: the phase name plus the
    /// counts the underlying operation actually supplies. Nothing here
    /// invents a percentage — a phase with no counts shows its name
    /// alone.
    pub(crate) fn progress_label(&self) -> String {
        let phase = match self.phase {
            ClonePhase::Connecting => "Connecting",
            ClonePhase::Negotiating => "Negotiating",
            ClonePhase::ReceivingObjects => "Receiving objects",
            ClonePhase::ResolvingDeltas => "Resolving deltas",
            ClonePhase::CheckingOut => "Checking out files",
            ClonePhase::Done => "Finalizing",
        };
        let counts = match self.phase {
            ClonePhase::ReceivingObjects => self
                .received_objects
                .zip(self.total_objects.filter(|total| *total > 0))
                .map(|(received, total)| format!("{received}/{total} objects"))
                .unwrap_or_else(|| {
                    self.received_objects
                        .filter(|received| *received > 0)
                        .map(|received| format!("{received} objects"))
                        .unwrap_or_default()
                }),
            ClonePhase::ResolvingDeltas => self
                .indexed_deltas
                .zip(self.total_deltas.filter(|total| *total > 0))
                .map(|(indexed, total)| format!("{indexed}/{total} deltas"))
                .unwrap_or_default(),
            ClonePhase::CheckingOut => self
                .checked_out
                .zip(self.total_checkouts.filter(|total| *total > 0))
                .map(|(done, total)| format!("{done}/{total} files"))
                .unwrap_or_default(),
            _ => String::new(),
        };
        if counts.is_empty() {
            phase.to_string()
        } else {
            format!("{phase} — {counts}")
        }
    }
}

/// The Git panel's whole state: the snapshot, the refresh lifecycle,
/// the diff dock's content, and a running clone.
#[derive(Debug, Default)]
pub(crate) struct GitPanel {
    /// Whether the Git panel body renders inside the sidebar column.
    pub(crate) visible: bool,
    pub(crate) snapshot: GitStatusSnapshot,
    pub(crate) refresh: Option<GitRefreshState>,
    /// The diff dock's content; the render drops it when its generation
    /// no longer matches the snapshot's.
    pub(crate) diff_view: Option<GitDiffView>,
    /// Whether a gutter-indicator flush is pending (debounced).
    pub(crate) gutters_dirty: bool,
    pub(crate) clone: Option<GitCloneRun>,
}

impl AppShell {
    /// Opens the Git panel (View → Sidebar → Git): brings the sidebar
    /// up with the Git panel active and refreshes the status if the
    /// panel has none yet.
    pub(crate) fn toggle_git_panel(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.git.visible = !self.git.visible;
        if self.git.visible {
            self.sidebar_visible = true;
            self.sidebar_panel = SidebarPanel::Git;
            if self.git.snapshot.root.is_none() && self.git.refresh.is_none() {
                self.schedule_git_refresh(cx);
            }
        }
        cx.notify();
    }

    /// Marks the status stale and schedules the debounced refresh.
    /// Watcher events, saves, and staging all land here, so a burst
    /// collapses into one refresh per debounce window.
    pub(crate) fn schedule_git_refresh(&mut self, cx: &mut Context<Self>) {
        if self.git_refresh_scheduled {
            return;
        }
        self.git_refresh_scheduled = true;
        if self.git.refresh.is_none() {
            self.git.refresh = Some(GitRefreshState::Refreshing {
                started: Instant::now(),
            });
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GIT_REFRESH_DEBOUNCE).await;
            this.update(cx, |shell, cx| {
                shell.git_refresh_scheduled = false;
                shell.run_git_refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The directory the Git repository is looked up from: the active
    /// document's directory first, then the first workspace root.
    fn git_lookup_dir(&self) -> Option<PathBuf> {
        if let Some(document) = self.opened() {
            return document.path.parent().map(Path::to_path_buf);
        }
        self.workspace_roots.first().map(|root| root.path.clone())
    }

    /// Whether the active document's directory moved out of the
    /// repository the panel currently describes — a tab switch into
    /// another repository (or out of one) reads as `true`.
    pub(crate) fn git_lookup_dir_changed(&self) -> bool {
        let lookup = self.git_lookup_dir();
        match (lookup, self.git.snapshot.root.as_ref()) {
            (Some(dir), Some(root)) => {
                // Equal only when `dir` still sits inside `root`.
                !dir.starts_with(root)
            }
            (Some(_), None) => true,
            (None, Some(_)) => true,
            (None, None) => false,
        }
    }

    /// Runs one status refresh round on the background executor and
    /// applies the snapshot when no newer refresh superseded it.
    pub(crate) fn run_git_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(lookup) = self.git_lookup_dir() else {
            self.git.snapshot = GitStatusSnapshot::default();
            self.git.refresh = None;
            self.git.diff_view = None;
            cx.notify();
            return;
        };
        self.git.refresh = Some(GitRefreshState::Refreshing {
            started: Instant::now(),
        });
        let generation = self.git_generation + 1;
        self.git_generation = generation;

        let (sender, receiver) = mpsc::channel();
        cx.background_executor()
            .spawn_with_priority(Priority::Low, async move {
                let result = Self::git_snapshot(&lookup);
                let _ = sender.send((generation, result));
            })
            .detach();

        cx.spawn(async move |this, cx| {
            while let Ok((event_generation, result)) = receiver.recv() {
                let applied = this.update(cx, |shell, cx| {
                    if event_generation == shell.git_generation {
                        shell.apply_git_snapshot(result, cx);
                    }
                });
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// The background half of a refresh: discovery, head, and status in
    /// one blocking call off the UI thread.
    fn git_snapshot(lookup: &Path) -> Result<GitStatusSnapshot, String> {
        let Some(root) = npp_git::discover(lookup) else {
            return Ok(GitStatusSnapshot::default());
        };
        let repo = npp_git::GitRepo::open(&root).map_err(|error| error.to_string())?;
        let head = repo.head().map_err(|error| error.to_string())?;
        let files = npp_git::status(&repo).map_err(|error| error.to_string())?;
        Ok(GitStatusSnapshot {
            root: Some(root),
            branch: head.branch,
            head_commit: head.commit,
            files,
            generation: 0,
        })
    }

    /// Applies one snapshot: status, branch, and the pending gutter
    /// flush for every open tab inside the repository.
    fn apply_git_snapshot(
        &mut self,
        result: Result<GitStatusSnapshot, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(mut snapshot) => {
                snapshot.generation = self.git_generation;
                self.git.snapshot = snapshot;
                self.git.refresh = None;
            }
            Err(error) => {
                self.git.refresh = Some(GitRefreshState::Failed { error });
            }
        }
        // The open tabs' gutter indicators follow the new snapshot, and
        // the diff dock re-derives against it.
        self.git.gutters_dirty = true;
        self.schedule_git_gutter_flush(cx);
        if let Some(selected) = self.git_diff_selected.clone() {
            self.git_show_diff(&selected, GitDiffSide::Unstaged, cx);
        }
        cx.notify();
    }

    /// The repository root the panel currently describes, if any.
    pub(crate) fn git_root(&self) -> Option<&PathBuf> {
        self.git.snapshot.root.as_ref()
    }

    /// The commit identity the repository resolves to, for the commit
    /// dialog's hint line. An empty string means no identity is
    /// configured; the commit itself reports the missing keys.
    pub(crate) fn git_identity_hint(&self) -> String {
        let Some(root) = self.git_root() else {
            return String::new();
        };
        let Ok(repo) = npp_git::GitRepo::open(root) else {
            return String::new();
        };
        match npp_git::commit_identity(&repo) {
            Ok((name, email)) => format!("{name} <{email}>"),
            Err(_) => String::new(),
        }
    }

    /// Stages whole files, optimistically: the snapshot flips the
    /// files' unstaged kinds into staged ones before the operation
    /// runs, and a failed operation restores the snapshot and reports
    /// the error.
    pub(crate) fn git_stage_files(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.git_root().cloned() else {
            return;
        };
        let previous = self.git.snapshot.files.clone();
        for file in &mut self.git.snapshot.files {
            if paths.contains(&file.path)
                && let Some(kind) = file.unstaged
            {
                file.unstaged = None;
                file.staged = match (kind, file.staged) {
                    (ChangeKind::Conflicted, _) => Some(ChangeKind::Conflicted),
                    (kind, _) => Some(kind),
                };
            }
        }
        cx.notify();
        self.run_git_index_operation(
            move || {
                let repo = npp_git::GitRepo::open(&root)?;
                let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
                npp_git::stage_paths(&repo, &refs)
            },
            previous,
            "Stage",
            window,
            cx,
        );
    }

    /// Unstages whole files with the same optimistic flip and rollback.
    pub(crate) fn git_unstage_files(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.git_root().cloned() else {
            return;
        };
        let previous = self.git.snapshot.files.clone();
        for file in &mut self.git.snapshot.files {
            if paths.contains(&file.path) && file.staged.is_some() {
                file.unstaged = file.staged;
                file.staged = None;
            }
        }
        cx.notify();
        self.run_git_index_operation(
            move || {
                let repo = npp_git::GitRepo::open(&root)?;
                let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
                npp_git::unstage_paths(&repo, &refs)
            },
            previous,
            "Unstage",
            window,
            cx,
        );
    }

    /// Runs one staging/unstaging operation on the background executor.
    /// On failure the panel restores the snapshot it showed before the
    /// optimistic flip; on success a refresh brings the authoritative
    /// state back.
    fn run_git_index_operation(
        &mut self,
        operation: impl FnOnce() -> Result<(), GitError> + Send + 'static,
        previous_files: Vec<FileStatus>,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (sender, receiver) = mpsc::channel();
        cx.background_executor()
            .spawn(async move {
                let _ = sender.send(operation());
            })
            .detach();
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver
                .recv()
                .unwrap_or_else(|_| Err(GitError::Git("the operation channel closed".into())));
            this.update_in(cx, |shell, window, cx| match result {
                Ok(()) => {
                    shell.schedule_git_refresh(cx);
                }
                Err(error) => {
                    // Roll the optimistic flip back: the panel goes back
                    // to the snapshot it showed before.
                    shell.git.snapshot.files = previous_files;
                    shell.git.gutters_dirty = true;
                    shell.schedule_git_gutter_flush(cx);
                    report_problem(title, &error.to_string(), window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Stages the active document's file (Git menu → Stage Active File).
    pub(crate) fn git_stage_active_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.opened().map(|document| document.path.clone()) else {
            return;
        };
        self.git_stage_files(vec![path], window, cx);
    }

    /// Unstages the active document's file.
    pub(crate) fn git_unstage_active_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.opened().map(|document| document.path.clone()) else {
            return;
        };
        self.git_unstage_files(vec![path], window, cx);
    }

    /// Stages every change the status reports.
    pub(crate) fn git_stage_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .git
            .snapshot
            .files
            .iter()
            .filter(|file| file.unstaged.is_some())
            .map(|file| file.path.clone())
            .collect();
        if !paths.is_empty() {
            self.git_stage_files(paths, window, cx);
        }
    }

    /// Unstages every staged change the status reports.
    pub(crate) fn git_unstage_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .git
            .snapshot
            .files
            .iter()
            .filter(|file| file.staged.is_some())
            .map(|file| file.path.clone())
            .collect();
        if !paths.is_empty() {
            self.git_unstage_files(paths, window, cx);
        }
    }

    /// Stages exactly one hunk. The hunk's identity comes from the
    /// panel's current diff view; the engine re-derives the live diff
    /// and refuses when the hunk no longer matches, so a stale view can
    /// never stage a modification the user did not select.
    pub(crate) fn git_stage_hunk(
        &mut self,
        path: &Path,
        hunk_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_git_hunk_operation(path, GitDiffSide::Unstaged, hunk_index, false, window, cx);
    }

    /// Unstages exactly one hunk of the staged diff.
    pub(crate) fn git_unstage_hunk(
        &mut self,
        path: &Path,
        hunk_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_git_hunk_operation(path, GitDiffSide::Staged, hunk_index, true, window, cx);
    }

    /// Reverts exactly one hunk in the worktree.
    pub(crate) fn git_revert_hunk(
        &mut self,
        path: &Path,
        hunk_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_git_hunk_operation(path, GitDiffSide::Unstaged, hunk_index, true, window, cx);
    }

    /// One hunk operation: capture the hunk identity from the panel's
    /// current diff view (never from a refetch, so the user's selection
    /// is what runs), run the engine call on the background executor,
    /// and refresh on success or report a changed hunk honestly.
    #[allow(clippy::too_many_arguments)]
    fn run_git_hunk_operation(
        &mut self,
        path: &Path,
        side: GitDiffSide,
        hunk_index: usize,
        reverse: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.git_root().cloned() else {
            return;
        };
        let current = match self.git.diff_view.as_ref() {
            Some(view) if view.path == path && view.side == side => Some(view),
            _ => None,
        };
        let Some(view) = current else {
            report_info(
                "Git",
                "Select the file in the Git panel first; its diff has to be current.",
                window,
                cx,
            );
            return;
        };
        let Ok(hunk_id) = HunkId::of(&view.diff, hunk_index) else {
            report_problem(
                "Git",
                "That hunk is no longer part of the diff.",
                window,
                cx,
            );
            return;
        };
        let title: &'static str = match (side, reverse) {
            (GitDiffSide::Unstaged, false) => "Stage hunk",
            (GitDiffSide::Staged, true) => "Unstage hunk",
            (GitDiffSide::Unstaged, true) => "Revert hunk",
            (GitDiffSide::Staged, false) => "Stage hunk",
        };
        let path = path.to_path_buf();
        let (sender, receiver) = mpsc::channel();
        cx.background_executor()
            .spawn(async move {
                let result = || -> Result<(), GitError> {
                    let repo = npp_git::GitRepo::open(&root)?;
                    match (side, reverse) {
                        (GitDiffSide::Unstaged, false) => {
                            npp_git::stage_hunk(&repo, &path, &hunk_id)
                        }
                        (GitDiffSide::Staged, true) => {
                            npp_git::unstage_hunk(&repo, &path, &hunk_id)
                        }
                        (GitDiffSide::Unstaged, true) => {
                            npp_git::discard_worktree_hunk(&repo, &path, &hunk_id)
                        }
                        (GitDiffSide::Staged, false) => Err(GitError::NotPatchable(
                            "staging the staged diff's hunk is not an operation",
                        )),
                    }
                }();
                let _ = sender.send(result);
            })
            .detach();
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver
                .recv()
                .unwrap_or_else(|_| Err(GitError::Git("the operation channel closed".into())));
            this.update_in(cx, |shell, window, cx| match result {
                Ok(()) => {
                    shell.schedule_git_refresh(cx);
                }
                // The file moved under the panel: say so instead of
                // guessing at a neighbor hunk.
                Err(error @ GitError::HunkChanged) => {
                    report_problem(
                        title,
                        &format!("{error} — refresh the Git panel and try again."),
                        window,
                        cx,
                    );
                }
                Err(error) => {
                    report_problem(title, &error.to_string(), window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Shows one file's diff in the bottom dock, generated on the
    /// background executor and guarded by the status generation.
    pub(crate) fn git_show_diff(&mut self, path: &Path, side: GitDiffSide, cx: &mut Context<Self>) {
        let Some(root) = self.git_root().cloned() else {
            return;
        };
        self.git_diff_selected = Some(path.to_path_buf());
        let generation = self.git_generation;
        let path = path.to_path_buf();
        let (sender, receiver) = mpsc::channel();
        cx.background_executor()
            .spawn(async move {
                let result = || -> Result<Option<npp_git::FileDiff>, GitError> {
                    let repo = npp_git::GitRepo::open(&root)?;
                    match side {
                        GitDiffSide::Unstaged => npp_git::worktree_diff(&repo, &path),
                        GitDiffSide::Staged => npp_git::staged_diff(&repo, &path),
                    }
                }();
                let _ = sender.send((generation, path, side, result));
            })
            .detach();
        cx.spawn(async move |this, cx| {
            while let Ok((event_generation, path, side, result)) = receiver.recv() {
                let applied = this.update(cx, |shell, cx| {
                    if event_generation != shell.git_generation {
                        return;
                    }
                    match result {
                        Ok(Some(diff)) => {
                            shell.git.diff_view = Some(GitDiffView {
                                path,
                                side,
                                diff,
                                generation: event_generation,
                            });
                        }
                        Ok(None) => {
                            shell.git.diff_view = None;
                        }
                        Err(error) => {
                            shell.git.diff_view = None;
                            shell.git_last_error = Some(error.to_string());
                        }
                    }
                    cx.notify();
                });
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Commits the index with the message the dialog holds, on the
    /// background executor.
    pub(crate) fn git_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.git_root().cloned() else {
            return;
        };
        let message = self.git_commit_message.read(cx).value().trim().to_string();
        if message.is_empty() {
            report_problem("Commit", "The commit message is empty.", window, cx);
            return;
        }
        let (sender, receiver) = mpsc::channel();
        cx.background_executor()
            .spawn(async move {
                let result = || -> Result<String, GitError> {
                    let repo = npp_git::GitRepo::open(&root)?;
                    npp_git::commit(&repo, &message)
                }();
                let _ = sender.send(result);
            })
            .detach();
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver
                .recv()
                .unwrap_or_else(|_| Err(GitError::Git("the operation channel closed".into())));
            this.update_in(cx, |shell, window, cx| match result {
                Ok(id) => {
                    shell.git_commit_message.update(cx, |state, cx| {
                        state.set_value("", window, cx);
                    });
                    report_info("Commit", &format!("Committed {id}."), window, cx);
                    shell.schedule_git_refresh(cx);
                }
                Err(error) => {
                    report_problem("Commit", &error.to_string(), window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Starts a clone from the clone dialog's inputs. The destination
    /// must not exist yet; the engine creates it and cleans it up on
    /// failure or cancellation.
    pub(crate) fn git_start_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.git_clone_url.read(cx).value().trim().to_string();
        let destination = self.git_clone_dest.read(cx).value().trim().to_string();
        if url.is_empty() || destination.is_empty() {
            report_problem(
                "Clone",
                "Both the repository URL and the destination directory are required.",
                window,
                cx,
            );
            return;
        }
        let target = PathBuf::from(&destination);
        if target.exists() {
            report_problem(
                "Clone",
                &format!(
                    "{} already exists; the clone needs an empty target.",
                    target.display()
                ),
                window,
                cx,
            );
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let run = GitCloneRun {
            url: url.clone(),
            target: target.clone(),
            phase: ClonePhase::Connecting,
            received_objects: None,
            total_objects: None,
            indexed_deltas: None,
            total_deltas: None,
            checked_out: None,
            total_checkouts: None,
            message: String::new(),
            error: None,
            finished: false,
            cancel: cancel.clone(),
        };
        self.git.clone = Some(run);
        self.dialog = None;
        cx.notify();

        let (sender, receiver) = mpsc::channel::<CloneProgress>();
        let (done_sender, done_receiver) = mpsc::channel::<Result<(), GitError>>();
        let options = npp_git::CloneOptions { url, into: target };
        cx.background_executor()
            .spawn_with_priority(Priority::Low, async move {
                let mut progress = |event: CloneProgress| -> bool {
                    // The cancel flag checked here mirrors the engine's
                    // internal check: one more stop at the reporting
                    // boundary.
                    if cancel.load(Ordering::Relaxed) {
                        return false;
                    }
                    let _ = sender.send(event);
                    true
                };
                let result = npp_git::clone_with_cancel(&options, &mut progress, &cancel);
                let _ = done_sender.send(result);
            })
            .detach();

        // Bridges progress events into the dialog state; the engine's
        // bounded channel plus the poll interval are the backpressure
        // boundary, so no event floods the frame loop.
        cx.spawn_in(window, async move |this, cx| {
            let mut last_update = Instant::now();
            loop {
                let mut progressed = false;
                while let Ok(event) = receiver.try_recv() {
                    progressed = true;
                    this.update(cx, |shell, cx| {
                        if let Some(run) = shell.git.clone.as_mut() {
                            run.phase = event.phase;
                            run.received_objects = event.received_objects;
                            run.total_objects = event.total_objects;
                            run.indexed_deltas = event.indexed_deltas;
                            run.total_deltas = event.total_deltas;
                            run.checked_out = event.checked_out;
                            run.total_checkouts = event.total_checkouts;
                            run.message = event.message;
                        }
                        cx.notify();
                    })
                    .ok();
                }
                match done_receiver.try_recv() {
                    Ok(result) => {
                        this.update_in(cx, |shell, window, cx| {
                            if let Some(run) = shell.git.clone.as_mut() {
                                run.finished = true;
                                match result {
                                    Ok(()) => {
                                        run.phase = ClonePhase::Done;
                                        let root = run.target.clone();
                                        report_info(
                                            "Clone",
                                            &format!("Cloned into {}.", root.display()),
                                            window,
                                            cx,
                                        );
                                        // The clone target becomes a
                                        // workspace root so the new
                                        // checkout is at hand.
                                        shell.add_workspace_root(root, window, cx);
                                    }
                                    Err(error) => {
                                        run.error = Some(error.to_string());
                                        report_problem(
                                            "Clone",
                                            &format!(
                                                "{error}{}",
                                                if matches!(error, GitError::Cancelled) {
                                                    " — the partial directory was removed."
                                                } else {
                                                    ""
                                                }
                                            ),
                                            window,
                                            cx,
                                        );
                                    }
                                }
                            }
                            shell.schedule_git_refresh(cx);
                            cx.notify();
                        })
                        .ok();
                        return;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        // The clone task died with the shell.
                        return;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                // Pace the drain: immediate between bursts, otherwise a
                // poll interval keeps the loop cheap.
                let wait = if progressed {
                    Duration::from_millis(30)
                } else {
                    Duration::from_millis(120)
                };
                if last_update.elapsed() > wait {
                    cx.background_executor().timer(wait).await;
                }
                last_update = Instant::now();
            }
        })
        .detach();
    }

    /// Cancels the running clone; the engine aborts at its next network
    /// callback and removes the partial directory.
    pub(crate) fn git_cancel_clone(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = self.git.clone.as_ref() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Clears the finished clone run from the panel.
    pub(crate) fn git_dismiss_clone(&mut self, cx: &mut Context<Self>) {
        self.git.clone = None;
        cx.notify();
    }

    /// Marks the open tabs' gutter indicators stale (after a save, a
    /// load, or a refresh) and schedules the debounced flush.
    pub(crate) fn mark_git_gutters_dirty(&mut self, cx: &mut Context<Self>) {
        self.git.gutters_dirty = true;
        self.schedule_git_gutter_flush(cx);
    }

    /// Schedules the debounced gutter flush — one background round per
    /// pause in edits, whatever number of saves or events queued it.
    pub(crate) fn schedule_git_gutter_flush(&mut self, cx: &mut Context<Self>) {
        if self.git_gutter_flush_scheduled || !self.git.gutters_dirty {
            return;
        }
        self.git_gutter_flush_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(GIT_GUTTER_FLUSH_DEBOUNCE)
                .await;
            this.update(cx, |shell, cx| {
                shell.git_gutter_flush_scheduled = false;
                shell.flush_git_gutters(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Recomputes the gutter change indicators of every open tab inside
    /// the current repository. Each tab's work runs with a snapshot of
    /// its rope and revision, and applies only when neither moved —
    /// the same stale-result discipline as the stats pipeline.
    pub(crate) fn flush_git_gutters(&mut self, cx: &mut Context<Self>) {
        if !self.git.gutters_dirty {
            return;
        }
        self.git.gutters_dirty = false;
        let Some(root) = self.git_root().cloned() else {
            return;
        };
        let pending: Vec<(usize, PathBuf, u64, Rope)> = self
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(index, tab)| {
                let path = tab
                    .document
                    .as_ref()
                    .map(|document| document.path.clone())?;
                if path.starts_with(&root) {
                    Some((
                        index,
                        path,
                        tab.revision,
                        tab.editor.read(cx).text().clone(),
                    ))
                } else {
                    None
                }
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            for (index, path, revision, rope) in pending {
                let root = root.clone();
                let compare_path = path.clone();
                let decorations = cx
                    .background_executor()
                    .spawn_with_priority(Priority::Low, async move {
                        Self::gutter_decorations_for(&root, &path, &rope)
                    })
                    .await;
                let stale = this.update(cx, |shell, cx| {
                    let Some(tab) = shell.tabs.get_mut(index) else {
                        return true;
                    };
                    let path_matches = tab
                        .document
                        .as_ref()
                        .is_some_and(|document| document.path == compare_path);
                    if !path_matches || tab.revision != revision {
                        // The tab moved on: this result is stale. Keep
                        // the dirty flag alive so a fresh flush follows.
                        return true;
                    }
                    // Swap out the old collection with the editor's
                    // state, then store the new handle on the tab.
                    let editor = tab.editor.clone();
                    let existing = tab.git_decorations.take();
                    let mut created = None;
                    editor.update(cx, |state, cx| {
                        if let Some(handle) = existing {
                            handle.dispose(cx);
                        }
                        if !decorations.is_empty() {
                            created =
                                Some(state.create_gutter_decorations_collection(decorations, cx));
                        }
                    });
                    if let Some(handle) = created
                        && let Some(tab) = shell.tabs.get_mut(index)
                    {
                        tab.git_decorations = Some(handle);
                    }
                    cx.notify();
                    false
                });
                match stale {
                    Ok(true) => {
                        // Stale: another flush follows on the debounce.
                        let _ = this.update(cx, |shell, cx| {
                            shell.git.gutters_dirty = true;
                            shell.schedule_git_gutter_flush(cx);
                        });
                    }
                    Ok(false) => {}
                    Err(_) => return,
                }
            }
        })
        .detach();
    }

    /// The background half of the gutter flush: the file's worktree
    /// diff mapped onto the rope's lines. Deleted lines have no
    /// new-side position; replaced lines carry the modified color, pure
    /// additions the added color.
    fn gutter_decorations_for(root: &Path, path: &Path, rope: &Rope) -> Vec<GutterDecoration> {
        let Ok(repo) = npp_git::GitRepo::open(root) else {
            return Vec::new();
        };
        let Ok(Some(diff)) = npp_git::worktree_diff(&repo, path) else {
            return Vec::new();
        };
        // The rope's line count guards out-of-bounds decoration lines:
        // a diff captured against an older snapshot must not reach past
        // this buffer's end.
        let last_line = rope.lines_len().saturating_sub(1);
        let mut decorations: Vec<GutterDecoration> = Vec::new();
        for hunk in &diff.hunks {
            // A hunk whose deletions precede additions is a replacement:
            // those additions carry the modified color; pure additions
            // carry the added one.
            let mut replacing = false;
            for line in &hunk.lines {
                match line.origin {
                    npp_git::LineOrigin::Deletion => {
                        replacing = true;
                    }
                    npp_git::LineOrigin::Addition => {
                        let Some(new_line) = line.new_line else {
                            continue;
                        };
                        let index = new_line as usize - 1;
                        if index > last_line {
                            continue;
                        }
                        let start = rope.line_start_offset(index);
                        let end = rope.line_end_offset(index);
                        let color = if replacing {
                            GIT_MODIFIED_COLOR
                        } else {
                            GIT_ADDED_COLOR
                        };
                        decorations.push(GutterDecoration::new(start..end).with_color(color));
                        replacing = false;
                    }
                    npp_git::LineOrigin::Context => {
                        replacing = false;
                    }
                }
            }
        }
        decorations
    }

    /// The watcher hook: an open file or repository-adjacent path
    /// changed on disk. The refresh coalesces through its debounce, so
    /// a burst of watcher events costs one refresh.
    pub(crate) fn git_handle_file_event(&mut self, path: &Path, cx: &mut Context<Self>) {
        let lookup = self.git_lookup_dir();
        let relevant = lookup.is_some_and(|dir| path.starts_with(dir))
            || path
                .components()
                .any(|component| component.as_os_str() == ".git");
        if relevant {
            self.schedule_git_refresh(cx);
        }
    }
}
