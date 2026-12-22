//! The Tasks tab's root strip and the shown tree's header: its state bar
//! and legend, the tree actions and the limit gauges. Drawn only from the
//! last read.

use super::super::super::{
    Look, OrchestratorView, TaskStartPrefill,
    look::{RED, YELLOW},
};
use super::super::{
    Act,
    actions::{TreeAction, tree_actions},
    progress::{self, Gauge, GaugeKind},
    tree::{self, Tree},
};
use crate::config::corners;
use crate::i18n::{tr, trf};
use crate::ledger::{Task, TaskState};
use gpui::{prelude::*, *};

/// The most characters of a root's title its strip chip shows.
const CHIP_TITLE: usize = 32;

/// A tooltip that shows `text`.
pub(super) fn hint(
    look: &Look,
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (foreground, surface) = (look.theme.foreground, look.theme.surface);
    let text = text.into();
    move |_, cx| {
        cx.new(|_| crate::usage::Hint {
            text: text.clone(),
            foreground,
            surface,
        })
        .into()
    }
}

/// Millionths of a US dollar as dollars with cents: "1.25".
fn dollars(micro: u64) -> String {
    format!("{:.2}", micro as f64 / 1_000_000.)
}

/// A gauge's label and its value as text.
fn gauge_text(gauge: &Gauge) -> (String, String) {
    let ratio = |value: u64| match gauge.limit {
        Some(limit) => format!("{value} / {limit}"),
        None => value.to_string(),
    };
    match gauge.kind {
        GaugeKind::Running => (tr("Running at once").to_owned(), ratio(gauge.value)),
        GaugeKind::Total => (tr("Sub-agents in all").to_owned(), ratio(gauge.value)),
        GaugeKind::Depth => (tr("Nesting depth").to_owned(), ratio(gauge.value)),
        GaugeKind::Budget => match gauge.limit {
            Some(limit) => (
                trf("Budget: ${}", &[&dollars(limit)]),
                format!("${} / ${}", dollars(gauge.value), dollars(limit)),
            ),
            None => (
                tr("No budget").to_owned(),
                trf("${} spent", &[&dollars(gauge.value)]),
            ),
        },
    }
}

/// How many of `tree`'s tasks await approval.
fn waiting(tree: &Tree) -> usize {
    tree.tasks
        .iter()
        .filter(|task| task.state == TaskState::AwaitingApproval)
        .count()
}

impl OrchestratorView {
    /// One chip per root, open roots first, then New task, refresh and the
    /// read's status. `picked` is the shown tree's index in the read.
    pub(super) fn render_task_strip(
        &self,
        picked: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let panel = &self.tasks;
        let chips: Vec<AnyElement> = tree::strip(&panel.loaded.trees)
            .into_iter()
            .filter_map(|index| {
                let tree = panel.loaded.trees.get(index)?;
                let root = tree.tasks.iter().find(|task| task.parent_id.is_none())?;
                let id = root.id;
                let waiting = waiting(tree);
                let on = picked == Some(index);
                Some(
                    div()
                        .id(("task-root", id as u64))
                        .debug_selector(move || format!("task-root-{id}"))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py(px(3.))
                        .rounded(px(corners::control()))
                        .bg(rgb(if on {
                            theme.primary_wash()
                        } else {
                            theme.surface
                        }))
                        .cursor_pointer()
                        .child(look.icon(
                            tree::state_icon(root.state),
                            12.,
                            look.hue(tree::state_hue(root.state)),
                        ))
                        .child(look.mono(format!("#{id}")).text_color(rgb(theme.muted)))
                        .child(
                            div()
                                .text_size(look.small())
                                .whitespace_nowrap()
                                .child(tree::plain(&root.title, CHIP_TITLE)),
                        )
                        .when(panel.paused.contains(&id), |el| {
                            el.child(look.badge(tr("Paused"), YELLOW))
                        })
                        .when(waiting > 0, |el| {
                            el.child(
                                look.badge(waiting.to_string(), YELLOW)
                                    .debug_selector(move || format!("task-root-waiting-{id}")),
                            )
                        })
                        .tooltip(hint(look, tree::plain(&root.title, 200)))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_root(id, cx)))
                        .into_any_element(),
                )
            })
            .collect();
        let status = if let Some(error) = &panel.read_error {
            error.clone()
        } else if panel.loading && panel.rows.is_empty() {
            tr("Reading tasks\u{2026}").to_owned()
        } else {
            trf("{} tasks", &[&panel.rows.len()])
        };
        div()
            .id("tasks-strip")
            .debug_selector(|| "tasks-strip".into())
            .flex()
            .items_center()
            .gap_2()
            .pb_1()
            .overflow_x_scroll()
            .children(chips)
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
            .child(
                look.muted(status)
                    .flex_none()
                    .whitespace_nowrap()
                    .when(panel.read_error.is_some(), |el| {
                        el.text_color(rgb(look.hue(RED)))
                    }),
            )
            .into_any_element()
    }

    /// The shown tree's header: its root, the stacked state bar and legend,
    /// the tree actions, then the limit gauges.
    pub(super) fn render_tree_header(
        &self,
        tree: &Tree,
        root: &Task,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let panel = &self.tasks;
        let id = root.id;
        let busy = panel.busy.contains(&id);
        let paused = panel.paused.contains(&id);
        let usage = panel.usage.get(&id).copied().unwrap_or_default();
        let end = if root.state.is_terminal() {
            root.updated_at
        } else {
            chrono::Utc::now()
        };
        let elapsed = root
            .started_at
            .map(|start| tree::elapsed(start, end))
            .unwrap_or_default();
        let hue = tree::state_hue(root.state);
        let title = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(look.icon(tree::state_icon(root.state), 14., look.hue(hue)))
            .child(look.badge(tr(tree::state_label(root.state)), hue))
            .child(look.mono(format!("#{id}")).text_color(rgb(theme.muted)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(tree::plain(&root.title, 200)),
            )
            .when(paused, |el| el.child(look.badge(tr("Paused"), YELLOW)))
            .child(look.chip(tr("Supervisor")))
            .child(look.chip(tree::agent(root)))
            .children(root.branch.clone().map(|branch| {
                look.mono(branch)
                    .text_color(rgb(theme.muted))
                    .truncate()
                    .max_w(px(200.))
            }))
            .child(look.muted(elapsed));
        let segments = progress::segments(tree);
        let bar = state_bar(look, &segments)
            .id("task-progress-bar")
            .debug_selector(|| "task-progress-bar".into());
        let legend = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .children(segments.iter().map(|&(state, count)| {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(look.icon(
                        tree::state_icon(state),
                        10.,
                        look.hue(tree::state_hue(state)),
                    ))
                    .child(look.muted(format!("{} {count}", tr(tree::state_label(state)))))
            }));
        let removable = panel.removable.get(&id).copied().unwrap_or(0);
        let actions = tree_actions(root, paused, removable)
            .into_iter()
            .map(|action| {
                let (name, label): (_, SharedString) = match action {
                    TreeAction::EditLimits => ("limits", tr("Edit limits").into()),
                    TreeAction::Pause => ("pause", tr("Pause").into()),
                    TreeAction::Resume => ("resume", tr("Resume").into()),
                    TreeAction::Tidy(0) => ("tidy", tr("Clean up worktrees").into()),
                    TreeAction::Tidy(count) => {
                        ("tidy", trf("Clean up worktrees ({})", &[&count]).into())
                    }
                    TreeAction::CancelTree => ("tree-cancel", tr("Cancel task").into()),
                };
                let button = look
                    .button(
                        SharedString::from(format!("task-{name}-{id}")),
                        label,
                        false,
                    )
                    .debug_selector(move || format!("task-{name}-{id}"));
                button.when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| match action {
                        TreeAction::EditLimits => this.open_task_limits(id, cx),
                        TreeAction::Pause => this.act_on_task(id, Act::Pause, cx),
                        TreeAction::Resume => this.act_on_task(id, Act::Resume, cx),
                        // The dialog scans and asks; opening it removes nothing.
                        TreeAction::Tidy(_) => this.open_task_tidy(id, cx),
                        TreeAction::CancelTree => this.ask_cancel_task(id, cx),
                    }))
                })
            })
            .collect::<Vec<_>>();
        let gauges = progress::gauges(tree, &usage)
            .into_iter()
            .enumerate()
            .map(|(index, gauge)| render_gauge(look, index, &gauge));
        div()
            .id("tasks-progress")
            .debug_selector(|| "tasks-progress".into())
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .child(title)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(bar)
                            .child(legend),
                    )
                    .when(!actions.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(look.muted(tr("Whole tree:")))
                                .when(busy, |el| el.child(look.muted(tr("Working\u{2026}"))))
                                .children(actions),
                        )
                    }),
            )
            .child(div().flex().flex_wrap().gap_3().children(gauges))
            .into_any_element()
    }
}

/// The stacked bar of a tree's sub-task states, one segment per entry of
/// `segments`, each as wide as its share.
pub(super) fn state_bar(look: &Look, segments: &[(TaskState, u32)]) -> Div {
    let total: u32 = segments.iter().map(|(_, count)| count).sum();
    div()
        .w_full()
        .h(px(6.))
        .flex()
        .rounded_full()
        .overflow_hidden()
        .bg(rgb(look.theme.active))
        .children(segments.iter().map(|&(state, count)| {
            div()
                .h_full()
                .w(relative(count as f32 / total.max(1) as f32))
                .bg(rgb(look.hue(tree::state_hue(state))))
        }))
}

/// One gauge: its label, `value / limit` and a 4 px meter, yellow once full.
fn render_gauge(look: &Look, index: usize, gauge: &Gauge) -> AnyElement {
    let (label, value) = gauge_text(gauge);
    let share = gauge.limit.map_or(0., |limit| {
        (gauge.value as f32 / limit.max(1) as f32).min(1.)
    });
    let fill = if gauge.full {
        look.hue(YELLOW)
    } else {
        look.theme.primary()
    };
    div()
        .id(("task-gauge", index))
        .debug_selector(move || format!("task-gauge-{index}"))
        .flex_1()
        .min_w(px(140.))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(look.muted(label).truncate())
                .child(look.mono(value).flex_none()),
        )
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(rgb(look.theme.active))
                .child(
                    div()
                        .h_full()
                        .w(relative(share))
                        .rounded_full()
                        .bg(rgb(fill)),
                ),
        )
        .when(gauge.kind == GaugeKind::Budget, |el| {
            el.tooltip(hint(look, tr("Spend the cost scanner has read so far")))
        })
        .into_any_element()
}
