//! Unsent text typed in a chat's composer, kept across agent switches and app
//! restarts and marked with a pencil on the agent's sidebar row. A draft
//! belongs to the specific Claude session it was typed in: switching to a new
//! session (`/clear`) in the same pane starts empty, and another window that
//! has not seen the latest stored draft cannot clear it.

#[cfg(test)]
mod tests;

use crate::state_file;
use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc, time::Duration};

/// Maximum drafts retained; oldest edits are evicted first.
const MAX_DRAFTS: usize = 64;
/// Maximum UTF-8 bytes kept per draft.
const MAX_TEXT_BYTES: usize = 32 * 1024;
/// Maximum UTF-8 bytes of a host, pane, or session identifier.
const MAX_FIELD_BYTES: usize = 1024;
/// Upper bound on the JSON file size when serialized with worst-case escapes.
const MAX_FILE_BYTES: u64 =
    (MAX_DRAFTS * (6 * (MAX_TEXT_BYTES + 3 * MAX_FIELD_BYTES) + 128) + 64) as u64;
const FILE: &str = "chat-drafts.json";
/// Debounce delay before writing edits to disk.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// Which agent pane holds a draft, keyed so the sidebar can mark rows across
/// endpoints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) struct Place {
    pub(crate) endpoint: String,
    pub(crate) pane: String,
}

impl Place {
    fn valid(&self) -> bool {
        !self.endpoint.is_empty()
            && self.endpoint.len() <= MAX_FIELD_BYTES
            && !self.pane.is_empty()
            && self.pane.len() <= MAX_FIELD_BYTES
    }
}

/// Set of places that currently hold an unsent draft.
pub(crate) type Marks = BTreeSet<Place>;

/// Revision token of the draft last restored or written by a composer.
pub(crate) type Seen = Option<u64>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Draft {
    place: Place,
    session: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    version: u64,
}

impl Draft {
    fn valid(&self) -> bool {
        self.place.valid()
            && !self.session.is_empty()
            && self.session.len() <= MAX_FIELD_BYTES
            && self.text.len() <= MAX_TEXT_BYTES
            && !self.text.trim().is_empty()
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    drafts: Vec<Draft>,
}

fn parse(bytes: &[u8]) -> crate::Result<Vec<Draft>> {
    let saved: Saved = serde_json::from_slice(bytes)?;
    let mut drafts: Vec<Draft> = saved.drafts.into_iter().filter(Draft::valid).collect();
    // Keep only the newest entry per place within MAX_DRAFTS.
    let mut seen = BTreeSet::new();
    drafts.reverse();
    drafts.retain(|draft| seen.insert(draft.place.clone()));
    drafts.truncate(MAX_DRAFTS);
    drafts.reverse();
    Ok(drafts)
}

/// Returns a prefix of `text` within [`MAX_TEXT_BYTES`] aligned to UTF-8.
pub(crate) fn bounded(text: &str) -> &str {
    if text.len() <= MAX_TEXT_BYTES {
        return text;
    }
    let mut end = MAX_TEXT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Persistent unsent chat drafts, ordered oldest edit first.
#[derive(Default)]
pub(crate) struct Drafts {
    drafts: Vec<Draft>,
    marks: Arc<Marks>,
    version: u64,
    dirty: bool,
    save_pending: bool,
    writer: Option<state_file::Writer<Saved>>,
    quitting: bool,
}

impl Global for Drafts {}

impl Drafts {
    fn path() -> Option<PathBuf> {
        crate::preferences::state_dir().map(|dir| dir.join(FILE))
    }

    /// Loads drafts before GPUI starts. Missing or corrupt files start empty.
    pub(crate) fn load() -> Self {
        Self::at(Self::path())
    }

    fn at(path: Option<PathBuf>) -> Self {
        let drafts: Vec<Draft> = path
            .as_deref()
            .map(|path| {
                state_file::read(path, MAX_FILE_BYTES)
                    .and_then(|bytes| bytes.as_deref().map_or(Ok(Vec::new()), parse))
            })
            .transpose()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "Cannot restore chat drafts");
                None
            })
            .unwrap_or_default();
        let writer = path.and_then(|path| {
            state_file::Writer::start("chat-drafts", path)
                .inspect_err(|error| tracing::warn!(%error, "Cannot start chat drafts writer"))
                .ok()
        });
        let marks = Arc::new(drafts.iter().map(|draft| draft.place.clone()).collect());
        let version = drafts.iter().map(|draft| draft.version).max().unwrap_or(0);
        Self {
            drafts,
            marks,
            version,
            writer,
            ..Self::default()
        }
    }

    pub(crate) fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.on_app_quit(|cx| {
            let drafts = cx.global_mut::<Self>();
            drafts.flush();
            drafts.quitting = true;
            let writer = drafts.writer.take();
            cx.background_executor().spawn(async move {
                if let Some(writer) = writer {
                    writer.finish();
                }
            })
        })
        .detach();
    }

    fn at_place(&self, place: &Place) -> Option<&Draft> {
        self.drafts.iter().find(|draft| draft.place == *place)
    }

    fn text(&self, place: &Place, session: &str) -> Option<(&str, u64)> {
        self.at_place(place)
            .filter(|draft| draft.session == session)
            .map(|draft| (draft.text.as_str(), draft.version))
    }

    fn unchanged(&self, place: &Place, session: &str, text: &str, seen: Seen) -> Option<Seen> {
        let text = bounded(text);
        match self.at_place(place) {
            Some(draft) if draft.session == session && draft.text == text => {
                Some(Some(draft.version))
            }
            // Prevent a composer that has not seen a newer draft from clearing it.
            Some(draft) if draft.session == session && text.trim().is_empty() => {
                (seen != Some(draft.version)).then_some(None)
            }
            Some(_) => None,
            None => text.trim().is_empty().then_some(None),
        }
    }

    fn set(&mut self, place: &Place, session: &str, text: &str, seen: Seen) -> Seen {
        if !place.valid() || session.is_empty() || session.len() > MAX_FIELD_BYTES {
            return None;
        }
        if let Some(held) = self.unchanged(place, session, text, seen) {
            return held;
        }
        self.drafts.retain(|draft| draft.place != *place);
        let text = bounded(text);
        let held = if text.trim().is_empty() {
            None
        } else {
            self.version += 1;
            self.drafts.push(Draft {
                place: place.clone(),
                session: session.to_owned(),
                text: text.to_owned(),
                version: self.version,
            });
            if self.drafts.len() > MAX_DRAFTS {
                let excess = self.drafts.len() - MAX_DRAFTS;
                self.drafts.drain(..excess);
            }
            Some(self.version)
        };
        let marks: Marks = self
            .drafts
            .iter()
            .map(|draft| draft.place.clone())
            .collect();
        if marks != *self.marks {
            self.marks = Arc::new(marks);
        }
        self.dirty = true;
        held
    }

    fn flush(&mut self) {
        if !std::mem::take(&mut self.dirty) || self.quitting {
            return;
        }
        if let Some(writer) = &self.writer {
            writer.save(Saved {
                drafts: self.drafts.clone(),
            });
        }
    }

    fn save_soon(cx: &mut App) {
        let drafts = cx.global_mut::<Self>();
        if drafts.save_pending || drafts.writer.is_none() {
            return;
        }
        drafts.save_pending = true;
        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            cx.background_executor().timer(SAVE_DELAY).await;
            cx.update(|cx| {
                let drafts = cx.global_mut::<Self>();
                drafts.save_pending = false;
                drafts.flush();
            });
        })
        .detach();
    }

    /// Places that currently hold an unsent draft.
    pub(crate) fn current(cx: &App) -> Arc<Marks> {
        cx.try_global::<Self>()
            .map(|drafts| drafts.marks.clone())
            .unwrap_or_default()
    }

    /// Restores the draft for `(place, session)`, or clears any stale draft left
    /// by another session at `place`.
    pub(crate) fn restore(cx: &mut App, place: &Place, session: &str) -> Option<(String, u64)> {
        let drafts = cx.try_global::<Self>()?;
        if let Some((text, version)) = drafts.text(place, session) {
            return Some((text.to_owned(), version));
        }
        Self::record(cx, place, session, "", None);
        None
    }

    /// Updates the draft store when text changes, debouncing writes to disk.
    pub(crate) fn record(
        cx: &mut App,
        place: &Place,
        session: &str,
        text: &str,
        seen: Seen,
    ) -> Seen {
        if let Some(held) = cx
            .try_global::<Self>()
            .and_then(|drafts| drafts.unchanged(place, session, text, seen))
        {
            return held;
        }
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        let held = cx.global_mut::<Self>().set(place, session, text, seen);
        Self::save_soon(cx);
        held
    }

    #[cfg(test)]
    fn finish(&mut self) {
        self.flush();
        if let Some(writer) = self.writer.take() {
            writer.finish();
        }
    }
}
