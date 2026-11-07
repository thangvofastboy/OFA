//! The Overview's activity chart: the organization chart with each member
//! drawn as a card in the colour of what they are doing now (working,
//! waiting for you, in review, free...), with a legend that counts each
//! state. It is drawn from the open runs the Overview last read and the
//! daemons' live agents, so a status changes as soon as an agent does.
//!
//! Each card says how long the member has been at their current run, what
//! they spent today and how many runs they got merged this week. A click
//! shows their work (its workspace, or the orchestrator listing the run),
//! and a free member of the active company has Give work, which opens the
//! dispatch dialog filled in from them.
use super::{CompaniesPage, overview::Read, ui};
use crate::{
    company::{self, Activity, Company, Member, MemberActivity},
    config::{Theme, corners},
    i18n::{tr, trf, trk},
};
use chrono::{DateTime, Utc};
use gpui::{prelude::*, *};

/// How far each level of the chart is indented.
const INDENT: f32 = 28.;

/// One member's numbers on their card.
#[derive(Clone, Debug, Default, PartialEq)]
struct Stats {
    /// When the run that sets their state was dispatched.
    since: Option<DateTime<Utc>>,
    /// What their runs spent today.
    spent_usd: Option<f64>,
    /// Runs merged this week.
    merged: usize,
}

/// How long ago `since` was, `now`, in the largest two units.
pub(super) fn ago(since: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = (now - since).num_minutes().max(0);
    let (days, hours) = (minutes / (24 * 60), minutes / 60 % 24);
    match (days, hours) {
        (0, 0) => trf("{}m", &[&minutes]),
        (0, _) => trf("{}h {}m", &[&hours, &(minutes % 60)]),
        _ => trf("{}d {}h", &[&days, &hours]),
    }
}

impl Stats {
    /// The card's line of numbers; nothing for a member with none.
    fn line(&self, now: DateTime<Utc>) -> Option<String> {
        let parts: Vec<String> = [
            self.since
                .map(|since| trf("Started {} ago", &[&ago(since, now)])),
            self.spent_usd
                .filter(|usd| *usd > 0.)
                .map(|usd| trf("${} today", &[&format!("{usd:.2}")])),
            (self.merged > 0).then(|| trf("{} merged this week", &[&self.merged])),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }
}

pub(super) fn label(activity: Activity) -> &'static str {
    match activity {
        Activity::NeedsYou => trk("Needs you"),
        Activity::Working => trk("Working"),
        Activity::Changes => trk("Changes asked"),
        Activity::InReview => trk("In review"),
        Activity::ToMerge => trk("To merge"),
        Activity::Open => trk("Open, idle"),
        Activity::Free => trk("Not busy"),
    }
}

/// A state's colour. Four hues at most: red for what waits on the user,
/// amber for changes asked, green for work under way, the accent for work
/// ready to merge; the rest stay grey, since grey is for what is fine.
pub(super) fn colour(theme: &Theme, activity: Activity) -> u32 {
    match activity {
        Activity::NeedsYou => theme.danger(),
        Activity::Working => theme.ink(theme.palette[2]),
        Activity::Changes => theme.warning(),
        Activity::ToMerge => theme.ink(theme.primary()),
        Activity::InReview => theme.foreground,
        Activity::Open => theme.muted,
        Activity::Free => theme.subtext(),
    }
}

impl CompaniesPage {
    /// What each member is doing, from the runs last read; everyone is free
    /// before the first read lands.
    fn member_activity(&self, company: &Company, cx: &App) -> Vec<MemberActivity> {
        let runs = self
            .last_read()
            .map_or(&[][..], |Read { runs, .. }| runs.as_slice());
        company::activity(company, runs, &company::live_workspaces(cx))
    }

    /// What the Overview last read, when it read anything.
    pub(super) fn last_read(&self) -> Option<&Read> {
        self.today
            .as_ref()
            .and_then(|today| today.read.as_ref())
            .and_then(|read| read.as_ref().ok())
    }

    fn stats(&self, member: &str, line: Option<&MemberActivity>) -> Stats {
        let read = self.last_read();
        Stats {
            since: line
                .filter(|line| line.activity.busy())
                .and_then(|line| line.since),
            spent_usd: read.and_then(|read| {
                read.digest
                    .members
                    .iter()
                    .find(|(id, _)| id == member)
                    .map(|(_, usd)| *usd)
            }),
            merged: read
                .and_then(|read| read.merged.iter().find(|(id, _)| id == member))
                .map_or(0, |(_, count)| *count),
        }
    }

    pub(super) fn activity_chart(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let lines = self.member_activity(company, cx);
        let busy = lines.iter().filter(|line| line.activity.busy()).count();
        let legend = Activity::ALL.iter().filter_map(|activity| {
            let count = lines
                .iter()
                .filter(|line| line.activity == *activity)
                .count();
            (count > 0).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .bg(rgb(colour(theme, *activity))),
                    )
                    .child(format!("{} {count}", tr(label(*activity))))
            })
        });
        let chart = div()
            .debug_selector(|| "companies-activity".into())
            .w_full()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .text_size(rems(12. / 16.))
                            .text_color(rgb(theme.subtext()))
                            .child(tr("Activity")),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(trf("{} of {} busy", &[&busy, &lines.len()])),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .text_size(rems(12. / 16.))
                            .children(legend),
                    ),
            );
        if company.agents.is_empty() {
            return chart.child(
                div()
                    .text_size(rems(12. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Add members on the Team tab to see who is working.")),
            );
        }
        let assignable = company::active(cx).slug == company.slug;
        let now = Utc::now();
        let nodes: Vec<Div> = company::rows(company)
            .into_iter()
            .enumerate()
            .map(|(index, (depth, member))| {
                let line = lines.iter().find(|line| line.member == member.id);
                let node = Node {
                    index,
                    depth,
                    line,
                    stats: self.stats(&member.id, line).line(now),
                    assignable,
                };
                self.activity_node(node, company, member, cx)
            })
            .collect();
        chart.children(nodes)
    }

    /// Shows the work on `branch` once the click is handled, as the main
    /// window cannot be updated while this page's window handles it.
    pub(super) fn show_work(&self, branch: Option<String>, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        cx.defer(move |cx| {
            if !company::show_work(branch.as_deref(), cx) {
                let _ = page.update(cx, |page, cx| {
                    page.error = Some(tr("No ofa window is open").to_owned());
                    cx.notify();
                });
            }
        });
    }

    /// Opens the dispatch dialog for work by `member`, as `show_work` does.
    pub(super) fn give_work(&self, company: String, member: String, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        cx.defer(move |cx| {
            let result = crate::routines::assign(&company, &member, cx);
            let _ = page.update(cx, |page, cx| {
                page.error = result.err().map(|error| error.to_string());
                cx.notify();
            });
        });
    }

    fn activity_node(
        &self,
        node: Node<'_>,
        company: &Company,
        member: &Member,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let Node {
            index,
            depth,
            line,
            stats,
            assignable,
        } = node;
        let activity = line.map_or(Activity::Free, |line| line.activity);
        let branch = line.and_then(|line| line.branch.clone());
        let give = (assignable && activity == Activity::Free).then(|| {
            let (slug, id) = (company.slug.clone(), member.id.clone());
            ui::button(
                theme,
                format!("companies-activity-give-{index}"),
                tr("Give work"),
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.give_work(slug.clone(), id.clone(), cx);
            }))
        });
        let tone = colour(theme, activity);
        let role = company
            .role(&member.role)
            .map_or(member.role.as_str(), |role| role.name.as_str());
        let detail = line.filter(|line| line.runs > 0).map(|line| {
            let runs = trf("{} open run(s)", &[&line.runs]);
            match &line.branch {
                Some(branch) => format!("{branch} \u{b7} {runs}"),
                None => runs,
            }
        });
        div()
            .debug_selector(move || format!("companies-activity-{index}"))
            .pl(px(INDENT * depth.min(6) as f32))
            .flex()
            .items_stretch()
            // A connector from the manager's card down to this one.
            .when(depth > 0, |row| {
                row.child(
                    div()
                        .flex_none()
                        .w(px(14.))
                        .mr(px(-1.))
                        .border_l_1()
                        .border_b_1()
                        .border_color(rgb(theme.active))
                        .rounded_bl(px(corners::scaled(6.)))
                        .mb(px(18.)),
                )
            })
            .child(
                div()
                    .id(("companies-activity-card", index))
                    .debug_selector(move || format!("companies-activity-open-{index}"))
                    .flex_1()
                    .min_w_0()
                    .max_w(px(560.))
                    .cursor_pointer()
                    .hover(|card| card.border_color(rgb(tone)))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_work(branch.clone(), cx)))
                    .px(px(10.))
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.background))
                    .child(div().flex_none().size(px(10.)).rounded_full().bg(rgb(tone)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .truncate()
                                            .child(member.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(theme.subtext()))
                                            .truncate()
                                            .child(role.to_owned()),
                                    ),
                            )
                            .children(detail.into_iter().chain(stats).enumerate().map(
                                |(row, text)| {
                                    div()
                                        .debug_selector(move || {
                                            format!("companies-activity-detail-{index}-{row}")
                                        })
                                        .text_size(rems(11. / 16.))
                                        .text_color(rgb(theme.subtext()))
                                        .truncate()
                                        .child(text)
                                },
                            )),
                    )
                    .children(give)
                    .child(
                        div()
                            .debug_selector(move || format!("companies-activity-state-{index}"))
                            .flex_none()
                            .px(px(8.))
                            .py(px(1.))
                            .rounded_full()
                            .bg(rgb(tone).opacity(0.16))
                            .text_color(rgb(tone))
                            .text_size(rems(11. / 16.))
                            .child(tr(label(activity))),
                    ),
            )
    }
}

/// What one card of the chart shows besides its member.
struct Node<'a> {
    index: usize,
    depth: usize,
    line: Option<&'a MemberActivity>,
    /// The card's line of numbers.
    stats: Option<String>,
    /// Whether Give work is offered: the company is the active one.
    assignable: bool,
}

#[cfg(test)]
mod tests;
