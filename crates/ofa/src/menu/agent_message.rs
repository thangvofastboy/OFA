//! Asks before typing one agent's message into another agent's pane. The
//! text came from a program in a terminal, so the user sees who sent it and
//! who gets it, and nothing is typed unless they say so.

use super::Page;
use crate::i18n::{tr, trf};
use crate::{HerdrWindow, agent_message::AgentMessage, fonts::StyledFont};
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// Shows the question for `message`; false when another page holds the
    /// window.
    pub(crate) fn ask_to_send_message(
        &mut self,
        message: AgentMessage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.menu.page.is_some() || !self.open_menu(window, cx) {
            return false;
        }
        self.menu.agent_message = Some(message);
        self.menu.page = Some(Page::AgentMessage);
        cx.notify();
        true
    }

    /// Types the message into its agent, or keeps the question open with
    /// the reason it could not be sent.
    pub(crate) fn confirm_agent_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = &self.menu.agent_message else {
            return;
        };
        let sent = (|| {
            if !self.input_ready() {
                return Err(crate::Error::StaleConnection);
            }
            let snapshot = self
                .live
                .snapshot
                .as_ref()
                .ok_or(crate::Error::NotConnected)?;
            message.check(snapshot)?;
            let handle = self.endpoints[self.selected_endpoint]
                .connection
                .handle
                .as_ref()
                .ok_or(crate::Error::NotConnected)?;
            handle.send_input(message.boot(), message.pane(), message.input())?;
            Ok(())
        })();
        match sent {
            Ok(()) => self.dismiss_menu(window, cx),
            Err(error) => {
                if let Some(message) = &mut self.menu.agent_message {
                    message.error = Some(error.to_string());
                }
                cx.notify();
            }
        }
    }

    pub(in crate::menu) fn render_agent_message(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(message) = &self.menu.agent_message else {
            return div();
        };
        let from = message
            .from
            .clone()
            .unwrap_or_else(|| tr("another agent").into());
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .p(px(8.))
                .rounded(px(crate::config::corners::CONTROL))
                .when(primary, |button| button.bg(rgb(theme.active)))
                .when(!primary, |button| button.hover(|s| s.bg(rgb(theme.active))))
                .cursor_pointer()
                .child(label)
        };
        div()
            .debug_selector(|| "agent-message".into())
            .child(div().p(px(8.)).font_weight(FontWeight::SEMIBOLD).child(trf(
                "{} wants to message {}",
                &[&from, &message.to],
            )))
            .child(
                div().px(px(8.)).child(
                    div()
                        .debug_selector(|| "agent-message-text".into())
                        .rounded(px(crate::config::corners::CONTROL))
                        .bg(rgb(theme.active))
                        .px(px(10.))
                        .py(px(6.))
                        .overflow_hidden()
                        .text_font(&self.config.terminal)
                        .child(message.text.clone()),
                ),
            )
            .child(div().p(px(8.)).text_color(rgb(theme.muted)).child(tr(
                "It is typed into that agent's terminal and submitted. Send it only if you trust it.",
            )))
            .children(message.error.clone().map(|error| {
                div()
                    .mx(px(8.))
                    .p(px(8.))
                    .bg(rgb(theme.active))
                    .child(error)
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .p(px(8.))
                    .child(
                        button("agent-message-send", tr("Send"), true).on_click(cx.listener(
                            |this, _, window, cx| {
                                cx.stop_propagation();
                                this.confirm_agent_message(window, cx);
                            },
                        )),
                    )
                    .child(
                        button("agent-message-cancel", tr("Cancel"), false).on_click(
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss_menu(window, cx);
                            }),
                        ),
                    ),
            )
    }
}
