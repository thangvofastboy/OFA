//! `security`: the Dependabot alerts the running app's Security tab last
//! read. `--repo PATH` is resolved here, from the checkout's origin remote,
//! so the app is only ever sent `owner/name`. An app older than the command
//! answers `invalid_request` and exits 1; no alert listed exits 4.
use super::{Context, Output, unexpected};
use crate::{
    cli::control::SecurityCommand,
    control::protocol::{
        Request, Response,
        security::{Reply, Repository, SecurityOp, State},
    },
};
use chrono::{DateTime, Utc};
use serde_json::json;
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// How long reading a checkout's origin remote may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) fn security(command: SecurityCommand, context: &Context) -> crate::Result<Output> {
    let SecurityCommand::List { repo, min_severity } = command;
    let repo = repo.as_deref().map(repository).transpose()?;
    match context.call(Request::Security, SecurityOp::List { repo, min_severity })? {
        Response::Security {
            reply:
                Reply::List {
                    read_at,
                    repositories,
                    cut,
                },
        } => {
            let listed: usize = repositories.iter().map(|repo| repo.alerts.len()).sum();
            let output = Output::data(
                text(read_at, &repositories, cut),
                &json!({ "read_at": read_at, "repositories": repositories, "cut": cut }),
            )?;
            Ok(if listed == 0 {
                output.nothing()
            } else {
                output
            })
        }
        response => Err(unexpected(response)),
    }
}

/// The github.com repository a checkout's origin remote names.
fn repository(path: &Path) -> crate::Result<String> {
    let checkout = path.to_str().ok_or_else(|| crate::security::Error::Path {
        path: path.to_path_buf(),
    })?;
    let (owner, name) =
        crate::pull_request::origin_repository(checkout, Instant::now() + GIT_TIMEOUT, &|| false)?;
    Ok(format!("{owner}/{name}"))
}

/// Each repository's state, then its alerts, one per line.
fn text(read_at: Option<DateTime<Utc>>, repositories: &[Repository], cut: bool) -> String {
    if read_at.is_none() {
        return "OFA has not read Dependabot alerts yet; open the orchestrator's Security tab"
            .to_owned();
    }
    if repositories.is_empty() {
        return "No repository read matches; the Security tab reads the orchestrator's github.com sources"
            .to_owned();
    }
    let mut lines = Vec::new();
    for repo in repositories {
        lines.push(match repo.state {
            State::Open => format!("{}: {} open alerts", repo.name, repo.total),
            State::Off => format!("{}: Dependabot alerts are off", repo.name),
            State::Hidden => format!("{}: alerts are not available for this token", repo.name),
            State::Failed => format!(
                "{}: {}",
                repo.name,
                repo.error.as_deref().unwrap_or("could not be read")
            ),
        });
        lines.extend(
            repo.alerts
                .iter()
                .map(|alert| format!("  {}", alert.line())),
        );
    }
    if cut {
        lines.push("Some alerts were left out; GitHub's page lists them all".to_owned());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests;
