//! Recent previews, shared between viewers for a moment. Reads of one pane that
//! run at the same time are not merged.
use super::Peek;
use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

pub(super) const TTL: Duration = Duration::from_secs(2);
pub(super) const MAX_ENTRIES: usize = 64;

/// A pane on one boot of one endpoint; pane ids repeat across both.
#[cfg_attr(not(test), allow(dead_code))] // T2/T3 key their reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub(crate) boot_id: String,
    pub(crate) endpoint_id: String,
    pub(crate) pane_id: String,
}

#[derive(Debug)]
struct Entry {
    at: Instant,
    peek: Peek,
}

#[cfg_attr(not(test), allow(dead_code))] // T2/T3 hold one.
#[derive(Debug, Default)]
pub(crate) struct Cache {
    entries: Mutex<HashMap<Key, Entry>>,
}

#[cfg_attr(not(test), allow(dead_code))] // T2/T3 read through it.
impl Cache {
    /// The preview of `key`, read with `read` unless a fresh one is held. The
    /// lock is not held while reading; failures are not kept.
    pub(crate) fn read_through<E>(
        &self,
        key: Key,
        now: Instant,
        read: impl FnOnce() -> Result<Peek, E>,
    ) -> Result<Peek, E> {
        if let Some(peek) = self.get(&key, now) {
            return Ok(peek);
        }
        let peek = read()?;
        self.insert(key, peek.clone(), now);
        Ok(peek)
    }

    pub(crate) fn get(&self, key: &Key, now: Instant) -> Option<Peek> {
        self.lock()
            .get(key)
            .filter(|entry| now.saturating_duration_since(entry.at) < TTL)
            .map(|entry| entry.peek.clone())
    }

    /// Keeps `peek`, read at `now`, dropping what the endpoint's earlier boots
    /// left and, when full, the oldest entry. A slow read that another boot's
    /// later read has overtaken is dropped instead.
    pub(crate) fn insert(&self, key: Key, peek: Peek, now: Instant) {
        let mut entries = self.lock();
        let overtaken = entries.iter().any(|(held, entry)| {
            held.endpoint_id == key.endpoint_id && held.boot_id != key.boot_id && entry.at > now
        });
        if overtaken {
            return;
        }
        entries
            .retain(|held, _| held.endpoint_id != key.endpoint_id || held.boot_id == key.boot_id);
        if entries.len() >= MAX_ENTRIES && !entries.contains_key(&key) {
            let oldest = entries
                .iter()
                .min_by_key(|(_, entry)| entry.at)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                entries.remove(&oldest);
            }
        }
        entries.insert(key, Entry { at: now, peek });
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
