//! The argocd call. The list is asked for as JSON, with the output cap
//! reached as an error, not a partial answer.

use super::{Error, Result, parse, state};
use crate::process;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Argo CD lists whole applications, so a long list needs room; past it the
/// list is refused.
const MAX_OUTPUT: usize = 16 << 20;
const NO_ENV: [(&str, &str); 0] = [];

/// The applications the user's login can list.
pub(crate) fn apps() -> Result<Vec<parse::App>> {
    parse::apps(&read(["app", "list", "-o", "json"])?)
}

/// What `argocd ARGS` prints, bounded; a failure or a cut answer is an error.
fn read<'a>(args: impl IntoIterator<Item = &'a str>) -> Result<String> {
    let output = match process::run_bounded("argocd", args, NO_ENV, "", TIMEOUT, MAX_OUTPUT) {
        Err(process::Error::Spawn(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::Missing);
        }
        result => result?,
    };
    if output.truncated {
        return Err(Error::TooMany);
    }
    if !output.status.success() {
        return Err(Error::Argocd(process::complaint(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_mutation(args: impl IntoIterator<Item = String>) -> Result<()> {
    let output = match process::run_bounded("argocd", args, NO_ENV, "", TIMEOUT, MAX_OUTPUT) {
        Err(process::Error::Spawn(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::Missing);
        }
        result => result?,
    };
    if !output.status.success() {
        return Err(Error::Argocd(process::complaint(&output.stderr)));
    }
    Ok(())
}

/// `app`'s synced revision and deployment history. An app `argocd` does not
/// know is an error.
pub(crate) fn app_state(app: &str) -> Result<state::AppState> {
    if !super::valid_name(app) {
        return Err(Error::Name(app.to_owned()));
    }
    state::app_state(&read(["app", "get", app, "-o", "json"])?)
}

/// The CLI's current context, when it has one.
pub(crate) fn current_server() -> Result<Option<state::Server>> {
    Ok(state::current_server(&read(["context"])?))
}

/// Syncs `app` through `argocd app sync` without a shell.
pub(crate) fn sync_app(app: &str) -> Result<()> {
    if !super::valid_name(app) {
        return Err(Error::Name(app.to_owned()));
    }
    run_mutation(["app".to_owned(), "sync".to_owned(), app.to_owned()])
}

/// Rolls back `app` to the deployment with history id `id`.
pub(crate) fn rollback_app(app: &str, id: u64) -> Result<()> {
    if !super::valid_name(app) {
        return Err(Error::Name(app.to_owned()));
    }
    run_mutation([
        "app".to_owned(),
        "rollback".to_owned(),
        app.to_owned(),
        id.to_string(),
    ])
}
