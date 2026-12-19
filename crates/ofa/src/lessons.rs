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
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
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
/// write. Each field is read leniently, so one of the wrong shape, as a
/// hand edit or another version may leave, reads as its default rather than
/// making the file unreadable; fields this OFA does not know are kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lesson {
    #[serde(default = "start", deserialize_with = "confidence")]
    pub(crate) confidence: u8,
    #[serde(flatten)]
    extra: Map<String, Value>,
    #[serde(default)]
    pub(crate) kind: Kind,
    #[serde(default, deserialize_with = "flag")]
    pub(crate) pinned: bool,
    #[serde(default = "once", deserialize_with = "seen")]
    pub(crate) seen: u32,
    pub(crate) text: String,
}

/// A repository's lessons, pinned first, then most confident. A lesson that
/// cannot be read at all, such as one without text, is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lessons {
    #[serde(flatten)]
    extra: Map<String, Value>,
    #[serde(deserialize_with = "readable")]
    items: Vec<Lesson>,
}

fn start() -> u8 {
    START
}

fn once() -> u32 {
    1
}

fn confidence<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    Ok(Value::deserialize(deserializer)?
        .as_u64()
        .map_or(START, |n| {
            u8::try_from(n.min(u64::from(CEILING))).unwrap_or(CEILING)
        }))
}

fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(deserializer)?.as_bool().unwrap_or(false))
}

fn seen<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    Ok(Value::deserialize(deserializer)?
        .as_u64()
        .map_or(1, |n| u32::try_from(n).unwrap_or(u32::MAX)))
}

fn readable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Lesson>, D::Error> {
    Ok(Vec::<Value>::deserialize(deserializer)?
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect())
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
                    extra: Map::new(),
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
    path(repo).map_or_else(|| Ok(Lessons::default()), |path| read_at(&path))
}

fn read_at(path: &Path) -> crate::Result<Lessons> {
    let Some(bytes) = state_file::read(path, FILE_LIMIT)? else {
        return Ok(Lessons::default());
    };
    Ok(serde_json::from_slice(&bytes)?)
}

/// `repo`'s lessons for reading only; none when the file cannot be read.
/// Blocking.
pub(crate) fn load(repo: Uuid) -> Lessons {
    read(repo).unwrap_or_default()
}

/// Runs `change` on `repo`'s lessons as the file holds them now, then saves
/// them, holding the repository's lock throughout so agents and the Lessons
/// tab changing them at once do not drop each other's lessons. Writes
/// nothing when `change` fails. Blocking.
pub(crate) fn modify(
    repo: Uuid,
    change: impl FnOnce(&mut Lessons) -> crate::Result<()>,
) -> crate::Result<Lessons> {
    let path = path(repo).ok_or(crate::Error::MissingStateRoot)?;
    modify_at(&path, change)
}

fn modify_at(
    path: &Path,
    change: impl FnOnce(&mut Lessons) -> crate::Result<()>,
) -> crate::Result<Lessons> {
    let parent = path.parent().ok_or(crate::Error::MissingStateRoot)?;
    fs::create_dir_all(parent)?;
    // The lessons file is replaced by a rename, so the lock is a sibling
    // that stays put, never truncated: Windows refuses that while another
    // process holds the lock. It is released when `lock` drops.
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    let mut found = read_at(path)?;
    change(&mut found)?;
    state_file::write(path, &found)?;
    Ok(found)
}

/// Applies `change` to `repo`'s file as it is now, so a lesson recorded
/// since the Lessons tab read it is kept. Blocking.
pub(crate) fn update(repo: Uuid, change: &Change) -> crate::Result<Lessons> {
    modify(repo, |found| Ok(change.apply(found)?))
}
