//! The Security tab: the open Dependabot alerts of the github.com
//! repositories this view's sources name, most severe first. Reads run on a
//! worker, fenced by a counter, and go again every 15 minutes only while the
//! tab is on screen and the app is in front; a spent GitHub quota pauses
//! them until GitHub said. Alert text is remote: drawn cleaned and clipped,
//! and only `Alert::fix_prompt`'s validated fields reach an agent, through
//! the fan-out dialog the user confirms.

use super::{
    Event, OrchestratorView,
    look::{BLUE, MAGENTA, RED, YELLOW},
    rows::Tab,
};
use crate::{
    i18n::{tr, trf},
    orchestrator::{Provider, Snapshot},
    security::{INTERVAL, Repo, Severity, valid_name},
};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// How often the tab looks whether a read is due. Cheap: nothing is asked
/// of GitHub until [`INTERVAL`] has passed since the last read.
const TICK: Duration = Duration::from_secs(30);

/// What the tab knows of the alerts.
#[derive(Default)]
pub(super) struct Sec {
    pub(super) repos: Vec<Repo>,
    /// The repositories the last read asked about.
    pub(super) names: Vec<String>,
    /// Whether a read is under way.
    pub(super) loading: bool,
    /// Counts reads, so an answer to an older one is dropped.
    pub(super) asked: u64,
    /// Whether the tab has read once; it reads on first show.
    pub(super) started: bool,
    /// When the last read finished; the next is due [`INTERVAL`] after.
    pub(super) read_at: Option<Instant>,
    /// GitHub's rate limit was spent: no read starts before this.
    pub(super) paused_until: Option<Instant>,
    /// The least severe alert listed; every alert when `None`.
    pub(super) min: Option<Severity>,
    pub(super) refresh: Option<Task<()>>,
}

impl OrchestratorView {
    /// Reads the alerts the first time the tab shows, and keeps them fresh
    /// while it is on screen.
    pub(super) fn ensure_security(&mut self, cx: &mut Context<Self>) {
        if !self.security.started {
            self.security.started = true;
            self.read_security(cx);
        }
        if self.security.refresh.is_none() {
            self.security.refresh = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if this.update(cx, |this, cx| this.security_tick(cx)).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// Reads again when a read is due and the tab is on screen with the app
    /// in front; a hidden tab asks GitHub nothing.
    pub(super) fn security_tick(&mut self, cx: &mut Context<Self>) {
        let shown = self.tab == Tab::Security
            && self.tab.shown(&self.right_bar)
            && self.visible
            && crate::power::foreground();
        if shown && self.security_due(Instant::now()) {
            self.read_security(cx);
        }
    }

    /// Whether the periodic read should go now: none under way, GitHub's
    /// pause over, and [`INTERVAL`] since the last read. Before a read with
    /// something to ask has finished, it is always due.
    pub(super) fn security_due(&self, now: Instant) -> bool {
        let security = &self.security;
        !security.loading
            && security.paused_until.is_none_or(|until| now >= until)
            && security
                .read_at
                .is_none_or(|at| now.saturating_duration_since(at) >= INTERVAL)
    }

    /// Starts a read and returns its number.
    pub(super) fn security_ask(&mut self, cx: &mut Context<Self>) -> u64 {
        self.security.asked = self.security.asked.wrapping_add(1);
        self.security.loading = true;
        cx.notify();
        self.security.asked
    }

    /// Reads the alerts of every repository the sources name, unless GitHub
    /// asked to wait. Signed out or with no github.com repository, nothing is
    /// asked and the status says why.
    pub(super) fn read_security(&mut self, cx: &mut Context<Self>) {
        if self
            .security
            .paused_until
            .is_some_and(|until| Instant::now() < until)
        {
            return;
        }
        let names = repositories(&self.snapshot);
        let tokens = self.request.token.clone();
        let asked = self.security_ask(cx);
        self.security.names = names.clone();
        let Some(tokens) = tokens.filter(|_| !names.is_empty()) else {
            // Asked first, so a read still on its way cannot cover this.
            self.security.loading = false;
            self.security.repos.clear();
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let mut cooldown = None;
            let repos = crate::security::read(&names, &tokens, || false, &mut cooldown);
            (repos, cooldown)
        });
        cx.spawn(async move |this, cx| {
            let (repos, cooldown) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.security_answer(asked, repos, cooldown, cx)
            });
        })
        .detach();
    }

    /// Ends read `asked` with `repos`, if it is still the latest, and keeps
    /// them app-wide for `ofa security`. `cooldown` is GitHub's pause after a
    /// spent quota.
    pub(super) fn security_answer(
        &mut self,
        asked: u64,
        repos: Vec<Repo>,
        cooldown: Option<Duration>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.security.asked != asked {
            return false;
        }
        let now = Instant::now();
        self.security.loading = false;
        self.security.read_at = Some(now);
        self.security.paused_until = cooldown.map(|wait| now + wait);
        cx.default_global::<crate::security::Last>()
            .keep(&repos, chrono::Utc::now());
        self.security.repos = repos;
        cx.notify();
        true
    }

    /// How many alerts the tab lists under its severity pills.
    pub(super) fn security_count(&self) -> usize {
        self.security
            .repos
            .iter()
            .map(|repo| listed(repo, self.security.min).count())
            .sum()
    }

    /// Asks the window to open the fan-out dialog with the prompt for the
    /// `alert`th alert the tab lists under `repo`.
    pub(super) fn fix_alert(&mut self, repo: usize, alert: usize, cx: &mut Context<Self>) {
        let prompt = self
            .security
            .repos
            .get(repo)
            .and_then(|repo| listed(repo, self.security.min).nth(alert))
            .and_then(crate::security::Alert::fix_prompt);
        if let Some(prompt) = prompt {
            cx.emit(Event::FixAlert { prompt });
        }
    }

    pub(super) fn render_security(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let security = &self.security;
        let pill = |id: &'static str, label: &'static str, min: Option<Severity>| {
            look.button(id, tr(label), security.min == min)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.security.min = min;
                    cx.notify();
                }))
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                look.icon_button("security-refresh", "icons/refresh.svg")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.security.loading {
                            this.read_security(cx);
                        }
                    })),
            )
            .child(pill("security-all", "All", None))
            .children(
                Severity::ALL
                    .iter()
                    .map(|&severity| pill(severity.name(), severity.label(), Some(severity))),
            );
        let paused = security
            .paused_until
            .is_some_and(|until| Instant::now() < until);
        let status = if self.request.token.is_none() {
            look.muted(tr("Sign in to GitHub to read Dependabot alerts"))
        } else if security.loading {
            look.muted(tr("Reading Dependabot alerts\u{2026}"))
        } else if security.started && security.names.is_empty() {
            look.muted(tr("No github.com repository among this view's sources"))
        } else if paused {
            look.muted(tr(
                "GitHub's rate limit is spent; the next read waits until it refills",
            ))
        } else {
            look.muted(trf("{} open alerts", &[&self.security_count()]))
        };
        let mut row = 0usize;
        let repos = security.repos.iter().enumerate().map(|(index, repo)| {
            let url = repo.alerts_url();
            let state = match &repo.alerts {
                Err(error) => Some(
                    div()
                        .text_color(rgb(look.hue(RED)))
                        .child(error.to_string()),
                ),
                Ok(crate::security::Alerts::Off) => {
                    Some(look.muted(tr("Dependabot alerts are off")))
                }
                Ok(crate::security::Alerts::Hidden) => {
                    Some(look.muted(tr("Alerts are not available for this token")))
                }
                Ok(crate::security::Alerts::Open { alerts, total }) => (*total
                    > alerts.len() as u64)
                    .then(|| look.muted(trf("Showing {} of {} alerts", &[&alerts.len(), total]))),
            };
            let alerts =
                listed(repo, security.min).enumerate().map(|(at, alert)| {
                    row += 1;
                    let fixable = alert.fix_prompt().is_some();
                    div()
                        .id(("security-alert", row))
                        .flex()
                        .items_center()
                        .gap_3()
                        .py_1()
                        .border_b_1()
                        .border_color(rgb(theme.active))
                        .child(look.badge(tr(alert.severity.label()), hue(alert.severity)))
                        .child(
                            div()
                                .flex_none()
                                .w(px(140.))
                                .truncate()
                                .child(SharedString::from(alert.package.clone())),
                        )
                        .child(look.mono(format!(
                            "{} \u{2192} {}",
                            alert.vulnerable,
                            alert.patched.as_deref().unwrap_or("?")
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(SharedString::from(alert.summary.clone())),
                        )
                        .child(
                            look.muted(alert.manifest.clone())
                                .flex_none()
                                .max_w(px(160.))
                                .truncate(),
                        )
                        .child(look.muted(alert.advisory.clone()).flex_none())
                        .when(fixable, |line| {
                            line.child(
                                look.button(("security-fix", row), tr("Fix with agent"), false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.fix_alert(index, at, cx)
                                    })),
                            )
                        })
                });
            let alerts: Vec<_> = alerts.collect();
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .id(("security-repo", index))
                        .cursor_pointer()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(repo.name.clone()))
                        .on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(Event::OpenUrl(url.clone()))),
                        ),
                )
                .children(state)
                .children(alerts)
        });
        let repos: Vec<_> = repos.collect();
        div()
            .id("orchestrator-security")
            .debug_selector(|| "orchestrator-security".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(look.small())
            .child(header)
            .child(status)
            .children(repos)
            .into_any_element()
    }
}

/// The alerts of `repo` at least as severe as `min`, most severe first.
pub(super) fn listed(
    repo: &Repo,
    min: Option<Severity>,
) -> impl Iterator<Item = &crate::security::Alert> {
    repo.open()
        .iter()
        .filter(move |alert| min.is_none_or(|min| alert.severity <= min))
}

/// The distinct github.com repositories the view's sources and its remote
/// name, as `owner/name`. Other hosts and Linear are left out.
pub(super) fn repositories(snapshot: &Snapshot) -> Vec<String> {
    let remote = snapshot
        .repo
        .as_ref()
        .and_then(|info| info.remote.as_ref())
        .map(|remote| &remote.source);
    let mut names: Vec<String> = Vec::new();
    for key in snapshot
        .sources
        .iter()
        .map(|status| &status.key)
        .chain(remote)
    {
        if key.provider == Provider::Github
            && key.host == "github.com"
            && valid_name(&key.repository)
            && !names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&key.repository))
        {
            names.push(key.repository.clone());
        }
    }
    names
}

fn hue(severity: Severity) -> usize {
    match severity {
        Severity::Critical => RED,
        Severity::High => MAGENTA,
        Severity::Moderate => YELLOW,
        Severity::Low => BLUE,
    }
}
