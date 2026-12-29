//! Tasks sub-panel of the Remote PC drawer: renders the peer's task rows
//! from prepared `PeerTasksView` state and routes every write action through
//! the drawer's confirmation modal before calling `/api/tasks/{id}/...`.
use super::{ConfirmKind, PeerDrawer, PendingConfirm};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::source::{PeerTask, PeerTaskLimits, TaskAction},
};
use gpui::{prelude::*, *};

/// Picks the next enabled profile different from the task's current profile,
/// or falls back to `"auto"` when no other named profile is available.
pub(super) fn next_profile(task: &PeerTask, profiles: &[String]) -> Option<String> {
    if let Some(other) = profiles.iter().find(|name| *name != &task.profile) {
        return Some(other.clone());
    }
    if !profiles.is_empty() && task.profile != "auto" {
        return Some("auto".to_owned());
    }
    None
}

/// Builds the raised limits payload (`max_running + 1`, `max_total + 2`),
/// keeping every other field of `was` unchanged.
pub(super) fn raised_limits(was: &PeerTaskLimits) -> PeerTaskLimits {
    let mut next = was.clone();
    next.max_running = next.max_running.saturating_add(1);
    next.max_total = next.max_total.saturating_add(2);
    next
}

/// Confirmation prompt describing a task action for the selected peer.
pub(super) fn confirm_for_action(
    host: &str,
    task: &PeerTask,
    action: TaskAction,
) -> PendingConfirm {
    let (title, detail) = match &action {
        TaskAction::Approve { id } => (tr("Approve"), format!("approve task #{id}: {}", task.title)),
        TaskAction::Cancel { id } => (tr("Cancel"), format!("cancel task #{id}: {}", task.title)),
        TaskAction::Retry { id } => (tr("Retry"), format!("retry task #{id}: {}", task.title)),
        TaskAction::Limits { id, limits, .. } => (
            tr("Raise limits"),
            format!(
                "raise limits for task #{id} to running={}, total={}",
                limits.max_running, limits.max_total
            ),
        ),
        TaskAction::Profile { id, profile } => (
            tr("Switch profile"),
            format!("switch task #{id} to profile {profile}"),
        ),
    };
    PendingConfirm::new(host, title, &detail, ConfirmKind::TaskAction(action))
}

impl HerdrWindow {
    pub(super) fn render_peer_tasks(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let view = &drawer.snapshot.tasks;
        let mut col = div()
            .debug_selector(|| "peer-tasks-panel".into())
            .flex()
            .flex_col()
            .gap(px(8.));
        if view.tasks.is_empty() {
            return col.child(
                div()
                    .debug_selector(|| "peer-tasks-empty".into())
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("No tasks.")),
            );
        }
        let host = drawer.selected_host.clone().unwrap_or_default();
        for (idx, task) in view.tasks.iter().enumerate() {
            let state_label = if task.waiting_approval() {
                tr("Awaiting approval").to_owned()
            } else {
                task.state.clone()
            };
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
                        .bg(rgb(if task.waiting_approval() {
                            theme.warning()
                        } else {
                            theme.active
                        }))
                        .text_xs()
                        .child(state_label),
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
            let make_btn =
                |suffix: &'static str,
                 label: &'static str,
                 task: &PeerTask,
                 action: TaskAction,
                 cx: &mut Context<Self>| {
                    let id = format!("peer-task-{}-{suffix}", task.id);
                    let confirm = confirm_for_action(&host, task, action);
                    div()
                        .id(SharedString::from(id.clone()))
                        .debug_selector(move || id.clone())
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(corners::control()))
                        .border_1()
                        .border_color(rgb(theme.active))
                        .text_xs()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme.hover())))
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(drawer) = &mut this.peer_drawer {
                                drawer.request_confirm(confirm.clone());
                                cx.notify();
                            }
                        }))
                };

            if task.waiting_approval() {
                actions = actions.child(make_btn(
                    "approve",
                    "Approve",
                    task,
                    TaskAction::Approve { id: task.id },
                    cx,
                ));
            }
            if !task.is_terminal() {
                actions = actions.child(make_btn(
                    "cancel",
                    "Cancel",
                    task,
                    TaskAction::Cancel { id: task.id },
                    cx,
                ));
            }
            if matches!(task.state.as_str(), "failed" | "cancelled") && !task.retried {
                actions = actions.child(make_btn(
                    "retry",
                    "Retry",
                    task,
                    TaskAction::Retry { id: task.id },
                    cx,
                ));
            }
            if task.parent_id.is_none()
                && !task.is_terminal()
                && let Some(was) = view.limits_by_root.get(&task.id)
            {
                let limits = raised_limits(was);
                actions = actions.child(make_btn(
                    "limits",
                    "Raise limits",
                    task,
                    TaskAction::Limits {
                        id: task.id,
                        limits,
                        was: was.clone(),
                    },
                    cx,
                ));
            }
            if task.state == "running"
                && task.kind == "claude"
                && let Some(profile) = next_profile(task, &view.profiles)
            {
                actions = actions.child(make_btn(
                    "profile",
                    "Switch profile",
                    task,
                    TaskAction::Profile {
                        id: task.id,
                        profile,
                    },
                    cx,
                ));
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
