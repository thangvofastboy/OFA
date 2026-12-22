//! The orchestrator in a tab: opening it for the focused workspace's
//! repository, restoring it after a restart, feeding it the theme, live
//! agents and GitHub account from the window's tick, and acting on its
//! events. The view itself is an entity that knows nothing of tabs.

use super::{Event, LiveAgent, LiveBranch, Look, OrchestratorView, Request, Timing};
use crate::{
    HerdrWindow, NavigationTarget,
    browser::{Location, OrchestratorRepo, Pick, Scope, Slot, Store, Tab, TabId, WebUrl},
    i18n::tr,
    window::Flash,
};
use gpui::{prelude::*, *};
use herdr_client::ConnectTarget;
use std::sync::Arc;

mod fix;
mod tasks;

/// Events waiting for the tick; a view cannot emit more than a few per frame.
const MAX_EVENTS: usize = 16;

/// An open orchestrator tab's view and its event subscription.
pub(crate) struct Orchestrator {
    pub(crate) view: Entity<OrchestratorView>,
    /// A Tasks tab's view, which is no orchestrator for routines or gates.
    pub(super) tasks_only: bool,
    pub(super) _events: Subscription,
}

#[cfg(test)]
impl Orchestrator {
    pub(crate) fn view(&self) -> &Entity<OrchestratorView> {
        &self.view
    }
}

impl Orchestrator {
    /// Syncs this tab's source again, so a changed `[linear]` filter applies.
    pub(crate) fn refresh(&self, cx: &mut App) {
        self.view.update(cx, |view, _| view.refresh());
    }
}

/// The live agents and workspace branches last handed to the views, and the
/// snapshots they came from, so they are rebuilt only when a snapshot changes.
#[derive(Default)]
pub(crate) struct LiveCache {
    from: Vec<usize>,
    agents: Arc<Vec<LiveAgent>>,
    branches: Arc<Vec<LiveBranch>>,
}

/// The orchestrator the popup shows and how wide it is drawn. Its tab is one
/// only the popup shows unless `in_strip`, when it is the workspace's tab
/// that already was in the strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OrchestratorPopup {
    in_strip: bool,
    tab: TabId,
    /// The share of the window it takes, at most [`MAX_POPUP_WIDTH`].
    width: f32,
}

/// The widest the popup is drawn: what it covers stays in sight beside it.
pub(crate) const MAX_POPUP_WIDTH: f32 = 0.7;

impl OrchestratorPopup {
    pub(crate) fn tab(self) -> TabId {
        self.tab
    }

    pub(crate) fn width(self) -> f32 {
        self.width
    }
}

/// The workspace's orchestrator tab, if it has one.
fn existing_orchestrator_tab(scope: &Scope, workspace: &str, cx: &App) -> Option<TabId> {
    cx.try_global::<Store>().and_then(|store| {
        store
            .in_workspace(scope, workspace)
            .find(|tab| matches!(&tab.location, Some(Location::Orchestrator { .. })))
            .map(|tab| tab.id)
    })
}

impl HerdrWindow {
    /// Opens the focused workspace's orchestrator tab, or brings back the one
    /// already open.
    pub(crate) fn open_orchestrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, workspace)) = self.browser_key() else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return;
        };
        let checkout = self.focused_checkout();
        self.open_orchestrator_in(workspace, checkout, window, cx);
    }

    /// Opens the focused workspace's orchestrator on its Companies tab, where
    /// the companies the agents work for are managed.
    pub(crate) fn open_companies_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_orchestrator_with(window, cx, |view, cx| view.show_companies(cx));
    }

    /// Opens the focused workspace's orchestrator, then lets `apply` set what
    /// it shows.
    fn open_orchestrator_with(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut OrchestratorView, &mut Context<OrchestratorView>),
    ) {
        let Some((_, workspace)) = self.browser_key() else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return;
        };
        let checkout = self.focused_checkout();
        let Some(id) = self.open_orchestrator_in(workspace, checkout, window, cx) else {
            return;
        };
        if let Some(orchestrator) = self.orchestrators.get(&id) {
            let view = orchestrator.view.clone();
            view.update(cx, apply);
        }
    }

    /// The workspace's orchestrator tab for `checkout`, or its Tasks tab when
    /// `tasks`, made when it is new, with its view ready. Shown by nothing
    /// here; callers decide where.
    fn orchestrator_tab_for(
        &mut self,
        workspace: String,
        checkout: Option<String>,
        tasks: bool,
        cx: &mut Context<Self>,
    ) -> Option<TabId> {
        let target = &self.endpoints[self.selected_endpoint].connection.target;
        if matches!(target, ConnectTarget::Socket(_) | ConnectTarget::Wsl { .. }) {
            self.show_flash(
                Flash::warning(tr("The orchestrator needs a local or SSH host")),
                cx,
            );
            return None;
        }
        let scope = crate::browser::scope(&self.endpoints[self.selected_endpoint]);
        let Some(repo) = checkout.and_then(|path| OrchestratorRepo::new(path).ok()) else {
            self.show_flash(
                Flash::warning(tr("This workspace has no folder to read")),
                cx,
            );
            return None;
        };
        let (existing, location) = if tasks {
            (
                tasks::existing_tasks_tab(&scope, &workspace, cx),
                Location::Tasks { repo },
            )
        } else {
            (
                existing_orchestrator_tab(&scope, &workspace, cx),
                Location::Orchestrator { repo },
            )
        };
        let opened = existing.or_else(|| {
            Store::update(cx, |store| {
                store.open(scope, &workspace, Some(location), None)
            })
        });
        let Some(id) = opened else {
            self.show_flash(Flash::warning(tr("Too many tabs are open")), cx);
            return None;
        };
        self.ensure_orchestrator(id, cx);
        Some(id)
    }

    /// Opens workspace `workspace`'s orchestrator tab, listing the repository
    /// of `checkout`. Another workspace than the focused one is switched to,
    /// and its tab shows once it is.
    pub(crate) fn open_orchestrator_in(
        &mut self,
        workspace: String,
        checkout: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabId> {
        let id = self.orchestrator_tab_for(workspace.clone(), checkout, false, cx)?;
        self.bring_forward(id, &workspace, window, cx);
        Some(id)
    }

    /// Shows app tab `id` of workspace `workspace` and focuses its view.
    /// Another workspace than the focused one is switched to, and the tab
    /// shows once it is.
    fn bring_forward(
        &mut self,
        id: TabId,
        workspace: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_menu(window, cx);
        if self
            .browser_key()
            .is_none_or(|(_, focused)| focused != workspace)
        {
            self.navigate(NavigationTarget::Workspace(workspace), cx);
            return;
        }
        // A workspace has one orchestrator tab and one Tasks tab: asked for
        // again, it moves to the group in use.
        match self.ensure_layout().map(|layout| layout.active()) {
            Some(group) => self.move_tab_to_group(Pick::Page(id), group, window, cx),
            None => self.show_browser_tab(id, window, cx),
        }
        if let Some(orchestrator) = self.orchestrators.get(&id) {
            let focus = orchestrator.view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
    }

    /// Shows the focused workspace's orchestrator in the popup beside the
    /// content, `width` of the window wide, instead of as a tab, and lets
    /// `apply` set what it shows. An open popup is reused: only its width and
    /// page change. Its full-screen button then makes it the tab; a tab made
    /// for the popup stays out of the strip until then.
    pub(crate) fn open_orchestrator_popup(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut OrchestratorView, &mut Context<OrchestratorView>),
    ) {
        if !self.close_cleanup_drawer(cx) {
            self.show_flash(
                Flash::warning(tr(
                    "Clean up is running a command as the administrator. Wait for it to finish.",
                )),
                cx,
            );
            return;
        }
        self.close_claude_drawer(cx);
        // A popup whose tab was closed elsewhere has nothing to show; it is
        // replaced rather than blocking the button.
        let open = self.orchestrator_popup.filter(|popup| {
            cx.try_global::<Store>()
                .is_some_and(|store| store.get(popup.tab()).is_some())
        });
        let Some((_, workspace)) = self.browser_key() else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return;
        };
        let scope = crate::browser::scope(&self.endpoints[self.selected_endpoint]);
        let existing = existing_orchestrator_tab(&scope, &workspace, cx);
        let checkout = self.focused_checkout();
        let Some(id) = self.orchestrator_tab_for(workspace, checkout, false, cx) else {
            return;
        };
        // Another workspace's popup gives way to this one's.
        let in_strip = match open {
            Some(popup) if popup.tab == id => popup.in_strip,
            Some(_) => {
                self.close_orchestrator_popup(window, cx);
                existing.is_some()
            }
            None => existing.is_some(),
        };
        self.dismiss_menu(window, cx);
        self.orchestrator_popup = Some(OrchestratorPopup {
            in_strip,
            tab: id,
            width: width.clamp(0.2, MAX_POPUP_WIDTH),
        });
        if let Some(orchestrator) = self.orchestrators.get(&id) {
            let view = orchestrator.view.clone();
            view.update(cx, apply);
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// The tab the popup shows that the strip must not list, if any.
    pub(crate) fn popup_hidden_tab(&self) -> Option<TabId> {
        let popup = self.orchestrator_popup?;
        (!popup.in_strip).then_some(popup.tab)
    }

    /// Makes the popup's orchestrator the full tab and shows it.
    pub(crate) fn orchestrator_popup_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.orchestrator_popup.take() else {
            return;
        };
        self.show_browser_tab(popup.tab(), window, cx);
        cx.notify();
    }

    /// Closes the popup, and the tab behind it when the popup made that tab.
    pub(crate) fn close_orchestrator_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.orchestrator_popup.take() else {
            return;
        };
        if !popup.in_strip {
            self.close_browser_tab(popup.tab, window, cx);
        }
        cx.notify();
    }

    /// Closes an open popup without a window handle, e.g. when switching the
    /// active device so the previous device's drawer never stays behind.
    pub(crate) fn dismiss_orchestrator_popup(&mut self, cx: &mut Context<Self>) {
        let Some(popup) = self.orchestrator_popup.take() else {
            return;
        };
        if !popup.in_strip {
            Store::update(cx, |store| store.close(popup.tab));
            self.forget_browser_tabs(|tab| tab == popup.tab);
        }
        cx.notify();
    }

    /// Whether the focused workspace's repository can be listed: a host
    /// scripts can run on, with a workspace open.
    pub(crate) fn can_open_orchestrator(&self) -> bool {
        self.orchestrator_host() && self.browser_key().is_some()
    }

    /// Whether the shown host can run the orchestrator's scripts.
    pub(crate) fn orchestrator_host(&self) -> bool {
        !matches!(
            self.endpoints[self.selected_endpoint].connection.target,
            ConnectTarget::Socket(_) | ConnectTarget::Wsl { .. }
        )
    }

    /// The folder new tabs of workspace `id` start in.
    pub(crate) fn workspace_folder(&self, id: &str) -> Option<String> {
        self.live
            .snapshot
            .as_deref()?
            .workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == id)
            .map(|workspace| workspace.new_workspace_cwd.clone())
            .filter(|path| !path.is_empty())
    }

    /// A folder of the focused workspace: its focused pane's, else the one
    /// new tabs start in.
    pub(crate) fn focused_checkout(&self) -> Option<String> {
        let snapshot = self.live.snapshot.as_deref()?;
        let workspace = snapshot.focused_workspace_id.as_deref()?;
        let pane = snapshot
            .panes
            .iter()
            .find(|pane| pane.workspace_id == workspace && pane.focused)
            .and_then(|pane| pane.foreground_cwd.clone().or_else(|| pane.cwd.clone()));
        pane.or_else(|| {
            snapshot
                .workspaces
                .iter()
                .find(|found| found.workspace_id == workspace)
                .map(|found| found.new_workspace_cwd.clone())
        })
        .filter(|path| !path.is_empty())
    }

    /// The orchestrator's look: the UI font's family at the terminal font's
    /// size, so Cmd-+ and Cmd-- scale it with the terminals.
    fn look(&self) -> Look {
        Look {
            theme: self.theme.clone(),
            ui: self.config.orchestrator.clone(),
            mono: self.config.terminal.clone(),
        }
    }

    /// The GitHub account a view on `target` reads and writes with: the SSH
    /// host's own account when it has one, as the GitHub page picks it for
    /// that host, else the main account. Never the host shown now, so a
    /// detached view keeps its account when another host is selected.
    pub(super) fn github_account(
        &self,
        target: &ConnectTarget,
    ) -> (Option<crate::github::Tokens>, Option<String>) {
        let host = self
            .endpoints
            .iter()
            .filter(|endpoint| matches!(endpoint.connection.target, ConnectTarget::Ssh { .. }))
            .find(|endpoint| &endpoint.connection.target == target)
            .and_then(|endpoint| self.menu.github_hosts.get(&endpoint.id));
        let profile =
            host.and_then(|auth| auth.profile.as_ref())
                .or(self.menu.github.profile.as_ref());
        match profile {
            Some(profile) => (Some(self.tokens_over(profile)), Some(profile.login.clone())),
            None => (None, None),
        }
    }

    /// Makes `id`'s view from its tab, if the window has none yet.
    fn ensure_orchestrator(&mut self, id: TabId, cx: &mut Context<Self>) {
        if self.orchestrators.contains_key(&id) {
            return;
        }
        let (repo, tasks_only) = match cx
            .try_global::<Store>()
            .and_then(|store| store.get(id))
            .and_then(|tab| tab.location.clone())
        {
            Some(Location::Orchestrator { repo }) => (repo, false),
            Some(Location::Tasks { repo }) => (repo, true),
            _ => return,
        };
        let Some((_, workspace_id)) = self.browser_key() else {
            return;
        };
        let target = self.endpoints[self.selected_endpoint]
            .connection
            .target
            .clone();
        let (token, login) = self.github_account(&target);
        let request = Request {
            target,
            checkout: repo.checkout,
            workspace_id,
            token,
            data_root: None,
            tracker_rules: crate::company::tracker_rules(cx),
            timing: Timing::default(),
        };
        let look = self.look();
        let view = cx.new(|cx| {
            let mut view = if tasks_only {
                OrchestratorView::tasks_only(request, look, cx)
            } else {
                OrchestratorView::new(request, look, cx)
            };
            view.set_github(None, login, cx);
            view
        });
        // Handled from the tick, which has the window acting on them needs.
        let events = cx.subscribe(&view, move |this, _, event: &Event, cx| {
            if this.orchestrator_events.len() < MAX_EVENTS {
                this.orchestrator_events.push((id, event.clone()));
                cx.notify();
            }
        });
        self.orchestrators.insert(
            id,
            Orchestrator {
                view,
                tasks_only,
                _events: events,
            },
        );
    }

    /// Runs every window tick: views for restored tabs are made, closed
    /// tabs' views go, and every view gets its worker's news and the
    /// window's current look, agents, and account.
    pub(crate) fn poll_orchestrators(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (id, event) in std::mem::take(&mut self.orchestrator_events) {
            self.orchestrator_event(id, event, window, cx);
        }
        let Some(store) = cx.try_global::<Store>() else {
            self.orchestrators.clear();
            return;
        };
        self.orchestrators.retain(|id, _| store.get(*id).is_some());
        if let Some((scope, workspace)) = self.browser_key() {
            let missing: Vec<TabId> = store
                .in_workspace(&scope, &workspace)
                .filter(|tab| {
                    matches!(
                        tab.location,
                        Some(Location::Orchestrator { .. } | Location::Tasks { .. })
                    ) && !self.orchestrators.contains_key(&tab.id)
                })
                .map(|tab| tab.id)
                .collect();
            for id in missing {
                self.ensure_orchestrator(id, cx);
            }
        }
        self.forget_closed_orchestrator_windows(cx);
        // Tasks tabs are fed too: their reads wait for them to be on screen.
        let views = self.hosted_views(true);
        if views.is_empty() {
            self.orchestrator_sampling = false;
            return;
        }
        // Hosts for open dispatch dialogs, ranked as smart dispatch ranks them.
        // Only a view of the shown host's repository can be ranked against it.
        let shown = self.endpoints[self.selected_endpoint]
            .connection
            .target
            .clone();
        let wanting: Vec<(Entity<OrchestratorView>, String)> = views
            .iter()
            .filter(|(_, view)| view.read(cx).wants_hosts())
            .map(|(_, view)| (view.clone(), view.read(cx).workspace_id().to_owned()))
            .collect();
        self.orchestrator_sampling = !wanting.is_empty();
        for (view, workspace) in wanting {
            let hosts = if view.read(cx).target() == &shown {
                let label = self
                    .orchestrator_repository(&workspace)
                    .map(|(_, label)| label)
                    .unwrap_or_default();
                self.dispatch_candidates(&label, cx)
            } else {
                Vec::new()
            };
            view.update(cx, |view, cx| view.set_hosts(hosts, cx));
        }
        let (live, branches) = self.live_agents();
        let look = self.look();
        // On screen: the drawer's view, a view a group shows, or one in its
        // own window.
        let popup = self.orchestrator_popup.map(|popup| popup.tab);
        let shown = self.shown_pages();
        for (id, view) in views {
            let visible = popup == Some(id)
                || shown.contains(&id)
                || self.detached_orchestrators.contains_key(&id);
            let (token, login) = self.github_account(view.read(cx).target());
            view.update(cx, |view, cx| {
                view.set_visible(visible, cx);
                view.poll(cx);
                view.set_look(look.clone(), cx);
                view.set_right_bar(self.config.right_bar, cx);
                view.set_grafana_url(&self.config.grafana.url, cx);
                view.set_live(live.clone(), branches.clone(), cx);
                view.set_github(token, login, cx);
            });
        }
        self.deliver_routines(window, cx);
    }

    /// Every agent and workspace branch on a connected host, rebuilt only
    /// when a snapshot changed.
    fn live_agents(&mut self) -> (Arc<Vec<LiveAgent>>, Arc<Vec<LiveBranch>>) {
        let snapshots: Vec<_> = (0..self.endpoints.len())
            .map(|index| {
                let live = if index == self.selected_endpoint {
                    &self.live
                } else {
                    &self.endpoints[index].live
                };
                live.snapshot
                    .as_ref()
                    .filter(|_| live.status.is_connected())
                    .cloned()
            })
            .collect();
        let from: Vec<usize> = snapshots
            .iter()
            .map(|snapshot| snapshot.as_ref().map_or(0, |s| Arc::as_ptr(s) as usize))
            .collect();
        if from == self.orchestrator_live.from {
            return (
                self.orchestrator_live.agents.clone(),
                self.orchestrator_live.branches.clone(),
            );
        }
        let place_of =
            |index: usize| super::actions::place(&self.endpoints[index].connection.target);
        let branches: Vec<LiveBranch> = snapshots
            .iter()
            .enumerate()
            .filter_map(|(index, snapshot)| Some((index, snapshot.as_ref()?)))
            .flat_map(|(index, snapshot)| {
                snapshot.workspaces.iter().filter_map(move |workspace| {
                    Some(LiveBranch {
                        host: place_of(index).0,
                        session: place_of(index).1,
                        workspace_id: workspace.workspace_id.clone(),
                        branch: workspace.branch.clone()?,
                    })
                })
            })
            .collect();
        let agents: Vec<LiveAgent> = snapshots
            .iter()
            .enumerate()
            .filter_map(|(index, snapshot)| Some((index, snapshot.as_ref()?)))
            .flat_map(|(index, snapshot)| {
                let (host, session) = place_of(index);
                snapshot.agents.iter().map(move |agent| LiveAgent {
                    endpoint: index,
                    host: host.clone(),
                    session: session.clone(),
                    workspace_id: agent.workspace_id.clone(),
                    pane_id: agent.pane_id.clone(),
                    status: agent.agent_status,
                    title: agent
                        .title
                        .as_deref()
                        .or(agent.terminal_title_stripped.as_deref())
                        .map(|title| crate::notifications::safe_text(title, 160))
                        .filter(|title| !title.trim().is_empty()),
                })
            })
            .collect();
        self.orchestrator_live = LiveCache {
            from,
            agents: Arc::new(agents),
            branches: Arc::new(branches),
        };
        (
            self.orchestrator_live.agents.clone(),
            self.orchestrator_live.branches.clone(),
        )
    }

    fn orchestrator_event(
        &mut self,
        id: TabId,
        event: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::LoadAgents { endpoint } => {
                if let Some(view) = self.orchestrator_view(id).cloned() {
                    let target = match &endpoint {
                        Some(endpoint) => self
                            .endpoints
                            .iter()
                            .find(|e| &e.id == endpoint)
                            .map(|e| e.connection.target.clone()),
                        None => Some(view.read(cx).target().clone()),
                    };
                    if let Some(target) = target {
                        view.update(cx, |view, cx| view.load_agents(endpoint, target, cx));
                    } else {
                        self.tell_orchestrator(id, super::Error::HostCannotTake, cx);
                    }
                }
            }
            Event::Dispatch { request, endpoint } => {
                self.dispatch_elsewhere(id, *request, &endpoint, cx)
            }
            Event::OpenWindow => self.detach_orchestrator(id, cx),
            Event::OpenDatabase { connection, file } => self.start_database(*connection, file, cx),
            Event::OpenKube(launch) => self.open_kube(&launch, cx),
            Event::OpenArgo(launch) => self.open_argo(&launch, cx),
            Event::OpenFile { path } => self.open_code_view(
                &crate::editor::EditorTarget { path, line: None },
                window,
                cx,
            ),
            Event::OpenReviewAt { path } => self.open_review_at(&path, window, cx),
            Event::OpenTaskReview(review) => self.open_task_review(id, *review, window, cx),
            Event::FixAlert { prompt } => self.fix_alert(id, prompt, window, cx),
            Event::OpenRun {
                endpoint, pane_id, ..
            } => {
                let Some(endpoint) = self.endpoints.get(endpoint).map(|e| e.id.clone()) else {
                    self.tell_orchestrator(id, super::Error::WorkspaceClosed, cx);
                    return;
                };
                if !self.navigate_endpoint(&endpoint, NavigationTarget::Pane(&pane_id), cx) {
                    self.tell_orchestrator(id, super::Error::MenuOpen, cx);
                }
            }
            Event::OpenWorkspace {
                host,
                session,
                workspace_id,
            } => {
                self.open_run_workspace(id, host.as_deref(), session.as_deref(), &workspace_id, cx)
            }
            Event::OpenUrl(url) => match WebUrl::try_from(url.as_str()) {
                Ok(url) => {
                    if let Some((_, workspace)) = self.browser_key() {
                        let endpoint = self.endpoints[self.selected_endpoint].id.clone();
                        self.open_workspace_page(&endpoint, &workspace, url, window, cx);
                    }
                }
                Err(_) => self.tell_orchestrator(id, super::Error::NotWebAddress, cx),
            },
            Event::OpenTasksTab { root } => self.open_tasks_tab_on(id, root, window, cx),
            Event::SignIn => {
                if self.open_menu(window, cx) {
                    self.menu.page = Some(crate::menu::Page::GitHub);
                }
                cx.notify();
            }
        }
    }

    /// The repository of workspace `id` on the shown host, as smart dispatch
    /// keys it: its Git common directory and its name.
    fn orchestrator_repository(&self, id: &str) -> Option<(String, String)> {
        let worktree = self
            .live
            .snapshot
            .as_deref()?
            .workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == id)?
            .worktree
            .as_ref()?;
        Some((worktree.key.clone(), worktree.label.clone()))
    }

    /// Sets `request` up for host `endpoint` as smart dispatch does, then
    /// hands it back to tab `id`'s view to run.
    fn dispatch_elsewhere(
        &mut self,
        id: TabId,
        mut request: super::DispatchRequest,
        endpoint: &str,
        cx: &mut Context<Self>,
    ) {
        let shown = &self.endpoints[self.selected_endpoint].connection.target;
        if self
            .orchestrator_view(id)
            .is_some_and(|view| view.read(cx).target() != shown)
        {
            self.tell_orchestrator(id, super::Error::HostNotShown, cx);
            return;
        }
        let set_up = self
            .orchestrator_repository(&request.workspace_id)
            .and_then(|(key, label)| {
                let origin = self.dispatch_origin(&request.workspace_id, &key, &label)?;
                let destination = self.dispatch_destination(endpoint)?;
                let target = self
                    .endpoints
                    .iter()
                    .find(|e| e.id == endpoint)?
                    .connection
                    .target
                    .clone();
                Some((
                    label,
                    super::actions::Elsewhere {
                        origin,
                        destination,
                        target,
                    },
                ))
            });
        let Some((label, elsewhere)) = set_up else {
            self.tell_orchestrator(id, super::Error::HostCannotTake, cx);
            return;
        };
        crate::dispatch::History::update(cx, |history| history.record(&label, endpoint));
        request.elsewhere = Some(elsewhere);
        if let Some(view) = self.orchestrator_view(id).cloned() {
            view.update(cx, |view, cx| view.dispatch_elsewhere(request, cx));
        }
    }

    /// Shows workspace `workspace_id` on the connected host `host` names:
    /// the shown host when it fits, else the first that does.
    fn open_run_workspace(
        &mut self,
        view: TabId,
        host: Option<&str>,
        session: Option<&str>,
        workspace_id: &str,
        cx: &mut Context<Self>,
    ) {
        let fits = |target: &ConnectTarget| {
            let place = super::actions::place(target);
            place.0.as_deref() == host && place.1.as_deref() == session
        };
        let has = |index: usize| {
            let live = if index == self.selected_endpoint {
                &self.live
            } else {
                &self.endpoints[index].live
            };
            live.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|workspace| workspace.workspace_id == workspace_id)
            })
        };
        let found = std::iter::once(self.selected_endpoint)
            .chain(0..self.endpoints.len())
            .find(|&index| fits(&self.endpoints[index].connection.target) && has(index));
        let Some(index) = found else {
            self.tell_orchestrator(view, super::Error::WorkspaceClosed, cx);
            return;
        };
        let id = self.endpoints[index].id.clone();
        if !self.navigate_endpoint(&id, NavigationTarget::Workspace(workspace_id), cx) {
            self.tell_orchestrator(view, super::Error::MenuOpen, cx);
        }
    }

    /// Shows why a view's request did not happen in that view's own banner:
    /// the window's flash draws over terminals, behind the view's tab.
    fn tell_orchestrator(&self, id: TabId, error: super::Error, cx: &mut Context<Self>) {
        if let Some(view) = self.orchestrator_view(id).cloned() {
            view.update(cx, |view, cx| view.report(error, cx));
        }
    }

    /// An orchestrator tab, drawn in `slot` where a page would be.
    pub(crate) fn render_orchestrator_tab(&self, slot: Slot, tab: &Tab) -> AnyElement {
        let body = match self.orchestrators.get(&tab.id) {
            Some(orchestrator) => orchestrator.view.clone().into_any_element(),
            None => div().into_any_element(),
        };
        div()
            .id(SharedString::from(slot.selector("orchestrator-tab")))
            .size_full()
            .min_w_0()
            .child(body)
            .into_any_element()
    }
}
