//! The Board tab: the repository's issues, pull requests, and agent runs laid
//! out as a board, one column per stage of the work, in the order super-board
//! and similar boards use:
//!
//! - **Backlog**: open issues nobody has marked ready.
//! - **Ready**: open, unblocked issues with a ready label (the company's
//!   autopilot `ready_labels`), waiting for an agent.
//! - **Building**: an agent is working on it, or the tracker says it is in
//!   progress.
//! - **Attention**: its agent needs input or its run failed.
//! - **Review**: its agent finished, or it is an open pull request.
//! - **Done**: closed or merged.
//!
//! Every card is derived from what the other tabs already read, so the board
//! never disagrees with them and needs no storage of its own. It shows; it
//! does not move cards, so dispatching and approving stay in the existing
//! dialogs and the policy gate. The derivation is pure and tested apart from
//! the window.

use super::{
    OrchestratorView,
    list::source_mark,
    look::{BLUE, CYAN, GREEN, MAGENTA, RED, YELLOW, agent_icon},
    rows::{Filters, RunRow, Runs, Sort, Status, matches},
};
use crate::{
    config::corners,
    i18n::{tr, trk},
    orchestrator::Item,
};
use gpui::{prelude::*, *};

/// The most cards one column keeps; the newest first.
const MAX_CARDS: usize = 200;
/// Finished work is only context, so its column is shorter.
const MAX_DONE: usize = 25;
const LANE_WIDTH: f32 = 272.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Lane {
    Backlog,
    Ready,
    Building,
    Attention,
    Review,
    Done,
}

impl Lane {
    /// Left to right.
    pub(crate) const ALL: [Self; 6] = [
        Self::Backlog,
        Self::Ready,
        Self::Building,
        Self::Attention,
        Self::Review,
        Self::Done,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Backlog => trk("BACKLOG"),
            Self::Ready => trk("READY"),
            Self::Building => trk("BUILDING"),
            Self::Attention => trk("NEEDS YOU"),
            Self::Review => trk("REVIEW"),
            Self::Done => trk("DONE"),
        }
    }

    fn hue(self) -> usize {
        match self {
            Self::Backlog => MAGENTA,
            Self::Ready => CYAN,
            Self::Building => BLUE,
            Self::Attention => RED,
            Self::Review => YELLOW,
            Self::Done => GREEN,
        }
    }
}

/// One card: an item, with its newest run when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) item: usize,
    pub(crate) run: Option<RunRow>,
}

fn finished(item: &Item) -> bool {
    matches!(item.state.as_str(), "closed" | "tombstone" | "merged")
}

/// Whether the tracker or a label says `item` may be picked up.
fn ready(item: &Item, labels: &[String]) -> bool {
    item.blocked_by.is_empty()
        && item.state != "blocked"
        && item
            .labels
            .iter()
            .any(|label| labels.iter().any(|ready| ready.eq_ignore_ascii_case(label)))
}

/// The column of `item`, given its newest run's status.
pub(crate) fn lane_of(item: &Item, run: Option<Status>, labels: &[String]) -> Lane {
    if finished(item) {
        return Lane::Done;
    }
    match run {
        Some(Status::Working | Status::Starting) => return Lane::Building,
        Some(Status::NeedsInput | Status::Failed) => return Lane::Attention,
        Some(Status::Idle | Status::Done) => return Lane::Review,
        Some(Status::Stopped) | None => {}
    }
    if item.pull_request.is_some() {
        Lane::Review
    } else if item.state == "in_progress" {
        Lane::Building
    } else if ready(item, labels) {
        Lane::Ready
    } else {
        Lane::Backlog
    }
}

/// The board: one list of cards per [`Lane::ALL`] entry, each newest first
/// by `sort`. `labels` are the labels that mean ready.
pub(crate) fn board(
    items: &[Item],
    runs: &Runs<'_>,
    query: &str,
    filters: Filters,
    labels: &[String],
    sort: Sort,
) -> Vec<Vec<Card>> {
    let latest = runs.latest();
    let mut lanes: Vec<Vec<Card>> = vec![Vec::new(); Lane::ALL.len()];
    for (index, item) in items.iter().enumerate() {
        if !matches(item, query)
            || filters
                .provider
                .is_some_and(|provider| item.key.source.provider != provider)
        {
            continue;
        }
        let run = latest.get(item.key.canonical().as_str()).copied();
        let lane = lane_of(item, run.map(|row| row.status), labels);
        let at = Lane::ALL
            .iter()
            .position(|other| *other == lane)
            .unwrap_or(0);
        lanes[at].push(Card { item: index, run });
    }
    for (at, cards) in lanes.iter_mut().enumerate() {
        cards.sort_by(|left, right| sort.compare(&items[left.item], &items[right.item]));
        let limit = if Lane::ALL[at] == Lane::Done {
            MAX_DONE
        } else {
            MAX_CARDS
        };
        cards.truncate(limit);
    }
    lanes
}

impl OrchestratorView {
    pub(super) fn render_board(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let total: usize = self.board.iter().map(Vec::len).sum();
        if total == 0 {
            return self.render_empty(cx).into_any_element();
        }
        div()
            .id("orchestrator-board")
            .debug_selector(|| "orchestrator-board".into())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .gap_3()
            .px_4()
            .py_2()
            .overflow_x_scroll()
            .children(Lane::ALL.into_iter().enumerate().map(|(at, lane)| {
                let cards = self.board.get(at).map_or(&[][..], Vec::as_slice);
                div()
                    .id(("orchestrator-lane", at))
                    .flex_none()
                    .w(px(LANE_WIDTH))
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(look.tiny())
                            .text_color(rgb(theme.muted))
                            .child(look.dot(look.hue(lane.hue()), 7.))
                            .child(tr(lane.label()))
                            .child(
                                div()
                                    .px(px(5.))
                                    .rounded_full()
                                    .bg(rgb(theme.active))
                                    .child(cards.len().to_string()),
                            ),
                    )
                    .child(
                        div()
                            .id(("orchestrator-lane-cards", at))
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .overflow_y_scroll()
                            .children(
                                cards
                                    .iter()
                                    .enumerate()
                                    .map(|(n, card)| self.render_card(at * 1000 + n, card, cx)),
                            ),
                    )
            }))
            .into_any_element()
    }

    fn render_card(&self, id: usize, card: &Card, cx: &mut Context<Self>) -> Stateful<Div> {
        let look = &self.look;
        let theme = &look.theme;
        let item = &self.snapshot.items[card.item];
        let key = item.key.canonical();
        let selected = self.selected.as_deref() == Some(key.as_str());
        let hover = theme.active;
        div()
            .id(("orchestrator-card", id))
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded(px(corners::control()))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(if selected {
                theme.primary()
            } else {
                theme.active
            }))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.selected = Some(key.clone());
                    if event.click_count == 2 {
                        this.open_detail(key.clone(), cx);
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(source_mark(look, item.key.source.provider))
                    .child(
                        look.mono(item.identifier.clone())
                            .flex_none()
                            .text_color(rgb(theme.muted)),
                    )
                    .when_some(item.priority, |el, priority| {
                        el.child(look.badge(format!("P{priority}"), look.priority_hue(priority)))
                    })
                    .when(!item.blocked_by.is_empty(), |el| {
                        el.child(look.icon("icons/lock.svg", 11., look.hue(YELLOW)))
                    })
                    .child(div().flex_1())
                    .when_some(card.run, |el, run| {
                        let agent = &self.snapshot.runs[run.run].agent;
                        el.child(look.icon(agent_icon(agent), 13., theme.foreground))
                            .child(look.dot(look.status_hue(run.status), 7.))
                    }),
            )
            .child(div().text_size(look.size()).child(item.title.clone()))
            .when(!item.labels.is_empty(), |el| {
                el.child(
                    div().flex().flex_wrap().gap_1().children(
                        item.labels
                            .iter()
                            .take(3)
                            .map(|label| look.chip(label.clone())),
                    ),
                )
            })
            .when_some(card.run, |el, run| {
                let found = &self.snapshot.runs[run.run];
                let detail = match &found.model {
                    Some(model) => format!("{} \u{00b7} {model}", found.agent),
                    None => found.agent.clone(),
                };
                el.child(
                    div()
                        .text_size(look.tiny())
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{} \u{00b7} {detail}", tr(run.status.label()))),
                )
            })
    }
}
