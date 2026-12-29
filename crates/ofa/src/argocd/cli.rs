//! The argocd call. The list is asked for as JSON, with the output cap
//! reached as an error, not a partial answer.

use super::{Error, Result, parse};
use crate::process;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Argo CD lists whole applications, so a long list needs room; past it the
/// list is refused.
const MAX_OUTPUT: usize = 16 << 20;
const NO_ENV: [(&str, &str); 0] = [];

/// The applications the user's login can list.
pub(crate) fn apps() -> Result<Vec<parse::App>> {
    let output = match process::run_bounded(
        "argocd",
        ["app", "list", "-o", "json"],
        NO_ENV,
        "",
        TIMEOUT,
        MAX_OUTPUT,
    ) {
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
    parse::apps(&String::from_utf8_lossy(&output.stdout))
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

/// The current target revision of `app`, if `argocd` lists it.
pub(crate) fn app_revision(app: &str) -> Result<Option<String>> {
    if !super::valid_name(app) {
        return Err(Error::Name(app.to_owned()));
    }
    Ok(apps()?
        .into_iter()
        .find(|row| row.name == app)
        .map(|row| row.revision))
}

/// Syncs `app` through `argocd app sync` without a shell.
pub(crate) fn sync_app(app: &str) -> Result<()> {
    if !super::valid_name(app) {
        return Err(Error::Name(app.to_owned()));
    }
    run_mutation(["app".to_owned(), "sync".to_owned(), app.to_owned()])
}

/// Rolls back `app` to `revision` (or the previous revision when `None`).
pub(crate) fn rollback_app(app: &str, revision: Option<u64>) -> Result<()> {
    if !super::valid_name(app) {
        return Err(Error::Name(app.to_owned()));
    }
    let mut args = vec!["app".to_owned(), "rollback".to_owned(), app.to_owned()];
    if let Some(rev) = revision {
        args.push(rev.to_string());
    }
    run_mutation(args)
}
