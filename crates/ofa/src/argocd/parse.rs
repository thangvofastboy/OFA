//! `argocd app list -o json`, read into rows. The JSON is read whole: a list
//! cut at the output cap is not valid JSON, so it is refused with a message
//! to narrow the list, rather than shown half-read.

use super::{Error, Result};
use serde::Deserialize;

/// How a sync compares the app with its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncState {
    Synced,
    OutOfSync,
    Unknown,
}

/// How the app's resources are doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Health {
    Healthy,
    Progressing,
    Degraded,
    Missing,
    Unknown,
}

impl SyncState {
    /// The English label the table shows, a key for `tr`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Synced => crate::i18n::trk("Synced"),
            Self::OutOfSync => crate::i18n::trk("Out of sync"),
            Self::Unknown => crate::i18n::trk("Unknown"),
        }
    }
}

impl Health {
    /// The English label the table shows, a key for `tr`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Healthy => crate::i18n::trk("Healthy"),
            Self::Progressing => crate::i18n::trk("Progressing"),
            Self::Degraded => crate::i18n::trk("Degraded"),
            Self::Missing => crate::i18n::trk("Missing"),
            Self::Unknown => crate::i18n::trk("Unknown"),
        }
    }
}

/// One application's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct App {
    pub(crate) name: String,
    pub(crate) project: String,
    pub(crate) revision: String,
    pub(crate) namespace: String,
    pub(crate) sync: SyncState,
    pub(crate) health: Health,
}

#[derive(Deserialize)]
struct Raw {
    metadata: Meta,
    #[serde(default)]
    spec: Spec,
    #[serde(default)]
    status: Status,
}

#[derive(Deserialize)]
struct Meta {
    name: String,
}

#[derive(Default, Deserialize)]
struct Spec {
    /// Null on some apps; empty then.
    #[serde(default, deserialize_with = "null_is_empty")]
    project: String,
    #[serde(default)]
    source: Option<Source>,
    #[serde(default)]
    destination: Destination,
}

#[derive(Deserialize)]
struct Source {
    #[serde(default, rename = "targetRevision")]
    target_revision: String,
}

#[derive(Default, Deserialize)]
struct Destination {
    #[serde(default)]
    namespace: String,
}

#[derive(Default, Deserialize)]
struct Status {
    #[serde(default)]
    sync: Option<StatusSync>,
    #[serde(default)]
    health: Option<StatusHealth>,
}

/// A new app may report `"health":{}` or `"sync":{}`: an empty status reads
/// as unknown rather than failing the whole list.
#[derive(Deserialize)]
struct StatusSync {
    #[serde(default)]
    status: String,
}

#[derive(Deserialize)]
struct StatusHealth {
    #[serde(default)]
    status: String,
}

fn null_is_empty<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

fn sync(status: &str) -> SyncState {
    match status {
        "Synced" => SyncState::Synced,
        "OutOfSync" => SyncState::OutOfSync,
        _ => SyncState::Unknown,
    }
}

fn health(status: &str) -> Health {
    match status {
        "Healthy" => Health::Healthy,
        "Progressing" => Health::Progressing,
        "Degraded" => Health::Degraded,
        "Missing" => Health::Missing,
        _ => Health::Unknown,
    }
}

/// The applications in `json`, in the order argocd lists them.
pub(crate) fn apps(json: &str) -> Result<Vec<App>> {
    let raw: Vec<Raw> = serde_json::from_str(json).map_err(Error::Answer)?;
    Ok(raw
        .into_iter()
        .map(|raw| App {
            name: raw.metadata.name,
            project: raw.spec.project,
            revision: raw
                .spec
                .source
                .map(|source| source.target_revision)
                .unwrap_or_default(),
            namespace: raw.spec.destination.namespace,
            sync: raw
                .status
                .sync
                .map_or(SyncState::Unknown, |status| sync(&status.status)),
            health: raw
                .status
                .health
                .map_or(Health::Unknown, |status| health(&status.status)),
        })
        .collect())
}
