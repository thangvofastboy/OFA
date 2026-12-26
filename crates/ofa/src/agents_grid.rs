//! The agents grid: a tab, beside the workspace's terminals and pages, with
//! a tile for every agent the sidebar lists, on every host: its status,
//! name, where it runs, and the last rows of its screen. Clicking a tile
//! opens its pane; the grid's shortcut comes back to the grid it was opened
//! from, scrolled where it was, the opened agent selected.
//!
//! Drawing reads what the window tick prepared. The screens come from
//! [`crate::agent_peek`], read by one background job only while a grid is
//! on screen and the app is in front, and only on this machine's daemons:
//! a tile on another host shows its status alone.

mod layout;
mod navigate;
mod order;
mod refresh;
mod view;

#[cfg(test)]
mod tests;

use crate::i18n::tr;
use crate::{
    HerdrWindow, agent_peek,
    browser::{Location, Pick, Shown, Store, TabId},
    window::Flash,
};
use gpui::{prelude::*, *};
use refresh::{Candidate, Card, Fence, Source, Tile};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

/// How long the grid waits to be drawn, coming back from another
/// workspace, before it gives up taking the keyboard.
const FOCUS_WAIT: Duration = Duration::from_secs(5);

/// A tile's agent: its endpoint, by id, and its pane. Pane ids repeat
/// across hosts, and endpoint indices move when devices are reordered.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TileKey {
    pub(crate) endpoint: String,
    pub(crate) pane: String,
}

/// One open grid tab's own state.
pub(crate) struct Page {
    /// The columns its tiles were last laid out in.
    columns: usize,
    pub(crate) focus: FocusHandle,
    pub(crate) order: order::Order,
    pub(crate) scroll: ScrollHandle,
    pub(crate) selected: Option<TileKey>,
    /// Whether it was on screen at the last tick.
    shown: bool,
}

/// The grids of a window: each tab's page, every listed agent's tile, and
/// the job reading the screens of those on screen.
#[derive(Default)]
pub(crate) struct AgentsGrid {
    /// A grid to give the keyboard once it is drawn, until a deadline.
    focus_when_shown: Option<(TabId, Instant)>,
    /// The grid that held the keyboard while no menu was open.
    held: Option<TabId>,
    job: Option<Task<()>>,
    menu_open: bool,
    /// The grid an agent was last opened from, which the shortcut returns to.
    origin: Option<TabId>,
    pub(crate) pages: HashMap<TabId, Page>,
    pub(crate) tiles: HashMap<TileKey, Tile>,
}

impl HerdrWindow {
    /// Opens the agents grid in a tab of the focused workspace, or brings
    /// back the one already open there.
    pub(crate) fn open_agents_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((scope, workspace)) = self.browser_key() else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return;
        };
        let existing = cx.try_global::<Store>().and_then(|store| {
            store
                .in_workspace(&scope, &workspace)
                .find(|tab| matches!(tab.location, Some(Location::Agents)))
                .map(|tab| tab.id)
        });
        let opened = existing.or_else(|| {
            Store::update(cx, |store| {
                store.open(scope, &workspace, Some(Location::Agents), None)
            })
        });
        let Some(id) = opened else {
            self.show_flash(Flash::warning(tr("Too many tabs are open")), cx);
            return;
        };
        self.dismiss_menu(window, cx);
        self.ensure_grid_page(id, cx);
        self.show_browser_tab(id, window, cx);
        if let Some(page) = self.agents_grid.pages.get(&id) {
            window.focus(&page.focus, cx);
        }
        cx.notify();
    }

    pub(crate) fn ensure_grid_page(&mut self, id: TabId, cx: &mut Context<Self>) {
        if self.agents_grid.pages.contains_key(&id) {
            return;
        }
        let mut order = order::Order::default();
        order.rebuild(
            &self
                .grid_listed()
                .into_iter()
                .map(|(key, _)| key)
                .collect::<Vec<_>>(),
        );
        self.agents_grid.pages.insert(
            id,
            Page {
                columns: 1,
                focus: cx.focus_handle(),
                order,
                scroll: ScrollHandle::new(),
                selected: None,
                shown: false,
            },
        );
    }

    /// Runs every window tick.
    pub(crate) fn poll_agents_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll_agents_grid_when(crate::power::foreground(), window, cx);
    }

    /// Gives restored grid tabs of the focused workspace a page and drops
    /// closed tabs' pages, prepares each listed agent's tile, keeps each
    /// page's order, hands the keyboard back after a menu, and runs the
    /// refresh job while a grid is on screen and the app, by `foreground`,
    /// in front.
    pub(crate) fn poll_agents_grid_when(
        &mut self,
        foreground: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = cx.try_global::<Store>() else {
            self.agents_grid = AgentsGrid::default();
            return;
        };
        self.agents_grid
            .pages
            .retain(|id, _| store.get(*id).is_some());
        let missing: Vec<TabId> = self
            .browser_key()
            .map(|(scope, workspace)| {
                store
                    .in_workspace(&scope, &workspace)
                    .filter(|tab| {
                        matches!(tab.location, Some(Location::Agents))
                            && !self.agents_grid.pages.contains_key(&tab.id)
                    })
                    .map(|tab| tab.id)
                    .collect()
            })
            .unwrap_or_default();
        for id in missing {
            self.ensure_grid_page(id, cx);
        }
        if self.agents_grid.pages.is_empty() {
            self.agents_grid = AgentsGrid::default();
            return;
        }

        let visible: HashSet<TabId> = self.visible_grid_pages(cx).into_iter().collect();
        if visible.is_empty() {
            // Nothing on screen: the tiles wait as they are, and a page
            // shown again takes the sidebar's order then.
            for page in self.agents_grid.pages.values_mut() {
                page.shown = false;
            }
            self.restore_grid_focus(window, cx);
            self.sync_grid_job(false, cx);
            return;
        }
        let listed = self.grid_listed();
        let mut changed = self.update_grid_tiles(&listed);
        let keys: Vec<TileKey> = listed.into_iter().map(|(key, _)| key).collect();
        let metrics = self.grid_metrics();
        for (id, page) in &mut self.agents_grid.pages {
            let shown = visible.contains(id);
            let width = f32::from(page.scroll.bounds().size.width);
            let columns = layout::columns(width);
            if page.columns != columns {
                page.columns = columns;
                changed = true;
            }
            if shown && !page.shown {
                changed |= page.order.rebuild(&keys);
                page.reveal_selected(metrics);
            } else if shown {
                changed |= page.order.merge(&keys);
            }
            page.shown = shown;
        }
        self.restore_grid_focus(window, cx);
        self.sync_grid_job(foreground && !visible.is_empty(), cx);
        if changed {
            cx.notify();
        }
    }

    /// Each listed agent's tile, and only theirs. Whether one changed.
    fn update_grid_tiles(&mut self, listed: &[(TileKey, Card)]) -> bool {
        let tiles = &mut self.agents_grid.tiles;
        let before = tiles.len();
        let wanted: HashSet<&TileKey> = listed.iter().map(|(key, _)| key).collect();
        tiles.retain(|key, _| wanted.contains(key));
        let mut changed = tiles.len() != before;
        for (key, card) in listed {
            match tiles.get_mut(key) {
                Some(tile) if tile.card == *card => {}
                Some(tile) => {
                    tile.card = card.clone();
                    changed = true;
                }
                None => {
                    tiles.insert(key.clone(), Tile::new(card.clone()));
                    changed = true;
                }
            }
        }
        changed
    }

    /// Every agent the sidebar lists, in its order, with what its tile says.
    fn grid_listed(&self) -> Vec<(TileKey, Card)> {
        let several = self.endpoints.len() > 1;
        self.grid_agents()
            .into_iter()
            .filter_map(|(index, agent, place)| {
                let endpoint = self.endpoints.get(index)?;
                let place = match place {
                    Some((workspace, Some(tab))) => format!("{workspace} \u{203a} {tab}"),
                    Some((workspace, None)) => workspace.to_owned(),
                    None => String::new(),
                };
                let card = Card {
                    host: several.then(|| endpoint.label.clone().into()),
                    name: crate::sidebar::agent_name(agent).to_owned().into(),
                    place: place.into(),
                    status: agent.agent_status,
                };
                let key = TileKey {
                    endpoint: endpoint.id.clone(),
                    pane: agent.pane_id.clone(),
                };
                Some((key, card))
            })
            .collect()
    }

    /// The grid pages some group draws now.
    pub(crate) fn visible_grid_pages(&self, cx: &App) -> Vec<TabId> {
        self.drawn_group_slots()
            .into_iter()
            .filter_map(|slot| match self.group_shown(slot.id, cx) {
                Shown::Page(id) if self.agents_grid.pages.contains_key(&id) => Some(id),
                _ => None,
            })
            .collect()
    }

    /// The grid the group in use shows, if it shows one.
    fn active_grid_page(&self) -> Option<TabId> {
        match self.group_pick(self.active_group()?)? {
            Pick::Page(id) if self.agents_grid.pages.contains_key(&id) => Some(id),
            _ => None,
        }
    }

    /// The tiles on screen, with how each can be read.
    fn grid_candidates(&self, cx: &App) -> Vec<Candidate> {
        let metrics = self.grid_metrics();
        let mut candidates = Vec::new();
        for id in self.visible_grid_pages(cx) {
            let Some(page) = self.agents_grid.pages.get(&id) else {
                continue;
            };
            let keys = page.order.keys();
            let range = layout::visible(
                keys.len(),
                page.columns,
                metrics,
                -f32::from(page.scroll.offset().y),
                f32::from(page.scroll.bounds().size.height),
            );
            candidates.extend(
                keys[range]
                    .iter()
                    .filter_map(|key| self.grid_candidate(key)),
            );
        }
        candidates
    }

    fn grid_candidate(&self, key: &TileKey) -> Option<Candidate> {
        let (index, endpoint) = self
            .endpoints
            .iter()
            .enumerate()
            .find(|(_, endpoint)| endpoint.id == key.endpoint)?;
        let live = if index == self.selected_endpoint {
            &self.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref()?;
        let agent = snapshot
            .agents
            .iter()
            .find(|agent| agent.pane_id == key.pane)?;
        let source = endpoint
            .connection
            .target
            .socket_path()
            .ok()
            .and_then(|client| agent_peek::api_socket(&client).ok())
            .map_or(Source::None, Source::Local);
        Some(Candidate {
            fence: Fence {
                boot_id: snapshot.boot_id.clone(),
                generation: endpoint.generation,
            },
            key: key.clone(),
            seq: agent.state_change_seq,
            source,
            status: agent.agent_status,
        })
    }

    /// The daemon `endpoint` speaks to now, if connected.
    fn grid_fence(&self, endpoint: &str) -> Option<Fence> {
        let (index, found) = self
            .endpoints
            .iter()
            .enumerate()
            .find(|(_, candidate)| candidate.id == endpoint)?;
        let live = if index == self.selected_endpoint {
            &self.live
        } else {
            &found.live
        };
        Some(Fence {
            boot_id: live.snapshot.as_ref()?.boot_id.clone(),
            generation: found.generation,
        })
    }

    fn grid_metrics(&self) -> layout::Metrics {
        layout::Metrics::new(self.config.ui.size, self.config.terminal.size)
    }

    /// Hands the keyboard back to the grid the group in use shows once a
    /// menu that took it from there closes, and to a grid that was asked
    /// for once it is drawn.
    fn restore_grid_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let menu_open = self.menu.page.is_some();
        let closed = std::mem::replace(&mut self.agents_grid.menu_open, menu_open) && !menu_open;
        if menu_open {
            return;
        }
        let active = self.active_grid_page();
        if let Some((id, until)) = self.agents_grid.focus_when_shown {
            if Instant::now() >= until || !self.agents_grid.pages.contains_key(&id) {
                self.agents_grid.focus_when_shown = None;
            } else if active == Some(id) {
                self.agents_grid.focus_when_shown = None;
                if let Some(page) = self.agents_grid.pages.get(&id) {
                    window.focus(&page.focus, cx);
                }
            }
        }
        if closed
            && active.is_some()
            && active == self.agents_grid.held
            && self.focus.is_focused(window)
            && let Some(page) = active.and_then(|id| self.agents_grid.pages.get(&id))
        {
            window.focus(&page.focus, cx);
        }
        self.agents_grid.held = self
            .agents_grid
            .pages
            .iter()
            .find(|(_, page)| page.focus.is_focused(window))
            .map(|(id, _)| *id);
    }

    /// Asks for the grid `id` to take the keyboard once it is drawn.
    fn focus_grid_when_shown(&mut self, id: TabId) {
        self.agents_grid.focus_when_shown = Some((id, Instant::now() + FOCUS_WAIT));
    }
}

impl Page {
    /// Scrolls so the selected tile is on screen, if it fell out of view.
    fn reveal_selected(&self, metrics: layout::Metrics) {
        let Some(index) = self
            .selected
            .as_ref()
            .and_then(|key| self.order.position(key))
        else {
            return;
        };
        let height = f32::from(self.scroll.bounds().size.height);
        if height <= 0. {
            return;
        }
        let top = -f32::from(self.scroll.offset().y);
        if let Some(top) = layout::reveal(index, self.columns, metrics, top, height) {
            let mut offset = self.scroll.offset();
            offset.y = px(-top);
            self.scroll.set_offset(offset);
        }
    }
}
