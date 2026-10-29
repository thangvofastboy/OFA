//! The Workflow tab: every run of the company's members on a board, one
//! coloured column per stage (working, waiting for you, idle, changes
//! asked, in review, to merge, done this week), so who does what and how far
//! each piece of work has come shows at a glance. Each card names the
//! member, the branch and how long ago the run started, over a five-step
//! progress bar from dispatch to merge.
//!
//! A click on a card opens its details under the board: the steps it has
//! reached, what it spent, its timeline (read from the ledger on the
//! background executor) and a button to its workspace. Free members of the
//! active company are listed above the board with Give work. The runs come
//! from the same reads as the Overview's.
use super::{
    CompaniesPage,
    activity_chart::{ago, colour, label},
    ui,
};
use crate::{
    company::{self, Activity, Card, Company, Stage, WORKFLOW_STEPS},
    config::{Theme, corners},
    i18n::{tr, trf, trk},
    ledger::{Entry, MAX_ROWS, Query},
};
use chrono::{Local, Utc};
use gpui::{prelude::*, *};
use uuid::Uuid;

/// Cards a column lists before "and N more".
const COLUMN_CARDS: usize = 20;
/// Timeline entries the details list, newest first.
const TIMELINE_SHOWN: usize = 30;
/// A column's width.
const COLUMN_WIDTH: f32 = 220.;

/// The names of the progress bar's steps.
const STEP_NAMES: [&str; WORKFLOW_STEPS] =
    ["Dispatched", "Working", "In review", "Approved", "Merged"];

/// The run whose details show, and its timeline as last read.
#[derive(Default)]
pub(in crate::settings_window) struct Picked {
    run: Option<(Uuid, String)>,
    timeline: Option<Result<Vec<Entry>, String>>,
    /// The read; dropping it cancels it.
    _task: Option<Task<()>>,
}

fn stage_label(stage: Stage) -> &'static str {
    match stage.activity() {
        Some(activity) => label(activity),
        None => trk("Done this week"),
    }
}

fn stage_colour(theme: &Theme, stage: Stage) -> u32 {
    match stage.activity() {
        Some(activity) => colour(theme, activity),
        None => theme.primary(),
    }
}

/// A member's colour, the same on every card of theirs.
fn member_colour(theme: &Theme, member: &str) -> u32 {
    let hash = member.bytes().fold(0usize, |hash, byte| {
        hash.wrapping_mul(31) ^ usize::from(byte)
    });
    theme.ink(theme.palette[1 + hash % 6])
}

/// Up to two initials of `name`.
pub(super) fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

fn avatar(theme: &Theme, member: &str, name: &str, size: f32) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(member_colour(theme, member)))
        .text_color(rgb(theme.background))
        .text_size(px(size * 0.42))
        .font_weight(FontWeight::BOLD)
        .child(initials(name))
}

/// The five-step bar, filled up to `reached` in `tone`.
fn progress(theme: &Theme, reached: usize, tone: u32, height: f32) -> Div {
    div()
        .flex()
        .gap(px(3.))
        .children((0..WORKFLOW_STEPS).map(|step| {
            div()
                .flex_1()
                .h(px(height))
                .rounded_full()
                .bg(if step < reached {
                    rgb(tone)
                } else {
                    rgb(theme.active)
                })
        }))
}

impl CompaniesPage {
    fn cards(&self, company: &Company, cx: &App) -> Vec<Card> {
        let Some(read) = self.last_read() else {
            return Vec::new();
        };
        company::board(
            company,
            &read.runs,
            &read.done,
            &company::live_workspaces(cx),
        )
    }

    /// Shows the details of `card`'s run and reads its timeline, or hides
    /// them when it is the one shown.
    fn pick_run(&mut self, card: &Card, cx: &mut Context<Self>) {
        let key = (card.run.stored.repo, card.run.run.clone());
        if self.workflow.run.as_ref() == Some(&key) {
            self.workflow = Picked::default();
            cx.notify();
            return;
        }
        self.workflow = Picked {
            run: Some(key.clone()),
            ..Picked::default()
        };
        self.read_timeline(cx);
        cx.notify();
    }

    fn read_timeline(&mut self, cx: &mut Context<Self>) {
        let Some((repo, run)) = self.workflow.run.clone() else {
            return;
        };
        let Some(path) = self.ledger.clone() else {
            self.workflow.timeline = Some(Err(
                tr("No activity is recorded on this machine yet.").to_owned()
            ));
            return;
        };
        let query = Query {
            repo: Some(repo),
            run: run.clone(),
            after: None,
            limit: MAX_ROWS,
        };
        let read = cx
            .background_executor()
            .spawn(async move { crate::ledger::read_timeline(&path, &query) });
        self.workflow._task = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.workflow.run.as_ref().map(|(_, shown)| shown) == Some(&run) {
                    this.workflow.timeline = Some(result.map_err(|error| error.to_string()));
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn render_workflow(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let cards = self.cards(company, cx);
        let count = |stage: Stage| cards.iter().filter(|card| card.stage == stage).count();
        let open = cards
            .iter()
            .filter(|card| card.stage != Stage::Done)
            .count();
        let headline = trf(
            "{} in progress \u{b7} {} need you \u{b7} {} done this week",
            &[&open, &count(Stage::NeedsYou), &count(Stage::Done)],
        );
        let reading = self.last_read().is_none();
        let mut page = div()
            .debug_selector(|| "companies-workflow".into())
            .mt(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(rems(15. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(headline),
                    )
                    .child(div().flex_1())
                    .child(self.steps_legend()),
            )
            .child(self.free_members(company, &cards, cx));
        if reading {
            page = page.child(
                div()
                    .text_size(rems(12. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(self.today_problem()),
            );
        }
        let board = div()
            .id("companies-workflow-board")
            .debug_selector(|| "companies-workflow-board".into())
            .w_full()
            .overflow_x_scroll()
            .pb(px(6.))
            .flex()
            .items_start()
            .gap(px(10.))
            .children(
                Stage::ALL
                    .iter()
                    .enumerate()
                    .map(|(column, stage)| self.column(column, *stage, &cards, company, cx)),
            );
        page.child(board)
            .children(self.details(&cards, company, cx))
    }

    /// Why nothing is on the board yet.
    fn today_problem(&self) -> String {
        match self.today.as_ref().and_then(|today| today.read.as_ref()) {
            Some(Err(error)) => error.clone(),
            _ => tr("Reading today's activity\u{2026}").to_owned(),
        }
    }

    /// The progress bar's step names, numbered.
    fn steps_legend(&self) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap(px(10.))
            .text_size(rems(11. / 16.))
            .text_color(rgb(self.theme.subtext()))
            .children(
                STEP_NAMES
                    .iter()
                    .enumerate()
                    .map(|(index, name)| format!("{} {}", index + 1, tr(name))),
            )
    }

    /// The members with nothing on the board's open columns, with Give work
    /// on the active company.
    fn free_members(&self, company: &Company, cards: &[Card], cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let assignable = company::active(cx).slug == company.slug;
        let free: Vec<_> = company
            .agents
            .iter()
            .enumerate()
            .filter(|(_, member)| {
                !cards
                    .iter()
                    .any(|card| card.stage != Stage::Done && card.member() == member.id)
            })
            .collect();
        let tone = colour(theme, Activity::Free);
        div()
            .debug_selector(|| "companies-workflow-free".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(rems(12. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(if free.is_empty() {
                        tr("Everyone has work.").to_owned()
                    } else {
                        trf("{} free:", &[&free.len()])
                    }),
            )
            .children(free.into_iter().map(|(index, member)| {
                let (slug, id) = (company.slug.clone(), member.id.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(3.))
                    .pr(px(if assignable { 3. } else { 10. }))
                    .py(px(3.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.surface))
                    .child(avatar(theme, &member.id, &member.name, 20.))
                    .child(
                        div()
                            .text_size(rems(12. / 16.))
                            .text_color(rgb(tone))
                            .child(member.name.clone()),
                    )
                    .when(assignable, |chip| {
                        chip.child(
                            ui::button(
                                theme,
                                format!("companies-workflow-give-{index}"),
                                tr("Give work"),
                                true,
                            )
                            .rounded_full()
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.give_work(slug.clone(), id.clone(), cx);
                                },
                            )),
                        )
                    })
            }))
    }

    fn column(
        &self,
        column: usize,
        stage: Stage,
        cards: &[Card],
        company: &Company,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let tone = stage_colour(theme, stage);
        let theirs: Vec<(usize, &Card)> = cards
            .iter()
            .enumerate()
            .filter(|(_, card)| card.stage == stage)
            .collect();
        let more = theirs.len().saturating_sub(COLUMN_CARDS);
        div()
            .debug_selector(move || format!("companies-workflow-column-{column}"))
            .flex_none()
            .w(px(COLUMN_WIDTH))
            .min_h(px(120.))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(corners::CONTROL))
            .bg(rgb(tone).opacity(0.07))
            .border_t_2()
            .border_color(rgb(tone))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().size(px(8.)).rounded_full().bg(rgb(tone)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(rems(12. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(stage_label(stage))),
                    )
                    .child(
                        div()
                            .px(px(7.))
                            .rounded_full()
                            .bg(rgb(tone).opacity(0.18))
                            .text_color(rgb(tone))
                            .text_size(rems(11. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(theirs.len().to_string()),
                    ),
            )
            .when(theirs.is_empty(), |column| {
                column.child(
                    div()
                        .py(px(10.))
                        .text_size(rems(11. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child("\u{2014}"),
                )
            })
            .children(
                theirs
                    .into_iter()
                    .take(COLUMN_CARDS)
                    .map(|(index, card)| self.run_card(index, card, company, cx)),
            )
            .when(more > 0, |column| {
                column.child(
                    div()
                        .text_size(rems(11. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(trf("and {} more", &[&more])),
                )
            })
    }

    fn run_card(
        &self,
        index: usize,
        card: &Card,
        company: &Company,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let tone = stage_colour(theme, card.stage);
        let member = card.member();
        let name = company
            .member(member)
            .map_or(member, |member| member.name.as_str());
        let picked =
            self.workflow.run.as_ref() == Some(&(card.run.stored.repo, card.run.run.clone()));
        let branch = card
            .run
            .stored
            .meta
            .branch
            .clone()
            .unwrap_or_else(|| card.run.run.clone());
        let started = card
            .run
            .started
            .map(|since| trf("{} ago", &[&ago(since, Utc::now())]));
        let clicked = card.clone();
        div()
            .id(("companies-workflow-card", index))
            .debug_selector(move || format!("companies-workflow-card-{index}"))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(corners::CONTROL))
            .border_1()
            .border_l_4()
            .border_color(if picked { rgb(tone) } else { rgb(theme.active) })
            .bg(rgb(theme.background))
            .cursor_pointer()
            .hover(|card| card.border_color(rgb(tone)))
            .on_click(cx.listener(move |this, _, _, cx| this.pick_run(&clicked, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(avatar(theme, member, name, 22.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(rems(12. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.to_owned()),
                    )
                    .children(started.map(|started| {
                        div()
                            .flex_none()
                            .text_size(rems(10. / 16.))
                            .text_color(rgb(theme.subtext()))
                            .child(started)
                    })),
            )
            .child(
                div()
                    .truncate()
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(branch),
            )
            .child(progress(theme, card.stage.reached(), tone, 4.))
    }

    /// The picked run's details, while it is still on the board.
    fn details(&self, cards: &[Card], company: &Company, cx: &mut Context<Self>) -> Option<Div> {
        let theme = &self.theme;
        let (repo, run) = self.workflow.run.as_ref()?;
        let card = cards
            .iter()
            .find(|card| card.run.stored.repo == *repo && card.run.run == *run)?;
        let tone = stage_colour(theme, card.stage);
        let member = company.member(card.member());
        let name = member.map_or(card.member(), |member| member.name.as_str());
        let role = member
            .and_then(|member| company.role(&member.role))
            .map(|role| role.name.clone());
        let spent = self.last_read().and_then(|read| {
            read.digest
                .members
                .iter()
                .find(|(id, _)| id == card.member())
                .map(|(_, usd)| *usd)
        });
        let mut facts = vec![tr(stage_label(card.stage)).to_owned()];
        facts.extend(
            card.run
                .started
                .map(|since| trf("Started {} ago", &[&ago(since, Utc::now())])),
        );
        facts.extend(spent.map(|usd| trf("${} spent today", &[&format!("{usd:.2}")])));
        let branch = card.run.stored.meta.branch.clone();
        let open_branch = branch.clone();
        Some(
            div()
                .debug_selector(|| "companies-workflow-details".into())
                .p(px(14.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .rounded(px(corners::CONTROL))
                .border_1()
                .border_color(rgb(tone))
                .bg(rgb(theme.surface))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(avatar(theme, card.member(), name, 34.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(
                                    match &role {
                                        Some(role) => format!("{name} \u{b7} {role}"),
                                        None => name.to_owned(),
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(rems(12. / 16.))
                                        .text_color(rgb(theme.subtext()))
                                        .truncate()
                                        .child(branch.unwrap_or_else(|| run.clone())),
                                ),
                        )
                        .child(
                            ui::button(
                                theme,
                                "companies-workflow-open",
                                tr("Open workspace"),
                                true,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.show_work(open_branch.clone(), cx),
                            )),
                        )
                        .child(
                            ui::button(theme, "companies-workflow-close", tr("Close"), true)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workflow = Picked::default();
                                    cx.notify();
                                })),
                        ),
                )
                .child(self.stepper(card.stage, tone))
                .child(
                    div()
                        .text_size(rems(12. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(facts.join(" \u{b7} ")),
                )
                .child(self.timeline()),
        )
    }

    /// The steps from dispatch to merge, those reached in `tone`.
    fn stepper(&self, stage: Stage, tone: u32) -> Div {
        let theme = &self.theme;
        let reached = stage.reached();
        div()
            .debug_selector(|| "companies-workflow-steps".into())
            .flex()
            .items_start()
            .children(STEP_NAMES.iter().enumerate().map(|(step, name)| {
                let done = step < reached;
                let current = step + 1 == reached;
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .child(div().flex_1().h(px(2.)).bg(if step == 0 {
                                rgba(0)
                            } else if done {
                                rgb(tone)
                            } else {
                                rgb(theme.active)
                            }))
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(if current { 18. } else { 14. }))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_2()
                                    .border_color(if done { rgb(tone) } else { rgb(theme.active) })
                                    .bg(if done {
                                        rgb(tone)
                                    } else {
                                        rgb(theme.background)
                                    })
                                    .text_color(rgb(theme.background))
                                    .text_size(px(9.))
                                    .child(if done { "\u{2713}" } else { "" }),
                            )
                            .child(div().flex_1().h(px(2.)).bg(if step + 1 == WORKFLOW_STEPS {
                                rgba(0)
                            } else if step + 1 < reached {
                                rgb(tone)
                            } else {
                                rgb(theme.active)
                            })),
                    )
                    .child(
                        div()
                            .text_size(rems(11. / 16.))
                            .text_color(if done {
                                rgb(theme.foreground)
                            } else {
                                rgb(theme.subtext())
                            })
                            .when(current, |text| text.font_weight(FontWeight::SEMIBOLD))
                            .child(tr(name)),
                    )
            }))
    }

    /// The picked run's timeline, newest first.
    fn timeline(&self) -> Div {
        let theme = &self.theme;
        let list = div()
            .debug_selector(|| "companies-workflow-timeline".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(rems(11. / 16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Timeline").to_uppercase()),
            );
        let entries = match &self.workflow.timeline {
            None => {
                return list.child(
                    div()
                        .text_size(rems(12. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(tr("Reading the timeline\u{2026}")),
                );
            }
            Some(Err(error)) => {
                return list.child(
                    div()
                        .text_size(rems(12. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(error.clone()),
                );
            }
            Some(Ok(entries)) => entries,
        };
        let today = Local::now().date_naive();
        list.children(entries.iter().rev().take(TIMELINE_SHOWN).map(|entry| {
            let at = entry.at.with_timezone(&Local);
            let when = if at.date_naive() == today {
                at.format("%H:%M").to_string()
            } else {
                at.format("%d/%m %H:%M").to_string()
            };
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(rems(12. / 16.))
                .child(
                    div()
                        .flex_none()
                        .w(px(76.))
                        .text_color(rgb(theme.subtext()))
                        .child(when),
                )
                .child(
                    div()
                        .flex_none()
                        .size(px(7.))
                        .rounded_full()
                        .bg(rgb(theme.primary())),
                )
                .child(div().flex_none().child(entry.kind.label()))
                .children(entry.summary().map(|summary| {
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(theme.subtext()))
                        .child(summary)
                }))
        }))
        .when(entries.is_empty(), |list| {
            list.child(
                div()
                    .text_size(rems(12. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Nothing recorded yet")),
            )
        })
    }
}

#[cfg(test)]
mod tests;
