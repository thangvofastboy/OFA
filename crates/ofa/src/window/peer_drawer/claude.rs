//! Claude commands sub-panel of the Remote PC drawer: picks a target agent
//! pane on the peer and lists grouped `claude-swap`, `/mods`, and `/tutien`
//! commands. Zero-slot rows run the two-step preview (`POST
//! /api/claude/commands/preview`) off-thread and open the drawer's
//! confirmation modal naming the target host, tab, and exact command text
//! before `POST /api/claude/commands/send`.
use super::{ConfirmKind, PeerDrawer, PendingConfirm, error_text};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::tr,
    remote::peer::{
        self,
        secret::Secrets,
        source::{self, PeerClaudeCommand, PeerClaudePreview},
    },
};
use gpui::{prelude::*, *};

/// Builds the confirmation prompt naming the peer host, target tab, and exact
/// sanitized preview text returned by `/api/claude/commands/preview`.
pub(super) fn confirm_for_preview(preview: &PeerClaudePreview, title: &str) -> PendingConfirm {
    let action_text = format!("[{}] {}", preview.tab, preview.text);
    PendingConfirm::new(
        &preview.host,
        title,
        &action_text,
        ConfirmKind::ClaudeSend {
            confirmed: true,
            token: preview.token.clone(),
        },
    )
}

impl HerdrWindow {
    fn preview_peer_claude_command(&mut self, cmd: PeerClaudeCommand, cx: &mut Context<Self>) {
        let host = self
            .peer_drawer
            .as_ref()
            .and_then(|drawer| drawer.selected_host.clone());
        let Some(host) = host else { return };
        let secret = cx
            .try_global::<Secrets>()
            .and_then(|secrets| secrets.get(&host))
            .cloned();
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(secret) = secret else {
            drawer.error = Some(
                tr("Enter this peer's terminal secret in Settings before running confirmed actions.")
                    .to_owned(),
            );
            cx.notify();
            return;
        };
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
        let cmd_id = cmd.id.clone();
        let cmd_label = cmd.label.clone();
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
                            &cmd_id,
                            &[],
                            &pane_id,
                            host_id.as_deref(),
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
                        drawer.request_confirm(confirm_for_preview(&preview, &cmd_label));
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
                let pane_id = agent.pane_id.clone();
                let label = if agent.label.is_empty() {
                    agent.pane_id.clone()
                } else {
                    agent.label.clone()
                };
                panes_row = panes_row.child(
                    div()
                        .id(("peer-claude-pane", idx))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(corners::control()))
                        .border_1()
                        .border_color(rgb(if active {
                            theme.primary()
                        } else {
                            theme.active
                        }))
                        .bg(rgb(if active {
                            theme.active
                        } else {
                            theme.surface
                        }))
                        .text_xs()
                        .cursor_pointer()
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(drawer) = &mut this.peer_drawer {
                                drawer.selected_claude_pane = Some(pane_id.clone());
                                cx.notify();
                            }
                        })),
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
        let mut last_group = String::new();
        for (idx, cmd) in drawer.snapshot.claude_commands.iter().enumerate() {
            if cmd.group_label != last_group {
                last_group.clone_from(&cmd.group_label);
                col = col.child(
                    div()
                        .pt(px(4.))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.subtext()))
                        .child(cmd.group_label.clone()),
                );
            }
            let can_preview = has_pane && !cmd.has_slots;
            let row_id = format!("peer-claude-cmd-{}", cmd.id);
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
            if cmd.has_slots {
                badges = badges.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Needs arguments")),
                );
            }
            let cmd_clone = cmd.clone();
            let mut row = div()
                .id(("peer-claude-cmd", idx))
                .debug_selector(move || row_id.clone())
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
            if can_preview {
                row = row.child(
                    div()
                        .flex()
                        .justify_end()
                        .child(
                            div()
                                .id(("peer-claude-preview", idx))
                                .px(px(8.))
                                .py(px(3.))
                                .rounded(px(corners::control()))
                                .border_1()
                                .border_color(rgb(theme.active))
                                .text_xs()
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(theme.hover())))
                                .child(tr("Preview"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.preview_peer_claude_command(cmd_clone.clone(), cx);
                                })),
                        ),
                );
            }
            col = col.child(row);
        }
        col
    }
}
