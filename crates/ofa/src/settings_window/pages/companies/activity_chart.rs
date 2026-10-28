//! The Overview's activity chart: the organization chart with each member
//! drawn as a card in the colour of what they are doing now (working,
//! waiting for you, in review, free...), with a legend that counts each
//! state. It is drawn from the open runs the Overview last read and the
//! daemons' live agents, so a status changes as soon as an agent does.
use super::{CompaniesPage, overview::Read};
use crate::{
    company::{self, Activity, Company, Member, MemberActivity},
    config::{Theme, corners},
    i18n::{tr, trf, trk},
};
use gpui::{prelude::*, *};

/// How far each level of the chart is indented.
const INDENT: f32 = 28.;

fn label(activity: Activity) -> &'static str {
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

fn colour(theme: &Theme, activity: Activity) -> u32 {
    match activity {
        Activity::NeedsYou => theme.ink(0xd96b6b),
        Activity::Working => theme.ink(theme.palette[2]),
        Activity::Changes => theme.ink(theme.palette[5]),
        Activity::InReview => theme.ink(theme.palette[4]),
        Activity::ToMerge => theme.ink(theme.palette[6]),
        Activity::Open => theme.ink(theme.palette[3]),
        Activity::Free => theme.subtext(),
    }
}

impl CompaniesPage {
    /// What each member is doing, from the runs last read; everyone is free
    /// before the first read lands.
    fn member_activity(&self, company: &Company, cx: &App) -> Vec<MemberActivity> {
        let runs = self
            .today
            .as_ref()
            .and_then(|today| today.read.as_ref())
            .and_then(|read| read.as_ref().ok())
            .map_or(&[][..], |Read { runs, .. }| runs.as_slice());
        let workspaces = crate::autopilot::window_facts(cx).workspaces;
        company::activity(company, runs, &workspaces)
    }

    pub(super) fn activity_chart(&self, company: &Company, cx: &App) -> Div {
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
            .rounded(px(corners::CONTROL))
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
                            .text_size(rems(11. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.subtext()))
                            .child(tr("Activity").to_uppercase()),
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
        chart.children(company::rows(company).into_iter().enumerate().map(
            |(index, (depth, member))| {
                let line = lines.iter().find(|line| line.member == member.id);
                self.activity_node(index, depth, company, member, line)
            },
        ))
    }

    fn activity_node(
        &self,
        index: usize,
        depth: usize,
        company: &Company,
        member: &Member,
        line: Option<&MemberActivity>,
    ) -> Div {
        let theme = &self.theme;
        let activity = line.map_or(Activity::Free, |line| line.activity);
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
                        .rounded_bl(px(6.))
                        .mb(px(18.)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(520.))
                    .px(px(10.))
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(corners::CONTROL))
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
                            .children(detail.map(|detail| {
                                div()
                                    .text_size(rems(11. / 16.))
                                    .text_color(rgb(theme.subtext()))
                                    .truncate()
                                    .child(detail)
                            })),
                    )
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
