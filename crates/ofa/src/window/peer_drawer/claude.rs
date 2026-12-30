//! Claude commands sub-panel of the Remote PC drawer: picks a target agent
//! pane on the peer and lists grouped `claude-swap`, `/mods`, and `/tutien`
//! commands. Zero-slot rows run the two-step preview (`POST
//! /api/claude/commands/preview`) off-thread and open the drawer's
//! confirmation modal naming the target host, tab, and exact command text
//! before `POST /api/claude/commands/send`.
use super::{
    ConfirmKind, PeerDrawer, PendingConfirm, error_text,
    shell::{button, chip},
    write::{missing_secret_text, peer_secret},
};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::{
        self,
        secret::Secrets,
        source::{self, PeerClaudePreview},
    },
};
use gpui::{prelude::*, *};

/// Builds the confirmation prompt for the selected peer `host` (the key its
/// terminal secret is kept under), naming the target tab and the exact
/// sanitized preview text from `/api/claude/commands/preview`. The far
/// computer's own endpoint label shows only in the detail.
pub(super) fn confirm_for_preview(
    host: &str,
    preview: &PeerClaudePreview,
    title: &str,
) -> PendingConfirm {
    let action_text = if preview.host.trim().is_empty() {
        trf("Type into {}: {}", &[&preview.tab, &preview.text])
    } else {
        trf(
            "Type into {} on {}: {}",
            &[&preview.tab, &preview.host, &preview.text],
        )
    };
    let confirm = PendingConfirm::new(
        host,
        title,
        &action_text,
        ConfirmKind::ClaudeSend {
            confirmed: true,
            token: preview.token.clone(),
        },
    )
    .labels(tr("Cancel"), tr("Type it"));
    if preview.danger == "destructive" {
        confirm.warn(tr("This command is destructive and cannot be undone."))
    } else {
        confirm
    }
}

impl HerdrWindow {
    /// Previews the command at `index` of the drawer's list for the picked
    /// pane, then opens the confirmation naming what will be typed.
    fn preview_peer_claude_command(&mut self, index: usize, cx: &mut Context<Self>) {
        let host = self
            .peer_drawer
            .as_ref()
            .filter(|drawer| !drawer.writing())
            .and_then(|drawer| drawer.selected_host.clone());
        let Some(host) = host else { return };
        let secret = peer_secret(&host, cx);
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(secret) = secret else {
            drawer.error = Some(missing_secret_text().to_owned());
            cx.notify();
            return;
        };
        let Some(cmd) = drawer
            .snapshot
            .claude_commands
            .get(index)
            .filter(|cmd| !cmd.has_slots)
        else {
            return;
        };
        let (cmd_id, cmd_label) = (cmd.id.clone(), cmd.label.clone());
        let Some(pane_id) = drawer.selected_claude_pane.clone() else {
            return;
        };
        let host_id = drawer
            .snapshot
            .agents
            .iter()
            .find(|agent| agent.pane_id == pane_id)
            .and_then(|agent| agent.host_id.clone());
        let Some(peer) = drawer.selected_peer().cloned() else {
            return;
        };
        let (serial, cancel) = drawer.begin_fetch();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move {
                    source::with_peer(&peer, &cancel, |client, token| {
                        source::claude_command_preview(
                            client,
                            token,
                            &secret,
                            source::ClaudePreviewRequest {
                                id: &cmd_id,
                                slots: &[],
                                pane_id: &pane_id,
                                host_id: host_id.as_deref(),
                            },
                            &cancel,
                        )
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
                    Ok(preview) => {
                        cx.default_global::<Secrets>().accepted(&host);
                        drawer.error = None;
                        drawer.request_confirm(confirm_for_preview(&host, &preview, &cmd_label));
                    }
                    Err(peer::Error::SecretRefused) => {
                        let dropped = cx.default_global::<Secrets>().refused(&host);
                        drawer.error = Some(if dropped {
                            tr("That computer refused its terminal secret three times; type it again.")
                                .to_owned()
                        } else {
                            error_text(&peer::Error::SecretRefused)
                        });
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

    pub(super) fn render_peer_claude(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let enabled = !drawer.writing();
        let mut col = div()
            .debug_selector(|| "peer-claude-panel".into())
            .flex()
            .flex_col()
            .gap(px(8.));

        let mut panes_row = div()
            .debug_selector(|| "peer-claude-panes".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.));
        panes_row = panes_row.child(
            div()
                .text_xs()
                .text_color(rgb(theme.subtext()))
                .child(tr("Target pane")),
        );
        if drawer.snapshot.agents.is_empty() {
            panes_row = panes_row.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("No agents.")),
            );
        } else {
            for (idx, agent) in drawer.snapshot.agents.iter().enumerate() {
                let active = drawer.selected_claude_pane.as_deref() == Some(agent.pane_id.as_str());
                let label = if agent.label.is_empty() {
                    agent.pane_id.clone()
                } else {
                    agent.label.clone()
                };
                panes_row = panes_row.child(
                    chip(("peer-claude-pane", idx), label, theme, active, enabled).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let Some(drawer) = &mut this.peer_drawer else {
                                return;
                            };
                            if drawer.writing() {
                                return;
                            }
                            let pane = drawer
                                .snapshot
                                .agents
                                .get(idx)
                                .map(|agent| agent.pane_id.clone());
                            if pane.is_some() {
                                drawer.selected_claude_pane = pane;
                                cx.notify();
                            }
                        }),
                    ),
                );
            }
        }
        col = col.child(panes_row);

        if drawer.snapshot.claude_commands.is_empty() {
            return col.child(
                div()
                    .debug_selector(|| "peer-claude-empty".into())
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("No commands.")),
            );
        }

        let has_pane = drawer.selected_claude_pane.is_some();
        let mut last_group: Option<&str> = None;
        for (idx, cmd) in drawer.snapshot.claude_commands.iter().enumerate() {
            if last_group != Some(cmd.group_label.as_str()) {
                last_group = Some(cmd.group_label.as_str());
                col = col.child(
                    div()
                        .pt(px(4.))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.subtext()))
                        .child(cmd.group_label.clone()),
                );
            }
            let mut badges = div().flex().flex_wrap().items_center().gap(px(6.));
            badges = badges.child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(cmd.label.clone()),
            );
            if cmd.danger == "destructive" {
                badges = badges.child(
                    div()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(corners::control()))
                        .bg(rgb(theme.danger()))
                        .text_color(rgb(theme.text_on(theme.danger())))
                        .text_xs()
                        .child(tr("Destructive")),
                );
            }
            if cmd.idle_only {
                badges = badges.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Idle only")),
                );
            }
            let mut row = div()
                .id(("peer-claude-cmd", idx))
                .debug_selector({
                    let id = cmd.id.clone();
                    move || format!("peer-claude-cmd-{id}")
                })
                .flex()
                .flex_col()
                .gap(px(3.))
                .p(px(8.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.background))
                .child(badges)
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(cmd.template.clone()),
                );
            if cmd.has_slots {
                // The drawer has no fields for a command's arguments.
                row = row.child(div().text_xs().text_color(rgb(theme.muted)).child(tr(
                    "Needs arguments: type it in that computer's Claude pane.",
                )));
            } else if has_pane {
                row = row.child(div().flex().justify_end().child(
                    button(("peer-claude-preview", idx), tr("Preview"), theme, enabled).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.preview_peer_claude_command(idx, cx);
                        }),
                    ),
                ));
            }
            col = col.child(row);
        }
        col
    }
}
