//! Which items the user has looked at: an item is unread when it changed
//! after the user last opened it, or never was opened since it appeared.
//! Kept per repository in OFA's state folder, apart from the tracker and
//! from Herdr's activity dots, which stay the daemon's.

use crate::state_file;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};
use uuid::Uuid;

const MAX_ITEMS: usize = 5000;
const FILE_LIMIT: u64 = 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seen {
    /// Item key to the `updated_at` the user saw, in milliseconds.
    at: BTreeMap<String, i64>,
    /// Set once the items present on the first visit were counted as seen,
    /// so a repository's backlog does not all start unread.
    #[serde(default)]
    started: bool,
}

impl Seen {
    pub(crate) fn started(&self) -> bool {
        self.started
    }

    /// Counts every one of `items` (key and last update) as seen, the first
    /// time a repository is opened.
    pub(crate) fn start(&mut self, items: impl IntoIterator<Item = (String, DateTime<Utc>)>) {
        for (key, updated) in items {
            self.at.insert(key, updated.timestamp_millis());
        }
        self.started = true;
        self.trim();
    }

    /// Whether `key`, last updated at `updated`, is unread. Nothing is
    /// before the repository's first visit has been counted.
    pub(crate) fn is_unread(&self, key: &str, updated: DateTime<Utc>) -> bool {
        self.started
            && self
                .at
                .get(key)
                .is_none_or(|seen| *seen < updated.timestamp_millis())
    }

    pub(crate) fn mark_read(&mut self, key: &str, updated: DateTime<Utc>) {
        self.at.insert(key.to_owned(), updated.timestamp_millis());
        self.trim();
    }

    pub(crate) fn mark_unread(&mut self, key: &str, updated: DateTime<Utc>) {
        self.at
            .insert(key.to_owned(), updated.timestamp_millis().saturating_sub(1));
    }

    /// Keeps the most recently seen [`MAX_ITEMS`].
    fn trim(&mut self) {
        if self.at.len() <= MAX_ITEMS {
            return;
        }
        let mut seen: Vec<(i64, String)> =
            self.at.iter().map(|(key, at)| (*at, key.clone())).collect();
        seen.sort();
        for (_, key) in seen.into_iter().take(self.at.len() - MAX_ITEMS) {
            self.at.remove(&key);
        }
    }
}

fn path(repo: Uuid) -> Option<PathBuf> {
    crate::preferences::state_dir()
        .map(|dir| dir.join("seen").join(format!("{}.json", repo.hyphenated())))
}

/// `repo`'s seen items; none when there is no file or it cannot be read.
/// Blocking.
pub(crate) fn load(repo: Uuid) -> Seen {
    path(repo)
        .and_then(|path| state_file::read(&path, FILE_LIMIT).ok().flatten())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Blocking.
pub(crate) fn save(repo: Uuid, seen: &Seen) -> crate::Result<()> {
    let path = path(repo).ok_or(crate::Error::MissingStateRoot)?;
    state_file::write(&path, seen)
}
