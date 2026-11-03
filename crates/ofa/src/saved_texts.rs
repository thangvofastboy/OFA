//! Texts the user saves to type into a focused agent again from the palette.
//! Like worktree notes they belong to this client alone: never sent to the
//! daemon nor written into a repository, and every window shows the same list.
use crate::state_file;
use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Texts kept; the oldest go first beyond this.
pub(crate) const MAX_TEXTS: usize = 100;
/// Characters in one saved text.
pub(crate) const MAX_CHARS: usize = 2_000;
/// JSON escapes at most six bytes per character (`\uXXXX`), plus punctuation.
const MAX_FILE_BYTES: u64 = (MAX_TEXTS * (MAX_CHARS * 6 + 16) + 64) as u64;
const FILE: &str = "saved-texts.json";

#[derive(Serialize, Deserialize)]
struct Saved {
    texts: Vec<String>,
}

/// The saved texts, oldest first.
#[derive(Default)]
pub(crate) struct SavedTexts {
    texts: Vec<String>,
    writer: Option<state_file::Writer<Saved>>,
    quitting: bool,
}

impl Global for SavedTexts {}

impl SavedTexts {
    fn path() -> Option<PathBuf> {
        crate::preferences::state_dir().map(|dir| dir.join(FILE))
    }

    /// Called before starting GPUI. A missing or damaged file starts empty.
    pub(crate) fn load() -> Self {
        let path = Self::path();
        let texts = path
            .as_deref()
            .map(|path| {
                state_file::read(path, MAX_FILE_BYTES).and_then(|bytes| {
                    bytes.map_or(Ok(Vec::new()), |bytes| {
                        serde_json::from_slice::<Saved>(&bytes)
                            .map(|saved| saved.texts)
                            .map_err(crate::Error::from)
                    })
                })
            })
            .transpose()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "Cannot restore saved texts");
                None
            })
            .unwrap_or_default();
        let writer = path.and_then(|path| {
            state_file::Writer::start("saved-texts", path)
                .map_err(|error| tracing::warn!(%error, "Cannot start the saved texts worker"))
                .ok()
        });
        Self {
            texts,
            writer,
            quitting: false,
        }
    }

    pub(crate) fn install(self, cx: &mut App) {
        cx.set_global(self);
        cx.on_app_quit(|cx| {
            let saved = cx.global_mut::<Self>();
            saved.quitting = true;
            let writer = saved.writer.take();
            cx.background_executor().spawn(async move {
                if let Some(writer) = writer {
                    writer.finish();
                }
            })
        })
        .detach();
    }

    /// The saved texts, oldest first; none before the store is installed.
    pub(crate) fn texts(cx: &App) -> Vec<String> {
        cx.try_global::<Self>()
            .map(|saved| saved.texts.clone())
            .unwrap_or_default()
    }

    /// Saves `text` as the newest; a text already saved moves to the end
    /// instead of repeating. Blank or over-long text is refused.
    pub(crate) fn add(cx: &mut App, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_CHARS {
            return false;
        }
        if !cx.has_global::<Self>() {
            return false;
        }
        let saved = cx.global_mut::<Self>();
        saved.texts.retain(|kept| kept != text);
        saved.texts.push(text.to_owned());
        if saved.texts.len() > MAX_TEXTS {
            let extra = saved.texts.len() - MAX_TEXTS;
            saved.texts.drain(..extra);
        }
        saved.save();
        true
    }

    fn save(&self) {
        if self.quitting {
            return;
        }
        if let Some(writer) = &self.writer {
            writer.save(Saved {
                texts: self.texts.clone(),
            });
        }
    }
}
