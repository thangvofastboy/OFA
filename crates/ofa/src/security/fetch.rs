// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/security/fetch.rs.
// Changes: the repositories come from the orchestrator's sources, no private reports, a spent
// quota hands GitHub's cooldown back to the caller instead of retrying, and the repositories one
// account reads share a GraphQL request.
//! Reading the alerts of github.com repositories on a background thread:
//! the repositories one account reads in GraphQL requests of aliased fields,
//! [`BATCH`] at a time, and per repository one REST request when its listing
//! comes back empty, as GraphQL answers a token that may not read the alerts
//! with an empty listing where REST refuses it.

use super::model::{Alerts, Repo, parse, valid_name};
use crate::github::Tokens;
use secrecy::SecretString;
use serde_json::Value;
use std::{fmt::Write as _, sync::Arc, time::Duration};

/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(20);
/// How often the Security tab reads the alerts again. They change when a
/// dependency is bumped or an advisory is published, not by the minute.
pub(crate) const INTERVAL: Duration = Duration::from_secs(15 * 60);
/// Repositories one request reads. A batch whose answer exceeds the
/// response bound is split in two and read again.
pub(super) const BATCH: usize = 8;

/// What each repository's alias reads: its open alerts, as GitHub caps one
/// page. The tab is a triage list, not a mirror: GitHub's own page holds the
/// rest, and the count says how many there are.
const SELECTION: &str = "hasVulnerabilityAlertsEnabled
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
    }";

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
    let names: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| valid_name(name))
        .collect();
    // Each account's repositories, in the order first named.
    let mut groups: Vec<(&Arc<SecretString>, Vec<usize>)> = Vec::new();
    for (at, name) in names.iter().enumerate() {
        let token = tokens.for_owner(owner(name));
        match groups
            .iter_mut()
            .find(|(known, _)| Arc::ptr_eq(known, token))
        {
            Some((_, ats)) => ats.push(at),
            None => groups.push((token, vec![at])),
        }
    }
    let mut pending: Vec<(&Arc<SecretString>, Vec<usize>)> = groups
        .iter()
        .flat_map(|(token, ats)| ats.chunks(BATCH).map(move |chunk| (*token, chunk.to_vec())))
        .collect();
    pending.reverse();
    let mut read: Vec<Option<Result<Alerts, Arc<crate::Error>>>> =
        names.iter().map(|_| None).collect();
    let mut limited: Option<Arc<crate::Error>> = None;
    while let Some((token, batch)) = pending.pop() {
        if cancelled() {
            break;
        }
        if let Some(error) = &limited {
            for &at in &batch {
                read[at] = Some(Err(error.clone()));
            }
            continue;
        }
        let batch_names: Vec<&str> = batch.iter().map(|&at| names[at]).collect();
        let mut pause = None;
        match read_batch(&batch_names, token, &cancelled, &mut pause) {
            Ok(alerts) => {
                for (&at, alerts) in batch.iter().zip(alerts) {
                    read[at] = Some(alerts.map_err(Arc::new));
                }
            }
            Err(crate::Error::GitHubSize) if batch.len() > 1 => {
                let mut first = batch;
                let second = first.split_off(first.len() / 2);
                pending.push((token, second));
                pending.push((token, first));
            }
            Err(crate::Error::PrCancelled) => break,
            Err(error) => {
                let spent = matches!(error, crate::Error::GitHubRateLimit { .. });
                if spent {
                    *cooldown = pause.or(Some(Duration::from_secs(3600)));
                }
                let alerts = refused(error, pause.is_some()).map_err(Arc::new);
                if spent {
                    limited = alerts.clone().err();
                }
                for &at in &batch {
                    read[at] = Some(alerts.clone());
                }
            }
        }
    }
    names
        .into_iter()
        .zip(read)
        .filter_map(|(name, alerts)| {
            Some(Repo {
                name: name.to_owned(),
                alerts: alerts?,
            })
        })
        .collect()
}

fn owner(name: &str) -> &str {
    name.split_once('/').map_or(name, |(owner, _)| owner)
}

/// The query reading `names`, its variables, and each alias with the
/// repository it reads. Names travel only as variables.
pub(super) fn query(names: &[&str]) -> (String, Value, Vec<(String, String)>) {
    let mut declarations = Vec::with_capacity(names.len());
    let mut fields = String::new();
    let mut variables = serde_json::Map::new();
    let mut aliases = Vec::with_capacity(names.len());
    for (index, name) in names.iter().enumerate() {
        let (owner, repo) = name.split_once('/').unwrap_or((name, ""));
        declarations.push(format!("$o{index}: String!, $r{index}: String!"));
        variables.insert(format!("o{index}"), owner.into());
        variables.insert(format!("r{index}"), repo.into());
        let _ = writeln!(
            fields,
            "  a{index}: repository(owner: $o{index}, name: $r{index}) {{ {SELECTION} }}"
        );
        aliases.push((format!("a{index}"), (*name).to_owned()));
    }
    let query = format!("query({}) {{\n{fields}}}", declarations.join(", "));
    (query, Value::Object(variables), aliases)
}

/// The alerts of `names`, all read with `token`, in their order. A failure
/// of the whole request is returned as one; a repository GitHub would not
/// show fails alone.
fn read_batch(
    names: &[&str],
    token: &SecretString,
    cancelled: &impl Fn() -> bool,
    pause: &mut Option<Duration>,
) -> crate::Result<Vec<crate::Result<Alerts>>> {
    let (query, variables, aliases) = query(names);
    let answers = crate::github::graphql_aliases(
        token, &query, variables, &aliases, TIMEOUT, cancelled, pause,
    )?;
    // The pause is the request's: an alias refused for the account sets it,
    // so another alias failing beside it reads as refused too.
    let paused = pause.is_some();
    Ok(names
        .iter()
        .zip(answers)
        .map(|(name, answer)| {
            let alerts = match answer {
                Ok(answer) => parse(&answer)?,
                Err(error) => return refused(error, paused),
            };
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
        })
        .collect())
}

/// A refusal of this account is a state of the repository, not a failure,
/// so the round goes on: `paused` says GraphQL paused the account for it
/// (FORBIDDEN, UNAUTHORIZED, HTTP 401 or 403). A spent quota fails.
pub(super) fn refused(error: crate::Error, paused: bool) -> crate::Result<Alerts> {
    if matches!(error, crate::Error::GitHubRateLimit { .. }) {
        return Err(error);
    }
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
