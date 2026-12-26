//! Chips that open the palette on one plugin's commands for the pane the
//! drawer shows: the palette is where they are typed, asked about and
//! refused.
use crate::{HerdrWindow, claude_commands::Group, config::corners, i18n::tr};
use gpui::{prelude::*, *};

impl HerdrWindow {
    pub(super) fn render_claude_commands(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(|| "claude-drawer-commands".into())
            .flex()
            .flex_col()
            .child(self.claude_title(tr("Commands")))
            .child(div().flex().flex_wrap().gap(px(4.)).children(
                Group::ALL.iter().enumerate().map(|(index, &group)| {
                    div()
                        .id(("claude-drawer-command-group", index))
                        .debug_selector(move || format!("claude-drawer-commands-{index}"))
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(corners::control()))
                        .border_1()
                        .border_color(rgb(theme.active))
                        .bg(rgb(theme.background))
                        .text_xs()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme.hover())))
                        .child(group.prefix())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_claude_group(group, window, cx);
                        }))
                }),
            ))
    }
}
