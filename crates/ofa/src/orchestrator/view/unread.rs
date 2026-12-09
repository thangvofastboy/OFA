//! Unread items: a dot and bold title in the lists, an Unread filter, and
//! Mark unread or read in the preview. What was seen is kept per repository,
//! read and written off the UI thread.

use super::OrchestratorView;
use crate::orchestrator::{Item, seen};
use gpui::Context;

/// When the tracker last changed `item`; items it gives no time never turn
/// unread by changing.
pub(super) fn updated(item: &Item) -> chrono::DateTime<chrono::Utc> {
    item.updated_at.unwrap_or(chrono::DateTime::UNIX_EPOCH)
}

impl OrchestratorView {
    pub(super) fn unread(&self, item: &Item) -> bool {
        self.seen.is_unread(&item.key.canonical(), updated(item))
    }

    /// Reads the repository's lessons off the UI thread, so a dispatch
    /// never waits on the disk, and the Lessons tab shows them.
    pub(super) fn reload_lessons(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.seen_repo else {
            return;
        };
        let read = cx
            .background_executor()
            .spawn(async move { crate::lessons::load(repo) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.seen_repo == Some(repo) {
                    this.take_lessons(found);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Loads the repository's seen items once per repository, counting what
    /// is listed on a first visit as seen.
    pub(super) fn sync_seen(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.snapshot.repo.as_ref().map(|info| info.repository.id()) else {
            return;
        };
        if self.seen_repo == Some(repo) {
            return;
        }
        self.seen_repo = Some(repo);
        self.reload_lessons(cx);
        let listed: Vec<_> = self
            .snapshot
            .items
            .iter()
            .map(|item| (item.key.canonical(), updated(item)))
            .collect();
        let loaded = cx.background_executor().spawn(async move {
            let mut found = seen::load(repo);
            if !found.started() {
                found.start(listed);
                if let Err(error) = seen::save(repo, &found) {
                    tracing::warn!(%error, "Cannot save the seen items");
                }
            }
            found
        });
        cx.spawn(async move |this, cx| {
            let found = loaded.await;
            let _ = this.update(cx, |this, cx| {
                if this.seen_repo == Some(repo) {
                    this.seen = found;
                    this.refresh_rows();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Marks the item `key` read, or unread, and saves it.
    pub(super) fn mark_item(&mut self, key: &str, read: bool, cx: &mut Context<Self>) {
        let (Some(repo), Some(item)) = (self.seen_repo, self.item(key)) else {
            return;
        };
        let updated = updated(item);
        if read != self.seen.is_unread(key, updated) {
            return;
        }
        if read {
            self.seen.mark_read(key, updated);
        } else {
            self.seen.mark_unread(key, updated);
        }
        let snapshot = self.seen.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = seen::save(repo, &snapshot) {
                    tracing::warn!(%error, "Cannot save the seen items");
                }
            })
            .detach();
        self.refresh_rows();
        cx.notify();
    }
}
