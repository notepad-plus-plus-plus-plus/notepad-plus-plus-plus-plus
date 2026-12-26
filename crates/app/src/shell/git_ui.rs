//! The Git panel's render half: the sidebar body, the bottom dock's
//! diff view with per-hunk actions, the commit and clone dialogs'
//! fields, and the status bar's branch segment.
//!
//! Rendering reads only [`GitPanel`]'s state; everything asynchronous
//! lands there through `git.rs`'s background operations.

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme, Disableable};
use gpui_kit::*;

use npp_git::{ChangeKind, LineOrigin};

use super::git::GitDiffSide;
use super::{
    AppShell, DialogKind, GIT_DIFF_ADD_TEXT, GIT_DIFF_DEL_TEXT, GIT_INDICATOR_DELAY,
    RESULTS_PANEL_HEIGHT,
};

/// One file status's change letter, the reference's status-column
/// glyph: A/M/D/R/T for the kind, U for a conflict.
fn change_letter(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "A",
        ChangeKind::Modified => "M",
        ChangeKind::Deleted => "D",
        ChangeKind::Renamed => "R",
        ChangeKind::TypeChange => "T",
        ChangeKind::Conflicted => "U",
    }
}

impl AppShell {
    /// The sidebar's Git panel body: the repository summary, the bulk
    /// actions, and the staged/unstaged file lists.
    pub(crate) fn git_panel_body(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let snapshot = &self.git.snapshot;

        // No repository above the lookup dir: say so and stop.
        let Some(root) = snapshot.root.as_ref() else {
            let busy = matches!(
                self.git.refresh,
                Some(super::git::GitRefreshState::Refreshing { .. })
            );
            let text = if busy {
                "Reading the repository…"
            } else {
                "No Git repository found above the active document or workspace."
            };
            return div()
                .id("git-panel-empty")
                .px_2()
                .py_2()
                .text_size(px(12.))
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element();
        };

        // The header: branch, abbreviated head commit, repository name.
        let mut header = div().flex().items_center().gap_2();
        match snapshot.branch.as_deref() {
            Some(branch) => {
                header = header
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(branch.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .child(
                                snapshot
                                    .head_commit
                                    .clone()
                                    .unwrap_or_else(|| "no commits".to_string()),
                            ),
                    );
            }
            None => {
                header = header.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.muted_foreground)
                        .child("detached HEAD"),
                );
            }
        }

        let staged: Vec<&npp_git::FileStatus> = snapshot
            .files
            .iter()
            .filter(|file| file.staged.is_some())
            .collect();
        let unstaged: Vec<&npp_git::FileStatus> = snapshot
            .files
            .iter()
            .filter(|file| file.unstaged.is_some())
            .collect();

        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(header.into_any_element());
        rows.push(
            div()
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .child(root.display().to_string())
                .into_any_element(),
        );

        // The delayed loading indicator: a refresh shorter than the
        // delay never shows one, so quick refreshes do not flicker.
        if let Some(super::git::GitRefreshState::Refreshing { started }) = self.git.refresh.as_ref()
            && started.elapsed() > GIT_INDICATOR_DELAY
        {
            rows.push(
                div()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child("Refreshing…")
                    .into_any_element(),
            );
        }
        if let Some(super::git::GitRefreshState::Failed { error, .. }) = self.git.refresh.as_ref() {
            rows.push(
                div()
                    .text_size(px(12.))
                    .text_color(theme.danger)
                    .child(format!("Refresh failed: {error}"))
                    .into_any_element(),
            );
        }

        // The action row: refresh, the two bulk stage directions, and
        // the commit entry point.
        rows.push(
            div()
                .id("git-panel-actions")
                .flex()
                .flex_wrap()
                .gap_1()
                .py_1()
                .child(
                    Button::new("git-refresh")
                        .label("Refresh")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.schedule_git_refresh(cx);
                        })),
                )
                .child(
                    Button::new("git-stage-all")
                        .label("Stage all")
                        .disabled(unstaged.is_empty())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.git_stage_all(window, cx);
                        })),
                )
                .child(
                    Button::new("git-unstage-all")
                        .label("Unstage all")
                        .disabled(staged.is_empty())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.git_unstage_all(window, cx);
                        })),
                )
                .child(
                    Button::new("git-commit")
                        .label("Commit…")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.start_dialog(DialogKind::GitCommit, window, cx);
                        })),
                )
                .child(
                    Button::new("git-clone")
                        .label("Clone…")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.start_dialog(DialogKind::GitClone, window, cx);
                        })),
                )
                .into_any_element(),
        );

        rows.push(self.git_file_section(
            "Staged changes",
            "git-staged",
            &staged,
            GitDiffSide::Staged,
            cx,
        ));
        rows.push(self.git_file_section(
            "Changes",
            "git-changes",
            &unstaged,
            GitDiffSide::Unstaged,
            cx,
        ));

        div()
            .id("git-panel-body")
            .flex_1()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .px_2()
            .py_1()
            .gap_1()
            .children(rows)
            .into_any_element()
    }

    /// One status section: the header row and one row per file with its
    /// change letters and the stage/unstage affordance.
    fn git_file_section(
        &self,
        title: &str,
        section_id: &'static str,
        files: &[&npp_git::FileStatus],
        side: GitDiffSide,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(format!("{title} ({})", files.len()))
                .into_any_element(),
        );
        for (index, file) in files.iter().enumerate() {
            let path = file.path.clone();
            let letters = match (file.staged, file.unstaged) {
                (Some(staged), Some(unstaged)) => {
                    format!("{} {}", change_letter(staged), change_letter(unstaged))
                }
                (Some(staged), None) => change_letter(staged).to_string(),
                (None, Some(unstaged)) => change_letter(unstaged).to_string(),
                (None, None) => String::new(),
            };
            let origin = file
                .origin
                .as_ref()
                .map(|origin| format!("{} → ", origin.display()))
                .unwrap_or_default();
            let name = format!("{origin}{}", file.path.display());
            let row_side = side;
            rows.push(
                div()
                    .id(SharedString::from(format!("{section_id}-{index}")))
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_2()
                    .py(px(1.))
                    .rounded_sm()
                    .hover(|row| row.bg(theme.secondary))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.accent_foreground)
                            .child(letters),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(theme.foreground)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(name),
                    )
                    // The row's action button sits opposite the diff
                    // affordance; both hit areas are the visible ones.
                    .child(match side {
                        GitDiffSide::Staged => {
                            let path = path.clone();
                            Button::new(SharedString::from(format!("{section_id}-un-{index}")))
                                .label("−")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.git_unstage_files(vec![path.clone()], window, cx);
                                }))
                                .into_any_element()
                        }
                        GitDiffSide::Unstaged => {
                            let path = path.clone();
                            Button::new(SharedString::from(format!("{section_id}-st-{index}")))
                                .label("+")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.git_stage_files(vec![path.clone()], window, cx);
                                }))
                                .into_any_element()
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.git_show_diff(&path, row_side, cx);
                    }))
                    .into_any_element(),
            );
        }
        div()
            .id(SharedString::from(section_id))
            .flex()
            .flex_col()
            .gap(px(1.))
            .children(rows)
            .into_any_element()
    }

    /// The bottom dock's diff view: one hunk block at a time with its
    /// per-hunk actions. Returns `None` when no diff is selected or the
    /// selected diff belongs to a superseded snapshot — the dock closes
    /// itself on staleness instead of showing a stale patch.
    pub(crate) fn git_diff_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.git.diff_view.as_ref()?;
        if view.generation != self.git_generation {
            return None;
        }
        let theme = cx.theme();

        let status = format!(
            "{} — {} ({})  +{} −{}",
            view.path.display(),
            if view.diff.binary {
                "binary".to_string()
            } else {
                format!(
                    "{} hunk{}",
                    view.diff.hunks.len(),
                    if view.diff.hunks.len() == 1 { "" } else { "s" }
                )
            },
            view.side.label(),
            view.diff.additions(),
            view.diff.deletions()
        );

        let mut blocks: Vec<AnyElement> = Vec::new();
        if view.diff.binary {
            blocks.push(
                div()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child("Binary file — no line-level diff; stage the whole file instead.")
                    .into_any_element(),
            );
        }
        if view.diff.mode_change {
            blocks.push(
                div()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child("File mode changed.")
                    .into_any_element(),
            );
        }
        for (hunk_index, hunk) in view.diff.hunks.iter().enumerate() {
            let path = view.path.clone();
            let side = view.side;
            let mut actions: Vec<AnyElement> = Vec::new();
            match side {
                GitDiffSide::Unstaged => {
                    let stage_path = path.clone();
                    actions.push(
                        Button::new(SharedString::from(format!("git-hunk-stage-{hunk_index}")))
                            .label("Stage hunk")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.git_stage_hunk(&stage_path, hunk_index, window, cx);
                            }))
                            .into_any_element(),
                    );
                    let revert_path = path.clone();
                    actions.push(
                        Button::new(SharedString::from(format!("git-hunk-revert-{hunk_index}")))
                            .label("Revert hunk")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.git_revert_hunk(&revert_path, hunk_index, window, cx);
                            }))
                            .into_any_element(),
                    );
                }
                GitDiffSide::Staged => {
                    let unstage_path = path.clone();
                    actions.push(
                        Button::new(SharedString::from(format!("git-hunk-unstage-{hunk_index}")))
                            .label("Unstage hunk")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.git_unstage_hunk(&unstage_path, hunk_index, window, cx);
                            }))
                            .into_any_element(),
                    );
                }
            }
            blocks.push(
                div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(theme.border)
                    .rounded_sm()
                    .my_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2()
                            .py(px(2.))
                            .bg(theme.secondary)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(hunk.header.clone()),
                            )
                            .child(div().flex().gap_1().children(actions)),
                    )
                    .child(div().flex().flex_col().px_2().py(px(1.)).children(
                        hunk.lines.iter().map(|line| {
                            let (marker, color) = match line.origin {
                                LineOrigin::Addition => ("+", GIT_DIFF_ADD_TEXT),
                                LineOrigin::Deletion => ("−", GIT_DIFF_DEL_TEXT),
                                LineOrigin::Context => (" ", theme.muted_foreground),
                            };
                            let mut text = format!("{marker} {}", line.content);
                            if line.no_newline {
                                text.push_str("   (no newline at end of file)");
                            }
                            div()
                                .text_size(px(11.5))
                                .font_family("monospace")
                                .text_color(color)
                                .child(text)
                        }),
                    ))
                    .into_any_element(),
            );
        }

        Some(
            div()
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .h(px(RESULTS_PANEL_HEIGHT))
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Git diff"),
                                )
                                .child(div().text_size(px(12.)).child(status)),
                        )
                        .child(
                            Button::new("git-diff-close")
                                .label("Close")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.git.diff_view = None;
                                    this.git_diff_selected = None;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .id("git-diff-body")
                        .flex_1()
                        .flex()
                        .flex_col()
                        .overflow_y_scroll()
                        .px_3()
                        .py_1()
                        .children(blocks),
                )
                .into_any_element(),
        )
    }

    /// The clone run's progress card, docked below the diff panel while
    /// a clone runs: the phase line, the latest remote message, and the
    /// cancel affordance.
    pub(crate) fn git_clone_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let run = self.git.clone.as_ref()?;
        let theme = cx.theme();
        let mut lines = vec![run.progress_label()];
        if !run.message.is_empty() {
            lines.push(run.message.clone());
        }
        if let Some(error) = &run.error {
            lines.push(format!("Failed: {error}"));
        }
        Some(
            div()
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .px_3()
                .py_1()
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(format!(
                                            "Cloning {}{}",
                                            run.url,
                                            if run.finished { "" } else { "…" }
                                        )),
                                )
                                .children(
                                    lines
                                        .into_iter()
                                        .map(|line| div().text_size(px(11.5)).child(line)),
                                ),
                        )
                        .child(if run.finished {
                            Button::new("git-clone-dismiss")
                                .label("Close")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.git_dismiss_clone(cx);
                                }))
                                .into_any_element()
                        } else {
                            Button::new("git-clone-cancel")
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.git_cancel_clone(window, cx);
                                }))
                                .into_any_element()
                        }),
                )
                .into_any_element(),
        )
    }

    /// The commit and clone dialogs' fields (rendered through the
    /// shell's dialog_fields match).
    pub(crate) fn git_dialog_fields(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let bordered = |element: AnyElement| {
            div()
                .border_1()
                .border_color(theme.border)
                .rounded_sm()
                .px_2()
                .py_1()
                .child(element)
                .into_any_element()
        };
        match self.dialog {
            Some(DialogKind::GitCommit) => {
                let mut fields = Vec::new();
                fields.push(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .child("Commits the currently staged changes.")
                        .into_any_element(),
                );
                let staged_count = self
                    .git
                    .snapshot
                    .files
                    .iter()
                    .filter(|file| file.staged.is_some())
                    .count();
                fields.push(
                    div()
                        .text_size(px(12.))
                        .child(format!("{staged_count} file(s) staged"))
                        .into_any_element(),
                );
                fields.push(bordered(
                    Input::new(&self.git_commit_message).into_any_element(),
                ));
                let identity = self.git_identity_hint();
                if !identity.is_empty() {
                    fields.push(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .child(format!("Author: {identity}"))
                            .into_any_element(),
                    );
                }
                fields
            }
            Some(DialogKind::GitClone) => vec![
                div()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child(
                        "Clones the repository into an empty target directory; progress \
                         reports the real phases, and Cancel removes the partial clone.",
                    )
                    .into_any_element(),
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Repository URL")
                    .into_any_element(),
                bordered(Input::new(&self.git_clone_url).into_any_element()),
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Destination directory")
                    .into_any_element(),
                bordered(Input::new(&self.git_clone_dest).into_any_element()),
            ],
            _ => Vec::new(),
        }
    }

    /// The status bar's branch segment: the current branch when a
    /// repository is in scope.
    pub(crate) fn git_status_branch(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let branch = self.git.snapshot.branch.as_ref()?;
        let theme = cx.theme();
        Some(
            div()
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .child(format!("⎇ {branch}"))
                .into_any_element(),
        )
    }
}
