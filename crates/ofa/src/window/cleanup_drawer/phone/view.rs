//! What the drawer shows of a phone's clean up: the countdown with Cancel,
//! and the latest refusal.
use super::{
    super::{CleanupDrawer, removal::Requester},
    HerdrWindow, Pending,
};
use crate::{
    config::corners,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// "Clean up from PHONE starts in N s", with Cancel.
    pub(in super::super) fn render_cleanup_starting(
        &self,
        pending: &Pending,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(|| "cleanup-phone-starting".into())
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match &pending.requester {
                        Requester::Phone(device) => trf(
                            "Clean up from {} starts in {} s",
                            &[device, &pending.starts_in],
                        ),
                        requester => trf(
                            "{} starts in {} s",
                            &[&requester.label(), &pending.starts_in],
                        ),
                    }),
            )
            .child(
                div()
                    .id("cleanup-phone-cancel")
                    .debug_selector(|| "cleanup-phone-cancel".into())
                    .flex_none()
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.hover())))
                    .child(tr("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_phone_cleanup(cx))),
            )
    }

    /// Why the latest request from a phone was not taken, until one is.
    pub(in super::super) fn render_cleanup_phone_refused(
        &self,
        drawer: &CleanupDrawer,
    ) -> Option<Div> {
        let refused = drawer.phone.latest()?;
        Some(
            div()
                .debug_selector(|| "cleanup-phone-refused".into())
                .px(px(12.))
                .py(px(6.))
                .text_xs()
                .text_color(rgb(self.theme.muted))
                .child(trf(
                    "Refused a clean up from {} at {}: {}",
                    &[&refused.device, &refused.at, &refused.message],
                )),
        )
    }
}
