//! One application's deployed state and the server the CLI talks to, which
//! a confirmed sync or rollback pins when its ticket is made.
use super::{Error, Result};
use serde::Deserialize;

/// One deployment in an application's history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Deployed {
    pub(crate) id: u64,
    pub(crate) revision: String,
}

/// What `argocd app get` says an application is synced to and deployed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppState {
    pub(crate) history: Vec<Deployed>,
    pub(crate) synced: String,
}

impl AppState {
    /// The newest deployment, by history id.
    pub(crate) fn latest(&self) -> Option<&Deployed> {
        self.history.iter().max_by_key(|deployed| deployed.id)
    }

    /// The deployment before the newest, which `argocd app rollback` picks
    /// when it is given no id.
    pub(crate) fn previous(&self) -> Option<&Deployed> {
        let latest = self.latest()?.id;
        self.history
            .iter()
            .filter(|deployed| deployed.id < latest)
            .max_by_key(|deployed| deployed.id)
    }

    /// The deployment with history id `id`.
    pub(crate) fn deployed(&self, id: u64) -> Option<&Deployed> {
        self.history.iter().find(|deployed| deployed.id == id)
    }
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    status: Option<RawStatus>,
}

#[derive(Deserialize)]
struct RawStatus {
    #[serde(default)]
    history: Option<Vec<RawDeployed>>,
    #[serde(default)]
    sync: Option<RawRevision>,
}

/// A single-source app names `revision`; a multi-source one `revisions`.
#[derive(Deserialize)]
struct RawRevision {
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    revisions: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct RawDeployed {
    id: u64,
    #[serde(flatten)]
    revision: RawRevision,
}

impl RawRevision {
    fn text(self) -> String {
        match self.revision.filter(|revision| !revision.is_empty()) {
            Some(revision) => revision,
            None => self.revisions.unwrap_or_default().join(","),
        }
    }
}

/// The state in `argocd app get -o json`'s answer.
pub(crate) fn app_state(json: &str) -> Result<AppState> {
    let raw: Raw = serde_json::from_str(json).map_err(Error::Answer)?;
    let Some(status) = raw.status else {
        return Ok(AppState::default());
    };
    Ok(AppState {
        history: status
            .history
            .unwrap_or_default()
            .into_iter()
            .map(|deployed| Deployed {
                id: deployed.id,
                revision: deployed.revision.text(),
            })
            .collect(),
        synced: status.sync.map(RawRevision::text).unwrap_or_default(),
    })
}

/// The CLI's current context: its name and the server it talks to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Server {
    pub(crate) name: String,
    pub(crate) server: String,
}

/// The current context in `argocd context`'s table, the row marked `*`.
pub(crate) fn current_server(table: &str) -> Option<Server> {
    table.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        if words.next()? != "*" {
            return None;
        }
        Some(Server {
            name: words.next()?.to_owned(),
            server: words.next()?.to_owned(),
        })
    })
}
