//! Drawing a chat: the agent's header, its conversation as a list that
//! keeps to the newest message, and the box to write in.
use super::{
    Key, Row, Target,
    diff::{Diff, Sign},
    transcript::Outcome,
};
use crate::{
    HerdrWindow,
    fonts::StyledFont,
    i18n::{tr, trf},
    icons::{AgentIcon, tint_rgba},
};
use gpui::{prelude::*, *};
use herdr_client::protocol::AgentStatus;

/// The widest a conversation's column grows, so long lines stay readable.
const COLUMN: f32 = 820.;

impl HerdrWindow {
    /// Tells the list how many rows there are: rows added at the end are
    /// spliced in so it keeps following the newest, and the last row is
    /// measured again, since a reply grows while it is written.
    fn sync_chat_list(&mut self, key: &Key) {
        let count = self.chats.chats.get(key).map_or(0, |chat| chat.rows.len());
        match &self.chats.listed {
            Some((listed, before)) if listed == key && *before <= count => {
                let start = before.saturating_sub(1);
                self.chats.list.splice(start..*before, count - start);
            }
            _ => self.chats.list.reset(count),
        }
        self.chats.listed = Some((key.clone(), count));
    }

    fn status_label(&self, status: AgentStatus) -> (&'static str, u32) {
        let theme = &self.theme;
        match status {
            AgentStatus::Working => (tr("Working"), theme.ink(theme.palette[3])),
            AgentStatus::Blocked => (tr("Waiting for you"), theme.ink(theme.palette[1])),
            AgentStatus::Idle | AgentStatus::Done => (tr("Ready"), theme.ink(theme.palette[2])),
            AgentStatus::Unknown => ("", theme.muted),
        }
    }

    pub(super) fn chat_button(&self, label: &'static str, selector: &'static str) -> Stateful<Div> {
        let theme = &self.theme;
        let button = div()
            .id(selector)
            .debug_selector(move || selector.into())
            .flex_none()
            .px(px(10.))
            .py(px(4.))
            .rounded(px(crate::config::corners::control()))
            .child(label);
        crate::button_style::tinted(button, theme, crate::button_style::accent(theme), true)
    }

    fn chat_header(&self, target: &Target, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (status, color) = self.status_label(target.status);
        let icon = AgentIcon::Claude.path();
        div()
            .flex_none()
            .px(px(16.))
            .py(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                svg()
                    .path(icon)
                    .size(px(18.))
                    .flex_none()
                    .text_color(tint_rgba(icon, rgb(theme.foreground))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(target.title.clone().unwrap_or_else(|| "Claude Code".into())),
                    )
                    .when(!status.is_empty(), |column| {
                        column.child(
                            div()
                                .debug_selector(|| "chat-status".into())
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_color(rgb(theme.muted))
                                .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
                                .child(status),
                        )
                    }),
            )
            .child(
                self.chat_button(tr("Terminal"), "chat-show-terminal")
                    .tooltip(self.hint(tr("Show this agent's terminal instead")))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.show_chat_terminal(window, cx)),
                    ),
            )
    }

    /// Opens or closes a tool row's diff, measuring only that row again.
    fn toggle_chat_diff(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(key) = self.chats.shown.as_ref().map(|target| target.key.clone()) else {
            return;
        };
        let Some(chat) = self.chats.chats.get_mut(&key) else {
            return;
        };
        if !chat.expanded.remove(&seq) {
            chat.expanded.insert(seq);
        }
        // Found by its number now: a read may have moved it since the click.
        if let Some(index) = chat
            .rows
            .iter()
            .position(|row| matches!(row, Row::Tool { seq: at, .. } if *at == seq))
        {
            self.chats.list.splice(index..index + 1, 1);
        }
        cx.notify();
    }

    /// An open diff: removed lines red, added green, and what was left out.
    fn chat_diff(&self, diff: &Diff) -> Div {
        let theme = &self.theme;
        let left_out = (diff.added + diff.removed).saturating_sub(diff.lines.len());
        div()
            .debug_selector(|| "chat-diff".into())
            .flex()
            .flex_col()
            .py(px(4.))
            .text_font(&self.config.terminal)
            .children(diff.lines.iter().map(|(sign, text)| {
                let (mark, color) = match sign {
                    Sign::Added => ('+', theme.ink(theme.palette[2])),
                    Sign::Removed => ('\u{2212}', theme.ink(theme.palette[1])),
                };
                div()
                    .px(px(8.))
                    .truncate()
                    .bg(rgb(color).opacity(0.12))
                    .text_color(rgb(color))
                    .child(format!("{mark} {text}"))
            }))
            .when(diff.clipped && left_out > 0, |column| {
                column.child(
                    div()
                        .px(px(8.))
                        .text_color(rgb(theme.muted))
                        .child(trf("{} more lines", &[&left_out])),
                )
            })
    }

    fn chat_row(
        &self,
        row: &Row,
        index: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let bubble = |text: String, mine: bool, faded: bool| {
            div()
                .w_full()
                .flex()
                .when(mine, |line| line.justify_end())
                .child(
                    div()
                        .max_w(relative(0.85))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(crate::config::corners::scaled(12.)))
                        .when(mine, |bubble| {
                            bubble.bg(crate::menu::accent(theme).opacity(0.22))
                        })
                        .when(faded, |bubble| bubble.opacity(0.6))
                        .child(text),
                )
        };
        let content = match row {
            Row::User(text) => bubble(text.clone(), true, false).into_any_element(),
            Row::Sending(text) => bubble(text.clone(), true, true).into_any_element(),
            Row::Assistant(lines) => div()
                .w_full()
                .px(px(4.))
                .child(crate::release_notes::render(
                    "chat-reply",
                    lines,
                    theme,
                    &self.config.terminal,
                ))
                .into_any_element(),
            Row::Tool {
                name,
                detail,
                diff,
                outcome,
                seq,
            } => {
                let (mark, color) = match outcome {
                    Outcome::Running => ("\u{2026}", theme.muted),
                    Outcome::Done => ("\u{2713}", theme.ink(theme.palette[2])),
                    Outcome::Failed => ("\u{2717}", theme.ink(theme.palette[1])),
                };
                let line = div()
                    .w_full()
                    .px(px(10.))
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(crate::config::corners::small()))
                    .bg(rgb(theme.active).opacity(0.5))
                    .text_color(rgb(theme.muted))
                    .child(
                        div()
                            .flex_none()
                            .w(px(12.))
                            .text_color(rgb(color))
                            .child(mark),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_font(&self.config.terminal)
                            .child(detail.clone()),
                    )
                    .when_some(diff.as_ref(), |line, diff| {
                        line.child(
                            div()
                                .flex_none()
                                .text_font(&self.config.terminal)
                                .child(format!("+{} \u{2212}{}", diff.added, diff.removed)),
                        )
                    });
                match diff {
                    // A row stays one line until its diff is opened.
                    Some(diff) if !diff.lines.is_empty() => {
                        let seq = *seq;
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                line.id(("chat-tool", index))
                                    .debug_selector(|| "chat-tool-diff".into())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_chat_diff(seq, cx);
                                    })),
                            )
                            .when(expanded, |column| column.child(self.chat_diff(diff)))
                            .into_any_element()
                    }
                    _ => line.into_any_element(),
                }
            }
            Row::Note(text) => div()
                .w_full()
                .flex()
                .justify_center()
                .text_color(rgb(theme.muted))
                .child(text.clone())
                .into_any_element(),
        };
        div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(16.))
            .py(px(5.))
            .child(div().w_full().max_w(px(COLUMN)).child(content))
            .into_any_element()
    }

    fn chat_composer(&mut self, target: &Target, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let composer = self.composer(cx);
        composer.update(cx, |input, cx| {
            input.set_appearance(self.config.ui.clone(), theme.clone(), cx);
        });
        let blocked = target.status == AgentStatus::Blocked;
        let field = div().flex_1().min_w_0().child(composer);
        let question = blocked.then(|| self.chat_question(target)).flatten();
        let body = if let Some(prompt) = question {
            self.chat_question_card(prompt, field, cx)
        } else if blocked {
            div()
                .debug_selector(|| "chat-blocked".into())
                .flex_1()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .text_color(rgb(theme.ink(theme.palette[1])))
                        .child(tr(
                            "The agent is asking something only its terminal can answer.",
                        )),
                )
                .child(
                    self.chat_button(tr("Answer in terminal"), "chat-answer")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.answer_in_terminal(window, cx)),
                        ),
                )
        } else {
            div()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(field)
                .child(
                    self.chat_button(tr("Send"), "chat-send")
                        .on_click(cx.listener(|this, _, _, cx| this.send_chat(cx))),
                )
        };
        // Shrinks in a short window so a question card's menu scrolls instead
        // of pushing the composer off screen.
        div()
            .min_h_0()
            .w_full()
            .flex()
            .justify_center()
            .px(px(16.))
            .pb(px(14.))
            .pt(px(6.))
            .child(
                div()
                    .w_full()
                    .max_w(px(COLUMN))
                    .flex()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(crate::config::corners::scaled(14.)))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.background))
                    .child(body),
            )
    }

    /// `terminal` with a button over its corner that shows its agent as a
    /// chat again, when the user switched that agent to its terminal. It
    /// sits at the foot: the top corner holds the pane's close button.
    pub(crate) fn with_chat_return(
        &mut self,
        terminal: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(key) = self.chat_left() else {
            return terminal;
        };
        div()
            .relative()
            .size_full()
            .flex()
            .child(terminal)
            .child(
                div().absolute().bottom(px(8.)).right(px(12.)).child(
                    self.chat_button(tr("Chat"), "chat-return")
                        .bg(rgb(self.theme.background))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.chats.wants_chat.insert(key.clone(), true);
                            this.poll_chats(window, cx);
                        })),
                ),
            )
            .into_any_element()
    }

    /// The chat drawn where the terminal would be.
    pub(crate) fn render_chat(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.shown_chat()?.clone();
        self.sync_chat_list(&target.key);
        let theme = self.theme.clone();
        let empty = self
            .chats
            .chats
            .get(&target.key)
            .is_none_or(|chat| chat.rows.is_empty());
        let conversation = if empty {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(theme.muted))
                .child(tr("Write a message to start."))
                .into_any_element()
        } else {
            list(
                self.chats.list.clone(),
                cx.processor(|this, index: usize, _, cx| {
                    this.chats
                        .shown
                        .as_ref()
                        .and_then(|target| this.chats.chats.get(&target.key))
                        .and_then(|chat| {
                            let row = chat.rows.get(index)?;
                            let open =
                                matches!(row, Row::Tool { seq, .. } if chat.expanded.contains(seq));
                            Some((row, open))
                        })
                        .map_or_else(
                            || div().into_any_element(),
                            |(row, open)| this.chat_row(row, index, open, cx),
                        )
                }),
            )
            .flex_1()
            .min_h_0()
            .py(px(10.))
            .into_any_element()
        };
        let header = self.chat_header(&target, cx);
        let composer = self.chat_composer(&target, cx);
        Some(
            div()
                .debug_selector(|| "chat".into())
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(theme.background))
                .text_color(rgb(theme.foreground))
                .text_font(&self.config.ui)
                .text_size(px(self.config.ui.size))
                .child(header)
                .child(conversation)
                .child(composer)
                .into_any_element(),
        )
    }
}
