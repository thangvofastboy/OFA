//! A security alert's Fix with agent: the fan-out dialog of the view's own
//! workspace, opened as its workspace menu would, with the alert's prompt
//! written in. Nothing starts until the user picks agents and confirms.

use crate::{
    HerdrWindow, browser::TabId, dialog_input::DialogInput, menu::Page, orchestrator::Error,
};
use gpui::{Context, Point, Window};

impl HerdrWindow {
    pub(super) fn fix_alert(
        &mut self,
        id: TabId,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.orchestrator_view(id).cloned() else {
            return;
        };
        let (shown, workspace) = {
            let view = view.read(cx);
            (
                view.target() == &self.endpoints[self.selected_endpoint].connection.target,
                view.workspace_id().to_owned(),
            )
        };
        if !shown {
            self.tell_orchestrator(id, Error::HostNotShown, cx);
            return;
        }
        // An open menu would be taken for the workspace's.
        if self.menu.page.is_some() {
            self.tell_orchestrator(id, Error::MenuOpen, cx);
            return;
        }
        if self
            .fan_out
            .as_ref()
            .is_some_and(|fan_out| !fan_out.composing())
        {
            self.tell_orchestrator(id, Error::FanOutBusy, cx);
            return;
        }
        self.open_workspace_menu(&workspace, Point::default(), window, cx);
        if self.menu.page != Some(Page::Workspace) {
            self.tell_orchestrator(id, Error::FanOutUnavailable, cx);
            return;
        }
        if self.fan_out_item().is_some() {
            self.open_fan_out(window, cx);
        }
        let opened = self.menu.page == Some(Page::FanOut)
            && self
                .fan_out
                .as_ref()
                .is_some_and(|fan_out| fan_out.composing());
        if !opened {
            // As every other refusal here, leave no menu behind.
            self.dismiss_menu(window, cx);
            self.tell_orchestrator(id, Error::FanOutUnavailable, cx);
            return;
        }
        let mut input = DialogInput::new(prompt);
        let end = input.text.len();
        input.selection = end..end;
        self.menu.input = Some(input);
        cx.notify();
    }
}
