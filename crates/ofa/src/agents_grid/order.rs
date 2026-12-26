//! The order a page shows its tiles in. It holds still while the page is on
//! screen, so a tile never jumps from under the pointer when its agent's
//! status changes: a new agent joins at the end and a gone one leaves. It
//! takes the sidebar's order again when the page is shown again.
use super::TileKey;
use std::collections::HashSet;

#[derive(Debug, Default)]
pub(crate) struct Order {
    keys: Vec<TileKey>,
}

impl Order {
    pub(crate) fn keys(&self) -> &[TileKey] {
        &self.keys
    }

    pub(crate) fn position(&self, key: &TileKey) -> Option<usize> {
        self.keys.iter().position(|held| held == key)
    }

    /// Drops the tiles `listed` no longer has and appends its new ones, in
    /// its order. Whether anything changed.
    pub(crate) fn merge(&mut self, listed: &[TileKey]) -> bool {
        let wanted: HashSet<&TileKey> = listed.iter().collect();
        let before = self.keys.len();
        self.keys.retain(|key| wanted.contains(key));
        let mut changed = self.keys.len() != before;
        let held: HashSet<TileKey> = self.keys.iter().cloned().collect();
        for key in listed {
            if !held.contains(key) {
                self.keys.push(key.clone());
                changed = true;
            }
        }
        changed
    }

    /// Takes `listed`'s order. Whether anything changed.
    pub(crate) fn rebuild(&mut self, listed: &[TileKey]) -> bool {
        if self.keys == listed {
            return false;
        }
        self.keys = listed.to_vec();
        true
    }
}
