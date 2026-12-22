//! Drawing the Tasks tab from the last read. The orchestrator's Tasks
//! sub-tab draws the narrow layout here: the pinned approval cards, then
//! one summary card per root, the picked one expanded in place. The
//! selected task's detail and the cancel confirmation are in `detail`; the
//! Tasks tab's wide layout is in `wide`, the root strip and tree header in
//! `header`. Prompts and reports come from agents: they are
//! drawn as plain, bounded text.

mod detail;
mod header;
mod wide;

use super::super::{
    Event, Look, OrchestratorView, TaskReview, TaskStartPrefill,
    look::{RED, YELLOW},
};
use super::{
    Act,
    actions::Facts,
    progress,
    tree::{self, Tree},
};
use crate::browser::ReviewCheckout;
use crate::config::corners;
use crate::i18n::{tr, trf};
use crate::ledger::{Task, TaskState};
use gpui::{prelude::*, *};
use header::hint;
use std::path::Path;

/// The most characters of a prompt an approval card shows.
const MAX_CARD: usize = 280;

impl OrchestratorView {
    pub(in super::super) fn render_tasks(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.tasks_only {
            return self.render_tasks_wide(cx);
        }
        let look = &self.look;
        let panel = &self.tasks;
        let trees = &panel.loaded.trees;
        let shown = wide::shown_tree(trees, panel.root);
        let shown_root = shown
            .and_then(|index| root_of(trees.get(index)?))
            .map(|root| root.id);
        let waiting = trees
            .iter()
            .flat_map(|tree| &tree.tasks)
            .filter(|task| task.state == TaskState::AwaitingApproval)
            .count();
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .when(waiting > 0, |el| {
                el.child(
                    look.badge(waiting.to_string(), YELLOW)
                        .debug_selector(|| "tasks-waiting".into()),
                )
            })
            .child(
                look.button("tasks-new", tr("New task"), true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_task_start(TaskStartPrefill::default(), cx);
                    })),
            )
            .child(
                look.icon_button("tasks-refresh", "icons/refresh.svg")
                    .tooltip(hint(look, tr("Refresh")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.tasks.loading {
                            this.read_tasks(cx);
                        }
                    })),
            )
            .children(shown_root.map(|root| {
                look.icon_button("tasks-open-tab", "icons/external.svg")
                    .debug_selector(|| "tasks-open-tab".into())
                    .tooltip(hint(look, tr("Open in a new tab")))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(Event::OpenTasksTab { root });
                    }))
            }))
            .child(look.muted(if let Some(error) = &panel.read_error {
                error.clone()
            } else if panel.loading && panel.rows.is_empty() {
                tr("Reading tasks\u{2026}").to_owned()
            } else {
                trf("{} tasks", &[&panel.rows.len()])
            }));
        let outcome = self.render_task_outcome(cx);
        let approvals = self.render_task_approvals(cx);
        let cards: Vec<AnyElement> = tree::strip(trees)
            .into_iter()
            .filter_map(|index| {
                let tree = trees.get(index)?;
                let root = root_of(tree)?;
                Some(self.render_root_card(index, tree, root, shown == Some(index), cx))
            })
            .collect();
        let empty = (cards.is_empty() && !panel.loading).then(|| {
            look.muted(tr(
                "No tasks yet. Start one with New task, or `ofa task start` in a terminal.",
            ))
        });
        div()
            .id("tasks")
            .debug_selector(|| "tasks-narrow".into())
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .overflow_y_scroll()
            .child(header)
            .children(outcome)
            .children(approvals)
            .children(empty)
            .children(cards)
            .into_any_element()
    }

    /// Root `root`'s summary card: its state, title and elapsed time, a
    /// button that opens it in the Tasks tab, the stacked state bar and the
    /// summary line, dimmed once the tree ended. A click picks it; `open`
    /// draws it expanded, with the tree's header, rows and the selected
    /// task's detail below it in one column.
    fn render_root_card(
        &self,
        index: usize,
        tree: &Tree,
        root: &Task,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let id = root.id;
        let end = if root.state.is_terminal() {
            root.updated_at
        } else {
            chrono::Utc::now()
        };
        let elapsed = root
            .started_at
            .map(|start| tree::elapsed(start, end))
            .unwrap_or_default();
        let usage = self.tasks.usage.get(&id).copied().unwrap_or_default();
        let summary = progress::summary(tree, &usage);
        let max_running = summary
            .max_running
            .map_or_else(|| "\u{2013}".to_owned(), |max| max.to_string());
        let line = trf(
            "{}/{} done \u{00b7} {} running \u{00b7} {} failed \u{00b7} {}/{} slots",
            &[
                &summary.done,
                &summary.total,
                &summary.running,
                &summary.failed,
                &summary.slots,
                &max_running,
            ],
        );
        let hue = tree::state_hue(root.state);
        let card = div()
            .id(("task-card", id as u64))
            .debug_selector(move || format!("task-card-{id}"))
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(if open { theme.primary() } else { theme.active }))
            .when(root.state.is_terminal(), |el| el.opacity(0.75))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.show_root(id, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(look.icon(tree::state_icon(root.state), 13., look.hue(hue)))
                    .child(look.mono(format!("#{id}")).text_color(rgb(theme.muted)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tree::plain(&root.title, 200)),
                    )
                    .when(self.tasks.paused.contains(&id), |el| {
                        el.child(look.badge(tr("Paused"), YELLOW))
                    })
                    .child(look.muted(elapsed).flex_none())
                    .child(
                        look.icon_button(("task-card-open", id as u64), "icons/external.svg")
                            .debug_selector(move || format!("task-card-open-{id}"))
                            .tooltip(hint(look, tr("Open in a new tab")))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(Event::OpenTasksTab { root: id });
                            })),
                    ),
            )
            .child(header::state_bar(look, &progress::segments(tree)))
            .child(look.muted(line));
        if !open {
            return card.into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(card)
            .child(self.render_tree_header(tree, root, cx))
            .child(self.render_tree_body(index, tree, false, Vec::new(), cx))
            .into_any_element()
    }

    /// The last action's outcome, with a button that dismisses it.
    fn render_task_outcome(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = &self.look;
        self.tasks.outcome.as_ref().map(|outcome| {
            let (hue, text) = match outcome {
                Ok(text) => (super::super::look::GREEN, text.clone()),
                Err(text) => (RED, text.clone()),
            };
            div()
                .id("tasks-outcome")
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .rounded(px(corners::control()))
                .bg(rgb(look.wash(hue)))
                .child(look.dot(look.hue(hue), 7.))
                .child(div().flex_1().min_w_0().text_size(look.small()).child(text))
                .child(
                    look.icon_button("tasks-outcome-close", "icons/close.svg")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tasks.outcome = None;
                            cx.notify();
                        })),
                )
                .into_any_element()
        })
    }

    /// An approval card for every task awaiting approval, in any root.
    fn render_task_approvals(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let waiting: Vec<&Task> = self
            .tasks
            .loaded
            .trees
            .iter()
            .flat_map(|tree| &tree.tasks)
            .filter(|task| task.state == TaskState::AwaitingApproval)
            .collect();
        waiting
            .into_iter()
            .map(|task| self.render_approval(task, cx))
            .collect()
    }

    fn render_approval(&self, task: &Task, cx: &Context<Self>) -> AnyElement {
        let look = &self.look;
        let id = task.id;
        let busy = self.tasks.busy.contains(&id);
        let reason = match (task.reason, &task.profile) {
            (Some(crate::ledger::Reason::ProfileNotAllowed), Some(profile)) => {
                trf("Claude profile {} is not allowed for this tree", &[profile])
            }
            (Some(reason), _) => tree::reason_label(reason).to_owned(),
            (None, _) => tr("Over a limit").to_owned(),
        };
        let action = |name: &'static str, label: &'static str, primary: bool, act: Act| {
            look.button(
                SharedString::from(format!("task-{name}-{id}")),
                label,
                primary && !busy,
            )
            .debug_selector(move || format!("task-{name}-{id}"))
            .when(!busy, |el| {
                el.on_click(cx.listener(move |this, _, _, cx| this.act_on_task(id, act, cx)))
            })
        };
        div()
            .id(("task-approval", id as u64))
            .debug_selector(move || format!("task-approval-{id}"))
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(look.hue(YELLOW)))
            .bg(rgb(look.wash(YELLOW)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(look.badge(tr("Needs approval"), YELLOW))
                    .child(look.mono(format!("#{id}")))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(tree::plain(&task.title, 200)),
                    ),
            )
            .child(look.muted(format!(
                "{} \u{00b7} {reason} \u{00b7} {}{}",
                tree::agent(task),
                trf(
                    "waiting {}",
                    &[&tree::elapsed(task.updated_at, chrono::Utc::now())]
                ),
                task.parent_id
                    .map(|parent| format!(" \u{00b7} {} #{parent}", tr("Parent")))
                    .unwrap_or_default(),
            )))
            .child(
                div()
                    .text_size(look.small())
                    .child(tree::plain(&task.prompt, MAX_CARD)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(div().flex_1())
                    .when(busy, |el| el.child(look.muted(tr("Working\u{2026}"))))
                    .child(action("deny", tr("Deny"), false, Act::Deny))
                    .child(action("approve", tr("Approve"), true, Act::Approve)),
            )
            .children(self.render_approve_as(task, cx))
            .into_any_element()
    }

    /// The live agent a task's pane shows, by endpoint and pane id.
    fn task_agent(&self, task: &Task) -> Option<(usize, String)> {
        let pane = task.pane.as_deref()?;
        self.live
            .iter()
            .find(|agent| agent.pane_id == pane && same_place(task, agent))
            .map(|agent| (agent.endpoint, agent.pane_id.clone()))
    }

    /// What the read and the live agents tell of `task` beyond its row.
    fn task_facts(&self, task: &Task) -> Facts {
        let live = self.task_agent(task).is_some();
        Facts {
            agent_live: live,
            has_pane: live,
            local: task.host.is_none(),
            retried: self.tasks.retried.contains(&task.id),
        }
    }

    /// The review of `task`'s worktree, opened in its workspace with its
    /// live agent taking the notes; `None` without a local worktree and
    /// branch. The tab is saved, so only absolute paths are offered.
    fn task_review(&self, task: &Task) -> Option<TaskReview> {
        let (Some(worktree), Some(branch)) = (&task.worktree, &task.branch) else {
            return None;
        };
        if task.host.is_some()
            || branch.is_empty()
            || !Path::new(worktree).is_absolute()
            || !Path::new(&task.repo).is_absolute()
        {
            return None;
        }
        Some(TaskReview {
            agent: self.task_agent(task).map(|(_, pane)| pane),
            base: task.base.clone(),
            checkout: ReviewCheckout {
                repo_key: task.repo.clone(),
                branch: branch.clone(),
                checkout: Some(worktree.clone()),
            },
            workspace: task.workspace.clone(),
        })
    }

    /// Whether an open root's supervisor is gone: a connected host shows
    /// agents of the root's session, and none in its pane. An empty or
    /// disconnected list never counts as gone.
    fn supervisor_gone(&self, task: &Task) -> bool {
        let Some(pane) = task.pane.as_deref() else {
            return false;
        };
        task.state == TaskState::Running
            && self.live.iter().any(|agent| same_place(task, agent))
            && !self
                .live
                .iter()
                .any(|agent| agent.pane_id == pane && same_place(task, agent))
    }
}

/// A tree's root task.
fn root_of(tree: &Tree) -> Option<&Task> {
    tree.tasks.iter().find(|task| task.parent_id.is_none())
}

/// Whether `agent` runs where `task` was launched: the same SSH host (or
/// this machine) and Herdr session, either spelling of a default session
/// counting as the same.
pub(super) fn same_place(task: &Task, agent: &super::super::LiveAgent) -> bool {
    let session =
        |session: Option<&str>| session.filter(|name| *name != "default").map(str::to_owned);
    task.host == agent.host && session(task.session.as_deref()) == session(agent.session.as_deref())
}

/// A button for an action that ends or removes something: filled red, its
/// ink picked for contrast.
pub(super) fn danger(
    look: &Look,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let fill = look.hue(RED);
    div()
        .id(id)
        .flex_none()
        .px_3()
        .py(px(4.))
        .rounded(px(corners::control()))
        .bg(rgb(fill))
        .cursor_pointer()
        .text_color(rgb(look.theme.text_on(fill)))
        .text_size(look.small())
        .whitespace_nowrap()
        .child(label.into())
}
