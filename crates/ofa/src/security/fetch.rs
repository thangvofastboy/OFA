//! Background GitHub GraphQL + REST probes for Dependabot vulnerability alerts.

use super::{
    Error,
    model::{Alerts, FetchOutcome, Repo, parse, valid_name},
};
use crate::github::Tokens;
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) const QUERY: &str = r#"query($owner: String!, $repo: String!) {
  repository(owner: $owner, name: $repo) {
    hasVulnerabilityAlertsEnabled
    vulnerabilityAlerts(first: 100, states: OPEN) {
      totalCount
      nodes {
        number createdAt vulnerableManifestPath
        securityVulnerability {
          severity vulnerableVersionRange
          firstPatchedVersion { identifier }
          package { name ecosystem }
          advisory { ghsaId summary }
        }
      }
    }
  }
}"#;

/// Maps an empty GraphQL listing paired with a REST probe result: GitHub's
/// GraphQL `vulnerabilityAlerts` answers empty for a token lacking the alerts
/// permission, whereas REST returns 401/403/404.
pub(crate) fn checked(empty: Alerts, rest_probe: crate::Result<()>) -> Alerts {
    match rest_probe {
        Err(ref error)
            if matches!(
                error,
                crate::Error::GitHubAuthentication
                    | crate::Error::GitHubForbidden
                    | crate::Error::GitHubStatus(403 | 404)
            ) =>
        {
            Alerts::Hidden
        }
        _ => empty,
    }
}

pub(crate) fn fetch_repo(
    name: &str,
    tokens: &Tokens,
    cancelled: &AtomicBool,
    cooldown: &mut Option<Duration>,
) -> Result<Alerts, Error> {
    let (owner, repo) = name.split_once('/').ok_or(Error::Output)?;
    let token = tokens.for_owner(owner);
    let response = crate::github::graphql(
        "security",
        token,
        QUERY,
        serde_json::json!({ "owner": owner, "repo": repo }),
        TIMEOUT,
        || cancelled.load(Ordering::Relaxed),
        cooldown,
    )
    .map_err(|error| Error::Github(Box::new(error)))?;
    let alerts = parse(&response)?;
    if !matches!(alerts, Alerts::Open { total: 0, .. }) {
        return Ok(alerts);
    }
    let probe = crate::github::rest_get(
        "security",
        token,
        &format!("/repos/{name}/dependabot/alerts?state=open&per_page=1"),
        TIMEOUT,
        || cancelled.load(Ordering::Relaxed),
    )
    .map(|_| ());
    Ok(checked(alerts, probe))
}

/// Fetches open Dependabot alerts for each unique validated `owner/repo`.
/// Stops further repository queries once GitHub rate-limits the account.
pub(crate) fn fetch_all(repos: &[String], tokens: &Tokens, cancelled: &AtomicBool) -> Vec<Repo> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut cooldown: Option<Duration> = None;

    for raw in repos {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        if !valid_name(raw) || !seen.insert(raw.to_ascii_lowercase()) {
            continue;
        }
        let result = if let Some(wait) = cooldown {
            FetchOutcome::Failed(format!(
                "GitHub rate limit active (wait {}s)",
                wait.as_secs()
            ))
        } else {
            let mut local_cooldown = None;
            let answer = fetch_repo(raw, tokens, cancelled, &mut local_cooldown);
            if answer.as_ref().is_err_and(Error::rate_limited) {
                cooldown = local_cooldown.or(Some(Duration::from_secs(300)));
            }
            match answer {
                Ok(alerts) => FetchOutcome::Loaded(alerts),
                Err(error) => FetchOutcome::Failed(error.to_string()),
            }
        };
        out.push(Repo {
            name: raw.clone(),
            alerts: result,
        });
    }
    out
}
