//! Going from a grid to an agent and back: a click or Enter opens the
//! tile's pane, and the shortcut returns to the grid it was opened from.
use super::{
    TileKey,
    layout::{self, Step},
};
use crate::{
    HerdrWindow,
    agent_notes::Origin,
    browser::{Pick, Store, TabId},
    navigation::NavigationTarget,
};
use gpui::{Context, KeyDownEvent, Window};

impl HerdrWindow {
    /// The grid's command: once, back to the grid an agent was last opened
    /// from, scrolled as it was, in its workspace; otherwise the focused
    /// workspace's grid, opened if need be.
    pub(crate) fn agents_grid_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origin = self.agents_grid.origin.take().and_then(|id| {
            let tab = cx.try_global::<Store>()?.get(id)?.clone();
            let index = self.endpoint_showing(&tab.scope, &tab.workspace_id)?;
            Some((tab, index))
        });
        let Some((tab, index)) = origin else {
            self.open_agents_grid(window, cx);
            return;
        };
        self.dismiss_menu(window, cx);
        self.ensure_grid_page(tab.id, cx);
        // Shown first: showing a page drops a pending terminal navigation.
        self.show_browser_tab(tab.id, window, cx);
        // Always asked for, even when the snapshot still shows the grid's
        // workspace: a navigation away, such as to the agent just opened,
        // may be on its way. Unlike `go_to_workspace`, it waits behind one
        // still landing rather than being dropped. Arriving keeps the page
        // the grid's group shows.
        let endpoint = self.endpoints[index].id.clone();
        self.navigate_endpoint(
            &endpoint,
            NavigationTarget::Workspace(&tab.workspace_id),
            cx,
        );
        match self.agents_grid.pages.get(&tab.id) {
            Some(page) if self.active_grid_page() == Some(tab.id) => {
                window.focus(&page.focus, cx);
            }
            Some(_) => self.focus_grid_when_shown(tab.id),
            None => {}
        }
        cx.notify();
    }

    /// Opens the agent of tile `key` on grid `id`, which remembers it as
    /// selected and as the grid to come back to.
    pub(crate) fn open_grid_agent(
        &mut self,
        id: TabId,
        key: &TileKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.menu.page.is_some() {
            return;
        }
        let Some(page) = self.agents_grid.pages.get_mut(&id) else {
            return;
        };
        page.selected = Some(key.clone());
        self.agents_grid.origin = Some(id);
        // In the workspace on screen, the agent's tab takes its group's
        // place at once, even from the grid in that group: the daemon may
        // already focus that tab, which then never moves. Elsewhere the
        // reveal does it once the daemon has arrived.
        if let Some(tab) = self.grid_agent_tab_here(key) {
            let group = self
                .ensure_layout()
                .map(|layout| layout.owner(&Pick::Herdr(tab.clone())));
            if let Some(group) = group {
                self.choose_herdr_tab(group, &tab, window, cx);
            }
        }
        if !self.navigate_endpoint(&key.endpoint, NavigationTarget::Pane(&key.pane), cx) {
            cx.notify();
            return;
        }
        // The notes' reveal: one slot a window, so a later notes delivery
        // replaces this one, and this replaces a pending delivery's.
        if let Some(origin) = Origin::of(self) {
            self.request_reveal(origin, &key.pane);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The Herdr tab of `key`'s agent when it runs in the workspace on
    /// screen.
    fn grid_agent_tab_here(&self, key: &TileKey) -> Option<String> {
        let selected = self.endpoints.get(self.selected_endpoint)?;
        if selected.id != key.endpoint {
            return None;
        }
        let snapshot = self.live.snapshot.as_deref()?;
        let agent = snapshot
            .agents
            .iter()
            .find(|agent| agent.pane_id == key.pane)?;
        (snapshot.focused_workspace_id.as_deref() == Some(agent.workspace_id.as_str())
            && snapshot.tabs.iter().any(|tab| tab.tab_id == agent.tab_id))
        .then(|| agent.tab_id.clone())
    }

    /// A key pressed on grid `id`: arrows, Home and End move the selection,
    /// Enter opens it. Whether the grid used the key.
    pub(crate) fn grid_key(
        &mut self,
        id: TabId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.modifiers.modified() {
            return false;
        }
        let metrics = self.grid_metrics();
        let Some(page) = self.agents_grid.pages.get_mut(&id) else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        if key == "enter" {
            let Some(selected) = page
                .selected
                .clone()
                .filter(|key| page.order.position(key).is_some())
            else {
                return false;
            };
            self.open_grid_agent(id, &selected, window, cx);
            return true;
        }
        let Some(step) = Step::of(key) else {
            return false;
        };
        let keys = page.order.keys();
        let from = page
            .selected
            .as_ref()
            .and_then(|key| page.order.position(key));
        let Some(to) = layout::step(from, keys.len(), page.columns, step) else {
            return true;
        };
        page.selected = Some(keys[to].clone());
        page.reveal_selected(metrics);
        cx.notify();
        true
    }
}
