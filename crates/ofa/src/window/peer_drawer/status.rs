//! Status sub-panel of the Remote PC drawer: renders the peer's health
//! metrics, usage summary, login-waiting badge, and pull request details with
//! confirmed merge buttons (`POST /api/pr/merge`, token-authenticated; peer
//! enforces `allow_merge`).
use super::{
    ConfirmKind, PeerDrawer, PendingConfirm,
    display::phone_cleanup_label,
    shell::{filled_button, note},
};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::source::PeerPr,
    window::bytes_text,
};
use gpui::{prelude::*, *};

/// The merge methods the drawer offers, in the order it shows them.
const METHODS: [&str; 3] = ["merge", "squash", "rebase"];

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

/// Builds the confirmation prompt naming the peer host, PR number and title,
/// its branches, short head SHA, and merge method.
pub(super) fn confirm_for_merge(host: &str, pr: &PeerPr, method: &str) -> PendingConfirm {
    let short_sha: String = pr.head_oid.chars().take(8).collect();
    let number = pr.number;
    let (title, detail) = match method {
        "squash" => (
            trf("Squash PR #{}", &[&number]),
            trf(
                "Squash and merge PR #{} “{}” from {} into {} at commit {}.",
                &[&number, &pr.title, &pr.head, &pr.base, &short_sha],
            ),
        ),
        "rebase" => (
            trf("Rebase PR #{}", &[&number]),
            trf(
                "Rebase and merge PR #{} “{}” from {} into {} at commit {}.",
                &[&number, &pr.title, &pr.head, &pr.base, &short_sha],
            ),
        ),
        _ => (
            trf("Merge PR #{}", &[&number]),
            trf(
                "Merge PR #{} “{}” from {} into {} at commit {}.",
                &[&number, &pr.title, &pr.head, &pr.base, &short_sha],
            ),
        ),
    };
    PendingConfirm::new(
        host,
        &title,
        &detail,
        ConfirmKind::PrMerge {
            head_oid: pr.head_oid.clone(),
            method: method.to_owned(),
        },
    )
    .labels(tr("Cancel"), method_label(method))
}

impl HerdrWindow {
    /// Opens the merge confirmation for the PR as the drawer holds it now.
    fn request_peer_merge_confirm(&mut self, method: &'static str, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let (Some(host), Some(pr)) = (drawer.selected_host.as_deref(), &drawer.snapshot.pr) else {
            return;
        };
        let confirm = confirm_for_merge(host, pr, method);
        drawer.request_confirm(confirm);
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
                let cores = health.cores.map(|c| format!(" ({c})")).unwrap_or_default();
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
                health_card =
                    health_card.child(div().text_xs().text_color(rgb(theme.subtext())).child(
                        format!(
                            "{}: {} / {}{pct}",
                            tr("Memory"),
                            bytes_text(health.memory_used),
                            bytes_text(health.memory_total)
                        ),
                    ));
            }
            if health.disk_total > 0 {
                let free = trf(
                    "{} free of {}",
                    &[
                        &bytes_text(health.disk_available),
                        &bytes_text(health.disk_total),
                    ],
                );
                let used = health
                    .disk_percent
                    .map(|p| format!(" ({})", trf("{}% used", &[&format!("{p:.1}")])))
                    .unwrap_or_default();
                health_card = health_card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{}: {free}{used}", tr("Disk"))),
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
            health_card = health_card.child(note(tr("This computer sent no health data."), theme));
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
                usage_card =
                    usage_card.child(div().text_xs().text_color(rgb(theme.muted)).child(trf(
                        "Phone cleanup: {}",
                        &[&phone_cleanup_label(&overview.phone_cleanup)],
                    )));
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
                usage_card =
                    usage_card.child(div().text_xs().text_color(rgb(theme.subtext())).child(line));
            }
            col = col.child(usage_card);
        }

        // PR card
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
                .child(
                    div()
                        .text_xs()
                        .child(format!("#{} {}", pr.number, pr.title)),
                )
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
                let enabled = !drawer.writing();
                let mut buttons = div().flex().flex_wrap().gap(px(6.)).pt(px(2.));
                for method in METHODS {
                    if !pr.merge_methods.iter().any(|m| m == method) {
                        continue;
                    }
                    let id = format!("peer-pr-merge-{method}");
                    buttons = buttons.child(
                        filled_button(
                            SharedString::from(id.clone()),
                            method_label(method),
                            theme,
                            theme.primary(),
                            enabled,
                        )
                        .debug_selector(move || id.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_peer_merge_confirm(method, cx);
                        })),
                    );
                }
                pr_card = pr_card.child(buttons);
            }
        } else {
            pr_card = pr_card.child(note(tr("No pull request."), theme));
        }
        col.child(pr_card)
    }
}
