//! Asks before linking an agent's tab to a Discord channel. The request came
//! from a program in a terminal, and a link lets allowed users in that
//! channel type into the agent, so nothing is linked unless the user says so.

use super::Page;
use crate::i18n::{tr, trf};
use crate::{HerdrWindow, discord::PendingLink, fonts::StyledFont};
use gpui::{prelude::*, *};

/// The question being shown, with why the last answer did not link.
#[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
pub(crate) struct Question {
    error: Option<String>,
    pending: PendingLink,
}

impl HerdrWindow {
    /// Shows the question for `pending`; false when another page holds the
    /// window.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn ask_to_link_discord(
        &mut self,
        pending: PendingLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.menu.page.is_some() || !self.open_menu(window, cx) {
            return false;
        }
        self.menu.discord_link = Some(Question {
            error: None,
            pending,
        });
        self.menu.page = Some(Page::DiscordLink);
        cx.notify();
        true
    }

    /// Links the tab and closes the question, or keeps it open with the
    /// reason the tab could not be linked.
    pub(crate) fn confirm_discord_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &self.menu.discord_link else {
            return;
        };
        match crate::discord::confirm_link(self, &question.pending, cx) {
            Ok(_) => self.dismiss_menu(window, cx),
            Err(error) => {
                if let Some(question) = &mut self.menu.discord_link {
                    question.error = Some(error.to_string());
                }
                cx.notify();
            }
        }
    }

    pub(in crate::menu) fn render_discord_link(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(question) = &self.menu.discord_link else {
            return div();
        };
        let link = &question.pending.link;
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
            .debug_selector(|| "discord-link".into())
            .child(div().p(px(8.)).font_weight(FontWeight::SEMIBOLD).child(trf(
                "Link {} to Discord channel {}?",
                &[&question.pending.label, &link.channel],
            )))
            .child(div().p(px(8.)).text_color(rgb(theme.muted)).child(tr(
                "Allowed users in that channel can type into this agent, and its status changes are posted there. The link lasts until OFA quits.",
            )))
            .children(question.error.clone().map(|error| {
                div()
                    .debug_selector(|| "discord-link-error".into())
                    .mx(px(8.))
                    .p(px(8.))
                    .rounded(px(crate::config::corners::control()))
                    .bg(rgb(theme.active))
                    .text_font(&self.config.terminal)
                    .child(error)
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .p(px(8.))
                    .child(
                        button("discord-link-yes", tr("Yes"), true).on_click(cx.listener(
                            |this, _, window, cx| {
                                cx.stop_propagation();
                                this.confirm_discord_link(window, cx);
                            },
                        )),
                    )
                    .child(
                        button("discord-link-no", tr("No"), false).on_click(cx.listener(
                            |this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss_menu(window, cx);
                            },
                        )),
                    ),
            )
    }
}
