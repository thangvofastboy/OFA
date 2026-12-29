//! Status sub-panel of the Remote PC drawer: renders the peer's health
//! metrics, usage summary, login-waiting badge, and pull request details with
//! confirmed merge buttons (`POST /api/pr/merge`, token-authenticated; peer
//! enforces `allow_merge`).
use super::{ConfirmKind, PeerDrawer, PendingConfirm, error_text};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::{
        self,
        source::{self, PeerPr},
    },
    window::bytes_text,
};
use gpui::{prelude::*, *};

fn method_label(method: &str) -> &'static str {
    match method {
        "squash" => tr("Squash"),
        "rebase" => tr("Rebase"),
        _ => tr("Merge"),
    }
}

fn format_uptime(secs: u64) -> String {
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    if hours >= 24 {
        format!("{}d {}h", hours / 24, hours % 24)
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

/// Builds the confirmation prompt naming the peer host, PR number, short head
/// SHA, and merge method.
pub(super) fn confirm_for_merge(host: &str, pr: &PeerPr, method: &str) -> PendingConfirm {
    let short_sha: String = pr.head_oid.chars().take(8).collect();
    let title = format!("{} PR #{}", method_label(method), pr.number);
    let detail = format!("merge PR #{} ({method}) at {short_sha}", pr.number);
    PendingConfirm::new(
        host,
        &title,
        &detail,
        ConfirmKind::PrMerge {
            head_oid: pr.head_oid.clone(),
            method: method.to_owned(),
        },
    )
}

impl HerdrWindow {
    /// Runs `POST /api/pr/merge` off the UI thread using token auth only (no
    /// terminal secret required by the server route) and refreshes Status.
    pub(super) fn run_peer_pr_merge(
        &mut self,
        host: String,
        head_oid: String,
        method: String,
        notice: String,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(peer) = drawer.peers.iter().find(|p| p.host == host).cloned() else {
            return;
        };
        let (serial, cancel) = drawer.begin_fetch();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move {
                    source::with_peer(&peer, &cancel, |client, token| {
                        source::pr_merge(client, token, &head_oid, &method, &cancel)
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(drawer) = &mut this.peer_drawer else {
                    return;
                };
                if drawer.generation != serial {
                    return;
                }
                drawer.loading = false;
                match outcome {
                    Ok(_) => {
                        drawer.notice = Some(notice);
                        drawer.error = None;
                        this.refresh_peer_drawer(cx);
                    }
                    Err(peer::Error::Cancelled) => {}
                    Err(error) => drawer.error = Some(error_text(&error)),
                }
                cx.notify();
            });
        });
        if let Some(drawer) = &mut self.peer_drawer {
            drawer._task = Some(task);
        }
        cx.notify();
    }

    pub(super) fn render_peer_status(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut col = div()
            .debug_selector(|| "peer-status-panel".into())
            .flex()
            .flex_col()
            .gap(px(10.));

        if drawer
            .snapshot
            .overview
            .as_ref()
            .is_some_and(|o| o.login_waiting)
        {
            col = col.child(
                div()
                    .debug_selector(|| "peer-status-login-waiting".into())
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(corners::control()))
                    .bg(rgb(theme.warning()))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Waiting for login")),
            );
        }

        // Health card
        let mut health_card = div()
            .debug_selector(|| "peer-status-health".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(8.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.background))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Health")),
            );
        if let Some(health) = &drawer.snapshot.health {
            if let Some(cpu) = health.cpu {
                let cores = health
                    .cores
                    .map(|c| format!(" ({c})"))
                    .unwrap_or_default();
                health_card = health_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{}: {cpu:.1}%{cores}", tr("CPU"))),
                );
            }
            if health.memory_total > 0 {
                let pct = health
                    .memory_percent
                    .map(|p| format!(" ({p:.1}%)"))
                    .unwrap_or_default();
                health_card = health_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!(
                            "{}: {} / {}{pct}",
                            tr("Memory"),
                            bytes_text(health.memory_used),
                            bytes_text(health.memory_total)
                        )),
                );
            }
            if health.disk_total > 0 {
                let pct = health
                    .disk_percent
                    .map(|p| format!(" ({p:.1}%)"))
                    .unwrap_or_default();
                health_card = health_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!(
                            "{}: {} / {}{pct}",
                            tr("Disk"),
                            bytes_text(health.disk_available),
                            bytes_text(health.disk_total)
                        )),
                );
            }
            if let Some([one, five, fifteen]) = health.load {
                health_card = health_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{}: {one:.2} {five:.2} {fifteen:.2}", tr("Load"))),
                );
            }
            if let Some(uptime) = health.uptime_secs {
                health_card = health_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{}: {}", tr("Uptime"), format_uptime(uptime))),
                );
            }
        } else {
            health_card = health_card.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("No data yet.")),
            );
        }
        col = col.child(health_card);

        // Overview & usage card
        if let Some(overview) = &drawer.snapshot.overview
            && (!overview.usage.is_empty() || !overview.phone_cleanup.is_empty())
        {
            let mut usage_card = div()
                .debug_selector(|| "peer-status-usage".into())
                .flex()
                .flex_col()
                .gap(px(4.))
                .p(px(8.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.background))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Usage")),
                );
            if !overview.phone_cleanup.is_empty() {
                usage_card = usage_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(trf("Phone cleanup: {}", &[&overview.phone_cleanup])),
                );
            }
            for row in &overview.usage {
                let pct = row
                    .used_percent
                    .map(|p| format!("{p:.0}%"))
                    .unwrap_or_default();
                let mut parts = vec![row.provider.clone()];
                if !row.plan.is_empty() {
                    parts.push(row.plan.clone());
                }
                if !row.window_title.is_empty() {
                    parts.push(row.window_title.clone());
                }
                let line = if pct.is_empty() {
                    parts.join(" · ")
                } else {
                    format!("{} — {pct}", parts.join(" · "))
                };
                usage_card = usage_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(line),
                );
            }
            col = col.child(usage_card);
        }

        // PR card
        let host = drawer.selected_host.clone().unwrap_or_default();
        let mut pr_card = div()
            .debug_selector(|| "peer-status-pr".into())
            .flex()
            .flex_col()
            .gap(px(5.))
            .p(px(8.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.background))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Pull request")),
            );
        if let Some(pr) = &drawer.snapshot.pr {
            pr_card = pr_card
                .child(div().text_xs().child(format!("#{} {}", pr.number, pr.title)))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{} → {} · {}", pr.head, pr.base, pr.state)),
                );
            if let Some(block) = &pr.merge_block {
                pr_card = pr_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.warning()))
                        .child(block.clone()),
                );
            }
            if !pr.checks.is_empty() {
                let mut checks = div().flex().flex_col().gap(px(2.));
                checks = checks.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Checks")),
                );
                for check in &pr.checks {
                    checks = checks.child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.subtext()))
                            .child(format!("{} — {}", check.name, check.outcome)),
                    );
                }
                pr_card = pr_card.child(checks);
            }
            if pr.allow_merge && pr.mergeable && !pr.head_oid.is_empty() {
                let mut buttons = div().flex().flex_wrap().gap(px(6.)).pt(px(2.));
                for method in ["merge", "squash", "rebase"] {
                    if !pr.merge_methods.iter().any(|m| m == method) {
                        continue;
                    }
                    let id = format!("peer-pr-merge-{method}");
                    let confirm = confirm_for_merge(&host, pr, method);
                    buttons = buttons.child(
                        div()
                            .id(SharedString::from(id.clone()))
                            .debug_selector(move || id.clone())
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(corners::control()))
                            .bg(rgb(theme.primary()))
                            .text_color(rgb(theme.text_on(theme.primary())))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .child(method_label(method))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(drawer) = &mut this.peer_drawer {
                                    drawer.request_confirm(confirm.clone());
                                    cx.notify();
                                }
                            })),
                    );
                }
                pr_card = pr_card.child(buttons);
            }
        } else {
            pr_card = pr_card.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("No pull request.")),
            );
        }
        col.child(pr_card)
    }
}
