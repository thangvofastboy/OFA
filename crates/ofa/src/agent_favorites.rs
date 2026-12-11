//! Persistent favorite agents per endpoint and daemon boot.
//!
//! Favorites are partitioned above non-favorite agents in both the desktop
//! sidebar and mobile agent lists while preserving sort order within each
//! group. When a daemon restarts (`boot` changes), pane IDs start over so the
//! previous boot's favorites for that endpoint are dropped.

#[cfg(test)]
mod tests;

use crate::state_file;
use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

/// Most favorite panes stored per endpoint.
pub(crate) const MAX_PANES_PER_ENDPOINT: usize = 256;
/// Most endpoints retained in the state file.
const MAX_ENDPOINTS: usize = 64;
/// Maximum byte length of an endpoint, boot, or pane identifier.
const MAX_FIELD_BYTES: usize = 256;
const MAX_FILE_BYTES: u64 =
    (MAX_ENDPOINTS * (MAX_PANES_PER_ENDPOINT + 2) * (MAX_FIELD_BYTES + 8) + 256) as u64;
const FILE: &str = "agent-favorites.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct EndpointFavorites {
    #[serde(default)]
    boot: String,
    #[serde(default)]
    panes: Vec<String>,
}

impl EndpointFavorites {
    fn sanitized(self) -> Option<Self> {
        if self.boot.len() > MAX_FIELD_BYTES {
            return None;
        }
        let mut panes = Vec::new();
        for pane in self.panes {
            if pane.is_empty() || pane.len() > MAX_FIELD_BYTES || panes.contains(&pane) {
                continue;
            }
            panes.push(pane);
            if panes.len() >= MAX_PANES_PER_ENDPOINT {
                break;
            }
        }
        (!panes.is_empty()).then_some(Self {
            boot: self.boot,
            panes,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    endpoints: BTreeMap<String, EndpointFavorites>,
}

/// Immutable snapshot of all favorite pane sets, shared with windows and views.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sets {
    endpoints: BTreeMap<String, EndpointFavorites>,
}

impl Sets {
    /// Returns whether `pane` is starred on `(endpoint, boot)`.
    pub(crate) fn is_favorite(&self, endpoint: &str, boot: &str, pane: &str) -> bool {
        self.endpoints
            .get(endpoint)
            .filter(|entry| entry.boot == boot)
            .is_some_and(|entry| entry.panes.iter().any(|item| item == pane))
    }

    /// Returns the starred pane IDs for `(endpoint, boot)`.
    pub(crate) fn panes(&self, endpoint: &str, boot: &str) -> Vec<String> {
        self.endpoints
            .get(endpoint)
            .filter(|entry| entry.boot == boot)
            .map(|entry| entry.panes.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn starred(records: &[(&str, &str, &[&str])]) -> Self {
        let mut endpoints = BTreeMap::new();
        for &(endpoint, boot, panes) in records {
            endpoints.insert(
                endpoint.to_owned(),
                EndpointFavorites {
                    boot: boot.to_owned(),
                    panes: panes.iter().map(|pane| (*pane).to_owned()).collect(),
                },
            );
        }
        Self { endpoints }
    }
}

fn parse(bytes: &[u8]) -> crate::Result<BTreeMap<String, EndpointFavorites>> {
    let saved: Saved = serde_json::from_slice(bytes)?;
    let mut endpoints = BTreeMap::new();
    for (key, value) in saved.endpoints {
        if key.is_empty() || key.len() > MAX_FIELD_BYTES {
            continue;
        }
        if let Some(clean) = value.sanitized() {
            endpoints.insert(key, clean);
            if endpoints.len() >= MAX_ENDPOINTS {
                break;
            }
        }
    }
    Ok(endpoints)
}

fn valid_field(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_FIELD_BYTES
}

/// Global store of starred agent panes, persisted asynchronously via [`state_file::Writer`].
#[derive(Default)]
pub(crate) struct AgentFavorites {
    sets: Arc<Sets>,
    writer: Option<state_file::Writer<Saved>>,
    quitting: bool,
}

impl Global for AgentFavorites {}

impl AgentFavorites {
    fn path() -> Option<PathBuf> {
        crate::preferences::state_dir().map(|dir| dir.join(FILE))
    }

    /// Loads favorites before GPUI starts; missing or corrupt files start empty.
    pub(crate) fn load() -> Self {
        Self::at(Self::path())
    }

    fn at(path: Option<PathBuf>) -> Self {
        let endpoints = path
            .as_deref()
            .map(|path| {
                state_file::read(path, MAX_FILE_BYTES)
                    .and_then(|bytes| bytes.as_deref().map_or(Ok(BTreeMap::new()), parse))
            })
            .transpose()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "Cannot restore favorite agents");
                None
            })
            .unwrap_or_default();
        let writer = path.and_then(|path| {
            state_file::Writer::start("agent-favorites", path)
                .inspect_err(|error| tracing::warn!(%error, "Cannot start favorites writer"))
                .ok()
        });
        Self {
            sets: Arc::new(Sets { endpoints }),
            writer,
            quitting: false,
        }
    }

    pub(crate) fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.on_app_quit(|cx| {
            let favorites = cx.global_mut::<Self>();
            favorites.quitting = true;
            let writer = favorites.writer.take();
            cx.background_executor().spawn(async move {
                if let Some(writer) = writer {
                    writer.finish();
                }
            })
        })
        .detach();
    }

    pub(crate) fn current(cx: &App) -> Arc<Sets> {
        cx.try_global::<Self>()
            .map(|favorites| favorites.sets.clone())
            .unwrap_or_default()
    }

    pub(crate) fn is_favorite(cx: &App, endpoint: &str, boot: &str, pane: &str) -> bool {
        Self::current(cx).is_favorite(endpoint, boot, pane)
    }

    pub(crate) fn panes(cx: &App, endpoint: &str, boot: &str) -> Vec<String> {
        Self::current(cx).panes(endpoint, boot)
    }

    /// Sets whether `pane` on `(endpoint, boot)` is a favorite and persists the update.
    pub(crate) fn set(
        cx: &mut App,
        endpoint: &str,
        boot: &str,
        pane: &str,
        favorite: bool,
    ) -> bool {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
            .set_inner(endpoint, boot, pane, favorite)
    }

    /// Toggles whether `pane` on `(endpoint, boot)` is a favorite, returning the new state.
    pub(crate) fn toggle(cx: &mut App, endpoint: &str, boot: &str, pane: &str) -> bool {
        let next = !Self::is_favorite(cx, endpoint, boot, pane);
        Self::set(cx, endpoint, boot, pane, next)
    }

    fn set_inner(&mut self, endpoint: &str, boot: &str, pane: &str, favorite: bool) -> bool {
        if !valid_field(endpoint) || !valid_field(boot) || !valid_field(pane) {
            return false;
        }
        let mut endpoints = self.sets.endpoints.clone();
        let mut entry = endpoints.get(endpoint).cloned().unwrap_or_default();
        if entry.boot != boot {
            entry.boot = boot.to_owned();
            entry.panes.clear();
        }
        let changed = if favorite {
            if entry.panes.iter().any(|item| item == pane) {
                false
            } else {
                if entry.panes.len() >= MAX_PANES_PER_ENDPOINT {
                    entry.panes.remove(0);
                }
                entry.panes.push(pane.to_owned());
                true
            }
        } else {
            let before = entry.panes.len();
            entry.panes.retain(|item| item != pane);
            entry.panes.len() != before
        };
        if entry.panes.is_empty() {
            endpoints.remove(endpoint);
        } else {
            if !endpoints.contains_key(endpoint)
                && endpoints.len() >= MAX_ENDPOINTS
                && let Some(first_key) = endpoints.keys().next().cloned()
            {
                endpoints.remove(&first_key);
            }
            endpoints.insert(endpoint.to_owned(), entry);
        }
        if changed {
            self.sets = Arc::new(Sets {
                endpoints: endpoints.clone(),
            });
            if !self.quitting
                && let Some(writer) = &self.writer
            {
                writer.save(Saved { endpoints });
            }
        }
        self.sets.is_favorite(endpoint, boot, pane)
    }

    #[cfg(test)]
    fn finish(&mut self) {
        if let Some(writer) = self.writer.take() {
            writer.finish();
        }
    }
}
