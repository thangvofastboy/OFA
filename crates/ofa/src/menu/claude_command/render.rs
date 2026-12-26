//! The question a Claude command asks before typing: the host, the tab and
//! the exact text, in the danger color when it removes or replaces something.

use crate::i18n::{tr, trf};
use crate::{HerdrWindow, claude_commands::Danger, fonts::StyledFont};
use gpui::{prelude::*, *};

impl HerdrWindow {
    pub(in crate::menu) fn render_claude_command(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(question) = &self.menu.claude_command else {
            return div();
        };
        let prepared = &question.prepared;
        let destructive = prepared.rendered.danger == Danger::Destructive;
        let danger = super::super::danger(theme);
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .p(px(8.))
                .rounded(px(crate::config::corners::control()))
                .when(primary, |button| button.bg(rgb(theme.active)))
                .when(primary && destructive, |button| button.text_color(danger))
                .when(!primary, |button| button.hover(|s| s.bg(rgb(theme.active))))
                .cursor_pointer()
                .child(label)
        };
        let tab = if prepared.place.tab.is_empty() {
            prepared.place.tab_id.clone()
        } else {
            prepared.place.tab.clone()
        };
        let warnings = destructive
            .then(|| tr("This command removes, replaces or updates something. Check the text first."))
            .into_iter()
            .chain([
                tr("Anything not yet sent in Claude's prompt is sent with it, and a picker open in that pane takes the text instead."),
                tr("OFA checks the agent again just before typing, but a question Claude has only just asked may not have reached OFA yet."),
            ]);
        div()
            .debug_selector(|| "claude-command".into())
            .child(div().p(px(8.)).font_weight(FontWeight::SEMIBOLD).child(trf(
                "Type this into Claude on {}, tab {}?",
                &[&prepared.place.host, &tab],
            )))
            .child(
                div().px(px(8.)).child(
                    div()
                        .debug_selector(|| "claude-command-text".into())
                        .rounded(px(crate::config::corners::control()))
                        .bg(rgb(theme.active))
                        .when(destructive, |text| {
                            text.border_1().border_color(danger).text_color(danger)
                        })
                        .px(px(10.))
                        .py(px(6.))
                        // A Custom word can be 200 characters with no space:
                        // it wraps mid-word, so all of it shows.
                        .min_w_0()
                        .whitespace_normal()
                        .text_font(&self.config.terminal)
                        .child(prepared.rendered.text.clone()),
                ),
            )
            .when(prepared.opens_in_pane, |page| {
                page.child(
                    div()
                        .debug_selector(|| "claude-command-in-pane".into())
                        .px(px(8.))
                        .pt(px(8.))
                        .text_color(rgb(theme.muted))
                        .child(tr("This opens in Claude's pane; continue there.")),
                )
            })
            .children(warnings.map(|warning| {
                div()
                    .px(px(8.))
                    .pt(px(8.))
                    .text_color(rgb(theme.muted))
                    .child(warning)
            }))
            .children(question.error.clone().map(|error| {
                div()
                    .debug_selector(|| "claude-command-error".into())
                    .mx(px(8.))
                    .mt(px(8.))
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
                    .child(button("claude-command-send", tr("Type it"), true).on_click(
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.confirm_claude_command(window, cx);
                        }),
                    ))
                    .child(
                        button("claude-command-cancel", tr("Cancel"), false).on_click(cx.listener(
                            |this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss_menu(window, cx);
                            },
                        )),
                    ),
            )
    }
}
