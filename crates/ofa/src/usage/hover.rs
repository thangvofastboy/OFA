//! The hover card for a usage segment: every window with its share, a bar in
//! its severity colour, and when it resets.

use super::{
    model::{Severity, Window as Limit, countdown},
    render::{calm, color},
};
use crate::{config::Theme, i18n::trf};
use gpui::{prelude::*, *};
use std::time::SystemTime;

const BAR_WIDTH: f32 = 110.;
const NAME_WIDTH: f32 = 64.;
const SHARE_WIDTH: f32 = 36.;

/// Owns what it draws, since a tooltip builder runs once per hover and the
/// card outlives the status bar's borrow of the report.
#[derive(Clone)]
struct UsageHover {
    title: SharedString,
    windows: Vec<Limit>,
    now: SystemTime,
    theme: Theme,
}

pub(super) fn tooltip(
    title: &str,
    windows: &[Limit],
    theme: &Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let title = SharedString::from(title.to_owned());
    let (windows, theme) = (windows.to_vec(), theme.clone());
    // `now` is read when the card opens, so the countdowns are not stale.
    move |_, cx| {
        let card = UsageHover {
            title: title.clone(),
            windows: windows.clone(),
            now: SystemTime::now(),
            theme: theme.clone(),
        };
        cx.new(|_| card).into()
    }
}

impl Render for UsageHover {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(crate::config::corners::control()))
            .shadow_md()
            .text_size(px(12.))
            .text_color(rgb(theme.foreground))
            .bg(rgb(theme.surface))
            .child(div().text_color(rgb(theme.muted)).child(self.title.clone()))
            .children(
                self.windows
                    .iter()
                    .map(|window| row(window, self.now, theme)),
            )
    }
}

/// `Weekly  41%  ▬▬▬▬` over `Resets 27/10 14:30 · in 4d 11h`.
fn row(window: &Limit, now: SystemTime, theme: &Theme) -> Div {
    let tint = color(Severity::from(window.used), theme, calm(theme));
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(NAME_WIDTH))
                        .flex_none()
                        .truncate()
                        .child(window.kind.shown().to_owned()),
                )
                .child(
                    div()
                        .w(px(SHARE_WIDTH))
                        .flex_none()
                        .text_color(rgb(tint))
                        .child(format!("{}%", window.percent())),
                )
                .child(
                    div()
                        .w(px(BAR_WIDTH))
                        .h(px(6.))
                        .flex_none()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(rgb(theme.active))
                        .child(
                            div()
                                .h_full()
                                .w(px(BAR_WIDTH * window.used / 100.))
                                .rounded_full()
                                .bg(rgb(tint)),
                        ),
                ),
        )
        .children(reset_text(window, now).map(|text| {
            div()
                .text_size(px(11.))
                .text_color(rgb(theme.muted))
                .child(text)
        }))
}

/// When the window resets, in local time, and how long that is from now.
pub(super) fn reset_text(window: &Limit, now: SystemTime) -> Option<String> {
    let at = window.resets_at?;
    let left = window.resets_in(now)?;
    let date = chrono::DateTime::<chrono::Local>::from(at).format("%d/%m %H:%M");
    Some(trf(
        "Resets {} · in {}",
        &[&date.to_string(), &countdown(left)],
    ))
}
