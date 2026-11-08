//! Grafana's answers, read into rows. The alert list is Alertmanager's v2
//! array, as Grafana serves it at `/api/alertmanager/grafana/api/v2/alerts`,
//! and the search is the folder/dashboard search at `/api/search`.

use super::{Error, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;

/// The most dashboards a search keeps.
pub(crate) const MAX_DASHBOARDS: usize = 50;

/// One firing alert's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Alert {
    pub(crate) name: String,
    pub(crate) summary: String,
    pub(crate) state: String,
    pub(crate) since: Option<DateTime<Utc>>,
}

/// One dashboard's row: its title and its path on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Dashboard {
    pub(crate) title: String,
    pub(crate) url: String,
}

#[derive(Deserialize)]
struct RawAlert {
    #[serde(default)]
    labels: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    annotations: std::collections::BTreeMap<String, String>,
    #[serde(default, rename = "startsAt")]
    starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    status: RawStatus,
}

#[derive(Default, Deserialize)]
struct RawStatus {
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct RawDashboard {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default, rename = "type")]
    kind: String,
}

/// The firing alerts in `json`, in the order Grafana lists them.
pub(crate) fn alerts(json: &[u8]) -> Result<Vec<Alert>> {
    let raw: Vec<RawAlert> = serde_json::from_slice(json).map_err(Error::Answer)?;
    Ok(raw
        .into_iter()
        .map(|raw| Alert {
            name: raw.labels.get("alertname").cloned().unwrap_or_default(),
            summary: raw.annotations.get("summary").cloned().unwrap_or_default(),
            state: raw.status.state,
            since: raw.starts_at,
        })
        .collect())
}

/// A path on the server, not a link to another host: `/x` yes, `//x` no.
fn is_path(url: &str) -> bool {
    url.starts_with('/') && !url.starts_with("//")
}

/// The dashboards in `json`, at most [`MAX_DASHBOARDS`], skipping folders.
pub(crate) fn dashboards(json: &[u8]) -> Result<Vec<Dashboard>> {
    let raw: Vec<RawDashboard> = serde_json::from_slice(json).map_err(Error::Answer)?;
    Ok(raw
        .into_iter()
        .filter(|raw| raw.kind == "dash-db" && is_path(&raw.url))
        .take(MAX_DASHBOARDS)
        .map(|raw| Dashboard {
            title: raw.title,
            url: raw.url,
        })
        .collect())
}
