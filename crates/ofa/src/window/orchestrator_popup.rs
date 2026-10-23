//! The orchestrator shown beside the window's content, in half its width, with
//! a button that makes it the full tab. The view is the tab's own, so its
//! state and events are the tab's.
use super::HerdrWindow;
use crate::i18n::tr;
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// The panel, or nothing while no popup is open or its view is not ready.
    pub(super) fn render_orchestrator_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.orchestrator_popup?.tab();
        let view = self.orchestrators.get(&id)?.view.clone();
        let theme = &self.theme;
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .py(px(3.))
                .rounded_md()
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.active)))
                .child(label)
        };
        Some(
            div()
                .debug_selector(|| "orchestrator-popup".into())
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(relative(0.5))
                .flex()
                .flex_col()
                .bg(rgb(theme.surface))
                .border_l_1()
                .border_color(rgb(theme.active))
                .occlude()
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .p_2()
                        .child(
                            button("orchestrator-popup-full", tr("Full screen")).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.orchestrator_popup_full(window, cx);
                                }),
                            ),
                        )
                        .child(button("orchestrator-popup-close", tr("Close")).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.close_orchestrator_popup(window, cx);
                            }),
                        )),
                )
                .child(div().flex_1().min_h_0().child(view))
                .into_any_element(),
        )
    }
}
