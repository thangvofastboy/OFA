//! Moving a workspace or agent into one of the sidebar's groups from its menu.
//! The group's name is typed into a dialog: a name that exists adds the item
//! to that group, and any other name makes a new group. Groups stay in this
//! app; nothing is sent to the daemon.

use super::Page;
use crate::config::corners;
use crate::dialog_input::DialogInput;
use crate::i18n::tr;
use crate::{
    HerdrWindow,
    sidebar_groups::{Kind, Member, clean_name},
};
use gpui::{prelude::*, *};

/// The sidebar item a group dialog moves, and the list it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GroupMember {
    pub kind: Kind,
    pub member: Member,
}

impl HerdrWindow {
    /// The group entry for a workspace on the selected host.
    pub(crate) fn space_group(&self, workspace: &str) -> Option<GroupMember> {
        self.group_entry(Kind::Spaces, workspace)
    }

    /// The group entry for an agent's pane on the selected host.
    pub(crate) fn agent_group(&self, pane: &str) -> Option<GroupMember> {
        self.group_entry(Kind::Agents, pane)
    }

    fn group_entry(&self, kind: Kind, id: &str) -> Option<GroupMember> {
        Some(GroupMember {
            kind,
            member: Member {
                endpoint: self.endpoints.get(self.selected_endpoint)?.id.clone(),
                id: id.to_owned(),
            },
        })
    }

    /// Opens the dialog that moves `group`'s member, starting from the name of
    /// the group it is in now.
    pub(crate) fn open_group_dialog(
        &mut self,
        group: GroupMember,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .sidebar_groups
            .group_of(group.kind, &group.member)
            .and_then(|index| self.sidebar_groups.of(group.kind).get(index))
            .map_or_else(String::new, |group| group.name.clone());
        self.menu.sidebar_group = Some(group);
        self.menu.input = Some(DialogInput::new(current));
        self.menu.error = None;
        self.menu.page = Some(Page::SidebarGroup);
        window.focus(&self.menu.focus, cx);
        cx.notify();
    }

    /// Puts the dialog's member in the group its name names, creating the
    /// group when no group has that name, then closes the dialog.
    pub(super) fn submit_sidebar_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A composition still in progress is not text yet.
        if self
            .menu
            .input
            .as_ref()
            .is_some_and(|input| input.marked.is_some())
        {
            return;
        }
        let Some(group) = self.menu.sidebar_group.clone() else {
            self.dismiss_menu(window, cx);
            return;
        };
        let text = self
            .menu
            .input
            .as_ref()
            .map_or_else(String::new, |input| input.text.clone());
        if clean_name(&text).is_none() {
            self.menu.error = Some(tr("Give the group a name.").to_owned());
            cx.notify();
            return;
        }
        if self
            .sidebar_groups
            .assign(group.kind, group.member, &text)
            .is_none()
        {
            self.menu.error = Some(tr("No room for another group here.").to_owned());
            cx.notify();
            return;
        }
        self.save_chrome();
        self.dismiss_menu(window, cx);
    }

    /// Takes the member out of its group and closes the menu.
    pub(crate) fn remove_from_sidebar_group(
        &mut self,
        group: GroupMember,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_groups.unassign(group.kind, &group.member);
        self.save_chrome();
        self.dismiss_menu(window, cx);
    }

    /// Deletes the group the member is in. Its other members stay in the list,
    /// ungrouped, and the menu closes.
    pub(crate) fn delete_sidebar_group_of(
        &mut self,
        group: GroupMember,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_groups
            .delete_group_of(group.kind, &group.member);
        self.save_chrome();
        self.dismiss_menu(window, cx);
    }

    /// The dialog that names a group for the member it opened from.
    pub(crate) fn render_sidebar_group(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let font = &self.config.ui;
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px(px(12.))
                .py(px(6.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .cursor_pointer()
                .hover(|button| button.bg(rgb(theme.active)))
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .debug_selector(|| "dialog-header".into())
                    .px(px(16.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(rgb(theme.active))
                    .child(
                        div()
                            .debug_selector(|| "dialog-title".into())
                            .text_size(px(font.size * 1.35))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Move to group")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .px(px(16.))
                    .py(px(12.))
                    .child(div().text_color(rgb(theme.subtext())).child(tr(
                        "Groups fold their members in the sidebar. A name that exists adds to that group; any other name makes a new one.",
                    )))
                    .child(self.render_dialog_input(cx))
                    .children(self.menu.error.as_ref().map(|error| {
                        div()
                            .debug_selector(|| "dialog-error".into())
                            .rounded(px(corners::control()))
                            .bg(rgb(theme.active))
                            .px(px(10.))
                            .py(px(6.))
                            .text_color(rgb(theme.ink(theme.palette[1])))
                            .child(error.clone())
                    })),
            )
            .child(
                div()
                    .debug_selector(|| "dialog-footer".into())
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .px(px(16.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(rgb(theme.active))
                    .child(
                        button("dialog-cancel")
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss_menu(window, cx);
                            })),
                    )
                    .child(
                        button("dialog-submit")
                            .bg(rgb(theme.active))
                            .child(tr("Save"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.submit_sidebar_group(window, cx);
                            })),
                    ),
            )
    }
}
