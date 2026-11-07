//! Choosing the project the IDE shows: the tree's header names it, and a
//! click lists the daemon's workspaces to switch to. Picking one focuses it
//! as the sidebar would, and the tree follows the focused pane to its
//! checkout on the next window tick.
use crate::{HerdrWindow, NavigationTarget};
use gpui::{prelude::*, *};

/// A workspace the list offers.
struct Project {
    id: String,
    label: String,
    branch: Option<String>,
    focused: bool,
}

impl HerdrWindow {
    /// The focused pane's folder, where the tree finds its checkout.
    pub(super) fn ide_focused_cwd(&self) -> Option<String> {
        let snapshot = self.live.snapshot.as_deref()?;
        let id = snapshot.focused_pane_id.as_deref()?;
        let pane = snapshot.panes.iter().find(|pane| pane.pane_id == id)?;
        pane.foreground_cwd.clone().or_else(|| pane.cwd.clone())
    }

    /// Every window tick: once the focused pane moves to another folder,
    /// whether another workspace was picked or the shell changed directory,
    /// the tree looks for that folder's checkout.
    pub(crate) fn poll_ide(&mut self, cx: &mut Context<Self>) {
        if !self.tree_shown() || self.ide_focused_cwd() == self.ide.located {
            return;
        }
        self.locate_ide_checkout(cx);
    }

    pub(super) fn toggle_project_picker(&mut self, cx: &mut Context<Self>) {
        self.ide.picking = !self.ide.picking;
        cx.notify();
    }

    /// Focuses workspace `id`; the tree follows it there.
    pub(super) fn pick_project(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ide.picking = false;
        self.navigate(NavigationTarget::Workspace(id), cx);
        cx.notify();
    }

    fn projects(&self) -> Vec<Project> {
        self.live
            .snapshot
            .as_deref()
            .map(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .map(|workspace| Project {
                        id: workspace.workspace_id.clone(),
                        label: workspace.label.clone(),
                        branch: workspace.branch.clone(),
                        focused: snapshot.focused_workspace_id.as_ref()
                            == Some(&workspace.workspace_id),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The list of workspaces under the header, while it is open.
    pub(super) fn render_project_picker(&self, top: f32, cx: &mut Context<Self>) -> Option<Div> {
        if !self.ide.picking {
            return None;
        }
        let theme = &self.theme;
        let projects = self.projects();
        let empty = projects.is_empty();
        Some(
            div()
                .debug_selector(|| "ide-projects".into())
                .absolute()
                .top(px(top))
                .left(px(6.))
                .right(px(6.))
                .max_h(px(320.))
                .overflow_hidden()
                .py(px(4.))
                .flex()
                .flex_col()
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .shadow_lg()
                .when(empty, |list| {
                    list.child(
                        div()
                            .px(px(10.))
                            .py(px(6.))
                            .text_color(rgb(theme.muted))
                            .child(crate::i18n::tr("No workspaces")),
                    )
                })
                .children(projects.into_iter().map(|project| {
                    let selector = format!("ide-project-{}", project.id);
                    let id = project.id;
                    div()
                        .id(SharedString::from(selector.clone()))
                        .debug_selector(move || selector.clone())
                        .mx(px(4.))
                        .px(px(8.))
                        .py(px(5.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(crate::config::corners::small()))
                        .cursor_pointer()
                        .when(project.focused, |row| row.bg(rgb(theme.active)))
                        .hover(|row| row.bg(rgb(theme.active)))
                        .child(
                            svg()
                                .path("icons/folder.svg")
                                .size(px(14.))
                                .flex_none()
                                .text_color(rgb(crate::icons::tint_for(
                                    "icons/folder.svg",
                                    theme.muted,
                                ))),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(project.label))
                        .children(project.branch.map(|branch| {
                            div()
                                .flex_none()
                                .max_w(px(110.))
                                .truncate()
                                .text_color(rgb(theme.muted))
                                .child(branch)
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pick_project(&id, cx);
                        }))
                })),
        )
    }
}
