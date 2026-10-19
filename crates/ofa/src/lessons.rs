//! What earlier agent runs learned about a repository, kept as short lessons
//! so the next dispatch can start with them instead of rediscovering them.
//! An agent records one with `ofa lessons add`; recording the same lesson
//! again raises its confidence. A dispatch carries only the confident ones,
//! few and short, fenced as untrusted data: any agent may write them.

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use crate::state_file;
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
    #[error("There is no lesson number {0}")]
    NoLesson(usize),
    // keep-sorted end
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lesson {
    pub(crate) confidence: u8,
    pub(crate) seen: u32,
    pub(crate) text: String,
}

/// A repository's lessons, most confident first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lessons {
    items: Vec<Lesson>,
}

impl Lessons {
    pub(crate) fn items(&self) -> &[Lesson] {
        &self.items
    }

    /// Records `text`, or raises the confidence of the same lesson. The
    /// least confident lesson goes when the list is full.
    pub(crate) fn add(&mut self, text: &str) -> Result<&Lesson, Error> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() || text.chars().count() > MAX_CHARS {
            return Err(Error::BadText);
        }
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
                    self.items.pop();
                }
                self.items.push(Lesson {
                    confidence: START,
                    seen: 1,
                    text: text.clone(),
                });
            }
        }
        self.items
            .sort_by(|a, b| b.confidence.cmp(&a.confidence).then(b.seen.cmp(&a.seen)));
        self.items.truncate(MAX_LESSONS);
        self.items
            .iter()
            .find(|lesson| lesson.text.eq_ignore_ascii_case(&text))
            .ok_or(Error::BadText)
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

    /// The lessons a dispatch carries: confident ones, within the limits.
    pub(crate) fn to_send(&self) -> Vec<String> {
        let mut budget = SENT_CHARS;
        self.items
            .iter()
            .filter(|lesson| lesson.confidence >= START)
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
