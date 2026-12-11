//! The autopilot's own orchestrator workers, one per repository the active
//! company names by checkout path, running without an open view so the
//! planner sees their issues and runs. They are bounded, started only while
//! the company's autopilot proposes, and dropped (which cancels them, never
//! joining a thread here) as soon as it stops or the company changes.
//!
//! What only a main window knows, the GitHub sign-in and the local daemon's
//! workspaces and agents, is read from the frontmost one.
use crate::{
    HerdrWindow,
    company::{self, Company},
    github::Tokens,
    orchestrator::{Notice, Request, Service, Snapshot, Timing},
};
use gpui::App;
use herdr_client::{
    ConnectTarget,
    protocol::{AgentStatus, ClientShellAgent, ClientShellTab, ClientShellWorkspace},
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

/// The most repositories synced at once for the autopilot.
pub(crate) const MAX_SYNCED: usize = 8;

/// One synced repository.
struct Synced {
    service: Service,
    snapshot: Snapshot,
    /// Whether it was started with a GitHub sign-in.
    signed_in: bool,
}

/// The autopilot's workers, by main checkout path as the company names it.
#[derive(Default)]
pub(crate) struct Workers {
    repos: HashMap<String, Synced>,
}

impl std::fmt::Debug for Workers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workers")
            .field("repos", &self.repos.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// The checkouts `company` names by path, `~` expanded, at most
/// [`MAX_SYNCED`]. Rules naming a remote have no checkout to sync here.
pub(crate) fn wanted(company: &Company, home: Option<&Path>) -> Vec<String> {
    let mut paths: Vec<String> = company
        .repos
        .iter()
        .map(|rule| rule.path_or_remote.trim())
        .filter(|written| company::is_path(written))
        .filter_map(|written| company::expand(written, home))
        .filter_map(|path| {
            path.to_str()
                .map(|path| path.trim_end_matches('/').to_owned())
        })
        .filter(|path| !path.is_empty())
        .collect();
    paths.dedup();
    paths.truncate(MAX_SYNCED);
    paths
}

impl Workers {
    /// Starts a worker for each of `wanted` without one and drops the rest.
    /// A worker started before the user signed in to GitHub is refreshed
    /// with the sign-in once there is one.
    pub(crate) fn reconcile(&mut self, wanted: &[String], tokens: Option<&Tokens>) {
        self.repos.retain(|path, _| wanted.contains(path));
        for path in wanted {
            if let Some(synced) = self.repos.get_mut(path) {
                if !synced.signed_in && tokens.is_some() {
                    synced.service.refresh(tokens.cloned());
                    synced.signed_in = true;
                }
                continue;
            }
            let request = Request {
                target: ConnectTarget::Local,
                checkout: path.clone(),
                // A dispatch names its workspace itself, from the window.
                workspace_id: String::new(),
                token: tokens.cloned(),
                data_root: None,
                tracker_rules: Vec::new(),
                timing: Timing::default(),
            };
            match Service::start(request) {
                Ok(service) => {
                    self.repos.insert(
                        path.clone(),
                        Synced {
                            service,
                            snapshot: Snapshot::default(),
                            signed_in: tokens.is_some(),
                        },
                    );
                }
                Err(error) => tracing::warn!(%error, path, "Cannot start an autopilot sync"),
            }
        }
    }

    /// Stops every worker.
    pub(crate) fn clear(&mut self) {
        self.repos.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.repos.len()
    }

    /// Takes each worker's newest snapshot and the outcomes of actions it
    /// carried out since the last call.
    pub(crate) fn poll(&mut self) -> Vec<Notice> {
        let mut notices = Vec::new();
        for synced in self.repos.values_mut() {
            if let Some(snapshot) = synced.service.poll() {
                synced.snapshot = snapshot;
            }
            notices.extend(synced.service.notices());
        }
        notices
    }

    /// Each synced repository's path and latest snapshot.
    pub(crate) fn snapshots(&self) -> impl Iterator<Item = (&str, &Snapshot)> {
        self.repos
            .iter()
            .map(|(path, synced)| (path.as_str(), &synced.snapshot))
    }

    pub(crate) fn snapshot(&self, path: &str) -> Option<&Snapshot> {
        self.repos.get(path).map(|synced| &synced.snapshot)
    }

    pub(crate) fn service(&self, path: &str) -> Option<&Service> {
        self.repos.get(path).map(|synced| &synced.service)
    }
}

/// What the frontmost main window knows that the autopilot needs.
#[derive(Clone, Default)]
pub(crate) struct WindowFacts {
    pub(crate) tokens: Option<Tokens>,
    /// The workspaces of this machine's daemons.
    pub(crate) workspaces: Vec<ClientShellWorkspace>,
    /// What each agent pane on this machine's daemons is doing.
    pub(crate) agents: HashMap<String, AgentStatus>,
    /// The agent panes themselves, in the daemons' order, for the phone.
    pub(crate) agent_panes: Vec<ClientShellAgent>,
    /// The tabs of every workspace, for the phone to switch between.
    pub(crate) tabs: Vec<ClientShellTab>,
    /// The agent panes starred on their own daemon (`agent_favorites`).
    pub(crate) favorites: HashSet<String>,
}

impl std::fmt::Debug for WindowFacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowFacts")
            .field("signed_in", &self.tokens.is_some())
            .field("workspaces", &self.workspaces.len())
            .field("agents", &self.agents.len())
            .field("agent_panes", &self.agent_panes.len())
            .field("tabs", &self.tabs.len())
            .field("favorites", &self.favorites.len())
            .finish()
    }
}

/// The main windows, the active one first.
pub(crate) fn windows(cx: &App) -> Vec<gpui::WindowHandle<HerdrWindow>> {
    let active = cx.active_window().map(|window| window.window_id());
    let mut windows: Vec<_> = cx
        .windows()
        .into_iter()
        .filter_map(|handle| handle.downcast::<HerdrWindow>())
        .collect();
    windows.sort_by_key(|handle| Some(handle.window_id()) != active);
    windows
}

/// Reads [`WindowFacts`] from the frontmost main window; nothing without one.
pub(crate) fn window_facts(cx: &App) -> WindowFacts {
    let Some(view) = windows(cx)
        .into_iter()
        .find_map(|handle| handle.read(cx).ok())
    else {
        return WindowFacts::default();
    };
    let mut facts = WindowFacts {
        tokens: view.main_tokens(),
        ..WindowFacts::default()
    };
    let starred = crate::agent_favorites::AgentFavorites::current(cx);
    for (index, endpoint) in view.endpoints.iter().enumerate() {
        if !matches!(
            endpoint.connection.target,
            ConnectTarget::Local | ConnectTarget::Session { .. }
        ) {
            continue;
        }
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let Some(snapshot) = live.snapshot.as_deref() else {
            continue;
        };
        facts.workspaces.extend(snapshot.workspaces.iter().cloned());
        facts.agents.extend(
            snapshot
                .agents
                .iter()
                .map(|agent| (agent.pane_id.clone(), agent.agent_status)),
        );
        facts.agent_panes.extend(snapshot.agents.iter().cloned());
        // Per host, so a pane id another daemon also uses is not starred too.
        let host = crate::agent_favorites::host_key(endpoint);
        facts.favorites.extend(
            snapshot
                .agents
                .iter()
                .filter(|agent| starred.contains(&host, &agent.pane_id))
                .map(|agent| agent.pane_id.clone()),
        );
        facts.tabs.extend(snapshot.tabs.iter().cloned());
    }
    facts
}
