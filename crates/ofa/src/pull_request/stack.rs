// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-github/src/pull_request/stack.rs.
// Changes: one crate; read leniently, without titles; a schema check gates the stack fields;
// badge and dialog text.
//! A pull request's place in a GitHub stack, and in its base branch's merge
//! queue. GitHub merges a stack from the bottom up, so merging one layer also
//! merges every open layer under it: the [`Verdict`] is about those layers
//! together, and the lowest one that cannot merge is what blocks the rest.
//!
//! Read-only, and no remote text is kept: a layer is its number, position,
//! and what decides whether it can merge. Layers past [`LAYER_LIMIT`] are not
//! read. Each of these
//! fields is read leniently: one that is null or not the expected shape is
//! left out, never failing the pull request it belongs to.

use super::{MergeState, Outcome, PullRequest, ReviewDecision, State};
use crate::i18n::{tr, trf};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::Value;
use std::sync::atomic::{AtomicU8, Ordering};

/// The most layers a lookup reads of a stack. The query names the same
/// number; a test holds them together.
pub(crate) const LAYER_LIMIT: usize = 16;

const UNKNOWN: u8 = 0;
const ABSENT: u8 = 1;
const PRESENT: u8 = 2;
/// What GitHub's schema said about stacks, asked once per run.
static SCHEMA: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Whether lookups ask for stacks: only once GitHub accepted the stacked
/// fragment, since a query naming an unknown field fails as a whole.
pub(super) fn readable() -> bool {
    SCHEMA.load(Ordering::Relaxed) == PRESENT
}

/// Has GitHub check the stacked fragment against its schema, once, on the
/// lookup worker. The check reads no pull request (`first: 0`).
pub(super) fn probe(token: &secrecy::SecretString, cancelled: &impl Fn() -> bool) {
    if SCHEMA.load(Ordering::Relaxed) != UNKNOWN {
        return;
    }
    let result = crate::github::graphql(
        "pr_stack_schema",
        token,
        super::fetch::STACK_PROBE,
        serde_json::json!({}),
        super::fetch::TIMEOUT,
        cancelled,
        &mut None,
    );
    if let Some(found) = schema_answer(&result) {
        SCHEMA.store(if found { PRESENT } else { ABSENT }, Ordering::Relaxed);
    }
}

/// What a check's result says: accepted, so stacks exist; refused by GitHub,
/// so this schema lacks them; `None` when GitHub was not reached or did not
/// answer, so the next batch asks again.
pub(super) fn schema_answer(result: &crate::Result<Value>) -> Option<bool> {
    match result {
        Ok(_) => Some(true),
        Err(crate::Error::GitHubRejected(_) | crate::Error::GitHubQuery) => Some(false),
        Err(_) => None,
    }
}

/// A field that is absent, null, or not the expected shape reads as `None`.
pub(super) fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(Option::<Value>::deserialize(deserializer)?
        .and_then(|value| serde_json::from_value(value).ok()))
}

/// A flag that is absent, null, or not a boolean reads as false.
pub(super) fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?
        .and_then(|value| value.as_bool())
        .unwrap_or(false))
}

/// A pull request's entry in its base branch's merge queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct QueueEntry {
    /// Its place in the queue, from 1; 0 when GitHub did not say.
    #[serde(default, deserialize_with = "position")]
    pub position: u64,
}

fn position<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    Ok(Option::<Value>::deserialize(deserializer)?
        .and_then(|value| value.as_u64())
        .unwrap_or(0))
}

/// A GitHub stack, bottom layer first.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "RawStack")]
pub(crate) struct Stack {
    /// How many layers GitHub says the stack has, read or not.
    pub size: u64,
    /// The layers read, by ascending position, which starts at 1.
    pub layers: Vec<Layer>,
}

/// One pull request in a stack, with what decides whether it can merge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layer {
    pub position: u64,
    pub number: u64,
    pub state: State,
    pub is_draft: bool,
    pub merge: MergeState,
    pub review: ReviewDecision,
    /// GitHub's rollup of the head commit's checks; `None` when none ran.
    pub checks: Option<Outcome>,
}

/// Why a layer cannot merge, most fundamental first: [`Layer::blocker`]
/// reports the first that applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Blocker {
    Closed,
    Draft,
    Conflicts,
    ChecksFailed,
    ChangesRequested,
    ChecksRunning,
    ReviewRequired,
    Behind,
    /// Branch protection holds it for a reason GitHub does not say.
    Held,
    /// GitHub has not worked out whether it can merge yet.
    Undecided,
}

impl Blocker {
    /// What blocks it, as "blocked by ..." ends.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Closed => tr("being closed"),
            Self::Draft => tr("being a draft"),
            Self::Conflicts => tr("merge conflicts"),
            Self::ChecksFailed => tr("failed checks"),
            Self::ChangesRequested => tr("requested changes"),
            Self::ChecksRunning => tr("running checks"),
            Self::ReviewRequired => tr("required review"),
            Self::Behind => tr("being behind its base"),
            Self::Held => tr("branch protection"),
            Self::Undecided => tr("GitHub not having decided yet"),
        }
    }
}

/// What merging a stack at one layer would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// That layer and every one under it merged already.
    Merged,
    /// `count` open layers, up to and including that one, can merge.
    Ready { count: usize },
    /// The lowest layer read up to that one that cannot merge, and why.
    Blocked {
        position: u64,
        number: u64,
        blocker: Blocker,
    },
    /// No layer read blocks, but some layer up to that one was not read
    /// (past the read limit, or hidden from this reader), so whether it can
    /// merge, and what it would land, is not known.
    Unread,
}

impl Layer {
    /// Why this layer cannot merge, or `None` when it can or already did.
    /// Agrees with the badge color: an open layer is unblocked exactly when
    /// its own pull request would show green.
    pub(crate) fn blocker(&self) -> Option<Blocker> {
        match self.state {
            State::Merged => return None,
            State::Closed => return Some(Blocker::Closed),
            State::Unknown => return Some(Blocker::Undecided),
            State::Open if self.is_draft => return Some(Blocker::Draft),
            State::Open => {}
        }
        let failed = self.checks == Some(Outcome::Failed);
        let running = self.checks == Some(Outcome::Pending);
        Some(match self.merge {
            MergeState::Dirty => Blocker::Conflicts,
            _ if failed || (self.merge == MergeState::Unstable && !running) => {
                Blocker::ChecksFailed
            }
            _ if self.review == ReviewDecision::ChangesRequested => Blocker::ChangesRequested,
            _ if running => Blocker::ChecksRunning,
            _ if self.review == ReviewDecision::ReviewRequired => Blocker::ReviewRequired,
            MergeState::Clean => return None,
            MergeState::Behind => Blocker::Behind,
            MergeState::Blocked => Blocker::Held,
            _ => Blocker::Undecided,
        })
    }
}

impl Stack {
    /// The layers merging at `position` would land: the open ones at or
    /// below it, bottom first.
    pub(crate) fn landing(&self, position: u64) -> impl Iterator<Item = &Layer> {
        self.layers
            .iter()
            .filter(move |layer| layer.position <= position && layer.state != State::Merged)
    }

    /// What merging at `position` would do. Ready and merged need every
    /// layer up to it read: an unread one may be open, and blocked.
    pub(crate) fn verdict(&self, position: u64) -> Verdict {
        let mut count = 0;
        for layer in self.landing(position) {
            if let Some(blocker) = layer.blocker() {
                return Verdict::Blocked {
                    position: layer.position,
                    number: layer.number,
                    blocker,
                };
            }
            count += 1;
        }
        if !self.read_through(position) {
            return Verdict::Unread;
        }
        match count {
            0 => Verdict::Merged,
            count => Verdict::Ready { count },
        }
    }

    /// Whether every layer from the bottom up to `position` was read.
    pub(crate) fn read_through(&self, position: u64) -> bool {
        (1..=position).all(|wanted| self.layers.iter().any(|layer| layer.position == wanted))
    }
}

impl PullRequest {
    /// Its stack and its position there, when GitHub reported both and the
    /// position is within the stack.
    pub(crate) fn stack(&self) -> Option<(&Stack, u64)> {
        let stack = self.stack.as_ref()?;
        let position = self.stack_entry?.position;
        (1..=stack.size)
            .contains(&position)
            .then_some((stack, position))
    }

    /// Whether queueing may be offered as far as its stack goes: in no
    /// stack, or every layer up to it read.
    pub(crate) fn stack_known(&self) -> bool {
        self.stack()
            .is_none_or(|(stack, position)| stack.read_through(position))
    }

    /// The badge's note after the number: its merge queue place, else its
    /// layer of a stack, else nothing.
    pub(crate) fn badge_note(&self) -> Option<String> {
        if let Some(queue) = self.queue {
            return Some(match queue.position {
                0 => tr("queued").to_owned(),
                position => trf("queued {}", &[&position]),
            });
        }
        let (stack, position) = self.stack()?;
        Some(format!("{position}/{}", stack.size))
    }

    /// What the merge dialog says about the stack: how many open layers it
    /// read below this one, which may merge with it, and the lowest layer
    /// that blocks, if any. Worded as "may": this client has not seen GitHub
    /// land a stack, so it does not promise what a merge takes along. With a
    /// layer below unread, no count is given, since it would be short.
    pub(crate) fn stack_line(&self) -> Option<String> {
        let (stack, position) = self.stack()?;
        let below = stack
            .landing(position)
            .filter(|layer| layer.position < position)
            .count();
        let (below, blocked) = match stack.verdict(position) {
            Verdict::Blocked {
                position, blocker, ..
            } => (
                below,
                Some(trf(
                    "layer {} is blocked by {}",
                    &[&position, &blocker.label()],
                )),
            ),
            Verdict::Unread => (
                0,
                Some(tr("not every layer below could be read").to_owned()),
            ),
            Verdict::Merged | Verdict::Ready { .. } => (below, None),
        };
        let merges = match below {
            0 => None,
            1 => Some(
                tr("The stack has 1 open layer below this one, which may merge with it").to_owned(),
            ),
            below => Some(trf(
                "The stack has {} open layers below this one, which may merge with it",
                &[&below],
            )),
        };
        match (merges, blocked) {
            (Some(merges), Some(blocked)) => Some(format!("{merges}; {blocked}")),
            (merges, blocked) => merges.or(blocked),
        }
    }
}

/// `stackEntry`: where the pull request itself sits.
#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct Entry {
    pub(super) position: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStack {
    size: u64,
    entries: Nodes<RawEntry>,
}

#[derive(Deserialize)]
struct Nodes<T> {
    #[serde(default = "Vec::new")]
    nodes: Vec<Option<T>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
    position: u64,
    /// Null when the reader may not see that pull request.
    pull_request: Option<RawLayer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLayer {
    number: u64,
    state: State,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    merge_state_status: MergeState,
    #[serde(default)]
    review_decision: ReviewDecision,
    commits: Option<Nodes<RawCommit>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCommit {
    commit: RawRollupHolder,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRollupHolder {
    status_check_rollup: Option<RawRollup>,
}

#[derive(Deserialize)]
struct RawRollup {
    state: Option<String>,
}

impl From<RawStack> for Stack {
    fn from(raw: RawStack) -> Self {
        let mut layers: Vec<Layer> = raw
            .entries
            .nodes
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let pr = entry.pull_request?;
                let checks = pr
                    .commits
                    .into_iter()
                    .flat_map(|commits| commits.nodes)
                    .flatten()
                    .next()
                    .and_then(|commit| commit.commit.status_check_rollup)
                    .and_then(|rollup| rollup.state)
                    .map(|state| Outcome::from(Some(state)));
                Some(Layer {
                    position: entry.position,
                    number: pr.number,
                    state: pr.state,
                    is_draft: pr.is_draft,
                    merge: pr.merge_state_status,
                    review: pr.review_decision,
                    checks,
                })
            })
            .take(LAYER_LIMIT)
            .collect();
        layers.sort_by_key(|layer| layer.position);
        layers.dedup_by_key(|layer| layer.position);
        Self {
            size: raw.size,
            layers,
        }
    }
}
