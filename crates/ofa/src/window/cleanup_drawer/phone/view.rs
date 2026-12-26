//! What the drawer shows of a phone's clean up: the countdown with Cancel,
//! and the latest refusal. An automatic run after a scan shows its own
//! countdown, with "Review instead" beside Cancel.
use super::{
    super::{CleanupDrawer, pick::Size, removal::Requester},
    HerdrWindow, Pending,
};
use crate::housekeeping::Trigger;
use crate::{
    config::corners,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// "Clean up from PHONE starts in N s", with Cancel; an automatic run
    /// after a scan says what it deletes, and offers "Review instead".
    pub(in super::super) fn render_cleanup_starting(
        &self,
        pending: &Pending,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let after_scan = pending.requester == Requester::Auto(Trigger::AfterScan);
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_none()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.hover())))
        };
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
                        _ if after_scan => self.after_scan_line(pending),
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
            .when(after_scan, |row| {
                row.child(
                    button("cleanup-auto-review")
                        .child(tr("Review instead"))
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_auto_cleanup(true, cx))),
                )
            })
            .child(
                button("cleanup-phone-cancel")
                    .child(tr("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_auto_cleanup(false, cx))),
            )
    }

    /// "Deleting N AI-picked items (about SIZE) in S s", sized from the scan.
    fn after_scan_line(&self, pending: &Pending) -> String {
        let mut size = Size::default();
        if let Some(listing) = self.cleanup_drawer.as_ref().and_then(|d| d.listing()) {
            for &id in &pending.ids {
                size.add(listing.item_size(id));
            }
        }
        trf(
            "Deleting {} AI-picked items (about {}) in {} s",
            &[&pending.ids.len(), &size.text(), &pending.starts_in],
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
