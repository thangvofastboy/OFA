//! Tasks sub-panel of the Remote PC drawer: renders the peer's task rows
//! from prepared `PeerTasksView` state and routes every write action through
//! the drawer's confirmation modal before calling `/api/tasks/{id}/...`.
use super::{
    ConfirmKind, PeerDrawer, PendingConfirm,
    display::task_state_label,
    shell::{button, note},
};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::source::{PeerTask, PeerTaskLimits, PeerTasksView, TaskAction},
};
use gpui::{prelude::*, *};

/// The other enabled profile a running task can switch to, borrowed from
/// `profiles`, or `"auto"` when no other named profile is available.
fn next_profile_name<'a>(task: &PeerTask, profiles: &'a [String]) -> Option<&'a str> {
    if let Some(other) = profiles.iter().find(|name| *name != &task.profile) {
        return Some(other);
    }
    if !profiles.is_empty() && task.profile != "auto" {
        return Some("auto");
    }
    None
}

/// Picks the next enabled profile different from the task's current profile,
/// or falls back to `"auto"` when no other named profile is available.
pub(super) fn next_profile(task: &PeerTask, profiles: &[String]) -> Option<String> {
    next_profile_name(task, profiles).map(str::to_owned)
}

/// Builds the raised limits payload (`max_running + 1`, `max_total + 2`),
/// keeping every other field of `was` unchanged.
pub(super) fn raised_limits(was: &PeerTaskLimits) -> PeerTaskLimits {
    let mut next = was.clone();
    next.max_running = next.max_running.saturating_add(1);
    next.max_total = next.max_total.saturating_add(2);
    next
}

/// One action button on a task row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaskButton {
    Approve,
    Cancel,
    Retry,
    Limits,
    Profile,
}

impl TaskButton {
    /// In the order a row shows them.
    const ALL: [Self; 5] = [
        Self::Approve,
        Self::Cancel,
        Self::Retry,
        Self::Limits,
        Self::Profile,
    ];

    const fn suffix(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Cancel => "cancel",
            Self::Retry => "retry",
            Self::Limits => "limits",
            Self::Profile => "profile",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Approve => tr("Approve"),
            Self::Cancel => tr("Cancel task"),
            Self::Retry => tr("Retry"),
            Self::Limits => tr("Raise limits"),
            Self::Profile => tr("Switch profile"),
        }
    }

    /// Whether `task` offers this button.
    fn offered(self, view: &PeerTasksView, task: &PeerTask) -> bool {
        match self {
            Self::Approve => task.waiting_approval(),
            Self::Cancel => !task.is_terminal(),
            Self::Retry => matches!(task.state.as_str(), "failed" | "cancelled") && !task.retried,
            Self::Limits => {
                task.parent_id.is_none()
                    && !task.is_terminal()
                    && view.limits_by_root.contains_key(&task.id)
            }
            Self::Profile => {
                task.state == "running"
                    && task.kind == "claude"
                    && next_profile_name(task, &view.profiles).is_some()
            }
        }
    }

    /// The action this button asks for on `task`, built when it is clicked.
    pub(super) fn action(self, view: &PeerTasksView, task: &PeerTask) -> Option<TaskAction> {
        if !self.offered(view, task) {
            return None;
        }
        let id = task.id;
        Some(match self {
            Self::Approve => TaskAction::Approve { id },
            Self::Cancel => TaskAction::Cancel { id },
            Self::Retry => TaskAction::Retry { id },
            Self::Limits => {
                let was = view.limits_by_root.get(&id)?;
                TaskAction::Limits {
                    id,
                    limits: raised_limits(was),
                    was: was.clone(),
                }
            }
            Self::Profile => TaskAction::Profile {
                id,
                profile: next_profile(task, &view.profiles)?,
            },
        })
    }
}

/// Confirmation prompt describing a task action for the selected peer.
pub(super) fn confirm_for_action(
    host: &str,
    task: &PeerTask,
    action: TaskAction,
) -> PendingConfirm {
    let title_text = &task.title;
    let (title, detail) = match &action {
        TaskAction::Approve { id } => (
            trf("Approve task #{}", &[id]),
            trf(
                "Start the agent of task #{} beyond its tree's limits: {}",
                &[id, title_text],
            ),
        ),
        TaskAction::Cancel { id } => (
            trf("Cancel task #{}", &[id]),
            trf("Cancel task #{}: {}", &[id, title_text]),
        ),
        TaskAction::Retry { id } => (
            trf("Retry task #{}", &[id]),
            trf("Run task #{} again as a new task: {}", &[id, title_text]),
        ),
        TaskAction::Limits { id, limits, .. } => (
            trf("Raise limits of task #{}", &[id]),
            trf(
                "Raise the limits of task #{} to {} running and {} agents in all.",
                &[id, &limits.max_running, &limits.max_total],
            ),
        ),
        TaskAction::Profile { id, profile } => (
            trf("Switch profile of task #{}", &[id]),
            trf(
                "Restart task #{} under profile {}; its current step stops and its conversation resumes.",
                &[id, profile],
            ),
        ),
    };
    let cancel = matches!(action, TaskAction::Cancel { .. });
    let confirm = PendingConfirm::new(host, &title, &detail, ConfirmKind::TaskAction(action));
    if cancel {
        confirm.labels(tr("Keep task"), tr("Cancel task")).warn(tr(
            "Its open sub-tasks end and their running agents stop. Worktrees are kept.",
        ))
    } else {
        confirm
    }
}

impl HerdrWindow {
    /// Opens the confirmation for `button` on task `id` as the drawer holds
    /// it now.
    fn request_peer_task_confirm(&mut self, id: i64, button: TaskButton, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(host) = drawer.selected_host.as_deref() else {
            return;
        };
        let view = &drawer.snapshot.tasks;
        let Some(task) = view.tasks.iter().find(|task| task.id == id) else {
            return;
        };
        let Some(action) = button.action(view, task) else {
            return;
        };
        let confirm = confirm_for_action(host, task, action);
        drawer.request_confirm(confirm);
        cx.notify();
    }

    pub(super) fn render_peer_tasks(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let view = &drawer.snapshot.tasks;
        let enabled = !drawer.writing();
        let mut col = div()
            .debug_selector(|| "peer-tasks-panel".into())
            .flex()
            .flex_col()
            .gap(px(8.));
        if view.tasks.is_empty() {
            return col
                .child(note(tr("No tasks."), theme).debug_selector(|| "peer-tasks-empty".into()));
        }
        for (idx, task) in view.tasks.iter().enumerate() {
            let waiting = task.waiting_approval();
            let mut badges = div().flex().flex_wrap().items_center().gap(px(6.));
            badges = badges
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_xs()
                        .child(format!("#{}", task.id)),
                )
                .child(
                    div()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(corners::control()))
                        .bg(rgb(if waiting {
                            theme.warning()
                        } else {
                            theme.active
                        }))
                        .text_xs()
                        .child(task_state_label(&task.state).to_owned()),
                );
            if !task.role.is_empty() {
                badges = badges.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(task.role.clone()),
                );
            }
            if !task.profile.is_empty() {
                badges = badges.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{}: {}", tr("Profile"), task.profile)),
                );
            }
            badges = badges.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(trf("Depth {}", &[&task.depth])),
            );
            if task.paused {
                badges = badges.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.warning()))
                        .child(tr("Paused")),
                );
            }
            if task.retried {
                badges = badges.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Retried")),
                );
            }

            let mut actions = div().flex().flex_wrap().gap(px(6.));
            for task_button in TaskButton::ALL {
                if !task_button.offered(view, task) {
                    continue;
                }
                let id = task.id;
                let selector = format!("peer-task-{id}-{}", task_button.suffix());
                actions = actions.child(
                    button(
                        SharedString::from(selector.clone()),
                        task_button.label(),
                        theme,
                        enabled,
                    )
                    .debug_selector(move || selector.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_peer_task_confirm(id, task_button, cx);
                    })),
                );
            }

            col = col.child(
                div()
                    .id(("peer-task-row", idx))
                    .debug_selector(move || format!("peer-task-row-{idx}"))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .p(px(8.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.background))
                    .child(badges)
                    .when(!task.title.is_empty(), |row| {
                        row.child(div().text_xs().child(task.title.clone()))
                    })
                    .child(actions),
            );
        }
        col
    }
}
