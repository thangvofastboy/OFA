//! Theme > Window and Terminal padding: what shows behind the main window,
//! and the space between each terminal and the edges of its tab group.
use super::{SettingsWindow, on_value, ui};
use crate::{
    config::{Axis, Side, preferences::Preference, window_presets::WindowPreset},
    i18n::{tr, trk},
    pane_layout::Template,
    settings_window::inputs::NumberField,
};
use gpui::{prelude::*, *};

/// The four padded sides, in the order the page lists them.
pub(in crate::settings_window) const PADDING_SIDES: [(Axis, Side); 4] = [
    (Axis::X, Side::Start),
    (Axis::X, Side::End),
    (Axis::Y, Side::Start),
    (Axis::Y, Side::End),
];

/// The row id, the number field's id and the title of one padded side.
pub(in crate::settings_window) fn padding_ids(
    axis: Axis,
    side: Side,
) -> (&'static str, &'static str, &'static str) {
    match (axis, side) {
        (Axis::X, Side::Start) => ("theme-padding-left", "terminal-padding-left", trk("Left")),
        (Axis::X, Side::End) => (
            "theme-padding-right",
            "terminal-padding-right",
            trk("Right"),
        ),
        (Axis::Y, Side::Start) => ("theme-padding-top", "terminal-padding-top", trk("Top")),
        (Axis::Y, Side::End) => (
            "theme-padding-bottom",
            "terminal-padding-bottom",
            trk("Bottom"),
        ),
    }
}

impl SettingsWindow {
    pub(in crate::settings_window) fn render_window_rows(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .flex()
            .flex_col()
            .child(
                ui::section(theme, trk("Window"), Some(ui::Source::Local))
                    .debug_selector(|| "settings-window-section".into()),
            )
            .child(self.window_preset_row(cx))
            .child(self.pane_layout_row(cx))
            .child(self.render_backdrop_controls(cx))
            .child(
                ui::section(theme, trk("Terminal padding"), Some(ui::Source::Local))
                    .debug_selector(|| "settings-terminal-padding".into()),
            )
            .children(PADDING_SIDES.map(|(axis, side)| self.padding_row(axis, side, cx)))
    }

    /// One click for the strips around the terminal; the preset the config
    /// is arranged as shows selected.
    fn window_preset_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let options: Vec<(WindowPreset, &'static str)> = WindowPreset::ALL
            .iter()
            .map(|&preset| (preset, tr(preset.label())))
            .collect();
        let current = WindowPreset::ALL
            .iter()
            .copied()
            .find(|preset| preset.matches(&self.config));
        let view = cx.entity().downgrade();
        ui::row(&self.theme, "theme-window-layout", tr("Window layout"))
            .description(tr(
                "Focus hides the right bar, status bar, sidebar search and system load; Workbench shows them all.",
            ))
            .control(ui::segmented(
                &self.theme,
                "theme-window-layouts",
                &options,
                current,
                true,
                move |preset: WindowPreset, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.save_native(move || preset.save(), cx);
                    });
                },
            ))
    }

    /// Splits the main window's focused pane into an arrangement. Only with
    /// one main window open: Settings has no focused pane of its own.
    fn pane_layout_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let windows: Vec<_> = cx
            .windows()
            .into_iter()
            .filter_map(|handle| handle.downcast::<crate::HerdrWindow>())
            .collect();
        let only = windows.len() == 1;
        let mut row = ui::row(&self.theme, "theme-pane-layout", tr("Pane layout")).description(tr(
            "Splits the focused pane of the main window into this arrangement.",
        ));
        if !only {
            row = row.disabled(tr("Open one main window to split its pane."));
        }
        for &template in Template::ALL {
            row = row.control(
                ui::button(
                    &self.theme,
                    format!("theme-pane-layout-{template:?}"),
                    tr(template.label()),
                    only,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    // The windows as they are now: one may have opened or
                    // closed since this row was drawn.
                    let windows: Vec<_> = cx
                        .windows()
                        .into_iter()
                        .filter_map(|handle| handle.downcast::<crate::HerdrWindow>())
                        .collect();
                    if let [handle] = windows.as_slice() {
                        let _ =
                            handle.update(cx, |view, _, cx| view.start_pane_layout(template, cx));
                    }
                })),
            );
        }
        row
    }

    fn padding_row(&self, axis: Axis, side: Side, cx: &mut Context<Self>) -> ui::Row {
        let field = NumberField::TerminalPadding(axis, side);
        let (row, _, title) = padding_ids(axis, side);
        let value = self.number_value(field, self.config.terminal_padding.axis(axis).side(side));
        let view = cx.entity().downgrade();
        ui::row(&self.theme, row, tr(title))
            .when(axis == Axis::X && side == Side::Start, |row| {
                row.description(tr(
                    "Beside the sidebar. A deprecated sidebar_gap stands in while unset.",
                ))
            })
            .control(ui::number(
                &self.theme,
                ui::Number {
                    id: field.selector(),
                    value,
                    range: field.range(),
                    unit: "px",
                    slider: true,
                    enabled: true,
                },
                self.number_edit_for(field),
                on_value(cx, move |this, change, _, cx| {
                    this.commit_number(field, change, cx)
                }),
                move |window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.begin_number_edit(field, value, window, cx)
                    });
                },
            ))
    }

    /// Saves one side; the other side of its axis is written along with it,
    /// since the file keeps them together.
    pub(in crate::settings_window) fn set_terminal_padding(
        &mut self,
        axis: Axis,
        side: Side,
        value: f32,
        cx: &mut Context<Self>,
    ) {
        let sides = self.config.terminal_padding.axis(axis);
        let moved = sides.stepped(side, value - sides.side(side));
        self.save_preference(Preference::TerminalPadding(axis, moved), cx);
    }
}
