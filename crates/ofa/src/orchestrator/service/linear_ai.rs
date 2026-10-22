//! Asking about a Linear issue from the orchestrator's worker: a search of its
//! team, and Claude's answers about it. Each runs on a thread of its own so
//! syncing is never held up, and sends its answer back as a command so the
//! snapshot is changed only by the worker. One such question runs at a time.

use super::{Command, Worker};
use crate::orchestrator::{Error, Item, Result, SourceKey, linear};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// What the user asks Claude about a Linear issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinearAsk {
    /// Which other issues of the team look related or duplicate.
    Related,
    /// A short summary.
    Brief,
    /// A triage: priority, effort, steps, and risks.
    Analyze,
    /// A comment to read, change, and post.
    DraftComment,
}

/// What Claude answered.
#[derive(Clone, Debug)]
pub(crate) enum LinearReply {
    /// What a search of the team found.
    Found(Vec<Item>),
    Related(Vec<Item>),
    Brief(String),
    Analysis(String),
    /// A comment to start from; it is posted only if the user sends it.
    CommentDraft(String),
    /// A new issue drafted from the user's request; it is created only if the
    /// user sends the form.
    IssueDraft(linear::IssueDraft),
}

/// The `item` of a draft answer. Canonical issue keys always name a provider,
/// so this never matches one, and an empty `item` stays a search's.
pub(crate) const DRAFT_ITEM: &str = "#draft";

/// The newest answer about a Linear issue. `seq` is the number the view gave
/// the request, so an old answer is never taken for the awaited one.
#[derive(Clone, Debug)]
pub(crate) struct LinearAnswer {
    pub(crate) seq: u64,
    /// The canonical key of the issue asked about; empty for a search.
    pub(crate) item: String,
    pub(crate) result: Arc<Result<LinearReply>>,
}

/// Clears the busy flag when a Claude question ends, whichever way it ends.
struct Idle(Arc<AtomicBool>);

impl Drop for Idle {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The words of `title` worth searching a team for, longest first: related
/// issues share them, while the whole title only finds itself.
pub(crate) fn keywords(title: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 4)
    {
        let word = word.to_lowercase();
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
    words.truncate(3);
    words
}

/// Asks Claude `ask` about `focus`. Runs on its own thread.
fn linear_ai(ask: LinearAsk, focus: &Item) -> Result<LinearReply> {
    if !linear::available() {
        return Err(linear::AiError::Unavailable.into());
    }
    let consent = linear::Consent::session();
    match ask {
        LinearAsk::Brief => Ok(LinearReply::Brief(linear::brief(&consent, focus)?)),
        LinearAsk::Analyze => Ok(LinearReply::Analysis(linear::analyze(&consent, focus)?)),
        LinearAsk::DraftComment => Ok(LinearReply::CommentDraft(linear::draft_comment(
            &consent, focus,
        )?)),
        LinearAsk::Related => {
            let key = linear::current_key(|| crate::linear_key::load().ok().flatten())
                .ok_or(linear::Error::MissingKey)?;
            let mut candidates: Vec<Item> = Vec::new();
            for word in keywords(&focus.title) {
                for item in linear::search(&key, &focus.key.source, &word, true)? {
                    let known = candidates.iter().any(|seen| seen.key == item.key);
                    if item.key != focus.key && !known {
                        candidates.push(item);
                    }
                }
            }
            let named = linear::related(&consent, &candidates, focus)?;
            let found = named
                .iter()
                .filter_map(|name| candidates.iter().find(|item| &item.identifier == name))
                .cloned()
                .collect();
            Ok(LinearReply::Related(found))
        }
    }
}

impl Worker {
    /// Starts Claude on `item` on its own thread, which sends the answer back
    /// as a command so the snapshot is changed only here.
    pub(super) fn start_linear_ai(&mut self, seq: u64, ask: LinearAsk, item: Item) {
        // One question at a time: each is a `claude` process and several
        // searches, and clicks must not pile them up.
        if self.linear_ai_busy.swap(true, Ordering::AcqRel) {
            self.snapshot.linear_ai = Some(LinearAnswer {
                seq,
                item: item.key.canonical(),
                result: Arc::new(Err(Error::Busy)),
            });
            self.publish();
            return;
        }
        let idle = Idle(self.linear_ai_busy.clone());
        let commands = self.commands.clone();
        let spawned = std::thread::Builder::new()
            .name("herdr-linear-ai".into())
            .spawn(move || {
                let _idle = idle;
                let answer = LinearAnswer {
                    seq,
                    item: item.key.canonical(),
                    result: Arc::new(linear_ai(ask, &item)),
                };
                // The worker may have stopped; then nobody waits for it.
                let _ = commands.send(Command::LinearAnswer(answer));
            });
        if let Err(error) = spawned {
            // The closure, and the flag it held, are gone with the failure.
            self.linear_ai_busy.store(false, Ordering::Release);
            self.notice(Err(Arc::new(Error::Worker(error))));
        }
    }

    /// Starts a draft of a new issue on its own thread, one question at a time.
    pub(super) fn start_linear_draft(&mut self, seq: u64, team: String, request: String) {
        if self.linear_ai_busy.swap(true, Ordering::AcqRel) {
            self.snapshot.linear_ai = Some(LinearAnswer {
                seq,
                item: DRAFT_ITEM.to_owned(),
                result: Arc::new(Err(Error::Busy)),
            });
            self.publish();
            return;
        }
        let idle = Idle(self.linear_ai_busy.clone());
        let commands = self.commands.clone();
        let spawned = std::thread::Builder::new()
            .name("herdr-linear-draft".into())
            .spawn(move || {
                let _idle = idle;
                let consent = linear::Consent::session();
                let result = linear::draft_issue(&consent, &team, &request)
                    .map(LinearReply::IssueDraft)
                    .map_err(Error::from);
                let answer = LinearAnswer {
                    seq,
                    item: DRAFT_ITEM.to_owned(),
                    result: Arc::new(result),
                };
                let _ = commands.send(Command::LinearAnswer(answer));
            });
        if let Err(error) = spawned {
            self.linear_ai_busy.store(false, Ordering::Release);
            self.notice(Err(Arc::new(Error::Worker(error))));
        }
    }

    /// Starts a Linear search on its own thread, one Linear question at a
    /// time like the Claude ones.
    pub(super) fn start_linear_search(&mut self, seq: u64, source: SourceKey, text: String) {
        if self.linear_ai_busy.swap(true, Ordering::AcqRel) {
            self.snapshot.linear_ai = Some(LinearAnswer {
                seq,
                item: String::new(),
                result: Arc::new(Err(Error::Busy)),
            });
            self.publish();
            return;
        }
        let idle = Idle(self.linear_ai_busy.clone());
        let commands = self.commands.clone();
        let spawned = std::thread::Builder::new()
            .name("herdr-linear-search".into())
            .spawn(move || {
                let _idle = idle;
                let result = linear::current_key(|| crate::linear_key::load().ok().flatten())
                    .ok_or(Error::from(linear::Error::MissingKey))
                    .and_then(|key| Ok(linear::search(&key, &source, &text, true)?))
                    .map(LinearReply::Found);
                let answer = LinearAnswer {
                    seq,
                    item: String::new(),
                    result: Arc::new(result),
                };
                let _ = commands.send(Command::LinearAnswer(answer));
            });
        if let Err(error) = spawned {
            self.linear_ai_busy.store(false, Ordering::Release);
            self.notice(Err(Arc::new(Error::Worker(error))));
        }
    }
}
