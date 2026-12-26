//! claude-swap, /mods and /tutien rows: listed for the focused Claude pane
//! and typed into it, asking first when a command changes or spends
//! something.

use super::{Action, Entry, Filter};
use crate::i18n::tr;
use crate::{HerdrWindow, claude_commands};
use gpui::*;

/// Every catalog row; one with slots opens its form. The template stays
/// searchable, so typing `/profile` lists the group.
pub(super) fn entries(entries: &mut Vec<Entry>) {
    entries.extend(claude_commands::all().map(|row| {
        Entry::with_keywords(
            tr(row.label).into(),
            row.template.into(),
            row.group.label(),
            Action::Claude(row),
            None,
            &format!("{} {}", row.label, row.id),
        )
    }));
}

/// The query that lists `group`'s rows alone: a leading `'` makes the
/// search match the prefix as written, not as letters scattered through
/// another group's text.
pub(super) fn group_query(group: claude_commands::Group) -> String {
    format!("'{} ", group.prefix())
}

impl HerdrWindow {
    /// Opens the palette on `group`'s commands for the pane the Claude
    /// drawer shows, which can lag the focus by a read; a pane gone since
    /// is refused in the palette.
    pub(crate) fn open_claude_group(
        &mut self,
        group: claude_commands::Group,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_palette(Filter::Claude, window, cx);
        let shown = self
            .claude_drawer
            .as_ref()
            .and_then(|drawer| drawer.target.as_ref())
            .map(|target| target.pane_id.clone());
        let found = shown.as_ref().map(|id| {
            self.live
                .snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.panes.iter().find(|pane| &pane.pane_id == id))
                .map(|pane| (pane.workspace_id.clone(), pane.tab_id.clone()))
        });
        let Some(palette) = &mut self.menu.palette else {
            return;
        };
        if let (Some(id), Some(found), Some(target)) = (shown, found, palette.target.as_mut())
            && target.pane.as_ref() != Some(&id)
        {
            match found {
                Some((workspace, tab)) => {
                    target.workspace = Some(workspace);
                    target.tab = Some(tab);
                    target.pane = Some(id);
                    // The highlight was the focused pane's, not this one's.
                    target.selection = None;
                }
                None => {
                    target.pane = None;
                    palette.error = Some(tr("The pane the Claude drawer shows is gone").into());
                }
            }
        }
        let search = palette.search.clone();
        search.update(cx, |input, cx| {
            input.set_text_selected(&group_query(group), cx)
        });
    }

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
        if !row.slots.is_empty() {
            self.open_claude_form(row, pane, window, cx);
            return;
        }
        let result = self
            .prepare_claude_command(row, &[], self.selected_host_id(), pane.as_deref())
            .and_then(|prepared| self.run_claude_command(prepared, window, cx));
        if let Err(error) = result {
            if let Some(palette) = &mut self.menu.palette {
                palette.error = Some(error.shown());
            }
            cx.notify();
        }
    }
}

#[cfg(test)]
impl super::Palette {
    /// The pane a Claude row is typed into, and the refusal shown.
    pub(crate) fn claude_target(&self) -> (Option<&str>, Option<&str>) {
        (
            self.target
                .as_ref()
                .and_then(|target| target.pane.as_deref()),
            self.error.as_deref(),
        )
    }
}
