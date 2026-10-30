//! Appearance › Custom colors: a row per part of the chrome, each with the
//! colour it shows now, swatches that suit it, a field for any `#rrggbb`, and
//! Reset when the user chose one. A strip above picks the table they edit:
//! `[colors]` for every theme, or `[colors.light]` or `[colors.dark]` for
//! one side. A click or Enter writes the key there. Resting on a swatch previews it in every
//! window, and a row whose colour is hard to read says so.
use super::{SettingsWindow, text_fields::TextKey, ui};
use crate::{
    config::{
        colors::{self, ColorKey, Scope},
        corners,
        preferences::Preference,
    },
    i18n::{tr, trf, trk},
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
            .child(
                ui::row(&self.theme, "theme-colors-file", tr("Share colours"))
                    .description(tr(
                        "Save these colours to a file, or load a set someone shared.",
                    ))
                    .control(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                ui::button(&self.theme, "theme-colors-export", tr("Export…"), true)
                                    .on_click(cx.listener(|this, _, _, cx| this.export_colors(cx))),
                            )
                            .child(
                                ui::button(&self.theme, "theme-colors-import", tr("Import…"), true)
                                    .on_click(cx.listener(|this, _, _, cx| this.import_colors(cx))),
                            ),
                    ),
            )
            .child(self.text_row(
                TextKey::ThemeName,
                "theme-save-as",
                tr("Save as my theme"),
                tr("Type a name and press Enter: the theme in use, with these colours, joins the list."),
                tr("Use one to 64 characters, without slashes or a leading dot."),
                cx,
            ))
            .child(
                ui::row(&self.theme, "theme-colors-scope", tr("Colours for"))
                    .description(tr(
                        "Every theme, or only light or only dark themes, which then take these over the ones for every theme.",
                    ))
                    .control(ui::segmented(
                        &self.theme,
                        "theme-colors-scope-control",
                        &[
                            (Scope::All, tr("Every theme")),
                            (Scope::Light, tr("Light themes")),
                            (Scope::Dark, tr("Dark themes")),
                        ],
                        Some(self.themes.color_scope),
                        true,
                        super::on_value(cx, |this, scope, _, cx| {
                            this.themes.color_scope = scope;
                            cx.notify();
                        }),
                    )),
            )
            .children(
                ColorKey::ALL
                    .iter()
                    .map(|key| self.custom_color_row(*key, cx)),
            )
    }

    /// Writes the theme in use as a theme file named `name`, then lists the
    /// themes again so it shows among them.
    pub(in crate::settings_window) fn save_my_theme(
        &mut self,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let theme = self.theme.clone();
        let write = cx
            .background_executor()
            .spawn(async move { crate::config::my_theme::save(&name, &theme).map(|_| name) });
        cx.spawn(async move |this, cx| {
            let result = write.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(name) => {
                        this.clear_text_field(TextKey::ThemeName, cx);
                        this.status =
                            Some(trf("Saved the theme {}: pick it under Themes.", &[&name]));
                        this.discover_settings_themes(cx);
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks where to save the colours in use, then writes them there.
    fn export_colors(&mut self, cx: &mut Context<Self>) {
        let colors = self.config.colors;
        let theme = self.config.theme.clone();
        // The save dialog starts in the home folder, or here without one.
        let start = crate::config::home().unwrap_or_else(|_| ".".into());
        let chosen = cx.prompt_for_new_path(&start, Some("ofa-colors.toml"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.save_native(
                    move || Ok(colors::file::export(&path, &colors, &theme)?),
                    cx,
                );
            });
        })
        .detach();
    }

    /// Asks for a colours file, then puts its `[colors]` in place of these.
    fn import_colors(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.save_native(
                    move || {
                        let colors = colors::file::import(&path)?;
                        crate::config::Config::save_preference(Preference::Colors(Box::new(colors)))
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    /// Previews `color` for `key` in every window while the pointer rests on
    /// its swatch, and puts the real colours back once it leaves.
    fn hover_swatch(&mut self, key: ColorKey, color: u32, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.themes.swatch = Some((key, color));
            let mut preview = self.theme.clone();
            key.set(&mut preview, color);
            self.broadcast_preview_theme(Some(&preview), cx);
        } else if self.themes.swatch == Some((key, color)) {
            // Moving to the next swatch may report the leave after the enter.
            self.themes.swatch = None;
            self.broadcast_preview_theme(None, cx);
        }
    }

    fn custom_color_row(&self, key: ColorKey, cx: &mut Context<Self>) -> ui::Row {
        let theme = &self.theme;
        let scope = self.themes.color_scope;
        let chosen = key.chosen(&self.config.colors, scope);
        let shown = chosen.unwrap_or_else(|| key.current(theme));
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
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    this.hover_swatch(key, color, *hovered, cx);
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hover_swatch(key, color, false, cx);
                    this.save_preference(Preference::Color(key, scope, Some(color)), cx);
                }))
        });
        let reset = chosen.map(|_| {
            ui::button(theme, format!("{id}-reset"), tr("Reset"), true).on_click(cx.listener(
                move |this, _, _, cx| this.save_preference(Preference::Color(key, scope, None), cx),
            ))
        });
        let contrast = key.low_contrast(theme);
        let description: SharedString = if self.text_refused(TextKey::Color(key, scope)) {
            tr("Type a colour like #3b82f6, or leave it empty to follow the theme.").into()
        } else if let Some(contrast) = contrast {
            SharedString::from(trf(
                "Hard to read: contrast {}:1 is below what text needs.",
                &[&format!("{contrast:.1}")],
            ))
        } else {
            tr(key.description()).into()
        };
        let warned = contrast.is_some();
        ui::row(theme, id.clone(), tr(key.label()))
            .description(description)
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
                            .rounded(px(corners::control()))
                            .bg(rgb(theme.active))
                            .when(warned, |chip| {
                                chip.border_1().border_color(rgb(theme.warning()))
                            })
                            .child(div().size(px(12.)).rounded_full().bg(rgb(shown)))
                            .child(colors::format(shown)),
                    )
                    .children(swatches)
                    .child(self.text_input(TextKey::Color(key, scope), px(84.), cx))
                    .children(reset),
            )
    }
}
