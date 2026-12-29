//! The behaviour pages: one module per Settings page, each rebuilt from the
//! shared row and control builders in `ui`.
pub(in crate::settings_window) mod autostart;
pub(in crate::settings_window) mod cleanup;
pub(crate) mod companies;
mod configuration;
mod custom_colors;
mod databases;
mod discord;
pub(in crate::settings_window) mod extensions;
mod fonts;
mod general;
mod linear;
mod notes;
pub(in crate::settings_window) mod notifications;
mod numbers;
pub(in crate::settings_window) mod remote;
mod remote_confirm;
mod sidebar;
mod status_bar;
mod tabs;
pub(in crate::settings_window) mod text_fields;
mod theme;
mod trusted_scripts;
mod usage_accounts;
mod window;

use super::{SettingsWindow, inputs::DropdownField, ui};
use crate::i18n::{tr, trk};
pub(crate) use companies::CompaniesPage;
pub(crate) use databases::{DatabasesEvent, DatabasesPage};
pub(super) use extensions::ExtensionsPage;
pub(super) use fonts::size_control;
use gpui::{prelude::*, *};
pub(crate) use notes::NotesPage;
pub(super) use sidebar::Spacing;
pub(super) use window::padding_ids;

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(in crate::settings_window) use configuration::open_path;

pub(in crate::settings_window) const SHARED_READ_ONLY: &str =
    trk("Shared Herdr settings are read-only on this platform.");
const SHARED_UNAVAILABLE: &str = trk("Shared settings are unavailable. Reload to retry.");

/// The text on an override dropdown: the local choice, or what Herdr says.
pub(super) fn override_label(shared_value: &str, local: Option<&str>) -> String {
    match local {
        Some(choice) => choice.to_owned(),
        None => format!("{}{shared_value}", tr("Use Herdr setting \u{b7} ")),
    }
}

impl SettingsWindow {
    /// Disables a row that edits Herdr's shared file when that file cannot be
    /// written, saying why instead of showing the description.
    fn gate_shared(&self, row: ui::Row) -> ui::Row {
        match self.shared_gate() {
            Some(reason) => row.disabled(reason),
            None => row,
        }
    }

    /// Why rows that edit Herdr's shared file are disabled, if they are.
    pub(in crate::settings_window) fn shared_gate(&self) -> Option<&'static str> {
        if !cfg!(unix) {
            Some(tr(SHARED_READ_ONLY))
        } else if self.shared.is_none() {
            Some(tr(SHARED_UNAVAILABLE))
        } else {
            None
        }
    }

    /// A dropdown whose first entry follows Herdr and whose other entries are
    /// local overrides. `local` is the index into `choices` of the current one.
    /// A dropdown over fixed `choices`, showing `current` when none is picked.
    pub(super) fn choice_dropdown(
        &self,
        field: DropdownField,
        choices: &[(&'static str, &'static str)],
        selected: Option<usize>,
        current: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = selected
            .and_then(|index| choices.get(index))
            .map_or(current, |(_, label)| tr(label).to_owned());
        let options: Vec<SharedString> = choices
            .iter()
            .map(|(_, label)| SharedString::from(tr(label).to_owned()))
            .collect();
        let selected = selected.unwrap_or(0);
        let view = cx.entity().downgrade();
        let (opener, picker, dismisser) = (view.clone(), view.clone(), view);
        ui::dropdown(
            &self.theme,
            field.selector(),
            label,
            false,
            true,
            self.dropdown.as_ref().filter(|open| open.field == field),
            move |window, cx| {
                let options = options.clone();
                let _ = opener.update(cx, |this, cx| {
                    this.open_dropdown(field, options, selected, window, cx)
                });
            },
            move |index, window, cx| {
                let _ = picker.update(cx, |this, cx| {
                    this.pick_dropdown(field, index, cx);
                    window.focus(&this.focus, cx);
                });
            },
            move |window, cx| {
                let _ = dismisser.update(cx, |this, cx| this.close_dropdown(window, cx));
            },
        )
    }

    fn override_dropdown(
        &self,
        field: DropdownField,
        shared_value: &'static str,
        choices: &[&'static str],
        local: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let shared_value = tr(shared_value);
        let label = override_label(
            shared_value,
            local.and_then(|i| choices.get(i).copied().map(tr)),
        );
        let options: Vec<SharedString> = std::iter::once(override_label(shared_value, None))
            .chain(choices.iter().map(|choice| tr(choice).to_owned()))
            .map(SharedString::from)
            .collect();
        let selected = local.map_or(0, |index| index + 1);
        let view = cx.entity().downgrade();
        let (opener, picker, dismisser) = (view.clone(), view.clone(), view);
        ui::dropdown(
            &self.theme,
            field.selector(),
            label,
            true,
            true,
            self.dropdown.as_ref().filter(|open| open.field == field),
            move |window, cx| {
                let options = options.clone();
                let _ = opener.update(cx, |this, cx| {
                    this.open_dropdown(field, options, selected, window, cx)
                });
            },
            move |index, window, cx| {
                let _ = picker.update(cx, |this, cx| {
                    this.pick_dropdown(field, index, cx);
                    window.focus(&this.focus, cx);
                });
            },
            move |window, cx| {
                let _ = dismisser.update(cx, |this, cx| this.close_dropdown(window, cx));
            },
        )
    }
}

/// A callback for a control that reports a value rather than a click.
fn on_value<T: 'static>(
    cx: &Context<SettingsWindow>,
    act: impl Fn(&mut SettingsWindow, T, &mut Window, &mut Context<SettingsWindow>) + 'static,
) -> impl Fn(T, &mut Window, &mut App) + 'static {
    let view = cx.entity().downgrade();
    move |value, window, cx| {
        let _ = view.update(cx, |this, cx| act(this, value, window, cx));
    }
}

pub(super) const CLIPBOARD_POSITIONS: [(crate::config::ClipboardToastPosition, &str); 6] = {
    use crate::config::ClipboardToastPosition as P;
    [
        (P::TopLeft, trk("Top left")),
        (P::TopCenter, trk("Top center")),
        (P::TopRight, trk("Top right")),
        (P::BottomLeft, trk("Bottom left")),
        (P::BottomCenter, trk("Bottom center")),
        (P::BottomRight, trk("Bottom right")),
    ]
};

/// The text cursor's choices: the spelling `[input]` takes, and its label.
pub(super) const CURSOR_SHAPES: &[(&str, &str)] = &[
    ("bar", trk("Bar")),
    ("block", trk("Block")),
    ("underline", trk("Underline")),
];
pub(super) const CURSOR_COLORS: &[(&str, &str)] = &[
    ("theme", trk("Theme")),
    ("foreground", trk("Text")),
    ("red", trk("Red")),
    ("green", trk("Green")),
    ("yellow", trk("Yellow")),
    ("blue", trk("Blue")),
    ("magenta", trk("Magenta")),
    ("cyan", trk("Cyan")),
];
pub(super) const CURSOR_WIDTHS: &[(&str, &str)] =
    &[("1", "1 px"), ("2", "2 px"), ("3", "3 px"), ("4", "4 px")];

/// Shares of a character cell the terminal's block cursor can cover.
pub(super) const TERMINAL_CURSOR_WIDTHS: &[(&str, &str)] = &[
    ("100", "100%"),
    ("75", "75%"),
    ("50", "50%"),
    ("35", "35%"),
    ("25", "25%"),
    ("15", "15%"),
];

/// The `[input]` key and value a cursor dropdown's pick `index` saves.
pub(super) fn cursor_choice(
    field: DropdownField,
    index: usize,
) -> Option<(&'static str, toml_edit::Value)> {
    let (key, choices) = match field {
        DropdownField::CursorShape => ("input.cursor_shape", CURSOR_SHAPES),
        DropdownField::CursorColor => ("input.cursor_color", CURSOR_COLORS),
        DropdownField::CursorWidth => ("input.cursor_width", CURSOR_WIDTHS),
        DropdownField::TerminalCursorWidth => {
            ("input.terminal_cursor_width", TERMINAL_CURSOR_WIDTHS)
        }
        _ => return None,
    };
    let (value, _) = choices.get(index)?;
    let value = match field {
        DropdownField::CursorWidth | DropdownField::TerminalCursorWidth => {
            toml_edit::Value::from(value.parse::<i64>().ok()?)
        }
        _ => toml_edit::Value::from(*value),
    };
    Some((key, value))
}

pub(super) const TOAST_POSITIONS: [(herdr_client::protocol::ToastHerdrPosition, &str); 4] = {
    use herdr_client::protocol::ToastHerdrPosition as P;
    [
        (P::TopLeft, trk("Top left")),
        (P::TopRight, trk("Top right")),
        (P::BottomLeft, trk("Bottom left")),
        (P::BottomRight, trk("Bottom right")),
    ]
};

/// "On" or "Off" for a boolean override dropdown.
pub(super) fn on_off(value: bool) -> &'static str {
    if value { trk("On") } else { trk("Off") }
}
