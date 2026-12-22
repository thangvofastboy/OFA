//! The selected task's detail, with the actions its state offers and the
//! message field, and the Tasks tab's dialog over the view: the start
//! dialog, the cancel confirmation, Edit limits, Clean up worktrees or
//! Change profile.
//! Prompts and reports come from agents: they are drawn as plain, bounded
//! text.

use super::super::super::{
    Event, OrchestratorView,
    dispatch::card,
    look::{BLUE, YELLOW},
};
use super::super::{
    Act,
    actions::{TaskAction, task_actions},
    profiles, tree,
};
use super::danger;
use crate::config::corners;
use crate::fonts::StyledFont;
use crate::i18n::{tr, trf};
use crate::ledger::Task;
use gpui::{prelude::*, *};
use herdr_client::protocol::AgentStatus;

/// The most characters of a prompt or report drawn.
const MAX_SHOWN: usize = 4_000;

impl OrchestratorView {
    pub(super) fn render_task_detail(&self, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let id = task.id;
        let busy = self.tasks.busy.contains(&id);
        let fact = |label: &'static str, value: String| {
            div()
                .flex()
                .gap_2()
                .child(
                    div()
                        .w(px(90.))
                        .flex_none()
                        .text_color(rgb(theme.muted))
                        .child(label),
                )
                .child(div().flex_1().min_w_0().truncate().child(value))
        };
        let text_block = |text: String| {
            div()
                .p_2()
                .rounded(px(corners::control()))
                .bg(rgb(theme.surface))
                .text_font(&look.mono)
                .text_size(look.small())
                .whitespace_normal()
                .child(text)
        };
        let mut facts = vec![fact(tr("Agent"), tree::agent(task))];
        if let Some(role) = &task.role {
            facts.push(fact(tr("Role"), role.clone()));
        }
        if let Some(reason) = task.reason {
            facts.push(fact(tr("Reason"), tree::reason_label(reason).to_owned()));
        }
        if let Some(profile) = profiles::fact(task) {
            facts.push(fact(tr("Profile"), profile));
        }
        if let Some(parent) = task.parent_id {
            facts.push(fact(tr("Parent"), format!("#{parent}")));
        }
        if let Some(after) = task.after_id {
            facts.push(fact(tr("After"), format!("#{after}")));
        }
        if let Some(branch) = &task.branch {
            facts.push(fact(tr("Branch"), branch.clone()));
        }
        if let Some(worktree) = &task.worktree {
            facts.push(fact(tr("Worktree"), worktree.clone()));
        }
        facts.push(fact(
            tr("Host"),
            task.host
                .clone()
                .unwrap_or_else(|| tr("this machine").to_owned()),
        ));
        // A root shows the limits the user confirmed for its tree.
        let limits = self
            .tasks
            .loaded
            .trees
            .iter()
            .find(|tree| tree.tasks.iter().any(|other| other.id == id))
            .and_then(|tree| tree.limits.as_ref())
            .filter(|_| task.parent_id.is_none());
        if let Some(limits) = limits {
            facts.push(fact(
                tr("Limits"),
                trf(
                    "{} at once, {} in all, depth {}",
                    &[&limits.max_running, &limits.max_total, &limits.max_depth],
                ),
            ));
        }
        let report = task.report.as_deref().map(|report| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(look.label(match task.report_status {
                    Some(crate::ledger::ReportStatus::Failed) => {
                        tr("Report: failed (written by the agent)")
                    }
                    _ => tr("Report (written by the agent)"),
                }))
                .child(text_block(tree::plain(report, MAX_SHOWN)))
        });
        div()
            .id("task-detail")
            .debug_selector(|| "task-detail".into())
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(look.badge(
                        tr(tree::state_label(task.state)),
                        tree::state_hue(task.state),
                    ))
                    .child(look.mono(format!("#{id}")))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(tree::plain(&task.title, 200)),
                    )
                    .when(busy, |el| el.child(look.muted(tr("Working\u{2026}")))),
            )
            .children(self.render_task_actions(task, cx))
            .children(self.render_profile_actions(
                task,
                task_actions(task, &self.task_facts(task)).contains(&TaskAction::Retry),
                cx,
            ))
            .children(self.render_task_message(task, cx))
            .children(facts)
            .child(look.label(tr("Prompt")))
            .child(text_block(tree::plain(&task.prompt, MAX_SHOWN)))
            .children(report)
            .into_any_element()
    }

    /// "Task actions" and a button for each action `task`'s state offers,
    /// the first one primary and Cancel red; none when it offers none. A
    /// message is written in the field below, not through a button.
    fn render_task_actions(&self, task: &Task, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = &self.look;
        let id = task.id;
        let busy = self.tasks.busy.contains(&id);
        let live = self.task_agent(task);
        let review = self.task_review(task);
        let actions: Vec<TaskAction> = task_actions(task, &self.task_facts(task))
            .into_iter()
            .filter(|action| match action {
                TaskAction::Message => false,
                TaskAction::OpenPane => live.is_some(),
                TaskAction::Review => review.is_some(),
                _ => true,
            })
            .collect();
        if actions.is_empty() {
            return None;
        }
        let buttons = actions.into_iter().enumerate().map(|(index, action)| {
            let (name, label) = match action {
                TaskAction::Approve => ("approve", tr("Approve")),
                TaskAction::Deny => ("deny", tr("Deny")),
                TaskAction::OpenPane => ("open", tr("Open pane")),
                TaskAction::Review => ("review", tr("Review changes")),
                TaskAction::Message => ("message", tr("Message to agent\u{2026}")),
                TaskAction::Retry => ("retry", tr("Retry")),
                TaskAction::Cancel => ("cancel", tr("Cancel task")),
            };
            let element = SharedString::from(format!("task-act-{name}-{id}"));
            let button = if action == TaskAction::Cancel {
                danger(look, element, label)
            } else {
                look.button(element, label, index == 0)
            };
            // Tests and the cancel confirm know the cancel button by its
            // own name.
            let selector = match action {
                TaskAction::Cancel => format!("task-cancel-{id}"),
                _ => format!("task-act-{name}-{id}"),
            };
            let live = live.clone();
            let review = review.clone();
            button
                .debug_selector(move || selector.clone())
                .when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| match action {
                        TaskAction::Approve => this.act_on_task(id, Act::Approve, cx),
                        TaskAction::Deny => this.act_on_task(id, Act::Deny, cx),
                        TaskAction::OpenPane => {
                            if let Some((endpoint, pane_id)) = live.clone() {
                                cx.emit(Event::OpenRun { endpoint, pane_id });
                            }
                        }
                        TaskAction::Review => {
                            if let Some(review) = review.clone() {
                                cx.emit(Event::OpenTaskReview(Box::new(review)));
                            }
                        }
                        TaskAction::Message => {}
                        TaskAction::Retry => this.retry_task(id, cx),
                        TaskAction::Cancel => this.ask_cancel_task(id, cx),
                    }))
                })
                .into_any_element()
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(look.label(tr("Task actions")))
                .child(div().flex().flex_wrap().gap_2().children(buttons))
                .into_any_element(),
        )
    }

    /// The field that sends a running task's own agent a message, after
    /// its agent's status, while the task offers Message. Enter sends too.
    fn render_task_message(&self, task: &Task, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = &self.look;
        let id = task.id;
        let offered = task_actions(task, &self.task_facts(task)).contains(&TaskAction::Message);
        let input = self.tasks.message.as_ref().filter(|_| offered)?;
        let busy = self.tasks.busy.contains(&id);
        let status = task.pane.as_deref().and_then(|pane| {
            self.live
                .iter()
                .find(|agent| agent.pane_id == pane && super::same_place(task, agent))
                .map(|agent| agent.status)
        });
        let badge = status.map(|status| {
            let (label, hue) = match status {
                AgentStatus::Working => (tr("Working"), BLUE),
                AgentStatus::Blocked => (tr("Needs input"), YELLOW),
                AgentStatus::Idle => (tr("Idle"), BLUE),
                AgentStatus::Done => (tr("Done"), BLUE),
                AgentStatus::Unknown => (tr("Unknown"), BLUE),
            };
            look.badge(label, hue)
        });
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(badge)
                .child(
                    div()
                        .id("task-message")
                        .debug_selector(|| "task-message".into())
                        .flex_1()
                        .min_w_0()
                        .px_2()
                        .py(px(4.))
                        .rounded(px(corners::control()))
                        .border_1()
                        .border_color(rgb(look.theme.active))
                        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                            if event.keystroke.key == "enter" {
                                this.act_on_task(id, Act::Message, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .child(input.clone()),
                )
                .child(
                    look.button(("task-send", id as u64), tr("Send"), !busy)
                        .debug_selector(move || format!("task-send-{id}"))
                        .when(!busy, |el| {
                            el.on_click(cx.listener(move |this, _, _, cx| {
                                this.act_on_task(id, Act::Message, cx)
                            }))
                        }),
                )
                .into_any_element(),
        )
    }

    /// The tab's dialog over the view, if one is open.
    pub(in super::super::super) fn render_task_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(dialog) = &self.tasks.start {
            return Some(self.render_task_start(dialog, cx));
        }
        if let Some(dialog) = &self.tasks.limits {
            return Some(self.render_task_limits(dialog, cx));
        }
        if let Some(dialog) = &self.tasks.tidy {
            return Some(self.render_task_tidy(dialog, cx));
        }
        if let Some(dialog) = &self.tasks.switch {
            return Some(self.render_task_switch(dialog, cx));
        }
        let id = self.tasks.confirm_cancel?;
        let look = &self.look;
        // `None` when the tab has not loaded the task's tree (a root older
        // than those it lists): the count is then unknown, not zero.
        let open = self
            .tasks
            .loaded
            .trees
            .iter()
            .find(|tree| tree.tasks.iter().any(|task| task.id == id))
            .map(|tree| tree::open_descendants(&tree.tasks, id));
        let what = match open {
            Some(open) => trf(
                "It and its open sub-tasks ({}) are cancelled, and its parent is told. Their \
                 running agents are stopped; their worktrees are kept.",
                &[&open],
            ),
            None => tr(
                "It and its open sub-tasks are cancelled, and its parent is told. Their running \
                 agents are stopped; their worktrees are kept.",
            )
            .to_owned(),
        };
        Some(
            card(look)
                .id("task-cancel-confirm")
                .debug_selector(|| "task-cancel-confirm".into())
                .w_full()
                .max_w(px(420.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(trf("Cancel task {}?", &[&id])),
                )
                .child(look.muted(what))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1())
                        .child(
                            look.button("task-cancel-keep", tr("Keep it"), false)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_task_dialogs(window, cx);
                                })),
                        )
                        .child(
                            danger(look, "task-cancel-go", tr("Cancel task"))
                                .debug_selector(|| "task-cancel-go".into())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.act_on_task(id, Act::Cancel, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }
}
