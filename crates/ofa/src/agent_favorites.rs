// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-remote-control/src/control/favorites.rs and crates/sheprd-gpui/src/agent_favorites.rs.
// Changes: one JSON file on this computer, by host, instead of each host's daemon; herdr-core and
// named-session panes dropped, so a new boot drops every pane of its host.
//! The agents the user starred, which the agents panel and the phone list
//! first. They are kept by host and pane in `agent-favorites.json` and every
//! window and the phone share them. Herdr numbers panes from one again when
//! it restarts, so a host's favorites remember the daemon boot they were
//! made in and are dropped when another boot answers.

use crate::{HerdrWindow, endpoint::Endpoint, state_file};
use gpui::{App, Context, Global};
use herdr_client::ConnectTarget;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap, path::PathBuf, sync::Arc};

/// The most favorites one host keeps; past it, the oldest go.
pub(crate) const MAX_FAVORITES: usize = 256;
/// The longest pane id, boot id or host key, in bytes.
pub(crate) const MAX_ID_BYTES: usize = 256;
/// The most hosts kept.
const MAX_HOSTS: usize = 64;
/// Room for the most hosts and panes kept, each as long as accepted and
/// every byte escaped.
const MAX_FILE_BYTES: u64 = (MAX_HOSTS * (MAX_FAVORITES + 2) * (6 * MAX_ID_BYTES + 8) + 64) as u64;
const FILE: &str = "agent-favorites.json";

/// One host's favorite agents, by pane, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Favorites {
    /// The daemon boot its panes were starred in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boot: Option<String>,
    #[serde(default)]
    panes: Vec<String>,
}

/// One pane starred or unstarred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) pane: String,
    pub(crate) favorite: bool,
}

impl Favorites {
    fn contains(&self, pane: &str) -> bool {
        self.panes.iter().any(|favorite| favorite == pane)
    }

    /// Within bounds: no blank, oversized, or repeated pane, and at most
    /// [`MAX_FAVORITES`], the newest kept.
    #[must_use]
    fn bounded(mut self) -> Self {
        let mut kept: Vec<String> = Vec::with_capacity(self.panes.len().min(MAX_FAVORITES));
        for pane in self.panes.into_iter().rev() {
            if kept.len() == MAX_FAVORITES {
                break;
            }
            if valid_id(&pane) && !kept.contains(&pane) {
                kept.push(pane);
            }
        }
        kept.reverse();
        self.panes = kept;
        if !self.boot.as_deref().is_none_or(valid_id) {
            self.boot = None;
        }
        self
    }

    /// With `change` made: a starred pane goes last, as the newest. `None`
    /// when the pane is not a valid id.
    #[must_use]
    fn changed(mut self, change: &Change) -> Option<Self> {
        if !valid_id(&change.pane) {
            return None;
        }
        self.panes.retain(|pane| *pane != change.pane);
        if change.favorite {
            self.panes.push(change.pane.clone());
        }
        Some(self.bounded())
    }

    /// Follows the host's daemon `boot`: when it differs from the one these
    /// were starred in, its panes are other panes now. Returns whether
    /// anything changed.
    fn follow_boot(&mut self, boot: &str) -> bool {
        if !valid_id(boot) || self.boot.as_deref() == Some(boot) {
            return false;
        }
        if self.boot.is_some() {
            self.panes.clear();
        }
        self.boot = Some(boot.to_owned());
        true
    }
}

fn valid_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= MAX_ID_BYTES && !id.chars().any(char::is_control)
}

/// The key a host's favorites are kept under. Every window's first host is
/// `local`, which may be another session of this machine, so a session or
/// socket is part of its key.
pub(crate) fn host_key(endpoint: &Endpoint) -> Cow<'_, str> {
    if endpoint.id != crate::endpoint::LOCAL {
        return Cow::Borrowed(&endpoint.id);
    }
    match &endpoint.connection.target {
        ConnectTarget::Session { name, development } => Cow::Owned(format!(
            "local:session:{name}{}",
            if *development { ":dev" } else { "" }
        )),
        ConnectTarget::Socket(path) => Cow::Owned(format!("local:socket:{}", path.display())),
        _ => Cow::Borrowed(&endpoint.id),
    }
}

/// Every host's favorites as the app shows them, by host key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sets {
    hosts: BTreeMap<String, Favorites>,
}

impl Sets {
    /// Whether the agent in `pane` is a favorite on the host `host`.
    pub(crate) fn contains(&self, host: &str, pane: &str) -> bool {
        self.hosts
            .get(host)
            .is_some_and(|favorites| favorites.contains(pane))
    }

    /// Whether any host has a favorite: until one does, the panel is as it
    /// always was.
    pub(crate) fn any(&self) -> bool {
        self.hosts
            .values()
            .any(|favorites| !favorites.panes.is_empty())
    }

    /// The panes starred on `host`, the oldest first.
    pub(crate) fn panes(&self, host: &str) -> &[String] {
        self.hosts
            .get(host)
            .map_or(&[], |favorites| favorites.panes.as_slice())
    }

    /// `records` as starred, for tests of what draws them.
    #[cfg(test)]
    pub(crate) fn starred(records: &[(&str, &[&str])]) -> Self {
        let hosts = records
            .iter()
            .map(|(host, panes)| {
                let favorites = Favorites {
                    boot: None,
                    panes: panes.iter().map(|pane| (*pane).to_owned()).collect(),
                };
                ((*host).to_owned(), favorites)
            })
            .collect();
        Self { hosts }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    endpoints: BTreeMap<String, Favorites>,
}

fn parse(bytes: &[u8]) -> crate::Result<BTreeMap<String, Favorites>> {
    let saved: Saved = serde_json::from_slice(bytes)?;
    Ok(saved
        .endpoints
        .into_iter()
        .filter(|(host, _)| valid_id(host))
        .map(|(host, favorites)| (host, favorites.bounded()))
        .filter(|(_, favorites)| !favorites.panes.is_empty())
        .take(MAX_HOSTS)
        .collect())
}

/// The favorites, shared with every window, and their writer.
#[derive(Default)]
pub(crate) struct AgentFavorites {
    sets: Arc<Sets>,
    writer: Option<state_file::Writer<Saved>>,
}

impl Global for AgentFavorites {}

impl AgentFavorites {
    fn path() -> Option<PathBuf> {
        crate::preferences::state_dir().map(|dir| dir.join(FILE))
    }

    /// Called before starting GPUI. A missing or damaged file keeps none.
    pub(crate) fn load() -> Self {
        Self::at(Self::path())
    }

    fn at(path: Option<PathBuf>) -> Self {
        let hosts = path
            .as_deref()
            .map(|path| {
                state_file::read(path, MAX_FILE_BYTES)
                    .and_then(|bytes| bytes.as_deref().map_or(Ok(BTreeMap::new()), parse))
            })
            .transpose()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "Cannot restore the favorite agents");
                None
            })
            .unwrap_or_default();
        let writer = path.and_then(|path| {
            state_file::Writer::start("agent-favorites", path)
                .inspect_err(|error| tracing::warn!(%error, "Cannot start the favorites worker"))
                .ok()
        });
        Self {
            sets: Arc::new(Sets { hosts }),
            writer,
        }
    }

    pub(crate) fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.on_app_quit(|cx| {
            // Each change was handed to the writer as it was made; what it
            // has not written yet is written before the app exits.
            let writer = cx.global_mut::<Self>().writer.take();
            cx.background_executor().spawn(async move {
                if let Some(writer) = writer {
                    writer.finish();
                }
            })
        })
        .detach();
    }

    /// The favorites to draw from; none before [`Self::install`].
    pub(crate) fn current(cx: &App) -> Arc<Sets> {
        cx.try_global::<Self>()
            .map(|this| this.sets.clone())
            .unwrap_or_default()
    }

    /// Stars or unstars a pane of `host`, whose daemon runs `boot`. Returns
    /// `false` when the pane or host is no valid id, or too many hosts keep
    /// favorites. Creates an unsaved store for fixtures that never installed
    /// one.
    pub(crate) fn set(cx: &mut App, host: &str, boot: &str, change: &Change) -> bool {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>().apply(host, boot, change)
    }

    fn apply(&mut self, host: &str, boot: &str, change: &Change) -> bool {
        let known = self.sets.hosts.get(host);
        if !valid_id(host) || (known.is_none() && self.sets.hosts.len() >= MAX_HOSTS) {
            return false;
        }
        let mut favorites = known.cloned().unwrap_or_default();
        favorites.follow_boot(boot);
        let Some(next) = favorites.changed(change) else {
            return false;
        };
        if self.sets.hosts.get(host) != Some(&next) {
            self.replace(host, next);
        }
        true
    }

    /// Drops the favorites of `host` when its daemon answers with another
    /// boot than they were starred in. Runs every window tick, so it touches
    /// nothing while the boot stays.
    pub(crate) fn follow(cx: &mut App, host: &str, boot: &str) {
        let Some(this) = cx.try_global::<Self>() else {
            return;
        };
        let Some(favorites) = this.sets.hosts.get(host) else {
            return;
        };
        if favorites.boot.as_deref() == Some(boot) {
            return;
        }
        let mut favorites = favorites.clone();
        if favorites.follow_boot(boot) {
            cx.global_mut::<Self>().replace(host, favorites);
        }
    }

    fn replace(&mut self, host: &str, favorites: Favorites) {
        let mut sets = (*self.sets).clone();
        if favorites.panes.is_empty() {
            sets.hosts.remove(host);
        } else {
            sets.hosts.insert(host.to_owned(), favorites);
        }
        self.sets = Arc::new(sets);
        if let Some(writer) = &self.writer {
            writer.save(Saved {
                endpoints: self.sets.hosts.clone(),
            });
        }
    }

    #[cfg(test)]
    fn finish(&mut self) {
        if let Some(writer) = self.writer.take() {
            writer.finish();
        }
    }
}

impl HerdrWindow {
    /// Drops the favorites of each host whose daemon restarted, and takes
    /// the favorites shown when they changed. Runs every window tick.
    pub(crate) fn sync_agent_favorites(&mut self, cx: &mut Context<Self>) {
        for (index, endpoint) in self.endpoints.iter().enumerate() {
            let live = if index == self.selected_endpoint {
                &self.live
            } else {
                &endpoint.live
            };
            if let Some(snapshot) = live.snapshot.as_deref() {
                AgentFavorites::follow(cx, &host_key(endpoint), &snapshot.boot_id);
            }
        }
        let sets = AgentFavorites::current(cx);
        if !Arc::ptr_eq(&sets, &self.agent_favorites) {
            let changed = *sets != *self.agent_favorites;
            self.agent_favorites = sets;
            if changed {
                cx.notify();
            }
        }
    }

    /// Whether the agent in `pane`, of the host at endpoint `index`, is a
    /// favorite there.
    pub(crate) fn favorite_agent(&self, index: usize, pane: &str) -> bool {
        self.endpoints
            .get(index)
            .is_some_and(|endpoint| self.agent_favorites.contains(&host_key(endpoint), pane))
    }

    /// Each endpoint's host key, in the window's order: made once for a pass
    /// over many agents rather than once an agent.
    pub(crate) fn favorite_hosts(&self) -> Vec<Cow<'_, str>> {
        self.endpoints.iter().map(host_key).collect()
    }

    /// [`Self::favorite_agent`] with the keys of [`Self::favorite_hosts`].
    pub(crate) fn favorite_in(&self, hosts: &[Cow<'_, str>], index: usize, pane: &str) -> bool {
        hosts
            .get(index)
            .is_some_and(|host| self.agent_favorites.contains(host, pane))
    }

    /// Whether the agent in `pane`, on the selected host, is a favorite
    /// there; `None` when no agent runs in it.
    pub(crate) fn pane_favorite(&self, pane: &str) -> Option<bool> {
        let snapshot = self.live.snapshot.as_ref()?;
        snapshot
            .agents
            .iter()
            .any(|agent| agent.pane_id == pane)
            .then(|| self.favorite_agent(self.selected_endpoint, pane))
    }

    /// The panes starred on the selected host, the oldest first.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn starred_panes(&self, cx: &App) -> Vec<String> {
        self.endpoints
            .get(self.selected_endpoint)
            .map(|endpoint| {
                AgentFavorites::current(cx)
                    .panes(&host_key(endpoint))
                    .to_vec()
            })
            .unwrap_or_default()
    }

    /// Stars or unstars the agent in `pane` of the host at endpoint `index`,
    /// and shows it at once. Returns `false` when no agent runs there, unless it unstars a starred pane.
    pub(crate) fn star_agent(
        &mut self,
        index: usize,
        pane: &str,
        favorite: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(endpoint) = self.endpoints.get(index) else {
            return false;
        };
        let live = if index == self.selected_endpoint {
            &self.live
        } else {
            &endpoint.live
        };
        let Some(snapshot) = live.snapshot.as_deref() else {
            return false;
        };
        let host = host_key(endpoint);
        // An agent that has exited can still be unstarred, else its star waits for the next boot.
        let known = snapshot.agents.iter().any(|agent| agent.pane_id == pane)
            || (!favorite && AgentFavorites::current(cx).contains(&host, pane));
        if !known {
            return false;
        }
        let change = Change {
            pane: pane.to_owned(),
            favorite,
        };
        if !AgentFavorites::set(cx, &host, &snapshot.boot_id, &change) {
            return false;
        }
        self.sync_agent_favorites(cx);
        true
    }

    /// [`Self::star_agent`] for the phone across any enabled endpoint (local or
    /// remote SSH). When `host_id` is omitted, checks the selected endpoint
    /// first, then any other enabled endpoint running an agent in `pane`.
    pub(crate) fn star_phone_agent(
        &mut self,
        pane: &str,
        host_id: Option<&str>,
        favorite: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let sets = AgentFavorites::current(cx);
        let matches = |index: usize, endpoint: &Endpoint| {
            if !endpoint.enabled {
                return false;
            }
            if let Some(host) = host_id
                && endpoint.id != host
            {
                return false;
            }
            let live = if index == self.selected_endpoint {
                &self.live
            } else {
                &endpoint.live
            };
            live.snapshot
                .as_deref()
                .is_some_and(|snapshot| snapshot.agents.iter().any(|agent| agent.pane_id == pane))
                || (!favorite && sets.contains(&host_key(endpoint), pane))
        };
        let index = self
            .endpoints
            .get(self.selected_endpoint)
            .filter(|endpoint| matches(self.selected_endpoint, endpoint))
            .map(|_| self.selected_endpoint)
            .or_else(|| {
                self.endpoints
                    .iter()
                    .enumerate()
                    .position(|(index, endpoint)| {
                        index != self.selected_endpoint && matches(index, endpoint)
                    })
            });
        index.is_some_and(|index| self.star_agent(index, pane, favorite, cx))
    }
}

#[cfg(test)]
mod tests;
