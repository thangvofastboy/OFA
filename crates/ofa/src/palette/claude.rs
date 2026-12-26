//! claude-swap, /mods and /tutien rows: listed for the focused Claude pane
//! and typed into it, asking first when a command changes or spends
//! something.

use super::{Action, Entry};
use crate::i18n::tr;
use crate::{HerdrWindow, claude_commands};
use gpui::*;

/// Every catalog row that needs nothing filled in. The template stays
/// searchable, so typing `/profile` lists the group.
pub(super) fn entries(entries: &mut Vec<Entry>) {
    entries.extend(
        claude_commands::all()
            .filter(|row| row.slots.is_empty())
            .map(|row| {
                Entry::with_keywords(
                    tr(row.label).into(),
                    row.template.into(),
                    row.group.label(),
                    Action::Claude(row),
                    None,
                    &format!("{} {}", row.label, row.id),
                )
            }),
    );
}

impl HerdrWindow {
    /// Types `row` into the pane the palette was opened on, or asks first;
    /// a refusal stays in the palette.
    pub(super) fn activate_claude_row(
        &mut self,
        row: &'static claude_commands::Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self
            .menu
            .palette
            .as_ref()
            .and_then(|palette| palette.target.as_ref())
            .and_then(|target| target.pane.clone());
        let result = self
            .prepare_claude_command(row, &[], pane.as_deref())
            .and_then(|prepared| self.run_claude_command(prepared, window, cx));
        if let Err(error) = result {
            if let Some(palette) = &mut self.menu.palette {
                palette.error = Some(error.shown());
            }
            cx.notify();
        }
    }
}
