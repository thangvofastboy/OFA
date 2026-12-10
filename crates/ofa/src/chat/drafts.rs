// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/chat/drafts.rs.
// Changes: keyed by endpoint, pane and Claude Code session; herdr-core places dropped; synced by the window tick.
//! What the user typed in a chat's composer and has not sent, kept across a
//! restart of the app and marked with a pencil on the agent's row so a draft
//! is not forgotten. A draft belongs to the session it was typed in: it comes
//! back only into the same Claude Code session in the same pane, so a pane id
//! Herdr reuses, or a session `/clear` starts, does not receive it. Drafts
//! stay on this computer; every window shares them.

use super::{Session, composer::Composer};
use crate::{HerdrWindow, state_file};
use gpui::{App, Context, Entity, Global};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc, time::Duration};

/// Drafts kept; the least recently edited go first beyond this.
const MAX_DRAFTS: usize = 64;
/// Bytes of one draft's text; a longer one keeps its beginning.
const MAX_TEXT_BYTES: usize = 32 * 1024;
/// Bytes of an endpoint, pane, or session id. A longer one keeps no draft.
const MAX_FIELD_BYTES: usize = 1024;
/// Room for the most drafts kept, each as large as accepted: JSON escapes a
/// control character in six bytes, plus field names and punctuation.
const MAX_FILE_BYTES: u64 =
    (MAX_DRAFTS * (6 * (MAX_TEXT_BYTES + 3 * MAX_FIELD_BYTES) + 128) + 64) as u64;
const FILE: &str = "drafts.json";
/// How long typing must pause before the drafts are written.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// The chat a draft was typed in: a Claude Code session in a pane of a host.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) struct Place {
    endpoint: String,
    pane: String,
    /// The session's transcript file stem.
    session: String,
}

impl Place {
    pub(crate) fn new(endpoint: &str, pane: &str, session: &str) -> Self {
        Self {
            endpoint: endpoint.to_owned(),
            pane: pane.to_owned(),
            session: session.to_owned(),
        }
    }

    fn valid(&self) -> bool {
        [&self.endpoint, &self.pane, &self.session]
            .iter()
            .all(|field| !field.is_empty() && field.len() <= MAX_FIELD_BYTES)
    }
}

/// The places holding a draft. The sidebar marks a pane while the session
/// it shows is one of them.
pub(crate) type Marks = BTreeSet<Place>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Draft {
    #[serde(flatten)]
    place: Place,
    #[serde(default)]
    text: String,
    /// Which edit this is, so a composer that never saw it cannot clear it.
    #[serde(default)]
    version: u64,
}

impl Draft {
    fn valid(&self) -> bool {
        self.place.valid() && self.text.len() <= MAX_TEXT_BYTES && !self.text.trim().is_empty()
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    drafts: Vec<Draft>,
}

fn parse(bytes: &[u8]) -> crate::Result<Vec<Draft>> {
    let saved: Saved = serde_json::from_slice(bytes)?;
    let mut drafts: Vec<Draft> = saved.drafts.into_iter().filter(Draft::valid).collect();
    // One draft per place, the latest edit winning, within the bound.
    let mut seen = BTreeSet::new();
    drafts.reverse();
    drafts.retain(|draft| seen.insert(draft.place.clone()));
    drafts.truncate(MAX_DRAFTS);
    drafts.reverse();
    Ok(drafts)
}

/// `text` within [`MAX_TEXT_BYTES`], cut at a character boundary.
fn bounded(text: &str) -> &str {
    if text.len() <= MAX_TEXT_BYTES {
        return text;
    }
    let mut end = MAX_TEXT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn marks_of(drafts: &[Draft]) -> Marks {
    drafts.iter().map(|draft| draft.place.clone()).collect()
}

/// What a composer holds of the stored draft at its place: the version it
/// restored or last wrote, which only it may clear.
pub(crate) type Seen = Option<u64>;

/// The place the window's composer text belongs to, and what it holds of
/// the stored draft there.
#[derive(Debug)]
pub(super) struct Held {
    place: Place,
    seen: Seen,
    /// The composer's text when last kept, so only an edit is recorded and
    /// two windows holding different text do not rewrite it each tick.
    typed: String,
}

/// The app's drafts, oldest edit first.
#[derive(Default)]
pub(crate) struct Drafts {
    drafts: Vec<Draft>,
    marks: Arc<Marks>,
    /// The last version given out.
    version: u64,
    /// Edits not yet handed to the writer.
    dirty: bool,
    /// Whether a save is already waiting out [`SAVE_DELAY`].
    save_pending: bool,
    writer: Option<state_file::Writer<Saved>>,
    quitting: bool,
}

impl Global for Drafts {}

impl Drafts {
    fn path() -> Option<PathBuf> {
        crate::preferences::state_dir().map(|dir| dir.join(FILE))
    }

    /// Called before starting GPUI. A missing or damaged file keeps nothing.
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
                // A JSON message can quote the file, which holds what the user typed.
                match &error {
                    crate::Error::Json(json) => tracing::warn!(
                        category = ?json.classify(),
                        line = json.line(),
                        "Cannot restore the chat drafts"
                    ),
                    _ => tracing::warn!(%error, "Cannot restore the chat drafts"),
                }
                None
            })
            .unwrap_or_default();
        let writer = path.and_then(|path| {
            state_file::Writer::start("chat-drafts", path)
                .inspect_err(|error| tracing::warn!(%error, "Cannot start the chat drafts worker"))
                .ok()
        });
        let marks = Arc::new(marks_of(&drafts));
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
            // What was typed within the last moment is saved too.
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

    /// The draft kept at `place`, with its version.
    pub(super) fn text(&self, place: &Place) -> Option<(&str, u64)> {
        self.drafts
            .iter()
            .find(|draft| draft.place == *place)
            .map(|draft| (draft.text.as_str(), draft.version))
    }

    /// What [`Self::set`] would leave the composer holding, when it would
    /// change nothing.
    fn unchanged(&self, place: &Place, text: &str, seen: Seen) -> Option<Seen> {
        let text = bounded(text);
        match self.text(place) {
            Some((kept, version)) if kept == text => Some(Some(version)),
            // Only a composer that saw the stored draft may clear it: another
            // window's newer text stays when this one sends older text.
            Some((_, version)) if text.trim().is_empty() => (seen != Some(version)).then_some(None),
            Some(_) => None,
            None => text.trim().is_empty().then_some(None),
        }
    }

    /// Keeps `text` as the draft at `place`; blank text removes it, if
    /// `seen` is the version stored. Returns the version the composer now
    /// holds.
    fn set(&mut self, place: &Place, text: &str, seen: Seen) -> Seen {
        if !place.valid() {
            return None;
        }
        if let Some(held) = self.unchanged(place, text, seen) {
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
                text: text.to_owned(),
                version: self.version,
            });
            if self.drafts.len() > MAX_DRAFTS {
                let excess = self.drafts.len() - MAX_DRAFTS;
                self.drafts.drain(..excess);
            }
            Some(self.version)
        };
        // A new set only when a pencil comes or goes, not with each key.
        let marks = marks_of(&self.drafts);
        if marks != *self.marks {
            self.marks = Arc::new(marks);
        }
        self.dirty = true;
        held
    }

    /// Hands the drafts to the writer, if anything changed since.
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

    /// Saves a moment after typing stops rather than with each key, so the
    /// drafts are copied and written once a pause, not once a keystroke.
    fn save_soon(cx: &mut App) {
        let drafts = cx.global_mut::<Self>();
        if drafts.save_pending || drafts.writer.is_none() {
            return;
        }
        drafts.save_pending = true;
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            cx.update(|cx| {
                let drafts = cx.global_mut::<Self>();
                drafts.save_pending = false;
                drafts.flush();
            });
        })
        .detach();
    }

    /// The panes holding a draft, shared until one comes or goes.
    fn marks(cx: &App) -> Arc<Marks> {
        cx.try_global::<Self>()
            .map(|drafts| drafts.marks.clone())
            .unwrap_or_default()
    }

    /// [`Self::set`] on the app's store, saved a moment later. Creates an
    /// unsaved store for fixtures that never installed one.
    pub(crate) fn record(cx: &mut App, place: &Place, text: &str, seen: Seen) -> Seen {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        let held = cx.global_mut::<Self>().set(place, text, seen);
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

impl HerdrWindow {
    /// Where the shown chat keeps its draft, once its session is found.
    fn chat_draft_place(&self) -> Option<Place> {
        let target = self.chats.shown.as_ref()?;
        let Session::Found(path) = &self.chats.chats.get(&target.key)?.session else {
            return None;
        };
        let session = path.file_stem()?.to_str()?;
        Some(Place::new(&target.key.endpoint, &target.key.pane, session))
    }

    /// Keeps what the composer holds as the draft of the chat it was typed
    /// in and, when the shown chat changed, puts that chat's own draft in
    /// the composer; then redraws the sidebar if a pencil came or went.
    /// Runs every window tick and after a send: a comparison while nothing
    /// changed, not a subscription to each key.
    pub(super) fn sync_chat_draft(&mut self, cx: &mut Context<Self>) {
        // Without a composer nothing was typed; and a place taken without
        // one would clear its draft on the next tick.
        if let Some(composer) = self.chats.composer.clone() {
            self.keep_chat_draft(&composer, cx);
        }
        let marks = Drafts::marks(cx);
        if marks != self.chats.marks {
            self.chats.marks = marks;
            cx.notify();
        }
    }

    fn keep_chat_draft(&mut self, composer: &Entity<Composer>, cx: &mut Context<Self>) {
        if let Some(held) = self.chats.draft.as_mut() {
            let text = composer.read(cx).text();
            if text != held.typed {
                held.typed = text.to_owned();
                held.seen = Drafts::record(cx, &held.place, &held.typed, held.seen);
            }
        }
        let place = self.chat_draft_place();
        if self.chats.draft.as_ref().map(|held| &held.place) == place.as_ref() {
            return;
        }
        let restored = place.as_ref().and_then(|place| {
            cx.try_global::<Drafts>()?
                .text(place)
                .map(|(text, version)| (text.to_owned(), version))
        });
        let (typed, seen) = restored.map_or((String::new(), None), |(text, version)| {
            (text, Some(version))
        });
        composer.update(cx, |composer, cx| composer.set_text(&typed, cx));
        self.chats.draft = place.map(|place| Held { place, seen, typed });
    }

    /// Whether the chat of `pane` on `endpoint` holds a draft not sent. Once
    /// this window found the pane's session, only that session's draft
    /// counts: one typed before a `/clear` stays kept, for a `--resume` to
    /// bring back, but is no longer marked.
    pub(crate) fn chat_drafted(&self, endpoint: &str, pane: &str) -> bool {
        let mut drafted = self
            .chats
            .marks
            .iter()
            .filter(|place| place.endpoint == endpoint && place.pane == pane)
            .peekable();
        if drafted.peek().is_none() {
            return false;
        }
        match self.found_session(endpoint, pane) {
            Some(session) => drafted.any(|place| place.session == session),
            None => true,
        }
    }

    /// The session this window last found in `pane` on `endpoint`, if it
    /// looked there.
    fn found_session(&self, endpoint: &str, pane: &str) -> Option<&str> {
        let (_, chat) = self
            .chats
            .chats
            .iter()
            .filter(|(key, _)| key.endpoint == endpoint && key.pane == pane)
            .max_by_key(|(_, chat)| chat.shown_at)?;
        let Session::Found(path) = &chat.session else {
            return None;
        };
        path.file_stem()?.to_str()
    }
}

#[cfg(test)]
mod tests;
