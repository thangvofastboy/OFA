//! Appearance › Custom colors: a row per part of the chrome, each with the
//! colour it shows now, swatches that suit it, and Reset when the user chose
//! one. A click writes `[colors] <key>`, which is laid over every theme.
use super::{SettingsWindow, ui};
use crate::{
    config::{
        colors::{self, ColorKey},
        corners,
        preferences::Preference,
    },
    i18n::{tr, trk},
};
use gpui::{prelude::*, *};

const SWATCH: f32 = 20.;

impl SettingsWindow {
    pub(in crate::settings_window) fn render_custom_colors(&self, cx: &mut Context<Self>) -> Div {
        div()
            .debug_selector(|| "theme-custom-colors".into())
            .flex()
            .flex_col()
            .child(ui::section(&self.theme, trk("Custom colors"), None))
            .children(
                ColorKey::ALL
                    .iter()
                    .map(|key| self.custom_color_row(*key, cx)),
            )
    }

    fn custom_color_row(&self, key: ColorKey, cx: &mut Context<Self>) -> ui::Row {
        let theme = &self.theme;
        let chosen = key.of(&self.config.colors);
        let shown = chosen.unwrap_or_else(|| current(theme, key));
        let id = format!("theme-color-{}", key.key());
        let swatches = colors::swatches(key.kind()).iter().map(|&color| {
            let picked = chosen == Some(color);
            div()
                .id(SharedString::from(format!("{id}-{color:06x}")))
                .debug_selector({
                    let id = id.clone();
                    move || format!("{id}-{color:06x}")
                })
                .flex_none()
                .size(px(SWATCH))
                .rounded_full()
                .bg(rgb(color))
                .border_2()
                .border_color(rgb(if picked {
                    theme.foreground
                } else {
                    theme.active
                }))
                .cursor_pointer()
                .hover(|swatch| swatch.border_color(rgb(theme.muted)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.save_preference(Preference::Color(key, Some(color)), cx);
                }))
        });
        let reset = chosen.map(|_| {
            ui::button(theme, format!("{id}-reset"), tr("Reset"), true).on_click(cx.listener(
                move |this, _, _, cx| this.save_preference(Preference::Color(key, None), cx),
            ))
        });
        ui::row(theme, id.clone(), tr(key.label()))
            .description(tr(key.description()))
            .control(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .debug_selector({
                                let id = id.clone();
                                move || format!("{id}-current")
                            })
                            .flex_none()
                            .px(px(8.))
                            .py(px(2.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(corners::CONTROL))
                            .bg(rgb(theme.active))
                            .child(div().size(px(12.)).rounded_full().bg(rgb(shown)))
                            .child(colors::format(shown)),
                    )
                    .children(swatches)
                    .children(reset),
            )
    }
}

/// The colour the theme in use shows for `key`.
fn current(theme: &crate::config::Theme, key: ColorKey) -> u32 {
    match key {
        ColorKey::Accent => theme.primary(),
        ColorKey::Background => theme.background,
        ColorKey::Surface => theme.surface,
        ColorKey::Active => theme.active,
        ColorKey::Sidebar => theme.sidebar_background(),
        ColorKey::Foreground => theme.foreground,
        ColorKey::Muted => theme.muted,
        ColorKey::Danger => theme.danger(),
        ColorKey::Warning => theme.warning(),
        ColorKey::Cursor => theme.cursor,
    }
}
