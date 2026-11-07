//! The argocd call. The list is asked for as JSON, with the output cap
//! reached as an error, not a partial answer.

use super::{Error, Result, parse};
use crate::process;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Argo CD lists whole applications, so a long list needs room; past it the
/// list is refused.
const MAX_OUTPUT: usize = 16 << 20;
const MAX_DETAIL: usize = 400;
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
        return Err(Error::Argocd(clean(&String::from_utf8_lossy(
            &output.stderr,
        ))));
    }
    parse::apps(&String::from_utf8_lossy(&output.stdout))
}

/// The CLI's complaint on one line, bounded.
pub(super) fn clean(stderr: &str) -> String {
    stderr
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_DETAIL)
        .collect()
}
