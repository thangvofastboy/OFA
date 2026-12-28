//! What phones and peers did while a headless OFA waited for its user to log
//! in, told to the user at their first window after login. It is bounded,
//! kept in memory only, and holds nothing secret: no terminal text, no
//! pairing code, only when, which device, which route or command, and how
//! it was answered.
use super::http::Method;
use chrono::{DateTime, Utc};
use std::{
    collections::VecDeque,
    net::IpAddr,
    sync::{Arc, Mutex, PoisonError},
};

/// The most entries kept; the oldest go first.
pub(crate) const MAX_ENTRIES: usize = 200;

/// The most entries a login toast lists; the rest are counted.
pub(crate) const SHOWN: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// A write to a route, by its table pattern.
    Route { method: Method, path: &'static str },
    /// A `/api/command` command, by its name in `desk::ALLOWED`.
    Command(&'static str),
    /// A pairing attempt.
    Pair,
    /// `ofa remote pair-code` issued a code, never kept here; `reported` is
    /// the client address its SSH shell reported.
    PairCodeIssued { reported: Option<IpAddr> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) action: Action,
    pub(crate) at: DateTime<Utc>,
    /// The device's name, when there is one.
    pub(crate) device: Option<String>,
    /// The HTTP status it was answered with; none for a code issue.
    pub(crate) status: Option<u16>,
}

/// The shared history, one per headless launch.
#[derive(Clone, Debug, Default)]
pub(crate) struct History(Arc<Mutex<VecDeque<Entry>>>);

impl History {
    pub(crate) fn record(&self, entry: Entry) {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.len() == MAX_ENTRIES {
            entries.pop_front();
        }
        entries.push_back(entry);
    }

    /// Every entry, oldest first, leaving the history empty.
    pub(crate) fn take(&self) -> Vec<Entry> {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.drain(..).collect()
    }
}

/// One entry as a line, in the user's language.
pub(crate) fn line(entry: &Entry) -> String {
    use crate::i18n::trf;
    let at = entry
        .at
        .with_timezone(&chrono::Local)
        .format("%H:%M")
        .to_string();
    let device = entry.device.as_deref().unwrap_or("?");
    let status = entry
        .status
        .map_or_else(String::new, |status| format!(" ({status})"));
    match &entry.action {
        Action::Route { path, .. } => format!("{at} {device}: {path}{status}"),
        Action::Command(name) => trf("{} {}: command {}{}", &[&at, &device, name, &status]),
        Action::Pair => trf("{} {}: pairing{}", &[&at, &device, &status]),
        Action::PairCodeIssued { reported } => {
            let from = reported.map_or_else(|| "?".to_owned(), |ip| ip.to_string());
            trf("{} pairing code issued over SSH from {}", &[&at, &from])
        }
    }
}

/// The toast's text for `entries`, the newest [`SHOWN`] listed; `None` when
/// nothing happened.
pub(crate) fn summary(entries: &[Entry]) -> Option<String> {
    use crate::i18n::trf;
    if entries.is_empty() {
        return None;
    }
    let mut lines = vec![trf(
        "{} remote actions while you were logged out:",
        &[&entries.len()],
    )];
    let shown = entries.len().min(SHOWN);
    lines.extend(entries[entries.len() - shown..].iter().map(line));
    if entries.len() > shown {
        lines.push(trf("and {} earlier.", &[&(entries.len() - shown)]));
    }
    Some(lines.join("\n"))
}
