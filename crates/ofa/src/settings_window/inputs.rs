//! Transient input state the pages share: the open dropdown, the number field
//! being typed into, and the root key routing for both.
use super::{
    SettingsWindow,
    pages::{Spacing, padding_ids, size_control},
    ui,
};
use crate::{
    config::{
        Axis, FONT_SIZE_RANGE, FontFace, MAX_PADDING, Side, SoundConfig, preferences::Preference,
    },
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::ops::RangeInclusive;

/// Every number field the pages show; the selector is the control's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum NumberField {
    /// `checkpoint_limit`: checkpoints kept per checkout.
    CheckpointLimit,
    Spacing(Spacing),
    FontSize(FontFace),
    ToastDelay,
    SoundVolume,
    TerminalPadding(Axis, Side),
    /// `[terminal] line_height`, shown in percent of the size.
    TerminalLineHeight,
    TerminalWeight,
    ZenFontSize,
    ZenColumns,
    ZenPercent,
}

impl NumberField {
    pub(in crate::settings_window) fn selector(self) -> &'static str {
        match self {
            Self::CheckpointLimit => "general-checkpoint-limit-control",
            Self::Spacing(spacing) => spacing.control(),
            Self::FontSize(face) => size_control(face),
            Self::ToastDelay => "notif-delay-control",
            Self::SoundVolume => "notif-volume-control",
            Self::TerminalPadding(axis, side) => padding_ids(axis, side).1,
            Self::TerminalLineHeight => "fonts-line-height-control",
            Self::TerminalWeight => "fonts-weight-control",
            Self::ZenFontSize => "tabs-zen-font-size-control",
            Self::ZenColumns => "tabs-zen-width-control",
            Self::ZenPercent => "tabs-zen-share-control",
        }
    }

    /// The values the field accepts.
    pub(in crate::settings_window) fn range(self) -> RangeInclusive<f32> {
        match self {
            Self::CheckpointLimit => {
                let range = crate::checkpoint::LIMIT_RANGE;
                *range.start() as f32..=*range.end() as f32
            }
            Self::Spacing(spacing) => spacing.range(),
            Self::FontSize(_) => FONT_SIZE_RANGE,
            Self::ToastDelay => 0.0..=3600.0,
            Self::SoundVolume => 0.0..=f32::from(SoundConfig::MAX_VOLUME),
            Self::TerminalPadding(..) => 0.0..=MAX_PADDING,
            Self::TerminalLineHeight => 100.0..=200.0,
            Self::TerminalWeight => 100.0..=900.0,
            Self::ZenFontSize => FONT_SIZE_RANGE,
            Self::ZenColumns => 20.0..=1000.0,
            Self::ZenPercent => 10.0..=100.0,
        }
    }
}

/// A slider that writes only on release: the value it shows while dragged,
/// and after release until the save's reload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::settings_window) struct NumberPreview {
    pub field: NumberField,
    pub value: f32,
}

/// Every dropdown the pages show; the selector is the button's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum DropdownField {
    Layout,
    ClipboardEnabled,
    ClipboardPosition,
    ToastEnabled,
    ToastPosition,
    CursorShape,
    CursorColor,
    CursorWidth,
    TerminalCursorWidth,
    /// `[cleanup] auto_every_hours`, as Off or one of a few intervals.
    CleanupSchedule,
    /// `[cleanup] junk_every_minutes`, as Off or one of a few intervals.
    JunkSchedule,
}

impl DropdownField {
    pub(in crate::settings_window) fn selector(self) -> &'static str {
        match self {
            Self::Layout => "sidebar-layout-control",
            Self::ClipboardEnabled => "general-copied-toast-control",
            Self::ClipboardPosition => "general-clipboard-position-control",
            Self::ToastEnabled => "notif-show-control",
            Self::ToastPosition => "notif-position-control",
            Self::CursorShape => "theme-cursor-shape-control",
            Self::CursorColor => "theme-cursor-color-control",
            Self::CursorWidth => "theme-cursor-width-control",
            Self::TerminalCursorWidth => "theme-terminal-cursor-width-control",
            Self::CleanupSchedule => "cleanup-schedule-control",
            Self::JunkSchedule => "cleanup-junk-schedule-control",
        }
    }
}

impl SettingsWindow {
    pub(super) fn open_dropdown(
        &mut self,
        field: DropdownField,
        options: Vec<SharedString>,
        selected: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.quitting {
            return;
        }
        self.dropdown = Some(ui::Dropdown::open(field, options, selected, window, cx));
        cx.notify();
    }

    /// Closes the list and hands focus back to the window unless the user
    /// already clicked into something else.
    pub(super) fn close_dropdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.dropdown.take()
            && open.focus().is_focused(window)
        {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Index 0 of an override dropdown follows Herdr; the rest are local choices.
    pub(super) fn pick_dropdown(
        &mut self,
        field: DropdownField,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        use super::pages::{CLIPBOARD_POSITIONS, TOAST_POSITIONS};
        self.dropdown = None;
        if self.quitting || self.closing.is_some() {
            cx.notify();
            return;
        }
        if let Some((key, value)) = super::pages::cursor_choice(field, index) {
            self.save_native(move || crate::config::Config::set_key(key, value), cx);
            cx.notify();
            return;
        }
        let local = index.checked_sub(1);
        let flag = local.map(|choice| choice == 0);
        let edit = match field {
            DropdownField::CleanupSchedule => {
                if let Some(hours) = super::pages::cleanup::schedule_hours(index) {
                    self.change_cleanup(super::pages::cleanup::Change::EveryHours(hours), cx);
                }
                cx.notify();
                return;
            }
            DropdownField::JunkSchedule => {
                if let Some(minutes) = super::pages::cleanup::junk_schedule_minutes(index) {
                    self.change_junk(crate::config::JunkChange::EveryMinutes(minutes), cx);
                }
                cx.notify();
                return;
            }
            DropdownField::Layout => {
                let choices = crate::config::LayoutMode::choices(self.config.layout.mode);
                if let Some(mode) = choices.get(index) {
                    self.accept_layout_choice(*mode, cx);
                }
                cx.notify();
                return;
            }
            DropdownField::ClipboardEnabled => Preference::ClipboardEnabled(flag),
            DropdownField::ClipboardPosition => Preference::ClipboardPosition(
                local
                    .and_then(|i| CLIPBOARD_POSITIONS.get(i))
                    .map(|(p, _)| *p),
            ),
            DropdownField::ToastEnabled => Preference::NotificationEnabled(flag),
            DropdownField::ToastPosition => Preference::NotificationPosition(
                local.and_then(|i| TOAST_POSITIONS.get(i)).map(|(p, _)| *p),
            ),
            // Saved above, by `cursor_choice`.
            DropdownField::CursorShape
            | DropdownField::CursorColor
            | DropdownField::CursorWidth
            | DropdownField::TerminalCursorWidth => {
                return;
            }
        };
        self.save_preference(edit, cx);
        cx.notify();
    }

    pub(super) fn begin_number_edit(
        &mut self,
        field: NumberField,
        value: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let NumberField::FontSize(face) = field {
            self.controls.set_active_face(face);
        }
        if self.quitting {
            return;
        }
        if !self.finish_number_edit(true, cx) {
            self.finish_number_edit(false, cx);
        }
        let input = cx.new(SearchInput::new);
        input.update(cx, |input, cx| {
            input.set_text_selected(&format!("{}", value as i64), cx);
            input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
        });
        let focus = input.read(cx).focus.clone();
        let blur = cx.on_blur(&focus, window, |this, _, cx| {
            if !this.finish_number_edit(true, cx) {
                this.finish_number_edit(false, cx);
            }
        });
        self.number_edit = Some(ui::NumberEdit {
            field,
            input,
            invalid: false,
            _blur: blur,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Commits or abandons the typed number. False means the text is not yet
    /// acceptable (invalid or mid-composition) and the field stays open.
    pub(super) fn finish_number_edit(&mut self, save: bool, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &mut self.number_edit else {
            return true;
        };
        let value = if save {
            if edit.input.read(cx).is_composing() {
                return false;
            }
            let range = edit.field.range();
            let Some(value) = ui::parse_number(edit.input.read(cx).text(), &range) else {
                edit.invalid = true;
                cx.notify();
                return false;
            };
            Some(value)
        } else {
            None
        };
        let field = edit.field;
        self.number_edit = None;
        if let Some(value) = value {
            self.commit_number(field, ui::NumberChange::Commit(value), cx);
        }
        cx.notify();
        true
    }

    /// Where each number field's changes go; previews only matter to sliders.
    pub(super) fn commit_number(
        &mut self,
        field: NumberField,
        change: ui::NumberChange,
        cx: &mut Context<Self>,
    ) {
        if let NumberField::Spacing(spacing) = field {
            let (ui::NumberChange::Preview(value) | ui::NumberChange::Commit(value)) = change
            else {
                return;
            };
            if field.range().contains(&value) {
                let commit = matches!(change, ui::NumberChange::Commit(_));
                self.set_spacing(spacing, Some(value), commit, cx);
            }
            return;
        }
        let value = match change {
            ui::NumberChange::Preview(value) => {
                // Shown at once; written only on release.
                let preview = NumberPreview { field, value };
                if matches!(
                    field,
                    NumberField::SoundVolume | NumberField::TerminalPadding(..)
                ) && field.range().contains(&value)
                    && self.number_preview != Some(preview)
                {
                    self.number_preview = Some(preview);
                    cx.notify();
                }
                return;
            }
            ui::NumberChange::Commit(value) => value,
            ui::NumberChange::Abandon => {
                self.drop_number_preview(cx);
                return;
            }
        };
        let valid = !self.quitting && field.range().contains(&value);
        // A busy window refuses the write, so only an idle one starts it.
        let started = valid && !self.busy();
        if valid {
            match field {
                NumberField::CheckpointLimit => {
                    self.save_preference(Preference::CheckpointLimit(Some(value as u16)), cx);
                }
                NumberField::ToastDelay => {
                    self.save_preference(Preference::NotificationDelay(Some(value as u64)), cx);
                }
                NumberField::SoundVolume => {
                    self.save_preference(Preference::SoundVolume(value as u8), cx);
                }
                NumberField::TerminalPadding(axis, side) => {
                    self.set_terminal_padding(axis, side, value, cx);
                }
                NumberField::FontSize(face) => self.accept_control_size(face, value, cx),
                NumberField::TerminalLineHeight => {
                    self.save_preference(Preference::TerminalLineHeight(Some(value / 100.)), cx);
                }
                NumberField::TerminalWeight => {
                    self.save_preference(Preference::TerminalWeight(Some(value as u16)), cx);
                }
                NumberField::ZenFontSize => {
                    self.save_preference(Preference::ZenFontSize(Some(value)), cx);
                }
                NumberField::ZenPercent => {
                    self.save_preference(Preference::ZenPercent(value as u8), cx);
                }
                NumberField::ZenColumns => {
                    self.save_preference(Preference::ZenColumns(Some(value as u16)), cx);
                }
                NumberField::Spacing(_) => {}
            }
        }
        if let Some(preview) = &mut self.number_preview
            && preview.field == field
        {
            // The released value stays until the save's reload shows it.
            if started && self.saving {
                preview.value = value;
            } else {
                self.number_preview = None;
            }
            cx.notify();
        }
    }

    /// What `field` shows: a live drag's value, else `saved`.
    pub(super) fn number_value(&self, field: NumberField, saved: f32) -> f32 {
        self.number_preview
            .filter(|preview| preview.field == field)
            .map_or(saved, |preview| preview.value)
    }

    /// Ends a slider preview unwritten: its drag was abandoned, its page
    /// went away, or a load now shows what the file holds.
    pub(super) fn drop_number_preview(&mut self, cx: &mut Context<Self>) {
        if self.number_preview.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn number_edit_for(&self, field: NumberField) -> Option<&ui::NumberEdit> {
        self.number_edit.as_ref().filter(|edit| edit.field == field)
    }

    /// Root key handler: an open dropdown owns Up/Down/Enter/Escape, and a
    /// hex or number field being typed into owns Enter and Escape.
    pub(super) fn settings_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if let Some(open) = &mut self.dropdown {
            if !matches!(key, "up" | "down" | "enter" | "escape") {
                return;
            }
            cx.stop_propagation();
            let field = open.field;
            match open.key(event) {
                Some(usize::MAX) => self.close_dropdown(window, cx),
                Some(index) => {
                    self.pick_dropdown(field, index, cx);
                    window.focus(&self.focus, cx);
                }
                None => cx.notify(),
            }
            return;
        }
        if !matches!(key, "enter" | "escape") {
            return;
        }
        // An invalid hex field stays open on blur, so both can be open: the
        // focused one takes the key, the hex field when neither is focused.
        let number_focused = self
            .number_edit
            .as_ref()
            .is_some_and(|edit| edit.input.read(cx).focus.is_focused(window));
        if !number_focused && let Some(edit) = &self.hex_edit {
            cx.stop_propagation();
            if edit.input.read(cx).is_composing() {
                return;
            }
            window.prevent_default();
            if self.finish_hex_edit(key == "enter", cx) {
                window.focus(&self.focus, cx);
            }
            return;
        }
        if self.number_edit.is_none() {
            let mut handled = self.search_key(key, window, cx);
            // Escape ends a theme card's preview while the pointer rests on it.
            if key == "escape" && self.theme_hovered() {
                self.hover_theme(None, cx);
                handled = true;
            }
            if handled {
                cx.stop_propagation();
            }
            return;
        }
        let Some(edit) = &self.number_edit else {
            return;
        };
        cx.stop_propagation();
        if edit.input.read(cx).is_composing() {
            return;
        }
        window.prevent_default();
        if self.finish_number_edit(key == "enter", cx) {
            window.focus(&self.focus, cx);
        }
    }
}
