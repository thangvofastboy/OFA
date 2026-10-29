//! The Add Device dialog's frame: one title and the platform's own form for
//! adding a host beneath it.

use crate::HerdrWindow;
use crate::i18n::tr;
use gpui::{prelude::*, *};

/// The dialog's width when there is room.
pub(in crate::menu) const WIDTH: f32 = 640.;
/// The dialog's height: room for the SSH form with its nearby list. A form
/// taller than that scrolls inside.
pub(in crate::menu) const HEIGHT: f32 = 620.;

/// The Devices picker's line under "Add Device…".
pub(super) fn add_device_offer() -> &'static str {
    if cfg!(windows) {
        tr("Attach to Herdr in a WSL distribution")
    } else {
        tr("Set up a remote host over SSH")
    }
}

impl HerdrWindow {
    /// The whole dialog: the shared header and `pane`, which draws its own
    /// body and footer. `selector` and `close` keep each form's
    /// own debug names for its frame and Close button.
    pub(in crate::menu) fn add_device_frame(
        &self,
        selector: &'static str,
        close: &'static str,
        pane: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let header = div()
            .debug_selector(|| "device-setup-header".into())
            .flex_none()
            .p(px(16.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(self.config.ui.size * 1.35))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Add Device")),
            )
            .child(
                div()
                    .id(close)
                    .debug_selector(move || close.into())
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .rounded(px(crate::config::corners::control()))
                    .hover(|s| s.bg(rgb(theme.active)))
                    .child(tr("Close"))
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_menu(window, cx))),
            );
        let body = div().flex_1().min_h_0().flex();
        div()
            .debug_selector(move || selector.into())
            .flex_1()
            .flex()
            .flex_col()
            .min_h_0()
            .child(header)
            .child(
                body.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(pane),
                ),
            )
    }
}
