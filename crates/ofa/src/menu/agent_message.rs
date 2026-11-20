//! Asks before typing one agent's message into another agent's pane. The
//! text came from a program in a terminal, so the user sees who sent it and
//! who gets it, and nothing is typed unless they say so.

use super::Page;
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow,
    agent_message::{
        AgentMessage,
        allow::Allowances,
        log::{self, Outcome},
    },
    fonts::StyledFont,
};
use gpui::{prelude::*, *};
use std::time::Instant;

impl HerdrWindow {
    /// Shows the question for `message`; false when another page holds the
    /// window.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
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

    /// Types `message` into its agent now, if the connection still shows
    /// that agent.
    pub(crate) fn deliver_agent_message(&self, message: &AgentMessage) -> crate::Result<()> {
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
    }

    /// Types the message into its agent, or keeps the question open with
    /// the reason it could not be sent.
    pub(crate) fn confirm_agent_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = &self.menu.agent_message else {
            return;
        };
        match self.deliver_agent_message(message) {
            Ok(()) => {
                if let Some(message) = self.menu.agent_message.take() {
                    log::record_in_background(message.entry(Outcome::Sent, None), cx);
                    if message.allow_hour {
                        cx.default_global::<Allowances>()
                            .grant(&message, Instant::now());
                    }
                }
                self.dismiss_menu(window, cx);
            }
            Err(error) => {
                if let Some(message) = &mut self.menu.agent_message {
                    let note = error.to_string();
                    log::record_in_background(
                        message.entry(Outcome::Failed, Some(note.clone())),
                        cx,
                    );
                    message.error = Some(note);
                }
                cx.notify();
            }
        }
    }

    /// Records a question closed unanswered, as the window dismisses it.
    pub(crate) fn decline_agent_message(&mut self, cx: &mut Context<Self>) {
        if let Some(message) = self.menu.agent_message.take() {
            log::record_in_background(message.entry(Outcome::Declined, None), cx);
        }
    }

    pub(crate) fn toggle_message_allow(&mut self, cx: &mut Context<Self>) {
        if let Some(message) = &mut self.menu.agent_message
            && message.sender_pane().is_some()
        {
            message.allow_hour = !message.allow_hour;
            cx.notify();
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
                .rounded(px(crate::config::corners::control()))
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
                        .rounded(px(crate::config::corners::control()))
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
            .when(message.sender_pane().is_some(), |panel| {
                panel.child(
                    div()
                        .id("agent-message-allow")
                        .debug_selector(|| "agent-message-allow".into())
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(8.))
                        .cursor_pointer()
                        .text_color(rgb(theme.muted))
                        .child(crate::toggles::checkbox(
                            theme,
                            self.config.ui.size + 2.,
                            message.allow_hour,
                        ))
                        .child(tr("Allow this agent to message that one for an hour"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_message_allow(cx))),
                )
            })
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
