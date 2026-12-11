//! What earlier agent runs learned about a repository, kept as short lessons
//! so the next dispatch can start with them instead of rediscovering them.
//! An agent records one with `ofa lessons add`; recording the same lesson
//! again raises its confidence. A dispatch carries only the confident ones,
//! few and short, fenced as untrusted data: any agent may write them.

#[cfg(test)]
pub(crate) mod safety;
#[cfg(not(test))]
mod safety;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use crate::{i18n::trk, state_file};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, path::PathBuf};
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
    #[error("All {MAX_LESSONS} lessons are pinned; unpin one first")]
    Full,
    #[error("Unknown lesson kind {0:?}")]
    InvalidKind(String),
    #[error("There is no lesson number {0}")]
    NoLesson(usize),
    #[error("No lesson matches the edited entry anymore")]
    StaleEntry,
    #[error(transparent)]
    Unsafe(#[from] safety::Unsafe),
    // keep-sorted end
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    #[default]
    Fact,
    Gotcha,
    Command,
    Decision,
    Preference,
    Handoff,
}

impl Kind {
    pub(crate) const ALL: [Self; 6] = [
        Self::Fact,
        Self::Gotcha,
        Self::Command,
        Self::Decision,
        Self::Preference,
        Self::Handoff,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Gotcha => "gotcha",
            Self::Command => "command",
            Self::Decision => "decision",
            Self::Preference => "preference",
            Self::Handoff => "handoff",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Fact => trk("Fact"),
            Self::Gotcha => trk("Gotcha"),
            Self::Command => trk("Command"),
            Self::Decision => trk("Decision"),
            Self::Preference => trk("Preference"),
            Self::Handoff => trk("Handoff"),
        }
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, Error> {
        let normalized = raw.trim().to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == normalized)
            .ok_or_else(|| Error::InvalidKind(raw.to_owned()))
    }

    pub(crate) fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }
}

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

/// A repository's lessons, pinned first, then most confident first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lessons {
    items: Vec<Lesson>,
}

fn normalize_text(text: &str) -> Result<String, Error> {
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() || cleaned.chars().count() > MAX_CHARS {
        return Err(Error::BadText);
    }
    safety::check(&cleaned)?;
    Ok(cleaned)
}

fn cmp_lessons(a: &Lesson, b: &Lesson) -> Ordering {
    b.pinned
        .cmp(&a.pinned)
        .then(b.confidence.cmp(&a.confidence))
        .then(b.seen.cmp(&a.seen))
}

impl Lessons {
    pub(crate) fn items(&self) -> &[Lesson] {
        &self.items
    }

    /// Records `text` as a [`Kind::Fact`], or raises the confidence of the
    /// same lesson. The least confident unpinned lesson goes when full.
    #[cfg(test)]
    pub(crate) fn add(&mut self, text: &str) -> Result<&Lesson, Error> {
        self.add_with_kind(text, Kind::Fact)
    }

    /// Records `text` with `kind`, or raises the confidence of the same lesson.
    pub(crate) fn add_with_kind(&mut self, text: &str, kind: Kind) -> Result<&Lesson, Error> {
        let text = normalize_text(text)?;
        match self
            .items
            .iter_mut()
            .find(|lesson| lesson.text.eq_ignore_ascii_case(&text))
        {
            Some(lesson) => {
                lesson.confidence = lesson.confidence.saturating_add(STEP).min(CEILING);
                lesson.seen += 1;
                if kind != Kind::Fact {
                    lesson.kind = kind;
                }
            }
            None => {
                if self.items.len() >= MAX_LESSONS {
                    let Some(victim) = self.items.iter().rposition(|lesson| !lesson.pinned) else {
                        return Err(Error::Full);
                    };
                    self.items.remove(victim);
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
        self.items.sort_by(cmp_lessons);
        self.items.truncate(MAX_LESSONS);
        self.items
            .iter()
            .find(|lesson| lesson.text.eq_ignore_ascii_case(&text))
            .ok_or(Error::BadText)
    }

    /// Updates lesson `number` (counting from 1) with validated `text` and optional `kind`.
    pub(crate) fn edit(
        &mut self,
        number: usize,
        text: &str,
        kind: Option<Kind>,
    ) -> Result<&Lesson, Error> {
        if number == 0 || number > self.items.len() {
            return Err(Error::NoLesson(number));
        }
        let cleaned = normalize_text(text)?;
        let lesson = &mut self.items[number - 1];
        lesson.text = cleaned;
        if let Some(kind) = kind {
            lesson.kind = kind;
        }
        Ok(&self.items[number - 1])
    }

    /// Panel-only edit matched by `original` text for safe read-modify-write saves.
    pub(crate) fn edit_by_text(
        &mut self,
        original: &str,
        text: &str,
        kind: Option<Kind>,
    ) -> Result<(), Error> {
        let cleaned = normalize_text(text)?;
        let Some(lesson) = self.items.iter_mut().find(|l| l.text == original) else {
            return Err(Error::StaleEntry);
        };
        lesson.text = cleaned;
        if let Some(kind) = kind {
            lesson.kind = kind;
        }
        Ok(())
    }

    /// Panel-only pin toggle matched by `original` text for read-modify-write saves.
    pub(crate) fn set_pin_by_text(&mut self, original: &str, pinned: bool) -> bool {
        let Some(lesson) = self.items.iter_mut().find(|l| l.text == original) else {
            return false;
        };
        lesson.pinned = pinned;
        self.items.sort_by(cmp_lessons);
        true
    }

    /// Panel-only delete matched by `original` text for read-modify-write saves.
    pub(crate) fn forget_by_text(&mut self, original: &str) -> bool {
        let Some(at) = self.items.iter().position(|l| l.text == original) else {
            return false;
        };
        self.items.remove(at);
        true
    }

    /// Drops lesson `number`, counting from 1 as `list` shows them.
    pub(crate) fn forget(&mut self, number: usize) -> Result<Lesson, Error> {
        if number == 0 || number > self.items.len() {
            return Err(Error::NoLesson(number));
        }
        Ok(self.items.remove(number - 1))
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

    /// The lessons a dispatch carries: pinned first, then confident ones,
    /// re-checking safety and keeping within the item and character budgets.
    pub(crate) fn to_send(&self) -> Vec<String> {
        let mut budget = SENT_CHARS;
        let mut ordered: Vec<&Lesson> = self.items.iter().collect();
        ordered.sort_by(|a, b| cmp_lessons(a, b));
        ordered
            .into_iter()
            .filter(|lesson| {
                (lesson.pinned || lesson.confidence >= START) && safety::check(&lesson.text).is_ok()
            })
            .take(SENT)
            .map_while(|lesson| {
                let line = if lesson.kind == Kind::Fact {
                    lesson.text.clone()
                } else {
                    format!("[{}] {}", lesson.kind.as_str(), lesson.text)
                };
                let used = line.chars().count();
                budget = budget.checked_sub(used)?;
                Some(line)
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

/// `repo`'s lessons; none when there is no file or it cannot be read.
/// Blocking.
pub(crate) fn load(repo: Uuid) -> Lessons {
    path(repo)
        .and_then(|path| state_file::read(&path, FILE_LIMIT).ok().flatten())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Blocking.
pub(crate) fn save(repo: Uuid, lessons: &Lessons) -> crate::Result<()> {
    let path = path(repo).ok_or(crate::Error::MissingStateRoot)?;
    state_file::write(&path, lessons)
}
