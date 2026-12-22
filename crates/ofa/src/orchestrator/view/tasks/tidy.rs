//! The Clean up worktrees dialog for a root's tree. Opening it scans the
//! tree on the background executor through `tasks::tidy`; it lists every
//! `done` or `cancelled` task's worktree with why it stays or that it can
//! go. Nothing is removed until the user presses Remove there, and then
//! only the rows the user saw, each still at the head the user saw.

use super::super::{
    LiveAgent, OrchestratorView,
    dispatch::card,
    look::{GREEN, RED},
    rows::Tab,
};
use super::render::{danger, same_place};
use super::{ledger_path, with_env};
use crate::i18n::{tr, trf};
use crate::ledger::Task;
use crate::merged_cleanup::Skip;
use crate::tasks::tidy::{Kept, Removed, Tidy, Verdict};
use gpui::{prelude::*, *};
use herdr_client::protocol::AgentStatus;

/// The dialog's state.
pub(crate) struct Dialog {
    pub(in super::super) problem: Option<String>,
    /// What became of each row Remove reached; `None` until it ran.
    pub(in super::super) removed: Option<Vec<(i64, Removed)>>,
    /// Whether the removal is under way.
    pub(in super::super) removing: bool,
    pub(in super::super) root: i64,
    /// The scanned rows; `None` while the scan runs.
    pub(in super::super) rows: Option<Vec<Tidy>>,
}

/// Why a worktree stays, in words. Every reason has its own.
pub(in super::super) fn kept_label(kept: Kept) -> String {
    match kept {
        Kept::CheckFailed => tr("Could not be checked").to_owned(),
        Kept::Needed { by } => trf("Task {} still starts from its branch", &[&by]),
        Kept::NotMerged => tr("Its work is not merged").to_owned(),
        Kept::OnHost => {
            tr("It ran on an SSH host; only this machine's worktrees are checked").to_owned()
        }
        Kept::Skipped(Skip::AgentBusy) => tr("An agent is working in it").to_owned(),
        Kept::Skipped(Skip::ArchiveScript) => tr("Runs an archive script when removed").to_owned(),
        Kept::Skipped(Skip::Dirty) => tr("Has uncommitted or untracked files").to_owned(),
        Kept::Skipped(Skip::HeadMoved) => tr("It changed since the check").to_owned(),
        Kept::Skipped(Skip::IgnoredFiles) => {
            tr("Has ignored files that only this checkout has").to_owned()
        }
        Kept::WorkspaceClosed => tr("OFA keeps no Herdr workspace for it").to_owned(),
        Kept::WorkspaceMoved => tr("Its Herdr workspace now holds another checkout").to_owned(),
    }
}

/// What became of a row Remove reached, in words.
pub(in super::super) fn removed_label(removed: &Removed) -> String {
    match removed {
        Removed::Failed(error) => trf("Not removed: {}", &[error]),
        Removed::Gone => tr("No longer a done or cancelled task of this tree").to_owned(),
        Removed::Kept(kept) => kept_label(*kept),
        Removed::Ok => tr("Removed").to_owned(),
    }
}

/// How many of `rows` can be removed.
pub(in super::super) fn removable(rows: &[Tidy]) -> usize {
    rows.iter()
        .filter(|row| matches!(row.verdict, Verdict::Removable { .. }))
        .count()
}

/// The live agents that are working or waiting on a prompt, owned so the
/// background scan can judge with them.
fn busy_agents(live: &[LiveAgent]) -> Vec<LiveAgent> {
    live.iter()
        .filter(|agent| matches!(agent.status, AgentStatus::Working | AgentStatus::Blocked))
        .cloned()
        .collect()
}

/// Whether one of `busy` is in `task`'s workspace, a whole workspace as
/// `merged_cleanup` judges it, on the host and session it ran on.
fn in_busy_workspace(busy: &[LiveAgent], task: &Task) -> bool {
    busy.iter().any(|agent| {
        task.workspace.as_deref() == Some(agent.workspace_id.as_str()) && same_place(task, agent)
    })
}

impl OrchestratorView {
    /// Opens root `root`'s clean up dialog for the phone's "Clean up on
    /// computer", on the Tasks tab. False, opening nothing, while another
    /// dialog of the view is open. Nothing is removed until the user
    /// presses Remove in the dialog.
    pub(crate) fn open_task_tidy_by_id(&mut self, root: i64, cx: &mut Context<Self>) -> bool {
        if self.has_dialog() {
            return false;
        }
        if self.tab != Tab::Tasks {
            self.select_tab(Tab::Tasks, cx);
        }
        self.open_task_tidy(root, cx);
        true
    }

    /// Opens root `root`'s clean up dialog and scans its tree on the
    /// background executor.
    pub(super) fn open_task_tidy(&mut self, root: i64, cx: &mut Context<Self>) {
        self.tasks.confirm_cancel = None;
        self.tasks.start = None;
        self.tasks.limits = None;
        self.tasks.switch = None;
        self.tasks.tidy = Some(Dialog {
            problem: None,
            removed: None,
            removing: false,
            root,
            rows: None,
        });
        cx.notify();
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            if let Some(dialog) = &mut self.tasks.tidy {
                dialog.rows = Some(Vec::new());
                dialog.problem = Some(tr("OFA's ledger is not running").to_owned());
            }
            return;
        };
        let busy = busy_agents(&self.live);
        let config = self.tasks.config.clone();
        let task = cx.background_executor().spawn(async move {
            with_env(&ledger, config, |env| {
                crate::tasks::tidy::scan(env, root, |task| in_busy_workspace(&busy, task))
            })
        });
        cx.spawn(async move |this, cx| {
            let scanned = task.await;
            let _ = this.update(cx, |this, cx| {
                // The header's button counts what the scan found.
                if let Ok(rows) = &scanned {
                    this.tasks.removable.insert(root, removable(rows));
                }
                cx.notify();
                let Some(dialog) = this
                    .tasks
                    .tidy
                    .as_mut()
                    .filter(|dialog| dialog.root == root && dialog.rows.is_none())
                else {
                    return;
                };
                match scanned {
                    Ok(rows) => dialog.rows = Some(rows),
                    Err(error) => {
                        dialog.rows = Some(Vec::new());
                        dialog.problem = Some(error.to_string());
                    }
                }
            });
        })
        .detach();
    }

    /// Removes the worktrees of the scanned rows that can go, as the user
    /// confirmed by pressing Remove, on the background executor. Each is
    /// judged again just before its removal, against the head the scan
    /// showed; busy agents are read again now.
    pub(in super::super) fn remove_task_worktrees(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.tasks.tidy else {
            return;
        };
        let Some(rows) = &dialog.rows else {
            return;
        };
        if dialog.removing || dialog.removed.is_some() || removable(rows) == 0 {
            return;
        }
        let picked: Vec<Tidy> = rows
            .iter()
            .filter(|row| matches!(row.verdict, Verdict::Removable { .. }))
            .cloned()
            .collect();
        let root = dialog.root;
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            dialog.problem = Some(tr("OFA's ledger is not running").to_owned());
            cx.notify();
            return;
        };
        dialog.removing = true;
        dialog.problem = None;
        let busy = busy_agents(&self.live);
        let config = self.tasks.config.clone();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            with_env(&ledger, config, |env| {
                crate::tasks::tidy::remove(env, root, &picked, |task| {
                    in_busy_workspace(&busy, task)
                })
            })
        });
        cx.spawn(async move |this, cx| {
            let removed = task.await;
            let _ = this.update(cx, |this, cx| {
                let gone = removed.as_ref().map_or(0, |removed| {
                    removed
                        .iter()
                        .filter(|(_, removed)| matches!(removed, Removed::Ok))
                        .count()
                });
                if let Some(left) = this.tasks.removable.get_mut(&root) {
                    *left = left.saturating_sub(gone);
                }
                match this
                    .tasks
                    .tidy
                    .as_mut()
                    .filter(|dialog| dialog.root == root)
                {
                    Some(dialog) => {
                        dialog.removing = false;
                        match removed {
                            Ok(removed) => dialog.removed = Some(removed),
                            Err(error) => dialog.problem = Some(error.to_string()),
                        }
                    }
                    // Closed meanwhile: the outcome line tells what happened.
                    None => {
                        this.tasks.outcome = Some(
                            removed
                                .map(|_| trf("Removed {} worktrees", &[&gone]))
                                .map_err(|error| error.to_string()),
                        );
                    }
                }
                this.read_tasks(cx);
            });
        })
        .detach();
    }

    pub(in super::super) fn render_task_tidy(
        &self,
        dialog: &Dialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let count = dialog.rows.as_deref().map_or(0, removable);
        let body =
            match &dialog.rows {
                None => look.muted(tr("Checking the worktrees\u{2026}")),
                Some(rows) if rows.is_empty() => {
                    look.muted(tr("No worktrees of done or cancelled tasks to clean up"))
                }
                Some(rows) => div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows.iter().map(|row| {
                        let id = row.id;
                        let result = dialog
                            .removed
                            .iter()
                            .flatten()
                            .find(|(removed, _)| *removed == id)
                            .map(|(_, removed)| removed);
                        let verdict = match (result, &row.verdict) {
                            (Some(Removed::Ok), _) => look.badge(tr("Removed"), GREEN),
                            (Some(removed), _) => look.muted(removed_label(removed)),
                            (None, Verdict::Removable { .. }) => {
                                look.badge(tr("Merged; can go"), GREEN)
                            }
                            (None, Verdict::Kept(kept)) => look.muted(kept_label(*kept)),
                        };
                        div()
                            .id(("task-tidy-row", id as u64))
                            .debug_selector(move || format!("task-tidy-row-{id}"))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .py_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(look.mono(format!("#{id}")).text_color(rgb(theme.muted)))
                                    .children(row.branch.clone().map(|branch| {
                                        look.mono(branch).flex_1().min_w_0().truncate()
                                    }))
                                    .child(verdict.flex_none()),
                            )
                            .child(
                                look.mono(row.worktree.clone())
                                    .text_size(look.tiny())
                                    .text_color(rgb(theme.muted))
                                    .truncate(),
                            )
                    })),
            };
        let remove = (dialog.removed.is_none() && count > 0).then(|| {
            let label = if dialog.removing {
                tr("Removing\u{2026}").to_owned()
            } else {
                trf("Remove worktrees: {}", &[&count])
            };
            danger(look, "task-tidy-remove", label)
                .debug_selector(|| "task-tidy-remove".into())
                .when(!dialog.removing, |el| {
                    el.on_click(cx.listener(|this, _, _, cx| this.remove_task_worktrees(cx)))
                })
        });
        card(look)
            .id("task-tidy")
            .debug_selector(|| "task-tidy-card".into())
            .w_full()
            .max_w(px(560.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf("Clean up the worktrees of task {}", &[&dialog.root])),
            )
            .child(look.muted(tr(
                "Worktrees of done and cancelled tasks whose work is merged can go. Failed tasks \
                 keep theirs. Nothing is forced: a worktree that gained files stays.",
            )))
            .child(body)
            .children(dialog.problem.clone().map(|problem| {
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(RED)))
                    .child(problem)
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1())
                    .child(look.button("task-tidy-close", tr("Close"), false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.close_task_dialogs(window, cx);
                        }),
                    ))
                    .children(remove),
            )
            .into_any_element()
    }
}
