//! Number rows for keys that are unset by default: the checkpoints kept, the
//! terminal's line height and weight, and zen mode's font size and width. Each shows a Reset while
//! the file sets it, which removes the key.
use super::super::{SettingsWindow, inputs::NumberField, ui};
use crate::{
    config::{ZenWidth, preferences::Preference},
    i18n::tr,
};
use gpui::{prelude::*, *};

/// What one row shows and resets.
struct Spec {
    row: &'static str,
    title: &'static str,
    description: &'static str,
    field: NumberField,
    value: f32,
    unit: &'static str,
    /// The edit that removes the key, while the file sets it.
    reset: Option<Preference>,
}

impl SettingsWindow {
    pub(in crate::settings_window) fn checkpoint_limit_row(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let limit = self.config.checkpoint_limit;
        self.number_row(
            Spec {
                row: "general-checkpoint-limit",
                title: tr("Checkpoints kept"),
                description: tr("Per checkout; the oldest go as new ones are taken."),
                field: NumberField::CheckpointLimit,
                value: limit as f32,
                unit: "",
                reset: (limit != crate::checkpoint::KEEP)
                    .then_some(Preference::CheckpointLimit(None)),
            },
            cx,
        )
    }

    pub(in crate::settings_window) fn terminal_number_rows(
        &self,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let terminal = &self.config.terminal;
        let weight = terminal.weight.0;
        let first = self.number_row(
            Spec {
                row: "fonts-line-height",
                title: tr("Terminal line height"),
                description: tr("Row height as a share of the font size."),
                field: NumberField::TerminalLineHeight,
                value: (terminal.line_height_multiple.unwrap_or(20. / 14.) * 100.).round(),
                unit: "%",
                reset: terminal
                    .line_height_multiple
                    .map(|_| Preference::TerminalLineHeight(None)),
            },
            cx,
        );
        let second = self.number_row(
            Spec {
                row: "fonts-weight",
                title: tr("Terminal font weight"),
                description: tr("400 is regular, 700 bold. Bold text draws heavier still."),
                field: NumberField::TerminalWeight,
                value: weight,
                unit: "",
                reset: (weight != FontWeight::NORMAL.0).then_some(Preference::TerminalWeight(None)),
            },
            cx,
        );
        [first, second]
    }

    pub(in crate::settings_window) fn zen_number_rows(
        &self,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 3] {
        let zen = &self.config.zen;
        let (columns, share) = match zen.width {
            Some(ZenWidth::Columns(columns)) => (f32::from(columns), 80.),
            Some(ZenWidth::Percent(share)) => (120., f32::from(share)),
            None => (120., 80.),
        };
        let first = self.number_row(
            Spec {
                row: "tabs-zen-font-size",
                title: tr("Zen font size"),
                description: tr("The terminal font size while in zen mode."),
                field: NumberField::ZenFontSize,
                value: zen.font_size.unwrap_or(self.config.terminal.size),
                unit: "px",
                reset: zen.font_size.map(|_| Preference::ZenFontSize(None)),
            },
            cx,
        );
        let second = self.number_row(
            Spec {
                row: "tabs-zen-width",
                title: tr("Zen column width"),
                description: tr(
                    "Centre a column this many terminal columns wide. Reset uses the whole width.",
                ),
                field: NumberField::ZenColumns,
                value: columns,
                unit: tr("cols"),
                reset: matches!(zen.width, Some(ZenWidth::Columns(_)))
                    .then_some(Preference::ZenColumns(None)),
            },
            cx,
        );
        let third = self.number_row(
            Spec {
                row: "tabs-zen-share",
                title: tr("Zen width share"),
                description: tr("Or centre a column this share of the window wide."),
                field: NumberField::ZenPercent,
                value: share,
                unit: "%",
                reset: matches!(zen.width, Some(ZenWidth::Percent(_)))
                    .then_some(Preference::ZenColumns(None)),
            },
            cx,
        );
        [first, second, third]
    }

    fn number_row(&self, spec: Spec, cx: &mut Context<Self>) -> AnyElement {
        let Spec {
            row,
            title,
            description,
            field,
            value,
            unit,
            reset,
        } = spec;
        let view = cx.entity().downgrade();
        let edit = view.clone();
        ui::row(&self.theme, row, title)
            .description(description)
            .control(ui::number(
                &self.theme,
                ui::Number {
                    id: field.selector(),
                    value,
                    range: field.range(),
                    unit,
                    slider: false,
                    enabled: true,
                },
                self.number_edit_for(field),
                move |change, _, cx| {
                    let _ = view.update(cx, |this, cx| this.commit_number(field, change, cx));
                },
                move |window, cx| {
                    let _ = edit.update(cx, |this, cx| {
                        this.begin_number_edit(field, value, window, cx)
                    });
                },
            ))
            .when_some(reset, |row, reset| {
                row.control(
                    ui::button(
                        &self.theme,
                        format!("{row_id}-reset", row_id = field.selector()),
                        tr("Reset"),
                        true,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.save_preference(reset.clone(), cx)),
                    ),
                )
            })
            .into_any_element()
    }
}
