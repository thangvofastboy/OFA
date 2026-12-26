//! Drawing the drawer from what `apply` prepared: no reads here.
use super::{ClaudeDrawer, Mcp, PrRow, Shown, rows};
use crate::{
    HerdrWindow,
    claude_session::{connectors::Connector, context::Breakdown, gather::Gathered},
    config::{RightBarItem, corners},
    i18n::{tr, trf, trk},
    window::{
        claude_drawer::NoSession,
        drawer_kit::{bars, palette},
        right_bar::drawer_width,
    },
};
use gpui::{prelude::*, *};
use std::time::Duration;

/// How long the drawer takes to slide in.
pub(super) const SLIDE: Duration = Duration::from_millis(180);

impl HerdrWindow {
    fn claude_heading(&self, text: &'static str) -> Div {
        self.claude_title(tr(text))
    }

    /// A section's heading, already in the user's language.
    pub(super) fn claude_title(&self, text: impl Into<SharedString>) -> Div {
        div()
            .pt(px(10.))
            .pb(px(4.))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.theme.subtext()))
            .child(text.into())
    }

    pub(super) fn claude_note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_xs()
            .text_color(rgb(self.theme.muted))
            .child(text.into())
    }

    fn claude_button(
        &self,
        id: &'static str,
        label: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
        click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(move || id.into())
            .px(px(10.))
            .py(px(4.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.active))
            .child(tr(label))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.hover())))
                    .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx)))
            })
            .when(!enabled, |button| button.opacity(0.5))
    }

    fn render_claude_environment(&self, drawer: &ClaudeDrawer) -> Div {
        let env = &drawer.environment;
        let profile = match &drawer.session {
            Shown::Session(gathered) => Some(rows::profile(&gathered.located)),
            _ => None,
        };
        let line = |label: &'static str, value: Option<String>| {
            value.map(|value| {
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(self.theme.subtext()))
                            .child(tr(label)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(value))
            })
        };
        let branch = env.branch.clone().map(|branch| match &env.worktree {
            Some(worktree) => trf("{} (worktree {})", &[&branch, worktree]),
            None => branch,
        });
        div()
            .debug_selector(|| "claude-drawer-environment".into())
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.claude_heading(trk("Environment")))
            .children(profile.map(|profile| div().child(profile)))
            .children(line(trk("Repository"), env.repo.clone()))
            .children(line(trk("Branch"), branch))
    }

    fn render_claude_context(&self, drawer: &ClaudeDrawer, gathered: &Gathered) -> Div {
        let theme = &self.theme;
        let section = div()
            .debug_selector(|| "claude-drawer-context".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.claude_heading(trk("Context")))
            .when(gathered.fallback, |col| {
                col.child(self.claude_note(tr("Newest session in this folder")))
            });
        let Some(context) = &drawer.context else {
            return section.child(self.claude_note(tr("The session has no reply yet.")));
        };
        let rows = rows::context_rows(context);
        let color = |hue: usize| -> Hsla { rgb(palette::color(theme, hue)).into() };
        let segments = rows::shares(context, &rows)
            .into_iter()
            .map(|(hue, share)| (color(hue), share))
            .collect::<Vec<_>>();
        section
            .child(
                div()
                    .debug_selector(|| "claude-drawer-used".into())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(rows::used_line(context)),
            )
            .when(!segments.is_empty(), |col| {
                col.child(bars::stacked(
                    "claude-drawer-share",
                    drawer.serial,
                    segments,
                    rgb(theme.active).into(),
                ))
            })
            .children(rows.iter().map(|row| {
                div()
                    .debug_selector(|| "claude-drawer-row".into())
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(match row.hue {
                        Some(hue) => bars::swatch("claude-drawer-swatch", [color(hue)]),
                        None => bars::swatch("claude-drawer-swatch", [rgb(theme.active).into()]),
                    })
                    .child(div().flex_1().min_w_0().truncate().child(tr(row.label)))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(theme.subtext()))
                            .child(rows::tokens(row.tokens)),
                    )
            }))
            .child(self.claude_note(match context.breakdown {
                Breakdown::Split { .. } => tr(
                    "Estimated: Claude Code's transcripts record totals, not categories. Only the total used is exact.",
                ),
                Breakdown::Whole(reason) => rows::whole_reason(reason),
            }))
            .when_some(context.window.filter(|window| window.inferred), |col, _| {
                col.child(self.claude_note(tr(
                    "The window is inferred from usage: the model's default is smaller.",
                )))
            })
            .when(context.window.is_none(), |col| {
                col.child(self.claude_note(tr("This model's window is unknown.")))
            })
            .when(gathered.located.ambiguous, |col| {
                col.child(
                    div()
                        .debug_selector(|| "claude-drawer-project-only".into())
                        .child(self.claude_note(tr(
                            "The profile is unknown, so memory files and skills count only this repository's. Files a CLAUDE.md imports are never counted.",
                        ))),
                )
            })
    }

    fn render_claude_connector(&self, connector: &Connector) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(|| "claude-drawer-connector".into())
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(connector.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(format!(
                        "{} {}",
                        rows::scope(connector.scope),
                        rows::transport(connector.transport)
                    )),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(theme.subtext()))
                    .child(rows::status(connector.status)),
            )
    }

    fn render_claude_connectors(
        &self,
        drawer: &ClaudeDrawer,
        gathered: &Gathered,
        cx: &mut Context<Self>,
    ) -> Div {
        let running = self.claude_mcp_running();
        let enabled = drawer.can_check_servers() && !running;
        let label = if running {
            trk("Checking…")
        } else {
            trk("Refresh")
        };
        div()
            .debug_selector(|| "claude-drawer-connectors".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.claude_heading(trk("Connectors")))
                    .child(self.claude_button(
                        "claude-drawer-refresh",
                        label,
                        enabled,
                        cx,
                        |this, _, cx| this.refresh_claude_drawer(cx),
                    )),
            )
            .when(gathered.located.ambiguous, |col| {
                col.child(self.claude_note(tr(
                    "The profile is unknown, so only this repository's servers are shown and their status is not checked.",
                )))
            })
            .when(drawer.connectors.is_empty(), |col| {
                col.child(self.claude_note(tr("No MCP servers configured")))
            })
            .children(drawer.connectors.iter().map(|connector| self.render_claude_connector(connector)))
            .when(!gathered.configured.notes.is_empty(), |col| {
                col.child(self.claude_note(trf(
                    "{} config files could not be read",
                    &[&gathered.configured.notes.len()],
                )))
            })
            .when_some(
                match &drawer.mcp {
                    Mcp::Failed(error) => Some(error.to_string()),
                    Mcp::Idle | Mcp::Listed(_) => None,
                },
                |col, why| col.child(self.claude_note(trf("Could not check the servers: {}", &[&why]))),
            )
    }

    fn render_claude_changes(&self, pr: Option<&PrRow>, cx: &mut Context<Self>) -> Div {
        let url = pr.map(|pr| pr.url.clone());
        div()
            .debug_selector(|| "claude-drawer-changes".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.claude_heading(trk("Changes")))
            .child(match pr {
                Some(pr) => div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .child(format!("#{} {}", pr.number, pr.title)),
                    )
                    .child(self.claude_note(trf(
                        "{} · +{} −{} · {} files · {}",
                        &[
                            &tr(pr.state),
                            &pr.additions,
                            &pr.deletions,
                            &pr.changed_files,
                            &pr.checks,
                        ],
                    ))),
                None => self.claude_note(tr("No pull request for this branch")),
            })
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(self.claude_button(
                        "claude-drawer-open-pr",
                        trk("Open pull request"),
                        url.is_some(),
                        cx,
                        move |_, _, cx| {
                            if let Some(url) = &url {
                                cx.open_url(url);
                            }
                        },
                    ))
                    .child(self.claude_button(
                        "claude-drawer-review",
                        trk("Review changes"),
                        true,
                        cx,
                        |this, window, cx| {
                            // The review opens under the drawer's scrim otherwise.
                            this.close_claude_drawer(cx);
                            this.open_review(window, cx);
                        },
                    )),
            )
    }

    fn render_claude_conversation(
        &self,
        chat: &[crate::remote::chat::ChatEntry],
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let last_reply = chat.iter().rev().find_map(|entry| match entry {
            crate::remote::chat::ChatEntry::Assistant { text } => Some(text.clone()),
            _ => None,
        });
        let section = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.claude_heading(trk("Conversation")))
                    .when_some(last_reply, |row, text| {
                        row.child(self.claude_button(
                            "claude-drawer-copy-reply",
                            trk("Copy reply"),
                            true,
                            cx,
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            },
                        ))
                    }),
            )
            .child(
                div().flex().flex_wrap().gap(px(4.)).children(
                    ["/status", "/compact", "/clear"]
                        .into_iter()
                        .enumerate()
                        .map(|(idx, cmd)| {
                            div()
                                .id(("claude-quick-cmd", idx))
                                .px(px(8.))
                                .py(px(2.))
                                .rounded(px(corners::control()))
                                .border_1()
                                .border_color(rgb(theme.active))
                                .bg(rgb(theme.background))
                                .text_xs()
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(theme.hover())))
                                .child(cmd)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.send_quick_text(cmd, cx);
                                }))
                        }),
                ),
            );
        if chat.is_empty() {
            return section.child(self.claude_note(tr("No chat messages recorded yet.")));
        }
        let preview_turns: Vec<_> = chat
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    crate::remote::chat::ChatEntry::User { .. }
                        | crate::remote::chat::ChatEntry::Assistant { .. }
                        | crate::remote::chat::ChatEntry::Tool { .. }
                )
            })
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        section.children(preview_turns.into_iter().map(|entry| {
            let (tag, color, preview) = match entry {
                crate::remote::chat::ChatEntry::User { text } => (
                    tr("You"),
                    theme.primary(),
                    text.chars().take(160).collect::<String>(),
                ),
                crate::remote::chat::ChatEntry::Assistant { text } => (
                    tr("Agent"),
                    theme.foreground,
                    text.chars().take(220).collect::<String>(),
                ),
                crate::remote::chat::ChatEntry::Tool { name, outcome, .. } => {
                    (tr("Tool"), theme.muted, format!("{name} ({outcome})"))
                }
                crate::remote::chat::ChatEntry::Note { text } => {
                    (tr("Note"), theme.muted, text.chars().take(120).collect())
                }
            };
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.background))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(tag),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(preview),
                )
        }))
    }

    fn render_claude_body(&self, drawer: &ClaudeDrawer, cx: &mut Context<Self>) -> Div {
        let body = div().flex().flex_col().gap(px(6.)).px(px(12.)).pb(px(12.));
        match &drawer.session {
            // The commands are typed into the pane, so they work on any host.
            Shown::NotLocal => body
                .child(div().pt(px(10.)).child(tr(
                    "Claude session details read this computer's files; this window shows another computer",
                )))
                .child(self.render_claude_commands(cx)),
            Shown::Loading => body
                .child(self.render_claude_environment(drawer))
                .child(self.claude_note(tr("Reading the session…"))),
            Shown::None(none) => body
                .child(self.render_claude_environment(drawer))
                .when(!drawer.chat.is_empty(), |col| {
                    col.child(self.render_claude_conversation(&drawer.chat, cx))
                })
                .when(drawer.chat.is_empty(), |col| {
                    col.child(
                        div()
                            .debug_selector(|| "claude-drawer-no-session".into())
                            .pt(px(10.))
                            .child(match none {
                                NoSession::Unreadable => tr("The session's files could not be read"),
                                NoSession::NoPane
                                | NoSession::NotClaude
                                | NoSession::NoTranscript => {
                                    tr("No Claude Code session in this pane")
                                }
                            }),
                    )
                })
                .child(self.render_claude_changes(drawer.pr.as_ref(), cx)),
            Shown::Session(gathered) => body
                .child(self.render_claude_environment(drawer))
                .child(self.render_claude_context(drawer, gathered))
                .children(self.render_claude_activity(&gathered.activity))
                .child(self.render_claude_conversation(&drawer.chat, cx))
                .child(self.render_claude_commands(cx))
                .child(self.render_claude_connectors(drawer, gathered, cx))
                .child(self.render_claude_changes(drawer.pr.as_ref(), cx)),
        }
    }

    /// The drawer, or nothing while it is closed; `DrawerView` draws it.
    pub(super) fn render_claude_drawer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawer = self.claude_drawer.as_ref()?;
        let theme = &self.theme;
        let width = drawer_width(RightBarItem::Claude).unwrap_or(0.45);
        let close = div()
            .id("claude-drawer-close")
            .debug_selector(|| "claude-drawer-close".into())
            .flex()
            .items_center()
            .justify_center()
            .size(px(32.))
            .rounded(px(corners::control()))
            .cursor_pointer()
            .tooltip(self.hint(tr("Close")))
            .hover(|style| style.bg(rgb(theme.hover())))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(14.))
                    .text_color(rgb(crate::icons::tint_for("icons/x.svg", theme.subtext()))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_claude_drawer(cx);
            }));
        let panel = div()
            .id("claude-drawer")
            .debug_selector(|| "claude-drawer".into())
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(relative(width))
            .flex()
            .flex_col()
            .bg(rgb(theme.surface))
            .text_color(rgb(theme.foreground))
            .text_sm()
            .border_l_1()
            .border_color(rgb(crate::popup_style::hairline(theme)))
            .shadow(crate::popup_style::shadow())
            .occlude()
            .when_some(drawer.focus.as_ref(), |panel, focus| {
                let focus = focus.clone();
                let escape_focus = focus.clone();
                panel
                    .track_focus(&focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, _, window, cx| window.focus(&focus, cx)),
                    )
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        // Only while the drawer has the keyboard: with focus in
                        // a pane, Escape stays the pane's.
                        if event.keystroke.key == "escape"
                            && !event.keystroke.modifiers.modified()
                            && escape_focus.is_focused(window)
                        {
                            cx.stop_propagation();
                            this.claude_drawer_escape(window, cx);
                        }
                    }))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .px(px(12.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(rgb(theme.active))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(RightBarItem::Claude.label())),
                    )
                    .child(close),
            )
            .child(
                div()
                    .id("claude-drawer-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.render_claude_body(drawer, cx)),
            )
            .with_animation(
                "claude-drawer-slide",
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| panel.right(relative(-width * (1. - delta))),
            );
        Some(
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .id("claude-drawer-scrim")
                        .debug_selector(|| "claude-drawer-scrim".into())
                        .absolute()
                        .size_full()
                        .bg(hsla(0., 0., 0., 0.32))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
                .child(panel)
                .into_any_element(),
        )
    }
}
