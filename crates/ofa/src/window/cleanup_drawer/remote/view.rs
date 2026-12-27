//! What the drawer draws for an SSH device: its home folder's free space,
//! what is not offered there, and, in the confirmation, the device and
//! every item that will go.
use super::listing::{Shown, unavailable_text};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

use super::super::{pick::Listing, rows};

/// The confirmation's question: what goes, and on which device.
pub(in super::super) fn confirm_title(listing: &Listing) -> String {
    match listing.device() {
        Some(shown) => trf(
            "Delete {} items on {}?",
            &[&listing.chosen().len(), &shown.host],
        ),
        None => tr("Delete the selected items?").to_owned(),
    }
}

impl HerdrWindow {
    /// The device's free space and what it is not offered for.
    pub(in super::super) fn render_cleanup_device(&self, shown: &Shown) -> Div {
        let theme = &self.theme;
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(12.))
            .py(px(4.))
            .text_xs()
            .text_color(rgb(theme.subtext()))
            .when_some(shown.free_text(), |col, free| {
                col.child(
                    div()
                        .debug_selector(|| "cleanup-device-free".into())
                        .child(free),
                )
            })
            .child(
                div()
                    .debug_selector(|| "cleanup-device-unavailable".into())
                    .child(unavailable_text()),
            )
    }

    /// Every item the confirmation removes on the device, by name: the
    /// list scrolls rather than leave any out.
    pub(in super::super) fn render_cleanup_device_chosen(
        &self,
        listing: &Listing,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id("cleanup-confirm-device-items")
            .debug_selector(|| "cleanup-confirm-device-items".into())
            .flex()
            .flex_col()
            .gap(px(2.))
            .max_h(px(180.))
            .overflow_y_scroll()
            .p(px(6.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .text_xs()
            .children(listing.chosen().iter().map(|item| {
                div()
                    .truncate()
                    .text_color(rgb(theme.subtext()))
                    .child(rows::label(item.target()))
            }))
    }
}
