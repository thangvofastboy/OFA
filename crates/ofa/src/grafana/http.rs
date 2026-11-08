//! The two Grafana calls. The URL is the configured base with a fixed path
//! and query appended, so the token can only go to that base. Redirects are
//! not followed (a 3xx is an error), the body is capped, and the call times out.

use super::parse::{self, Alert, Dashboard};
use super::{Error, Result};
use secrecy::{ExposeSecret, SecretString};
use std::time::Duration;
use url::Url;

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BODY: u64 = 2 << 20;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}

/// `base` with `path` and `query` added, keeping any path `base` has (a
/// Grafana served under a subpath). The origin never changes.
pub(super) fn endpoint(base: &Url, path: &str, query: &[(&str, &str)]) -> Result<Url> {
    let joined = format!("{}{}", base.as_str().trim_end_matches('/'), path);
    let mut url = Url::parse(&joined).map_err(|_| Error::InvalidUrl)?;
    if url.origin() != base.origin() {
        return Err(Error::InvalidUrl);
    }
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query.iter().copied());
    }
    Ok(url)
}

/// GETs `url` with the token, returning the body when the status is 2xx.
pub(super) fn get(url: &Url, token: &SecretString) -> Result<Vec<u8>> {
    let mut auth = ureq::http::HeaderValue::from_str(&format!("Bearer {}", token.expose_secret()))
        .map_err(|_| Error::InvalidToken)?;
    auth.set_sensitive(true);
    let mut response = agent()
        .get(url.as_str())
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .call()
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => Error::TimedOut,
            other => Error::Unreachable(other),
        })?;
    let status = response.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(Error::Status(status));
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => Error::TooLarge,
            ureq::Error::Timeout(_) => Error::TimedOut,
            other => Error::Unreachable(other),
        })
}

/// The firing alerts on `base`.
pub(crate) fn alerts(base: &Url, token: &SecretString) -> Result<Vec<Alert>> {
    let url = endpoint(
        base,
        "/api/alertmanager/grafana/api/v2/alerts",
        &[
            ("active", "true"),
            ("silenced", "false"),
            ("inhibited", "false"),
        ],
    )?;
    parse::alerts(&get(&url, token)?)
}

/// The dashboards whose title matches `query`, on `base`.
pub(crate) fn search(base: &Url, token: &SecretString, query: &str) -> Result<Vec<Dashboard>> {
    let url = endpoint(
        base,
        "/api/search",
        &[("type", "dash-db"), ("limit", "50"), ("query", query)],
    )?;
    parse::dashboards(&get(&url, token)?)
}
