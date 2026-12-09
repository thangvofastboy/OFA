//! What earlier agent runs learned about a repository, kept as short lessons
//! so the next dispatch can start with them instead of rediscovering them.
//! An agent records one with `ofa lessons add`; recording the same lesson
//! again raises its confidence. A dispatch carries only the confident ones,
//! pinned first, few and short, fenced as untrusted data: any agent may
//! write them, so text failing `safety::check` is refused when written and
//! dropped when sent. Only the user pins, from the orchestrator's Lessons tab.

mod kind;
mod safety;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use crate::state_file;
pub use kind::Kind;
pub use safety::Unsafe;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

const MAX_LESSONS: usize = 50;
const MAX_CHARS: usize = 240;
const FILE_LIMIT: u64 = 64 * 1024;
const START: u8 = 50;
const STEP: u8 = 10;
const CEILING: u8 = 90;
/// What a dispatch carries: the most lessons, and the most characters.
const SENT: usize = 8;
const SENT_CHARS: usize = 1500;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("A lesson is one non-empty line of at most {MAX_CHARS} characters")]
    BadText,
    #[error("Lesson {0} already says that")]
    Duplicate(usize),
    #[error("All {MAX_LESSONS} lessons are pinned; unpin one before adding another")]
    Full,
    #[error("That lesson was changed or forgotten meanwhile")]
    Gone,
    #[error("There is no lesson number {0}")]
    NoLesson(usize),
    #[error(transparent)]
    Unsafe(#[from] Unsafe),
    // keep-sorted end
}

/// One lesson. `kind` and `pinned` are newer than the file: an older file
/// reads as facts, none pinned, and an older OFA drops both on its next
/// write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lesson {
    pub(crate) confidence: u8,
    #[serde(default)]
    pub(crate) kind: Kind,
    #[serde(default)]
    pub(crate) pinned: bool,
    pub(crate) seen: u32,
    pub(crate) text: String,
}

/// A repository's lessons, pinned first, then most confident.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lessons {
    items: Vec<Lesson>,
}

/// One change the Lessons tab makes. It is applied to the file as it is
/// when saved, not to the list the tab read, so a lesson an agent recorded
/// meanwhile is kept; lessons are named by text, as numbers move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    // keep-sorted start
    Edit { text: String, was: String },
    Forget(String),
    Pin { pinned: bool, text: String },
    // keep-sorted end
}

impl Change {
    pub(crate) fn apply(&self, lessons: &mut Lessons) -> Result<(), Error> {
        let (Self::Edit { was: text, .. } | Self::Forget(text) | Self::Pin { text, .. }) = self;
        let number = lessons.number_of(text).ok_or(Error::Gone)?;
        match self {
            Self::Edit { text, .. } => lessons.edit(number, text).map(|_| ()),
            Self::Forget(_) => lessons.forget(number).map(|_| ()),
            Self::Pin { pinned, .. } => lessons.set_pinned(number, *pinned),
        }
    }
}

/// `text` as one line, refused when empty, too long, or unsafe.
fn clean(text: &str) -> Result<String, Error> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().count() > MAX_CHARS {
        return Err(Error::BadText);
    }
    safety::check(&text)?;
    Ok(text)
}

impl Lessons {
    pub(crate) fn items(&self) -> &[Lesson] {
        &self.items
    }

    /// Records `text` as a `kind`, or raises the confidence of the same
    /// lesson, which keeps its kind. The least confident lesson not pinned
    /// goes when the list is full.
    pub(crate) fn add(&mut self, text: &str, kind: Kind) -> Result<&Lesson, Error> {
        let text = clean(text)?;
        match self
            .items
            .iter_mut()
            .find(|lesson| lesson.text.eq_ignore_ascii_case(&text))
        {
            Some(lesson) => {
                lesson.confidence = lesson.confidence.saturating_add(STEP).min(CEILING);
                lesson.seen += 1;
            }
            None => {
                if self.items.len() >= MAX_LESSONS {
                    let last = self
                        .items
                        .iter()
                        .rposition(|lesson| !lesson.pinned)
                        .ok_or(Error::Full)?;
                    self.items.remove(last);
                }
                self.items.push(Lesson {
                    confidence: START,
                    kind,
                    pinned: false,
                    seen: 1,
                    text: text.clone(),
                });
            }
        }
        self.sort();
        self.items.truncate(MAX_LESSONS);
        self.items
            .iter()
            .find(|lesson| lesson.text.eq_ignore_ascii_case(&text))
            .ok_or(Error::BadText)
    }

    /// Rewrites lesson `number`'s text, keeping its kind, confidence and pin.
    pub(crate) fn edit(&mut self, number: usize, text: &str) -> Result<&Lesson, Error> {
        let at = self.index(number)?;
        let text = clean(text)?;
        if let Some(other) = self
            .items
            .iter()
            .position(|lesson| lesson.text.eq_ignore_ascii_case(&text))
            .filter(|&other| other != at)
        {
            return Err(Error::Duplicate(other + 1));
        }
        let lesson = self.items.get_mut(at).ok_or(Error::NoLesson(number))?;
        lesson.text = text;
        Ok(lesson)
    }

    /// Pins or unpins lesson `number`; a pinned lesson is never evicted and
    /// sorts and is sent first.
    pub(crate) fn set_pinned(&mut self, number: usize, pinned: bool) -> Result<(), Error> {
        let at = self.index(number)?;
        if let Some(lesson) = self.items.get_mut(at) {
            lesson.pinned = pinned;
        }
        self.sort();
        Ok(())
    }

    /// Drops lesson `number`, counting from 1 as `list` shows them.
    pub(crate) fn forget(&mut self, number: usize) -> Result<Lesson, Error> {
        let at = self.index(number)?;
        Ok(self.items.remove(at))
    }

    /// The number `list` shows the lesson saying `text` by, ignoring case.
    pub(crate) fn number_of(&self, text: &str) -> Option<usize> {
        self.items
            .iter()
            .position(|lesson| lesson.text.eq_ignore_ascii_case(text))
            .map(|at| at + 1)
    }

    fn index(&self, number: usize) -> Result<usize, Error> {
        number
            .checked_sub(1)
            .filter(|&at| at < self.items.len())
            .ok_or(Error::NoLesson(number))
    }

    fn sort(&mut self) {
        self.items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.confidence.cmp(&a.confidence))
                .then(b.seen.cmp(&a.seen))
        });
    }

    /// The lessons whose text holds `query`, ignoring case, with the numbers
    /// `list` shows them by.
    pub(crate) fn search(&self, query: &str) -> Vec<(usize, &Lesson)> {
        let query = query.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, lesson)| lesson.text.to_lowercase().contains(&query))
            .map(|(at, lesson)| (at + 1, lesson))
            .collect()
    }

    pub(crate) fn clear(&mut self) {
        self.items.clear();
    }

    /// The lessons a dispatch carries: pinned and confident ones that pass
    /// the safety check now, within the limits. A file written by hand or
    /// by an older OFA may hold text `add` would refuse.
    pub(crate) fn to_send(&self) -> Vec<String> {
        let mut budget = SENT_CHARS;
        self.items
            .iter()
            .filter(|lesson| lesson.pinned || lesson.confidence >= START)
            .filter(|lesson| safety::check(&lesson.text).is_ok())
            .take(SENT)
            .map_while(|lesson| {
                let used = lesson.text.chars().count();
                budget = budget.checked_sub(used)?;
                Some(lesson.text.clone())
            })
            .collect()
    }
}

fn path(repo: Uuid) -> Option<PathBuf> {
    crate::preferences::state_dir().map(|dir| {
        dir.join("lessons")
            .join(format!("{}.json", repo.hyphenated()))
    })
}

/// `repo`'s lessons; none when there is no file, refused when it cannot be
/// read or parsed, so a change never saves over lessons it could not see.
/// Blocking.
pub(crate) fn read(repo: Uuid) -> crate::Result<Lessons> {
    let Some(bytes) = path(repo)
        .map(|path| state_file::read(&path, FILE_LIMIT))
        .transpose()?
        .flatten()
    else {
        return Ok(Lessons::default());
    };
    Ok(serde_json::from_slice(&bytes)?)
}

/// `repo`'s lessons for reading only; none when the file cannot be read.
/// Blocking.
pub(crate) fn load(repo: Uuid) -> Lessons {
    read(repo).unwrap_or_default()
}

/// Blocking.
pub(crate) fn save(repo: Uuid, lessons: &Lessons) -> crate::Result<()> {
    let path = path(repo).ok_or(crate::Error::MissingStateRoot)?;
    state_file::write(&path, lessons)
}

/// Applies `change` to `repo`'s file as it is now, so a lesson recorded
/// since the Lessons tab read it is kept. Writes nothing when it fails.
/// Blocking.
pub(crate) fn update(repo: Uuid, change: &Change) -> crate::Result<Lessons> {
    let mut found = read(repo)?;
    change.apply(&mut found)?;
    save(repo, &found)?;
    Ok(found)
}
