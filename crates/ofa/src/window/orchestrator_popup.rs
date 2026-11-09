//! The orchestrator shown as a drawer that slides in from the right, the
//! window's full height and as wide as its page needs (never more than 70%
//! of the window), with a button that makes it the full tab. The view is the
//! tab's own, so its state and events are the tab's. The rest of the window
//! dims behind it; a click there, Escape, or Close shuts it, while the right
//! bar stays usable so another of its pages replaces this one.
use super::HerdrWindow;
use crate::{config::corners, i18n::tr};
use gpui::{prelude::*, *};
use std::time::Duration;

/// How long the drawer takes to slide in.
const SLIDE: Duration = Duration::from_millis(180);

impl HerdrWindow {
    /// The drawer, or nothing while no popup is open or its view is not ready.
    pub(super) fn render_orchestrator_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let popup = self.orchestrator_popup?;
        let view = self.orchestrators.get(&popup.tab())?.view.clone();
        let theme = &self.theme;
        let button = |id: &'static str, icon: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded(px(corners::control()))
                .text_color(rgb(theme.subtext()))
                .cursor_pointer()
                // The icon says what it does; the name shows on hover.
                .tooltip(self.hint(label))
                .hover(|style| {
                    style
                        .bg(rgb(theme.hover()))
                        .text_color(rgb(theme.foreground))
                })
                .child(
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .text_color(rgb(crate::icons::tint_for(icon, theme.subtext()))),
                )
        };
        let width = popup.width();
        let escape_view = view.clone();
        let panel = div()
            .id("orchestrator-popup")
            .debug_selector(|| "orchestrator-popup".into())
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(relative(width))
            .flex()
            .flex_col()
            .bg(rgb(theme.surface))
            // Flush to the window's right edge, so only its open side has the
            // popups' hairline, square corners, and their shadow.
            .border_l_1()
            .border_color(rgb(crate::popup_style::hairline(theme)))
            .shadow(crate::popup_style::shadow())
            .occlude()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                // Escape is the drawer's only when the view's list has the
                // keyboard: a field or dialog of the view takes it first.
                let view = escape_view.read(cx);
                if event.keystroke.key == "escape"
                    && !event.keystroke.modifiers.modified()
                    && view.focus_handle().is_focused(window)
                    && !view.has_dialog()
                {
                    cx.stop_propagation();
                    this.close_orchestrator_popup(window, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap(px(2.))
                    .px(px(8.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(rgb(theme.active))
                    .child(
                        button(
                            "orchestrator-popup-full",
                            "icons/window-maximize.svg",
                            tr("Full screen"),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.orchestrator_popup_full(window, cx);
                        })),
                    )
                    .child(
                        button("orchestrator-popup-close", "icons/x.svg", tr("Close")).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.close_orchestrator_popup(window, cx);
                            }),
                        ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(view))
            .with_animation(
                ElementId::Name(format!("orchestrator-popup-slide-{:?}", popup.tab()).into()),
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| panel.right(relative(-width * (1. - delta))),
            );
        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right(px(self.right_bar_width()))
                .child(
                    div()
                        .id("orchestrator-popup-scrim")
                        .debug_selector(|| "orchestrator-popup-scrim".into())
                        .absolute()
                        .size_full()
                        .bg(hsla(0., 0., 0., 0.32))
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.close_orchestrator_popup(window, cx);
                            }),
                        ),
                )
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
