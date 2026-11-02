//! Theme: appearance mode, the library to browse, the card grid whose hover
//! previews the theme in the real Herdr windows, then the window backdrop and
//! terminal padding.
use super::{SettingsWindow, on_value, ui};
use crate::settings_window::inputs::DropdownField;
use crate::{
    config::{Config, ThemeName, preferences::Preference},
    contrast::{Contrast, luminance},
    i18n::{tr, trf, trk},
    settings_window::themes::{Choice, FOLLOW, Scope},
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Light,
    Dark,
    System,
}

#[derive(Clone, Copy, PartialEq)]
enum Library {
    All,
    Ghostty,
    Herdr,
}

/// The saved theme as a file on disk, when it is one.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn theme_file(name: &str) -> Option<std::path::PathBuf> {
    if let Some(relative) = name.strip_prefix("~/") {
        return Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(relative));
    }
    std::path::Path::new(name)
        .is_absolute()
        .then(|| std::path::PathBuf::from(name))
}

impl SettingsWindow {
    pub(in crate::settings_window) fn render_theme(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mode_row = self.theme_mode_row(cx);
        let side_row = self.theme_side_row(cx);
        let schedule_row = self.text_row(
            super::text_fields::TextKey::ThemeSchedule,
            "theme-schedule",
            tr("Switch by time"),
            tr("When System is chosen, show the light side between these times and the dark side otherwise, such as 07:00-19:00. Empty follows the system."),
            tr("Type two different times, light first, such as 07:00-19:00."),
            cx,
        );
        let follow_row = self.theme_follow_row(cx);
        let contrast_row = self.theme_contrast_row(cx);
        let colorful_row = self.theme_colorful_row(cx);
        let corner_row = self.theme_corner_row(cx);
        let cursor_rows = self.theme_cursor_rows(cx);
        let source_row = self.theme_source_row(cx);
        let search = self.render_theme_search(cx);
        let open_file = self.theme_open_file(cx);
        let results = self.render_theme_results(window, cx);
        let window_rows = self.render_window_rows(cx);
        let theme = &self.theme;
        div()
            .debug_selector(|| "settings-appearance".into())
            .w_full()
            .flex()
            .flex_col()
            .min_w_0()
            .child(ui::section(theme, trk("Mode"), None))
            .child(mode_row)
            .children(side_row)
            .child(schedule_row)
            .child(follow_row)
            .child(contrast_row)
            .child(colorful_row)
            .child(corner_row)
            .children(cursor_rows)
            .child(ui::section(theme, trk("Themes"), None))
            .child(source_row)
            .child(div().mt(px(8.)).child(search))
            .children(open_file)
            .child(
                div()
                    .debug_selector(|| "settings-theme-grid".into())
                    .mt(px(8.))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .child(results),
            )
            .child(window_rows)
            .child(self.render_custom_colors(cx))
    }

    /// Whether the theme in effect is light, read from the drafted choice
    /// when its colors are at hand.
    pub(in crate::settings_window) fn drafted_is_light(&self, cx: &App) -> bool {
        let light = crate::app::light_appearance(cx);
        let background = self
            .prepared_app_theme(self.drafted_theme(), light)
            .map_or(self.theme.background, |theme| theme.background);
        luminance(background) > 0.4
    }

    fn theme_mode_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let following = ThemeName::follows_system(self.drafted_theme());
        let is_light = self.drafted_is_light(cx);
        let selected = if following {
            Mode::System
        } else if is_light {
            Mode::Light
        } else {
            Mode::Dark
        };
        ui::row(&self.theme, "theme-mode", tr("Appearance"))
            .description(tr(
                "Light, dark, or follow the system. Pick a theme below to change it.",
            ))
            .control(ui::segmented(
                &self.theme,
                "theme-mode-control",
                &[
                    (Mode::Light, tr("Light")),
                    (Mode::Dark, tr("Dark")),
                    (Mode::System, tr("System")),
                ],
                Some(selected),
                true,
                on_value(cx, move |this, mode, window, cx| {
                    let focus = this.themes.search.read(cx).focus.clone();
                    window.focus(&focus, cx);
                    match mode {
                        Mode::System => this.start_system_theme(cx),
                        Mode::Light => this.use_single_theme(true, cx),
                        Mode::Dark => this.use_single_theme(false, cx),
                    }
                }),
            ))
    }

    /// Shown while following: which side of the pair the grid changes.
    fn theme_side_row(&self, cx: &mut Context<Self>) -> Option<ui::Row> {
        let value = self.drafted_theme();
        ThemeName::follows_system(value).then(|| {
            ui::row(&self.theme, "theme-side", tr("Editing"))
                .description(trf(
                    "Which side of the pair the themes below change. Light: {} \u{b7} Dark: {}",
                    &[
                        &ThemeName::side(value, true),
                        &ThemeName::side(value, false),
                    ],
                ))
                .control(ui::segmented(
                    &self.theme,
                    "theme-side-control",
                    &[(true, tr("Light")), (false, tr("Dark"))],
                    Some(self.themes.editing_light),
                    true,
                    on_value(cx, |this, light, window, cx| {
                        let focus = this.themes.search.read(cx).focus.clone();
                        window.focus(&focus, cx);
                        this.edit_theme_side(light, cx);
                    }),
                ))
        })
    }

    fn theme_follow_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let following = self.config.theme == FOLLOW;
        ui::row(&self.theme, "theme-follow", tr("Follow Herdr's theme"))
            .tag(ui::Source::Shared)
            .description(tr(
                "Use the theme set in Herdr's own config instead of a GUI choice.",
            ))
            .control(
                ui::toggle(&self.theme, "theme-follow-toggle", following, true).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let name = if following {
                            this.themes
                                .choice()
                                .filter(|choice| choice.scope == Scope::App)
                                .map_or_else(|| "Default".to_owned(), |choice| choice.name)
                        } else {
                            FOLLOW.to_owned()
                        };
                        this.accept_theme_choice(
                            Choice {
                                scope: Scope::App,
                                name,
                            },
                            cx,
                        );
                    }),
                ),
            )
    }

    /// Shape, color and thickness of the text cursor in OFA's own fields.
    fn theme_cursor_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        use super::{CURSOR_COLORS, CURSOR_SHAPES, CURSOR_WIDTHS, TERMINAL_CURSOR_WIDTHS};
        let input = self.config.input;
        let position = |choices: &[(&str, &str)], name: &str| {
            choices.iter().position(|(value, _)| *value == name)
        };
        let shape = self.choice_dropdown(
            DropdownField::CursorShape,
            CURSOR_SHAPES,
            position(CURSOR_SHAPES, input.cursor_shape.name()),
            input.cursor_shape.name().to_owned(),
            cx,
        );
        let color_name = input.cursor_color.name();
        let color = self.choice_dropdown(
            DropdownField::CursorColor,
            CURSOR_COLORS,
            position(CURSOR_COLORS, &color_name),
            color_name.clone(),
            cx,
        );
        let width_name = input.cursor_width.to_string();
        let width = self.choice_dropdown(
            DropdownField::CursorWidth,
            CURSOR_WIDTHS,
            position(CURSOR_WIDTHS, &width_name),
            format!("{width_name} px"),
            cx,
        );
        let terminal_name = input.terminal_cursor_width.to_string();
        let terminal_width = self.choice_dropdown(
            DropdownField::TerminalCursorWidth,
            TERMINAL_CURSOR_WIDTHS,
            position(TERMINAL_CURSOR_WIDTHS, &terminal_name),
            format!("{terminal_name}%"),
            cx,
        );
        let theme = &self.theme;
        vec![
            ui::row(theme, "theme-cursor-shape", tr("Cursor shape"))
                .description(tr("How the cursor looks in OFA's own text fields: search, rename and Settings."))
                .control(shape),
            ui::row(theme, "theme-cursor-color", tr("Cursor color"))
                .description(tr("Theme follows the theme's cursor color; a #rrggbb color can be set as input.cursor_color in the config."))
                .control(color),
            ui::row(theme, "theme-cursor-width", tr("Cursor thickness"))
                .description(tr("The width of a bar, or the height of an underline."))
                .control(width),
            ui::row(theme, "theme-terminal-cursor-width", tr("Terminal cursor width"))
                .description(tr("How much of a character cell the terminal's block cursor covers. Bars and underlines keep their thickness."))
                .control(terminal_width),
        ]
    }

    fn theme_colorful_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let colorful = self.config.colorful_icons;
        ui::row(&self.theme, "theme-colorful", tr("Colorful icons"))
            .description(tr(
                "Accent colors from the theme on the status bar's and rail's icons.",
            ))
            .control(self.preference_toggle(
                "theme-colorful-toggle",
                colorful,
                Preference::ColorfulIcons(!colorful),
                cx,
            ))
    }

    fn theme_contrast_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let high = self.config.contrast == Contrast::High;
        ui::row(&self.theme, "theme-contrast", tr("High contrast"))
            .description(tr("Raise text and marker contrast on every theme."))
            .control(
                ui::toggle(&self.theme, "theme-contrast-toggle", high, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let contrast = if high {
                            Contrast::Standard
                        } else {
                            Contrast::High
                        };
                        this.save_native(move || Config::save_contrast(contrast), cx);
                    },
                )),
            )
    }

    /// `corner_radius` as four steps, from square to extra round.
    fn theme_corner_row(&self, cx: &mut Context<Self>) -> ui::Row {
        ui::row(&self.theme, "theme-corners", tr("Corners"))
            .description(tr("How round buttons, fields, cards and panels are drawn."))
            .control(ui::segmented(
                &self.theme,
                "theme-corners-control",
                &[
                    (0, tr("Square")),
                    (50, tr("Soft")),
                    (100, tr("Round")),
                    (150, tr("Extra round")),
                ],
                Some(self.config.corner_radius),
                true,
                on_value(cx, |this, percent, _, cx| {
                    this.save_preference(Preference::CornerRadius(percent), cx);
                }),
            ))
    }

    fn theme_source_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let selected = match (self.themes.ghostty_enabled, self.themes.herdr_enabled) {
            (true, true) => Library::All,
            (true, false) => Library::Ghostty,
            (false, _) => Library::Herdr,
        };
        let note = if Scope::Herdr.editable() {
            tr("Ghostty themes apply to this app; Herdr themes are shared.")
        } else {
            tr("Shared Herdr themes are read-only on this platform.")
        };
        ui::row(&self.theme, "theme-source", tr("Source"))
            .description(note)
            .control(ui::segmented(
                &self.theme,
                "theme-source-control",
                &[
                    (Library::All, tr("All")),
                    (Library::Ghostty, "Ghostty"),
                    (Library::Herdr, "Herdr"),
                ],
                Some(selected),
                true,
                on_value(cx, |this, library, window, cx| {
                    let focus = this.themes.search.read(cx).focus.clone();
                    window.focus(&focus, cx);
                    let (ghostty, herdr) = match library {
                        Library::All => (true, true),
                        Library::Ghostty => (true, false),
                        Library::Herdr => (false, true),
                    };
                    this.set_theme_sources(ghostty, herdr, cx);
                }),
            ))
    }

    /// A button that opens the saved theme when it is a file.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn theme_open_file(&self, cx: &mut Context<Self>) -> Option<Div> {
        let path = theme_file(self.edited_theme())?;
        Some(div().mt(px(8.)).flex().child(
            ui::button(&self.theme, "theme-open-file", tr("Open theme file"), true).on_click(
                cx.listener(move |_, _, _, cx| super::open_path(false, path.clone(), cx)),
            ),
        ))
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fn theme_open_file(&self, _: &mut Context<Self>) -> Option<Div> {
        None
    }
}
