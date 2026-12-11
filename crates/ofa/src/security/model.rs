//! Dependabot alerts as GitHub's GraphQL API answers them, parsed into
//! bounded, sanitized types. Remote text is untrusted: every string is cleaned
//! and length-bounded, and URLs are constructed from validated segments.

use super::Error;
use crate::i18n::trk;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How severe an advisory is, ordered most severe first so sorting places
/// critical alerts at the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum Severity {
    Critical,
    High,
    Moderate,
    Low,
}

impl Severity {
    pub(crate) const ALL: [Self; 4] = [Self::Critical, Self::High, Self::Moderate, Self::Low];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Moderate => "moderate",
            Self::Low => "low",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Critical => trk("Critical"),
            Self::High => trk("High"),
            Self::Moderate => trk("Moderate"),
            Self::Low => trk("Low"),
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let lower = raw.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.as_str() == lower)
    }
}

/// One open Dependabot alert.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Alert {
    pub(crate) number: u64,
    pub(crate) severity: Severity,
    pub(crate) package: String,
    pub(crate) ecosystem: String,
    pub(crate) vulnerable: String,
    pub(crate) patched: Option<String>,
    pub(crate) manifest: String,
    pub(crate) advisory: String,
    pub(crate) summary: String,
    pub(crate) created_at: Option<DateTime<Utc>>,
}

impl Alert {
    /// Validated fix prompt for the dispatch confirm dialog. Keeps prompt
    /// fields scrubbed through [`clean`] and [`valid_package`]/[`ghsa`] guards.
    pub(crate) fn fix_prompt(&self) -> String {
        let id = if ghsa(&self.advisory) {
            self.advisory.clone()
        } else {
            format!("#{}", self.number)
        };
        let pkg = clean_token(&self.package, "package");
        let manifest = clean_token(&self.manifest, "manifest");
        let upgrade = match self.patched.as_deref().map(|v| clean_token(v, "")) {
            Some(ref version) if !version.is_empty() => format!("to >= {version}"),
            _ => "to a patched version".to_owned(),
        };
        format!("Fix Dependabot alert {id}: upgrade {pkg} {upgrade} in {manifest}")
    }
}

/// What a repository's Dependabot alerts lookup returned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Alerts {
    /// Dependabot alerts are turned off for this repository.
    Off,
    /// This GitHub token may not read Dependabot alerts for this repository.
    Hidden,
    /// Open alerts sorted most severe first, alongside GitHub's total count.
    Open { alerts: Vec<Alert>, total: u64 },
}

/// Outcome of fetching Dependabot alerts for a single repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FetchOutcome {
    Loaded(Alerts),
    Failed(String),
}

/// One tracked GitHub repository and the outcome of reading its alerts.
#[derive(Clone, Debug)]
pub(crate) struct Repo {
    /// `owner/name` on github.com, verified via [`valid_name`].
    pub(crate) name: String,
    pub(crate) alerts: FetchOutcome,
}

impl Repo {
    pub(crate) fn open(&self) -> &[Alert] {
        match &self.alerts {
            FetchOutcome::Loaded(Alerts::Open { alerts, .. }) => alerts,
            _ => &[],
        }
    }

    pub(crate) fn alert_url(&self, alert: &Alert) -> String {
        format!(
            "https://github.com/{}/security/dependabot/{}",
            self.name, alert.number
        )
    }
}

/// Validates an `owner/name` slug using only safe GitHub repository path chars.
pub(crate) fn valid_name(name: &str) -> bool {
    let segment = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && part != "."
            && part != ".."
    };
    name.split_once('/')
        .is_some_and(|(owner, repo)| segment(owner) && segment(repo))
}

/// `GHSA-xxxx-xxxx-xxxx` identifier validation.
pub(crate) fn ghsa(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("GHSA-") else {
        return false;
    };
    let groups: Vec<&str> = rest.split('-').collect();
    groups.len() == 3
        && groups
            .iter()
            .all(|group| group.len() == 4 && group.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Parses the `data.repository` object returned by Dependabot GraphQL [`super::fetch::QUERY`].
pub(crate) fn parse(response: &Value) -> Result<Alerts, Error> {
    let repository = response
        .get("data")
        .and_then(|data| data.get("repository"))
        .filter(|repository| !repository.is_null())
        .ok_or(Error::Output)?;
    let node = RepositoryNode::deserialize(repository)?;
    if !node.has_vulnerability_alerts_enabled {
        return Ok(Alerts::Off);
    }
    let Some(listing) = node.vulnerability_alerts else {
        return Ok(Alerts::Open {
            alerts: Vec::new(),
            total: 0,
        });
    };
    let mut alerts: Vec<Alert> = listing
        .nodes
        .into_iter()
        .flatten()
        .filter_map(AlertNode::into_alert)
        .collect();
    alerts.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| b.created_at.cmp(&a.created_at))
    });
    let total = listing.total_count.max(alerts.len() as u64);
    Ok(Alerts::Open { alerts, total })
}

fn clean(text: &str) -> String {
    crate::pull_request::clean(text.trim())
}

fn clean_token(raw: &str, fallback: &str) -> String {
    let filtered: String = clean(raw)
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@' | ':' | '+')
        })
        .take(128)
        .collect();
    if filtered.is_empty() {
        fallback.to_owned()
    } else {
        filtered
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepositoryNode {
    has_vulnerability_alerts_enabled: bool,
    vulnerability_alerts: Option<Listing>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    total_count: u64,
    nodes: Vec<Option<AlertNode>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlertNode {
    number: u64,
    created_at: Option<DateTime<Utc>>,
    vulnerable_manifest_path: Option<String>,
    security_vulnerability: Option<VulnerabilityNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VulnerabilityNode {
    severity: Severity,
    vulnerable_version_range: Option<String>,
    first_patched_version: Option<Version>,
    package: Package,
    advisory: Advisory,
}

#[derive(Deserialize)]
struct Version {
    identifier: String,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    ecosystem: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Advisory {
    ghsa_id: String,
    summary: String,
}

impl AlertNode {
    fn into_alert(self) -> Option<Alert> {
        let vulnerability = self.security_vulnerability?;
        Some(Alert {
            number: self.number,
            severity: vulnerability.severity,
            package: clean(&vulnerability.package.name),
            ecosystem: clean(&vulnerability.package.ecosystem.to_ascii_lowercase()),
            vulnerable: vulnerability
                .vulnerable_version_range
                .as_deref()
                .map(clean)
                .unwrap_or_default(),
            patched: vulnerability
                .first_patched_version
                .map(|version| clean(&version.identifier))
                .filter(|version| !version.is_empty()),
            manifest: self
                .vulnerable_manifest_path
                .as_deref()
                .map(clean)
                .unwrap_or_default(),
            advisory: clean(&vulnerability.advisory.ghsa_id),
            summary: clean(&vulnerability.advisory.summary),
            created_at: self.created_at,
        })
    }
}
