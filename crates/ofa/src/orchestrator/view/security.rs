//! The Security tab: open Dependabot alerts across tracked GitHub
//! repositories, sorted most severe first, with an explicit confirm dialog
//! before dispatching a fix agent.

use super::{
    Event, OrchestratorView,
    look::{BLUE, CYAN, RED, YELLOW},
    rows::Tab,
};
use crate::{
    config::corners,
    i18n::{tr, trf},
    orchestrator::{Action, DispatchRequest, Provider, Snapshot},
    security::{
        self,
        model::{Alert, Alerts, FetchOutcome, Repo, Severity},
    },
    teleport::AgentKind,
};
use gpui::{prelude::*, *};
use std::{collections::HashSet, sync::atomic::AtomicBool, time::Duration};

/// Re-read interval while the Security tab is visible and focused.
const REFRESH: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FixConfirm {
    pub(super) repo: String,
    pub(super) alert_number: u64,
    pub(super) advisory: String,
    pub(super) package: String,
    pub(super) prompt: String,
    pub(super) branch: String,
}

#[derive(Default)]
pub(super) struct Sec {
    pub(super) repos: Vec<Repo>,
    pub(super) loading: bool,
    pub(super) started: bool,
    pub(super) asked: u64,
    pub(super) min_severity: Option<Severity>,
    pub(super) confirm_fix: Option<FixConfirm>,
    pub(super) error: Option<String>,
    pub(super) refresh: Option<Task<()>>,
}

/// Distinct `owner/repo` names on `github.com` present in the current snapshot.
pub(super) fn distinct_github_repos(snapshot: &Snapshot) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let candidates = snapshot
        .repo
        .as_ref()
        .and_then(|repo| repo.remote.as_ref())
        .map(|remote| &remote.source)
        .into_iter()
        .chain(snapshot.sources.iter().map(|status| &status.key));

    for source in candidates {
        if source.provider == Provider::Github
            && source.host.eq_ignore_ascii_case("github.com")
            && security::model::valid_name(&source.repository)
            && seen.insert(source.repository.to_ascii_lowercase())
        {
            out.push(source.repository.clone());
        }
    }
    out
}

/// Keeps alerts at or above `min` severity (smaller ordinal = higher severity).
pub(super) fn filter_alerts(alerts: &[Alert], min: Option<Severity>) -> Vec<&Alert> {
    alerts
        .iter()
        .filter(|alert| min.is_none_or(|limit| alert.severity <= limit))
        .collect()
}

pub(super) fn prepare_fix_confirm(repo: &str, alert: &Alert) -> FixConfirm {
    FixConfirm {
        repo: repo.to_owned(),
        alert_number: alert.number,
        advisory: alert.advisory.clone(),
        package: alert.package.clone(),
        prompt: alert.fix_prompt(),
        branch: format!("fix/dependabot-{}", alert.number),
    }
}

fn severity_hue(severity: Severity) -> usize {
    match severity {
        Severity::Critical => RED,
        Severity::High => YELLOW,
        Severity::Moderate => CYAN,
        Severity::Low => BLUE,
    }
}

impl OrchestratorView {
    pub(super) fn security_count(&self) -> usize {
        self.security
            .repos
            .iter()
            .map(|repo| filter_alerts(repo.open(), self.security.min_severity).len())
            .sum()
    }

    pub(super) fn ensure_security(&mut self, cx: &mut Context<Self>) {
        if !self.right_bar.security && self.tab != Tab::Security {
            return;
        }
        if !self.security.started {
            self.security.started = true;
            self.read_security(cx);
        }
        if self.security.refresh.is_none() {
            self.security.refresh = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(REFRESH).await;
                    let ok = this.update(cx, |this, cx| {
                        let shown = this.tab == Tab::Security
                            && this.tab.shown(&this.right_bar)
                            && this.visible
                            && crate::power::foreground();
                        if shown && !this.security.loading {
                            this.read_security(cx);
                        }
                    });
                    if ok.is_err() {
                        return;
                    }
                }
            }));
        }
    }

    pub(super) fn read_security(&mut self, cx: &mut Context<Self>) {
        self.security.asked = self.security.asked.wrapping_add(1);
        let asked = self.security.asked;
        self.security.confirm_fix = None;

        let Some(tokens) = self.request.token.clone() else {
            self.security.loading = false;
            self.security.error = Some(tr("Sign in to GitHub in OFA first").to_owned());
            self.security.repos.clear();
            cx.notify();
            return;
        };
        let repos = distinct_github_repos(&self.snapshot);
        if repos.is_empty() {
            self.security.loading = false;
            self.security.error = None;
            self.security.repos.clear();
            cx.notify();
            return;
        }
        self.security.loading = true;
        self.security.error = None;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let cancelled = AtomicBool::new(false);
            security::fetch::fetch_all(&repos, &tokens, &cancelled)
        });
        cx.spawn(async move |this, cx| {
            let repos = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.security.asked != asked {
                    return;
                }
                this.security.loading = false;
                this.security.error = None;
                this.security.repos = repos.clone();
                cx.set_global(security::Latest {
                    repos,
                    updated_at: Some(chrono::Utc::now()),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_fix_dispatch(&mut self, cx: &mut Context<Self>) {
        let Some(confirm) = self.security.confirm_fix.take() else {
            return;
        };
        let kind = self
            .snapshot
            .installed
            .as_ref()
            .and_then(|installed| installed.first().copied())
            .unwrap_or(AgentKind::Claude);
        let request = DispatchRequest {
            item_key: format!("security:{}:{}", confirm.repo, confirm.alert_number),
            config_dir: None,
            effort: None,
            kind,
            model: None,
            prompt: confirm.prompt,
            record: None,
            branch: confirm.branch,
            workspace_id: self.request.workspace_id.clone(),
            base: None,
            elsewhere: None,
            member: None,
            persona: None,
            routine: None,
            tuning: None,
        };
        self.act(Action::Dispatch(Box::new(request)), cx);
        cx.notify();
    }

    pub(super) fn render_security(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let sec = &self.security;
        let total = self.security_count();

        let pills = std::iter::once((None, tr("All").to_owned()))
            .chain(
                Severity::ALL
                    .into_iter()
                    .map(|s| (Some(s), tr(s.label()).to_owned())),
            )
            .enumerate()
            .map(|(i, (value, label))| {
                let active = sec.min_severity == value;
                look.button(("sec-sev", i), label, active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.security.min_severity = value;
                        cx.notify();
                    }))
            });

        let header = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                look.icon_button("security-refresh", "icons/refresh.svg")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.security.loading {
                            this.read_security(cx);
                        }
                    })),
            )
            .children(pills)
            .child(div().flex_1())
            .child(look.muted(trf("{} alerts", &[&total])));

        let status = match (&sec.error, sec.loading) {
            (Some(err), _) => Some(
                div()
                    .text_color(rgb(look.hue(RED)))
                    .child(err.clone())
                    .into_any_element(),
            ),
            (None, true) => Some(
                look.muted(tr("Reading Dependabot alerts\u{2026}"))
                    .into_any_element(),
            ),
            (None, false) => None,
        };

        let confirm_card = sec.confirm_fix.as_ref().map(|confirm| {
            div()
                .p_3()
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .flex()
                .flex_col()
                .gap_2()
                .child(look.label(trf(
                    "Fix {} in {} on branch {}",
                    &[&confirm.advisory, &confirm.repo, &confirm.branch],
                )))
                .child(look.mono(confirm.prompt.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1())
                        .child(look.button("sec-fix-cancel", tr("Cancel"), false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.security.confirm_fix = None;
                                cx.notify();
                            }),
                        ))
                        .child(
                            look.button("sec-fix-confirm", tr("Start agent"), true)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_fix_dispatch(cx);
                                })),
                        ),
                )
        });

        let groups: AnyElement = if sec.repos.is_empty() && !sec.loading && sec.error.is_none() {
            look.muted(tr("No GitHub repositories in this view"))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .children(sec.repos.iter().enumerate().map(|(r_idx, repo)| {
                    let body: AnyElement = match &repo.alerts {
                        FetchOutcome::Loaded(Alerts::Off) => look
                            .muted(tr("Dependabot alerts are off"))
                            .into_any_element(),
                        FetchOutcome::Loaded(Alerts::Hidden) => look
                            .muted(tr("Alerts are not available for this token"))
                            .into_any_element(),
                        FetchOutcome::Failed(err) => div()
                            .text_color(rgb(look.hue(RED)))
                            .child(err.clone())
                            .into_any_element(),
                        FetchOutcome::Loaded(Alerts::Open { alerts, .. }) => {
                            let shown = filter_alerts(alerts, sec.min_severity);
                            if shown.is_empty() {
                                look.muted(tr("No matching alerts")).into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .children(shown.into_iter().enumerate().map(
                                        |(a_idx, alert)| {
                                            let open_url = repo.alert_url(alert);
                                            let confirm = prepare_fix_confirm(&repo.name, alert);
                                            let version = match &alert.patched {
                                                Some(patched) => {
                                                    format!("{} -> {}", alert.vulnerable, patched)
                                                }
                                                None => alert.vulnerable.clone(),
                                            };
                                            div()
                                                .id(("sec-alert", (r_idx * 1024) + a_idx))
                                                .py_1()
                                                .border_b_1()
                                                .border_color(rgb(theme.active))
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(look.badge(
                                                    tr(alert.severity.label()),
                                                    severity_hue(alert.severity),
                                                ))
                                                .child(
                                                    div()
                                                        .w(px(140.))
                                                        .flex_none()
                                                        .truncate()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .child(alert.package.clone()),
                                                )
                                                .child(look.mono(version).flex_none())
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_color(rgb(theme.muted))
                                                        .child(format!(
                                                            "{} · {}",
                                                            alert.manifest, alert.advisory
                                                        )),
                                                )
                                                .child(
                                                    look.button(
                                                        ("sec-open", (r_idx * 1024) + a_idx),
                                                        tr("Open"),
                                                        false,
                                                    )
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        cx.emit(Event::OpenUrl(open_url.clone()));
                                                    })),
                                                )
                                                .child(
                                                    look.button(
                                                        ("sec-fix", (r_idx * 1024) + a_idx),
                                                        tr("Fix with agent"),
                                                        false,
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.security.confirm_fix =
                                                            Some(confirm.clone());
                                                        cx.notify();
                                                    })),
                                                )
                                        },
                                    ))
                                    .into_any_element()
                            }
                        }
                    };
                    div()
                        .id(("sec-repo", r_idx))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(look.label(repo.name.clone()))
                        .child(body)
                }))
                .into_any_element()
        };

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
            .children(status)
            .children(confirm_card)
            .child(groups)
            .into_any_element()
    }
}
