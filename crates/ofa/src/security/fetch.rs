// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/security/fetch.rs.
// Changes: the repositories come from the orchestrator's sources, no private reports, and a spent
// quota hands GitHub's cooldown back to the caller instead of retrying.
//! Reading the alerts of github.com repositories on a background thread:
//! per repository one GraphQL request, and one REST request when the listing
//! comes back empty, as GraphQL answers a token that may not read the alerts
//! with an empty listing where REST refuses it.

use super::model::{Alerts, Repo, parse, valid_name};
use crate::github::Tokens;
use secrecy::SecretString;
use std::{sync::Arc, time::Duration};

/// How long one repository's request may take.
const TIMEOUT: Duration = Duration::from_secs(20);
/// How often the Security tab reads the alerts again. They change when a
/// dependency is bumped or an advisory is published, not by the minute.
pub(crate) const INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Open alerts per repository, as GitHub caps one page. The tab is a triage
/// list, not a mirror: GitHub's own page holds the rest, and the count says
/// how many there are.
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

/// The alerts of each repository `names` lists (`owner/name`, others are
/// skipped), each read with the account that reads its owner. Blocking:
/// never call it on the UI thread.
///
/// A spent quota stops the round: the rest are marked with the same error,
/// unread, and `cooldown` says how long GitHub asked to wait, so the caller
/// does not ask again before then.
pub(crate) fn read(
    names: &[String],
    tokens: &Tokens,
    cancelled: impl Fn() -> bool,
    cooldown: &mut Option<Duration>,
) -> Vec<Repo> {
    let mut repos = Vec::with_capacity(names.len());
    let mut limited: Option<Arc<crate::Error>> = None;
    for name in names.iter().filter(|name| valid_name(name)) {
        if cancelled() {
            break;
        }
        let alerts = match &limited {
            Some(error) => Err(error.clone()),
            None => {
                let owner = name
                    .split_once('/')
                    .map_or(name.as_str(), |(owner, _)| owner);
                let mut pause = None;
                let read =
                    alerts(name, tokens.for_owner(owner), &cancelled, &mut pause).map_err(Arc::new);
                if let Err(error) = &read
                    && matches!(**error, crate::Error::GitHubRateLimit { .. })
                {
                    *cooldown = pause.or(Some(Duration::from_secs(3600)));
                    limited = Some(error.clone());
                }
                read
            }
        };
        repos.push(Repo {
            name: name.clone(),
            alerts,
        });
    }
    repos
}

fn alerts(
    name: &str,
    token: &SecretString,
    cancelled: &impl Fn() -> bool,
    pause: &mut Option<Duration>,
) -> crate::Result<Alerts> {
    let (owner, repo) = name.split_once('/').ok_or(super::Error::Output)?;
    let response = match crate::github::graphql(
        "security",
        token,
        QUERY,
        serde_json::json!({"owner": owner, "repo": repo}),
        TIMEOUT,
        cancelled,
        pause,
    ) {
        Ok(response) => response,
        Err(error) => return refused(error, pause),
    };
    let alerts = parse(&response)?;
    if !matches!(alerts, Alerts::Open { total: 0, .. }) {
        return Ok(alerts);
    }
    let check = crate::github::rest_check(
        "security",
        token,
        &format!("/repos/{name}/dependabot/alerts?state=open&per_page=1"),
        TIMEOUT,
    );
    Ok(checked(alerts, check))
}

/// A refusal of this account is a state of the repository, not a failure:
/// `graphql` paused the account for it (FORBIDDEN, UNAUTHORIZED, HTTP 401 or
/// 403), but it is this repository's alone, so the round goes on. A spent
/// quota keeps its pause and fails.
pub(super) fn refused(error: crate::Error, pause: &mut Option<Duration>) -> crate::Result<Alerts> {
    if matches!(error, crate::Error::GitHubRateLimit { .. }) {
        return Err(error);
    }
    let paused = pause.take().is_some();
    if paused
        || matches!(
            error,
            crate::Error::GitHubForbidden
                | crate::Error::GitHubAuthentication
                | crate::Error::GitHubRepositoryHidden { .. }
        )
    {
        return Ok(Alerts::Hidden);
    }
    Err(error)
}

/// An empty listing as REST's `check` of it says: whatever else goes wrong
/// there, it stands, and only a refusal says it was not the whole story.
pub(super) fn checked(empty: Alerts, check: crate::Result<()>) -> Alerts {
    match check {
        Err(crate::Error::GitHubForbidden | crate::Error::GitHubStatus(404)) => Alerts::Hidden,
        _ => empty,
    }
}
