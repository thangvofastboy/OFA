//! The Tasks tab's wide layout: the root strip and the shown tree's header
//! on top, then two columns, the pinned approval cards, the filter and the
//! tree rows on the left and the selected task's detail on the right. The
//! columns wrap in a narrow group so the detail drops below the tree.

use super::super::super::{
    Event, Look, OrchestratorView,
    look::{BLUE, RED},
};
use super::super::{
    actions::{TaskAction, task_actions},
    progress,
    tree::{self, Filter, Tree},
};
use super::header::hint;
use crate::config::corners;
use crate::i18n::{tr, trf};
use crate::ledger::{Task, TaskState};
use chrono::{DateTime, Utc};
use gpui::{prelude::*, *};

/// The width of a row's time bar.
const BAR: f32 = 110.;
/// The narrowest a row's time bar is drawn, so a short task still shows.
const MIN_BAR: f32 = 2.;

/// The index in `trees` of the tree to show: the picked root's, else the
/// strip's first.
pub(super) fn shown_tree(trees: &[Tree], root: Option<i64>) -> Option<usize> {
    root.and_then(|id| {
        trees.iter().position(|tree| {
            tree.tasks
                .iter()
                .any(|task| task.id == id && task.parent_id.is_none())
        })
    })
    .or_else(|| tree::strip(trees).first().copied())
}

/// A row's time bar: a track `BAR` wide with the task's run on it.
fn time_bar(look: &Look, hue: u32, bar: Option<(f32, f32)>) -> Div {
    div()
        .flex_none()
        .w(px(BAR))
        .h(px(6.))
        .relative()
        .rounded_full()
        .bg(rgb(look.theme.active))
        .children(bar.map(|(left, width)| {
            let width = (width * BAR).max(MIN_BAR);
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(px((left * BAR).min(BAR - width)))
                .w(px(width))
                .rounded_full()
                .bg(rgb(hue))
        }))
}

impl OrchestratorView {
    pub(super) fn render_tasks_wide(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let panel = &self.tasks;
        let picked = shown_tree(&panel.loaded.trees, panel.root);
        let shown = picked.and_then(|index| {
            let tree = panel.loaded.trees.get(index)?;
            let root = tree.tasks.iter().find(|task| task.parent_id.is_none())?;
            Some((index, tree, root))
        });
        let strip = self.render_task_strip(picked, cx);
        let outcome = self.render_task_outcome(cx);
        let header = shown.map(|(_, tree, root)| self.render_tree_header(tree, root, cx));
        let approvals = self.render_task_approvals(cx);
        let body = match shown {
            Some((index, tree, _)) => self.render_tree_body(index, tree, true, approvals, cx),
            None if panel.loading => look.muted(tr("Reading tasks\u{2026}")).into_any_element(),
            None => look
                .muted(tr(
                    "No tasks yet. Start one with New task, or `ofa task start` in a terminal.",
                ))
                .into_any_element(),
        };
        div()
            .id("tasks")
            .debug_selector(|| "tasks-wide".into())
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .overflow_y_scroll()
            .child(strip)
            .children(outcome)
            .children(header)
            .child(body)
            .into_any_element()
    }

    /// Tree `index`'s filter and the rows it keeps, with `above` pinned over
    /// them, and the selected task's detail. With `columns` the detail sits
    /// beside the rows, the two wrapping in a narrow group so it drops below
    /// instead of clipping; without, it is always below them.
    pub(super) fn render_tree_body(
        &self,
        index: usize,
        tree: &Tree,
        columns: bool,
        above: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let panel = &self.tasks;
        let filters = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(look.muted(tr("Filter:")))
            .children(Filter::ALL.iter().enumerate().map(|(index, &filter)| {
                look.toggle(
                    ("tasks-filter", index),
                    tr(filter.label()),
                    panel.filter == filter,
                )
                .debug_selector(move || format!("tasks-filter-{index}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tasks.filter = filter;
                    cx.notify();
                }))
            }));
        let rows = self.render_wide_rows(index, tree, cx);
        let detail = match panel.selected.and_then(|id| panel.task(id)) {
            Some(task) => self.render_task_detail(task, cx),
            None => look
                .muted(tr("Pick a task to see its details"))
                .debug_selector(|| "task-detail-empty".into())
                .p_3()
                .into_any_element(),
        };
        let list = div()
            .flex()
            .flex_col()
            .gap_2()
            .children(above)
            .child(filters)
            .child(rows);
        if !columns {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(list)
                .child(detail)
                .into_any_element();
        }
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .child(list.flex_1().min_w(px(480.)))
            .child(div().w(px(400.)).max_w_full().flex_none().child(detail))
            .into_any_element()
    }

    /// The rows of tree `index` of the read that the filter keeps.
    fn render_wide_rows(&self, index: usize, tree: &Tree, cx: &mut Context<Self>) -> AnyElement {
        let panel = &self.tasks;
        let now = Utc::now();
        let span = tree
            .tasks
            .iter()
            .find(|task| task.parent_id.is_none())
            .map(|root| progress::span(root, now));
        let kept = tree::kept(&tree.tasks, panel.filter);
        let rows: Vec<AnyElement> = panel
            .rows
            .iter()
            .filter(|row| row.tree == index)
            .filter_map(|row| {
                let task = tree.tasks.get(row.index)?;
                kept.contains(&task.id)
                    .then(|| self.render_wide_row(task, row.depth, span, now, cx))
            })
            .collect();
        div()
            .id("tasks-tree")
            .debug_selector(|| "tasks-tree".into())
            .flex()
            .flex_col()
            .children(rows)
            .into_any_element()
    }

    fn render_wide_row(
        &self,
        task: &Task,
        depth: usize,
        span: Option<(DateTime<Utc>, DateTime<Utc>)>,
        now: DateTime<Utc>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let panel = &self.tasks;
        let id = task.id;
        let selected = panel.selected == Some(id);
        let end = if task.state.is_terminal() {
            task.updated_at
        } else {
            now
        };
        let elapsed = task
            .started_at
            .map(|start| tree::elapsed(start, end))
            .unwrap_or_default();
        let gone = depth == 0 && self.supervisor_gone(task);
        let ended = matches!(task.state, TaskState::Cancelled | TaskState::Denied);
        let hue = look.hue(tree::state_hue(task.state));
        let live = self.task_agent(task);
        let review = self.task_review(task);
        let busy = panel.busy.contains(&id);
        let row_actions: Vec<AnyElement> = if selected || panel.hovered == Some(id) {
            task_actions(task, &self.task_facts(task))
                .into_iter()
                .filter_map(|action| match action {
                    TaskAction::OpenPane => live.clone().map(|(endpoint, pane_id)| {
                        look.icon_button(("task-hover-open", id as u64), "icons/terminal.svg")
                            .debug_selector(move || format!("task-hover-open-{id}"))
                            .tooltip(hint(look, tr("Open pane")))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(Event::OpenRun {
                                    endpoint,
                                    pane_id: pane_id.clone(),
                                });
                            }))
                            .into_any_element()
                    }),
                    TaskAction::Review => review.clone().map(|review| {
                        look.icon_button(("task-hover-review", id as u64), "icons/diff-unified.svg")
                            .debug_selector(move || format!("task-hover-review-{id}"))
                            .tooltip(hint(look, tr("Review changes")))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(Event::OpenTaskReview(Box::new(review.clone())));
                            }))
                            .into_any_element()
                    }),
                    // Picks the row, whose detail holds the field, and puts
                    // the keyboard in it.
                    TaskAction::Message => Some(
                        look.icon_button(("task-hover-message", id as u64), "icons/note.svg")
                            .debug_selector(move || format!("task-hover-message-{id}"))
                            .tooltip(hint(look, tr("Message to agent\u{2026}")))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.set_selected(Some(id), cx);
                                if let Some(input) = &this.tasks.message {
                                    window.focus(&input.read(cx).focus.clone(), cx);
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    TaskAction::Retry => Some(
                        look.icon_button(("task-hover-retry", id as u64), "icons/refresh.svg")
                            .debug_selector(move || format!("task-hover-retry-{id}"))
                            .tooltip(hint(look, tr("Retry")))
                            .when(!busy, |el| {
                                el.on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.retry_task(id, cx);
                                }))
                            })
                            .into_any_element(),
                    ),
                    // Approving, denying and cancelling are never row
                    // actions.
                    TaskAction::Approve | TaskAction::Deny | TaskAction::Cancel => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        let after = task
            .after_id
            .filter(|_| task.state == TaskState::Queued)
            .map(|after| look.badge(trf("After #{}", &[&after]), BLUE));
        div()
            .id(("task-row", id as u64))
            .debug_selector(move || format!("task-row-{id}"))
            .flex()
            .items_center()
            .gap_2()
            .py_1()
            .pr_2()
            .pl(px(8. + 16. * depth.min(8) as f32))
            .rounded(px(corners::small()))
            .cursor_pointer()
            .when(selected, |el| el.bg(rgb(theme.active)))
            .hover(|style| style.bg(rgb(theme.surface)))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.tasks.hovered = Some(id);
                } else if this.tasks.hovered == Some(id) {
                    this.tasks.hovered = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.select_task(id, cx)))
            .child(
                div()
                    .id(("task-state", id as u64))
                    .flex_none()
                    .child(look.icon(tree::state_icon(task.state), 13., hue))
                    .tooltip(hint(look, tr(tree::state_label(task.state)))),
            )
            .when(gone, |el| el.child(look.badge(tr("Supervisor gone"), RED)))
            .child(look.mono(format!("#{id}")).text_color(rgb(theme.muted)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(ended, |el| el.text_color(rgb(theme.muted)))
                    .child(tree::plain(&task.title, 200)),
            )
            .children(task.role.clone().map(|role| look.chip(role)))
            .child(look.chip(tree::agent(task)))
            .children(after)
            .children(row_actions)
            .child(time_bar(
                look,
                hue,
                span.and_then(|span| progress::time_bar(task, span, now)),
            ))
            .child(
                look.mono(elapsed)
                    .w(px(38.))
                    .flex_none()
                    .text_right()
                    .text_size(look.tiny()),
            )
            .into_any_element()
    }
}
