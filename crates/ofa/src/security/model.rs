// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/security/model.rs.
// Changes: Dependabot alerts only (no private reports, accounts or checkouts), lowercase wire
// names, and the fix prompt built here from validated fields.
//! Dependabot alerts as GitHub's GraphQL API answers them, read into the
//! shapes the Security tab and `ofa security` show. Remote text is untrusted:
//! every string is cleaned and length-bounded, and links and the agent's
//! prompt are built from validated names rather than taken from the answer.

use super::Error;
use crate::i18n::trk;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// How bad an advisory is, most severe first, so sorting puts it on top.
/// GitHub's GraphQL names them in capitals; the wire uses lowercase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    #[serde(alias = "CRITICAL")]
    Critical,
    #[serde(alias = "HIGH")]
    High,
    #[serde(alias = "MODERATE")]
    Moderate,
    #[serde(alias = "LOW")]
    Low,
}

impl Severity {
    pub(crate) const ALL: &[Self] = &[Self::Critical, Self::High, Self::Moderate, Self::Low];
    pub(crate) const LISTED: &str = "critical, high, moderate, low";

    /// The word the CLI prints, its JSON carries, and the prompt names.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Moderate => "moderate",
            Self::Low => "low",
        }
    }

    /// The word the window shows.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Critical => trk("Critical"),
            Self::High => trk("High"),
            Self::Moderate => trk("Moderate"),
            Self::Low => trk("Low"),
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|severity| severity.name().eq_ignore_ascii_case(text))
    }
}

/// One open Dependabot alert.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Alert {
    pub(crate) number: u64,
    pub(crate) severity: Severity,
    pub(crate) package: String,
    pub(crate) ecosystem: String,
    /// The versions the advisory covers, as GitHub writes the range.
    pub(crate) vulnerable: String,
    /// The first version without it, when one is published.
    pub(crate) patched: Option<String>,
    /// The manifest or lockfile that pulls the package in.
    pub(crate) manifest: String,
    /// The advisory's GHSA identifier.
    pub(crate) advisory: String,
    pub(crate) summary: String,
    pub(crate) created_at: Option<DateTime<Utc>>,
}

impl Alert {
    /// `critical  lodash  <4.17.21 -> 4.17.21  package.json  GHSA-xxxx`.
    pub(crate) fn line(&self) -> String {
        format!(
            "{}  {}  {} -> {}  {}  {}",
            self.severity.name(),
            self.package,
            self.vulnerable,
            self.patched.as_deref().unwrap_or("?"),
            self.manifest,
            self.advisory
        )
    }

    /// What an agent is asked to do about the alert, or `None` when its
    /// advisory or package is not plain enough to put in a prompt. Only
    /// fields checked against a strict alphabet go in, never the summary.
    pub(crate) fn fix_prompt(&self) -> Option<String> {
        if !ghsa(&self.advisory) || !plain(&self.package) {
            return None;
        }
        let mut prompt = match self.patched.as_deref() {
            Some(version) if plain(version) => format!(
                "Fix Dependabot alert {}: upgrade {} to >= {version}",
                self.advisory, self.package
            ),
            Some(_) => format!(
                "Fix Dependabot alert {}: upgrade {} to a patched version",
                self.advisory, self.package
            ),
            None => format!(
                "Fix Dependabot alert {}: {} has no patched version; remove or replace it",
                self.advisory, self.package
            ),
        };
        if plain(&self.manifest)
            && !self.manifest.starts_with('/')
            && !self.manifest.split('/').any(|part| part == "..")
        {
            prompt.push_str(" in ");
            prompt.push_str(&self.manifest);
        }
        Some(prompt)
    }
}

/// What a repository's alerts listing said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Alerts {
    /// Dependabot alerts are turned off for the repository.
    Off,
    /// This sign-in may not read them.
    Hidden,
    /// The open alerts read, most severe first, and how many GitHub counts,
    /// which is more when the listing was capped.
    Open { alerts: Vec<Alert>, total: u64 },
}

/// One repository and what reading its alerts gave.
#[derive(Clone, Debug)]
pub(crate) struct Repo {
    /// `owner/name` on github.com, checked by [`valid_name`].
    pub(crate) name: String,
    pub(crate) alerts: Result<Alerts, Arc<crate::Error>>,
}

impl Repo {
    /// The open alerts read, none when they are off or could not be read.
    pub(crate) fn open(&self) -> &[Alert] {
        match &self.alerts {
            Ok(Alerts::Open { alerts, .. }) => alerts,
            _ => &[],
        }
    }

    /// The repository's Dependabot alerts page.
    pub(crate) fn alerts_url(&self) -> String {
        format!("https://github.com/{}/security/dependabot", self.name)
    }
}

/// An `owner/name` safe to put in a github.com address: two segments of the
/// characters GitHub allows in them.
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

/// `GHSA-xxxx-xxxx-xxxx`, in the alphabet GitHub uses for the groups.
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

/// A package name, version, or manifest path in the characters ecosystems
/// use for them: nothing that could end the prompt's line or quote it.
fn plain(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 214
        && text.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@' | ':' | '+' | '~')
        })
}

/// One repository's answer of [`super::fetch::query`].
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

/// Bounded, without control or bidirectional-override characters.
fn clean(text: &str) -> String {
    crate::pull_request::clean(text.trim()).trim().to_owned()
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
    #[serde(deserialize_with = "severity")]
    severity: Severity,
    vulnerable_version_range: Option<String>,
    first_patched_version: Option<Version>,
    package: Package,
    advisory: Advisory,
}

/// A level GitHub adds later reads as moderate, so one alert cannot fail
/// the whole repository's read.
fn severity<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Severity, D::Error> {
    Ok(Severity::parse(&String::deserialize(deserializer)?).unwrap_or(Severity::Moderate))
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
    /// An alert without its vulnerability, which GitHub sends for one it
    /// can no longer describe, is left out: there is nothing to show.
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
