//! The panes open on each daemon OFA is connected to on this machine, from
//! the windows' snapshots. A pane names its daemon by the API socket in
//! `HERDR_SOCKET_PATH`; it maps to a window's daemon only when the client
//! socket beside it is exactly the one that window dials. Anything else,
//! a socket no window dials, a detached GUI's daemon, a remote host, is
//! unknown, and unknown always keeps.

use crate::listening_ports::client_socket;
use herdr_client::{ConnectTarget, protocol::ClientShellSnapshot};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// One window's connection, as the UI thread sees it.
#[derive(Clone, Debug)]
pub(crate) struct Endpoint<'a> {
    pub(crate) target: &'a ConnectTarget,
    /// Connected, with its peer checked as this user's daemon
    /// (`local_daemon_peer`).
    pub(crate) verified: bool,
    /// What its current snapshot shows; `None` before the first one.
    pub(crate) view: Option<View<'a>>,
}

/// The parts of a snapshot the rules read.
#[derive(Clone, Debug)]
pub(crate) struct View<'a> {
    pub(crate) boot: &'a str,
    pub(crate) panes: Vec<&'a str>,
}

impl<'a> View<'a> {
    pub(crate) fn of(snapshot: &'a ClientShellSnapshot) -> Self {
        Self {
            boot: &snapshot.boot_id,
            panes: snapshot
                .panes
                .iter()
                .map(|pane| pane.pane_id.as_str())
                .collect(),
        }
    }
}

/// A daemon by its client socket and boot: the same key in two looks
/// means the same daemon run.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DaemonKey {
    pub(crate) boot: String,
    pub(crate) client: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Boot {
    One(String),
    /// Windows showed different boots of one socket: no telling which
    /// panes are current.
    Conflicting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    boot: Boot,
    panes: HashSet<String>,
}

/// Open panes per daemon, keyed by client socket.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PaneSets {
    daemons: HashMap<PathBuf, Known>,
}

impl PaneSets {
    /// From every window's connection. Only verified connections to this
    /// machine's sessions with a snapshot count; two windows on one daemon
    /// add up.
    pub(crate) fn gather<'a>(endpoints: impl IntoIterator<Item = Endpoint<'a>>) -> Self {
        let mut daemons: HashMap<PathBuf, Known> = HashMap::new();
        for endpoint in endpoints {
            let local = matches!(
                endpoint.target,
                ConnectTarget::Local | ConnectTarget::Session { .. }
            );
            let (true, true, Some(view)) = (local, endpoint.verified, endpoint.view) else {
                continue;
            };
            let Ok(client) = endpoint.target.socket_path() else {
                continue;
            };
            let known = daemons.entry(client).or_insert_with(|| Known {
                boot: Boot::One(view.boot.to_owned()),
                panes: HashSet::new(),
            });
            if known.boot != Boot::One(view.boot.to_owned()) {
                known.boot = Boot::Conflicting;
            }
            known
                .panes
                .extend(view.panes.iter().map(|&pane| pane.to_owned()));
        }
        Self { daemons }
    }

    /// The daemon a pane whose `HERDR_SOCKET_PATH` is `api` belongs to, or
    /// `None` when that is not known for sure.
    pub(crate) fn daemon(&self, api: &Path) -> Option<Daemon<'_>> {
        let client = client_socket(api)?;
        let (client, known) = self.daemons.get_key_value(&client)?;
        match &known.boot {
            Boot::One(boot) => Some(Daemon {
                boot,
                client,
                panes: &known.panes,
            }),
            Boot::Conflicting => None,
        }
    }

    /// How many daemons the windows are connected to.
    pub(crate) fn len(&self) -> usize {
        self.daemons.len()
    }

    /// Whether any daemon shows `pane` open: what protects a process whose
    /// daemon is not known.
    pub(crate) fn any_open(&self, pane: &str) -> bool {
        self.daemons
            .values()
            .any(|known| known.panes.contains(pane))
    }
}

/// One daemon's open panes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Daemon<'a> {
    boot: &'a str,
    client: &'a Path,
    panes: &'a HashSet<String>,
}

impl Daemon<'_> {
    pub(crate) fn is_open(&self, pane: &str) -> bool {
        self.panes.contains(pane)
    }

    pub(crate) fn key(&self) -> DaemonKey {
        DaemonKey {
            boot: self.boot.to_owned(),
            client: self.client.to_owned(),
        }
    }
}
