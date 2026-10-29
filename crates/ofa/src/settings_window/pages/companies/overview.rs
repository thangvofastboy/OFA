//! The Overview tab: where the company stands, at a glance, as cards. It
//! shows in the app what `ofa autopilot status`, `ofa budget`, `ofa digest`
//! and `ofa org` print: the autopilot's mode and waiting approvals (with
//! the queue and the emergency stop a click away), the period's spend
//! against the budgets, today's activity, and the team and repositories.
//! Today's digest and the members' open runs are read from the ledger on
//! the background executor, again every half minute while the tab shows,
//! or at once on Refresh; the activity chart (`activity_chart`) matches
//! the runs to what the daemons' agents are doing as it draws.
use super::{CompaniesPage, tabs::Tab, ui};
use crate::{
    company::{self, BudgetPeriod, BudgetState, Company},
    config::corners,
    digest::Digest,
    i18n::{tr, trf},
};
use chrono::{Datelike, Local, Utc};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// Members and repositories a card lists before "and N more".
const LISTED: usize = 5;

/// How often the shown tab reads the ledger again.
const REFRESH: Duration = Duration::from_secs(30);
/// Runs untouched for longer than this are not counted as open work.
const OPEN_FOR: chrono::Duration = chrono::Duration::days(7);

/// What the ledger said for one company.
pub(super) struct Read {
    pub(super) digest: Digest,
    pub(super) runs: Vec<crate::ledger::OpenRun>,
    /// Runs each member got merged this week, by member id.
    pub(super) merged: Vec<(String, usize)>,
    /// The runs merged this week, newest first, for the workflow board.
    pub(super) done: Vec<crate::ledger::OpenRun>,
}

/// The start of this week, Monday at midnight local time, in UTC; a week
/// ago where that midnight does not exist.
fn week_start() -> chrono::DateTime<Utc> {
    let now = Local::now();
    let monday =
        now.date_naive() - chrono::Duration::days(i64::from(now.weekday().num_days_from_monday()));
    monday
        .and_hms_opt(0, 0, 0)
        .and_then(|midnight| midnight.and_local_timezone(Local).earliest())
        .map_or_else(
            || Utc::now() - chrono::Duration::days(7),
            |start| start.with_timezone(&Utc),
        )
}

/// Today's digest and the open runs for one company, as last read.
pub(in crate::settings_window) struct Today {
    slug: String,
    /// A read is with the background executor.
    reading: bool,
    /// The read and the redraw after it; dropping it cancels both.
    _task: Option<Task<()>>,
    /// When the last read started, so the tab reads again when it is old.
    read_at: Instant,
    /// What the ledger said, or why it could not, as display text.
    pub(super) read: Option<Result<Read, String>>,
}

impl CompaniesPage {
    /// Reads `company`'s digest unless it is read or being read.
    pub(super) fn want_today(&mut self, company: &Company, refresh: bool, cx: &mut Context<Self>) {
        let current = self
            .today
            .as_ref()
            .filter(|today| today.slug == company.slug);
        let stale = current.is_none_or(|today| {
            !today.reading && today.read_at.elapsed() >= REFRESH && self.ledger.is_some()
        });
        if current.is_some_and(|today| today.reading) || (!stale && !refresh) {
            return;
        }
        let Some(path) = self.ledger.clone() else {
            self.today = Some(Today {
                slug: company.slug.clone(),
                reading: false,
                _task: None,
                read_at: Instant::now(),
                read: Some(Err(
                    tr("No activity is recorded on this machine yet.").to_owned()
                )),
            });
            return;
        };
        let (slug, name) = (company.slug.clone(), company.display_name().to_owned());
        let day = Local::now().date_naive();
        let read_slug = slug.clone();
        let (since, week) = (Utc::now() - OPEN_FOR, week_start());
        let read = cx.background_executor().spawn(async move {
            let digest = Digest::read(&path, &read_slug, &name, day)?;
            let runs = crate::ledger::read_company_open_runs(&path, &read_slug, since)?;
            let merged = crate::ledger::read_company_merged_counts(&path, &read_slug, week)?;
            let done = crate::ledger::read_company_merged_runs(&path, &read_slug, week)?;
            Ok::<_, crate::ledger::Error>(Read {
                digest,
                runs,
                merged,
                done,
            })
        });
        let timer = cx.background_executor().clone();
        let reading = cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(today) = this.today.as_mut().filter(|today| today.slug == slug) {
                    today.read = Some(result.map_err(|error| error.to_string()));
                    today.reading = false;
                    cx.notify();
                }
            });
            // A redraw once the read is old, which reads again if the tab
            // still shows; a page no longer drawn reads nothing.
            timer.timer(REFRESH).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        });
        self.today = Some(Today {
            slug: company.slug.clone(),
            reading: true,
            _task: Some(reading),
            read_at: Instant::now(),
            read: self
                .today
                .take()
                .filter(|today| today.slug == company.slug)
                .and_then(|today| today.read),
        });
    }

    /// Shows `company` as if the ledger had said this, as tests never read
    /// the user's ledger.
    #[cfg(test)]
    pub(in crate::settings_window) fn show_ledger(
        &mut self,
        company: &Company,
        runs: Vec<crate::ledger::OpenRun>,
        members: Vec<(String, f64)>,
        merged: Vec<(String, usize)>,
        done: Vec<crate::ledger::OpenRun>,
    ) {
        let digest = Digest {
            slug: company.slug.clone(),
            name: company.display_name().to_owned(),
            day: Local::now().date_naive(),
            spend_usd: members.iter().map(|(_, usd)| usd).sum(),
            members,
            activity: Vec::new(),
            waiting: 0,
        };
        self.today = Some(Today {
            slug: company.slug.clone(),
            reading: false,
            _task: None,
            read_at: Instant::now(),
            read: Some(Ok(Read {
                digest,
                runs,
                merged,
                done,
            })),
        });
    }

    /// The error the page shows, if any.
    #[cfg(test)]
    pub(in crate::settings_window) fn shown_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn card(&self, id: &'static str, title: String) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(move || id.into())
            .flex_1()
            .min_w(px(240.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(corners::CONTROL))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .child(
                div()
                    .text_size(rems(11. / 16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme.subtext()))
                    .child(title.to_uppercase()),
            )
    }

    fn big(&self, text: String) -> Div {
        div()
            .text_size(rems(20. / 16.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    }

    fn small(&self, text: String) -> Div {
        div()
            .text_size(rems(12. / 16.))
            .text_color(rgb(self.theme.subtext()))
            .child(text)
    }

    pub(super) fn render_overview(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        div()
            .debug_selector(|| "companies-overview".into())
            .mt(px(16.))
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .child(self.activity_chart(company, cx))
            .child(self.autopilot_card(company, cx))
            .child(self.budget_card(company, cx))
            .child(self.today_card(company, cx))
            .child(self.team_card(company, cx))
            .child(self.repos_card(company, cx))
    }

    fn autopilot_card(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mode = crate::autopilot::mode(company, cx);
        let active = company::active(cx).slug == company.slug;
        let waiting = if active {
            crate::autopilot::waiting(cx)
        } else {
            0
        };
        let tone = match (mode.acts(), mode.proposes()) {
            (true, _) => theme.ink(theme.palette[2]),
            (false, true) => theme.ink(theme.palette[4]),
            _ => theme.subtext(),
        };
        let (font, look) = (self.font.clone(), self.theme.clone());
        self.card("companies-overview-autopilot", tr("Autopilot").to_owned())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(8.)).rounded_full().bg(rgb(tone)))
                    .child(self.big(tr(mode.label()).to_owned())),
            )
            .child(self.small(match (mode.proposes(), active) {
                (false, _) => tr("Turn it on under Automation.").to_owned(),
                (true, false) => tr("Works for the active company only.").to_owned(),
                (true, true) => trf("{} waiting for your approval", &[&waiting]),
            }))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        ui::button(theme, "companies-overview-queue", tr("Open queue"), true)
                            .on_click(move |_, _, cx| {
                                crate::autopilot::open_panel(look.clone(), font.clone(), cx)
                            }),
                    )
                    .when(mode.proposes(), |row| {
                        row.child(
                            ui::button(
                                theme,
                                "companies-overview-stop",
                                tr("Emergency stop"),
                                true,
                            )
                            .text_color(rgb(theme.ink(0xd96b6b)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Err(error) = crate::autopilot::emergency_stop(cx) {
                                    this.error = Some(error.to_string());
                                }
                                cx.notify();
                            })),
                        )
                    }),
            )
    }

    fn budget_card(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let budgets = &company.budgets;
        let spend = company::spend(company, cx);
        let state = company::budget_state(budgets, spend);
        let limit = budgets.hard_usd.or(budgets.soft_usd);
        let period = match budgets.period {
            BudgetPeriod::Day => tr("today"),
            BudgetPeriod::Week => tr("this week"),
            BudgetPeriod::Month => tr("this month"),
        };
        let tone = match state {
            BudgetState::OverHard => theme.ink(0xd96b6b),
            BudgetState::OverSoft => theme.ink(0xd9a441),
            BudgetState::Within | BudgetState::Unknown => theme.primary(),
        };
        let share = spend
            .zip(limit)
            .filter(|(_, limit)| *limit > 0.)
            .map_or(0., |(spend, limit)| (spend / limit).clamp(0., 1.)) as f32;
        self.card("companies-overview-budget", tr("Spend").to_owned())
            .child(self.big(spend.map_or_else(|| "–".to_owned(), |usd| format!("${usd:.2}"))))
            .child(self.small(match limit {
                Some(limit) => trf("of ${} {}", &[&format!("{limit:.2}"), &period]),
                None => trf("{} · no budget set", &[&period]),
            }))
            .when(limit.is_some(), |card| {
                card.child(
                    div()
                        .debug_selector(|| "companies-overview-budget-bar".into())
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(rgb(theme.active))
                        .child(
                            div()
                                .h_full()
                                .w(relative(share))
                                .rounded_full()
                                .bg(rgb(tone)),
                        ),
                )
            })
            .child(
                ui::button(theme, "companies-overview-budgets", tr("Budgets"), true).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.advanced = true;
                        this.show_tab(Tab::Rules, cx);
                    }),
                ),
            )
    }

    fn today_card(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let today = self
            .today
            .as_ref()
            .filter(|today| today.slug == company.slug);
        let reading = today.is_some_and(|today| today.reading);
        let card = self.card("companies-overview-today", tr("Today").to_owned());
        let card = match today.and_then(|today| today.read.as_ref()) {
            None => card.child(self.small(tr("Reading today's activity\u{2026}").to_owned())),
            Some(Err(error)) => card.child(self.small(error.clone())),
            Some(Ok(Read { digest, .. })) => {
                let activity: Vec<String> = digest
                    .activity
                    .iter()
                    .take(3)
                    .map(|(kind, count)| format!("{kind} {count}"))
                    .collect();
                card.child(self.big(format!("${:.2}", digest.spend_usd)))
                    .child(self.small(if activity.is_empty() {
                        tr("No run activity yet today").to_owned()
                    } else {
                        activity.join(" \u{b7} ")
                    }))
                    .children(digest.members.first().map(|(member, usd)| {
                        self.small(trf("Most spent: {} (${})", &[member, &format!("{usd:.2}")]))
                    }))
            }
        };
        let slug = company.slug.clone();
        card.child(
            ui::button(
                &self.theme,
                "companies-overview-refresh",
                tr("Refresh"),
                !reading,
            )
            .when(!reading, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| {
                    let company = this.current(cx);
                    if company.slug == slug {
                        this.want_today(&company, true, cx);
                    }
                }))
            }),
        )
    }

    fn team_card(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let card = self
            .card("companies-overview-team", tr("Team").to_owned())
            .child(self.big(trf(
                "{} members \u{b7} {} roles",
                &[&company.agents.len(), &company.roles.len()],
            )));
        let names = company.agents.iter().take(LISTED).map(|member| {
            let role = company
                .role(&member.role)
                .map_or(member.role.as_str(), |role| role.name.as_str());
            self.small(format!("{} \u{b7} {role}", member.name))
        });
        let more = company.agents.len().saturating_sub(LISTED);
        card.children(names)
            .when(more > 0, |card| {
                card.child(self.small(trf("and {} more", &[&more])))
            })
            .child(
                ui::button(
                    &self.theme,
                    "companies-overview-team-edit",
                    tr("Edit team"),
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| this.show_tab(Tab::Team, cx))),
            )
    }

    fn repos_card(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let card = self
            .card("companies-overview-repos", tr("Repositories").to_owned())
            .child(self.big(company.repos.len().to_string()));
        let more = company.repos.len().saturating_sub(LISTED);
        card.children(
            company
                .repos
                .iter()
                .take(LISTED)
                .map(|repo| self.small(repo.path_or_remote.clone())),
        )
        .when(more > 0, |card| {
            card.child(self.small(trf("and {} more", &[&more])))
        })
        .when(company.repos.is_empty(), |card| {
            card.child(self.small(tr("Add the repositories agents work in.").to_owned()))
        })
        .child(
            ui::button(
                &self.theme,
                "companies-overview-repos-edit",
                tr("Edit repositories"),
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| this.show_tab(Tab::Basics, cx))),
        )
    }
}
