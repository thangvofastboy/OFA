//! Keeps the company files in a Supabase table, by hand: push sends them,
//! pull brings them back. Nothing runs on its own, and the window that
//! starts either asks first, naming what will be sent or replaced.
//!
//! The address and key come from `OFA_SUPABASE_URL` and `OFA_SUPABASE_KEY`
//! and are never saved. The key goes only to that address, over HTTPS (plain
//! HTTP only to this machine, for a local Supabase). Only company files are
//! synced, never tokens, pairing data, or Herdr's own settings, and a file
//! that looks like it holds a secret is refused. Files that come back are
//! untrusted: each must parse as a company before any is written.
//!
//! The table, `ofa_company_files(slug text primary key, content text not null,
//! updated_at timestamptz default now())`, is in `docs/config-sync.md`.

mod http;
mod panel;
mod plan;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use http::{Remote, fetch, push};
pub(crate) use panel::open as open_panel;
pub(crate) use plan::{Change, Entry, apply_pull, local_entries, plan_pull, refuse_secrets};

use std::path::PathBuf;

/// The most files one sync moves, and the most bytes in each.
pub(crate) const MAX_FILES: usize = crate::company::MAX_COMPANIES;
pub(crate) const MAX_FILE: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The address in OFA_SUPABASE_URL must be https, or http to this machine")]
    Address,
    #[error("Supabase refused the key; replace OFA_SUPABASE_KEY")]
    Authentication,
    #[error("Cannot read or write {}", path.display())]
    File {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Supabase's answer is not the expected JSON: {0}")]
    Json(#[source] serde_json::Error),
    #[error("{slug}.toml looks like it holds a secret; keep tokens in the environment")]
    LooksSecret { slug: String },
    #[error("Supabase could not be reached: {0}")]
    Network(#[source] Box<ureq::Error>),
    #[error("Supabase has no table ofa_company_files; create it as docs/config-sync.md says")]
    NoTable,
    #[error("Set OFA_SUPABASE_URL and OFA_SUPABASE_KEY to sync")]
    NotConfigured,
    #[error("Supabase's answer could not be read: {0}")]
    Read(#[source] std::io::Error),
    #[error("The file {slug:?} from Supabase is not a company file: {reason}")]
    Rejected { slug: String, reason: String },
    #[error("Supabase request failed (HTTP {0})")]
    Status(u16),
    #[error("OFA_SUPABASE_KEY is not one an HTTP header can carry")]
    Token,
    #[error("Supabase's answer holds more or larger files than a sync takes")]
    TooMuch,
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;
