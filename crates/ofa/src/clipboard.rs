#![allow(dead_code)]

//! Clipboard history manager with bookmarking, capacity limits, and unbookmarked purging.

use serde::{Deserialize, Serialize};
use std::time::SystemTime;

#[cfg(test)]
mod tests;

/// Maximum preview length in characters for list views.
const PREVIEW_LIMIT: usize = 60;

/// A single captured clipboard history entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: String,
    pub text: String,
    pub bookmarked: bool,
    pub copied_at: u64,
    pub preview: String,
}

/// Capacity and behavior settings for the clipboard history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardConfig {
    /// Maximum number of total items to retain (default: 50).
    pub max_items: usize,
    /// Automatically prune oldest unbookmarked items when reaching capacity.
    pub auto_prune: bool,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            max_items: 50,
            auto_prune: true,
        }
    }
}

/// Clipboard history store managing entries, bookmarks, and capacity retention.
#[derive(Clone, Debug)]
pub struct ClipboardHistory {
    entries: Vec<ClipboardEntry>,
    config: ClipboardConfig,
}

impl Default for ClipboardHistory {
    fn default() -> Self {
        Self::new(ClipboardConfig::default())
    }
}

impl ClipboardHistory {
    pub fn new(config: ClipboardConfig) -> Self {
        Self {
            entries: Vec::new(),
            config: ClipboardConfig {
                max_items: config.max_items.max(1),
                auto_prune: config.auto_prune,
            },
        }
    }

    /// Records newly copied text into history. Deduplicates and maintains capacity.
    pub fn record(&mut self, text: &str) -> Option<&ClipboardEntry> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }

        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Deduplication: if same text already exists, keep bookmark status and move to top
        let mut was_bookmarked = false;
        if let Some(pos) = self.entries.iter().position(|e| e.text == text) {
            was_bookmarked = self.entries[pos].bookmarked;
            self.entries.remove(pos);
        }

        let preview = if text.chars().count() > PREVIEW_LIMIT {
            let truncated: String = text.chars().take(PREVIEW_LIMIT).collect();
            format!("{}...", truncated.trim_end())
        } else {
            text.to_string()
        };

        let id = format!("clip-{:x}", now ^ (text.len() as u64));

        let entry = ClipboardEntry {
            id,
            text: text.to_string(),
            bookmarked: was_bookmarked,
            copied_at: now,
            preview,
        };

        self.entries.insert(0, entry);

        if self.config.auto_prune {
            self.prune();
        }

        self.entries.first()
    }

    /// Toggles the bookmarked/pinned state of an entry. Returns new state if found.
    pub fn toggle_bookmark(&mut self, id: &str) -> Option<bool> {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.bookmarked = !entry.bookmarked;
            Some(entry.bookmarked)
        } else {
            None
        }
    }

    /// Explicitly sets the bookmark state of an entry.
    pub fn set_bookmark(&mut self, id: &str, bookmarked: bool) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.bookmarked = bookmarked;
            true
        } else {
            false
        }
    }

    /// Deletes all unbookmarked entries, keeping only bookmarked ones.
    /// Returns the number of removed entries.
    pub fn clear_unbookmarked(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| e.bookmarked);
        before - self.entries.len()
    }

    /// Clears the entire clipboard history, including bookmarked items.
    pub fn clear_all(&mut self) {
        self.entries.clear();
    }

    /// Updates the maximum number of items and re-prunes.
    pub fn set_max_items(&mut self, max: usize) {
        self.config.max_items = max.max(1);
        self.prune();
    }

    /// Prunes oldest unbookmarked entries when capacity is exceeded.
    fn prune(&mut self) {
        if self.entries.len() <= self.config.max_items {
            return;
        }

        // Iteratively remove the oldest unbookmarked item
        while self.entries.len() > self.config.max_items {
            if let Some(pos) = self.entries.iter().rposition(|e| !e.bookmarked) {
                self.entries.remove(pos);
            } else {
                // If all items are bookmarked, stop pruning to avoid data loss
                break;
            }
        }
    }

    /// Retrieves all bookmarked entries.
    pub fn bookmarked_entries(&self) -> Vec<&ClipboardEntry> {
        self.entries.iter().filter(|e| e.bookmarked).collect()
    }

    /// Searches entries by text or preview query.
    pub fn search(&self, query: &str) -> Vec<&ClipboardEntry> {
        let q = query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| e.text.to_lowercase().contains(&q))
            .collect()
    }

    pub fn total_count(&self) -> usize {
        self.entries.len()
    }

    pub fn bookmarked_count(&self) -> usize {
        self.entries.iter().filter(|e| e.bookmarked).count()
    }

    pub fn unbookmarked_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.bookmarked).count()
    }

    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    pub fn config(&self) -> &ClipboardConfig {
        &self.config
    }
}
