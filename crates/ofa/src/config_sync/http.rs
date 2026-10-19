//! The Supabase REST calls: one table, read and upserted whole.
use super::{Entry, Error, MAX_FILE, MAX_FILES, Result};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};
use zeroize::Zeroizing;

const TIMEOUT: Duration = Duration::from_secs(30);
const LIMIT: u64 = (MAX_FILES * MAX_FILE) as u64 + 64 * 1024;
const TABLE: &str = "ofa_company_files";

/// Where the table is and the key that reads it.
pub(crate) struct Remote {
    base: url::Url,
    key: SecretString,
}

impl Remote {
    /// From the environment; `None` when unset. Blocks the first time on
    /// Unix.
    pub(crate) fn from_env() -> Result<Self> {
        let var = |name| crate::login_env::var(name).and_then(|value| value.into_string().ok());
        let (Some(address), Some(key)) = (var("OFA_SUPABASE_URL"), var("OFA_SUPABASE_KEY")) else {
            return Err(Error::NotConfigured);
        };
        Self::new(address.trim(), key.trim())
    }

    pub(crate) fn new(address: &str, key: &str) -> Result<Self> {
        let base = url::Url::parse(address).map_err(|_| Error::Address)?;
        let local = matches!(
            base.host_str(),
            Some("localhost" | "127.0.0.1" | "::1" | "[::1]")
        );
        let scheme_ok = base.scheme() == "https" || (base.scheme() == "http" && local);
        if !scheme_ok || !base.has_host() || !base.username().is_empty() || base.query().is_some() {
            return Err(Error::Address);
        }
        if key.is_empty() || key.len() > 512 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Token);
        }
        Ok(Self {
            base,
            key: key.into(),
        })
    }

    /// The host shown to the user, never the key.
    pub(crate) fn host(&self) -> String {
        self.base.host_str().unwrap_or_default().to_owned()
    }

    fn table(&self) -> Result<url::Url> {
        self.base
            .join(&format!("rest/v1/{TABLE}"))
            .map_err(|_| Error::Address)
    }

    fn headers(&self) -> Result<(ureq::http::HeaderValue, ureq::http::HeaderValue)> {
        let secret = self.key.expose_secret();
        let key = Zeroizing::new(secret.to_owned());
        let bearer = Zeroizing::new(format!("Bearer {secret}"));
        let mut api = ureq::http::HeaderValue::from_str(&key).map_err(|_| Error::Token)?;
        let mut auth = ureq::http::HeaderValue::from_str(&bearer).map_err(|_| Error::Token)?;
        api.set_sensitive(true);
        auth.set_sensitive(true);
        Ok((api, auth))
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}

#[derive(Serialize, Deserialize)]
struct Row {
    slug: String,
    content: String,
}

fn check(status: u16) -> Result<()> {
    match status {
        200 | 201 | 204 => Ok(()),
        401 | 403 => Err(Error::Authentication),
        404 => Err(Error::NoTable),
        status => Err(Error::Status(status)),
    }
}

/// Every file in the table. Blocks.
pub(crate) fn fetch(remote: &Remote) -> Result<Vec<Entry>> {
    let mut url = remote.table()?;
    url.query_pairs_mut()
        .append_pair("select", "slug,content")
        .append_pair("order", "slug")
        .append_pair("limit", &(MAX_FILES + 1).to_string());
    let (api, auth) = remote.headers()?;
    let mut reply = agent()
        .get(url.as_str())
        .header("apikey", api)
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .call()
        .map_err(|error| Error::Network(Box::new(error)))?;
    check(reply.status().as_u16())?;
    let mut bytes = Vec::new();
    reply
        .body_mut()
        .as_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Read)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Error::TooMuch);
    }
    let rows: Vec<Row> = serde_json::from_slice(&bytes).map_err(Error::Json)?;
    if rows.len() > MAX_FILES || rows.iter().any(|row| row.content.len() > MAX_FILE) {
        return Err(Error::TooMuch);
    }
    Ok(rows
        .into_iter()
        .map(|row| Entry {
            slug: row.slug,
            content: row.content,
        })
        .collect())
}

/// Upserts `entries` by slug. Blocks.
pub(crate) fn push(remote: &Remote, entries: &[Entry]) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut url = remote.table()?;
    url.query_pairs_mut().append_pair("on_conflict", "slug");
    let rows: Vec<Row> = entries
        .iter()
        .map(|entry| Row {
            slug: entry.slug.clone(),
            content: entry.content.clone(),
        })
        .collect();
    let body = serde_json::to_vec(&rows).map_err(Error::Json)?;
    let (api, auth) = remote.headers()?;
    let reply = agent()
        .post(url.as_str())
        .header("apikey", api)
        .header("Authorization", auth)
        .header("Prefer", "resolution=merge-duplicates,return=minimal")
        .content_type("application/json")
        .send(body)
        .map_err(|error| Error::Network(Box::new(error)))?;
    check(reply.status().as_u16())
}
