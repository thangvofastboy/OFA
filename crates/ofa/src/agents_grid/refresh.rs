//! Reading the screens of the tiles on screen. One job a window: each pass
//! the UI thread picks the tiles that are due, a background thread reads
//! them one after another under one deadline, and the UI thread takes in
//! what is still current. It runs only while a grid is on screen and the
//! app is in front.
use super::{TileKey, layout::TILE_ROWS};
use crate::{
    HerdrWindow,
    agent_peek::{self, Due, Peek, Reason},
};
use gpui::{Context, SharedString, Task};
use herdr_client::protocol::AgentStatus;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};

/// How often the job looks for due tiles, before the power profile.
pub(super) const TICK: Duration = Duration::from_secs(3);
/// The most tiles one pass reads.
pub(super) const MAX_READS: usize = 16;
/// How long one pass may take in all; tiles left over wait for the next.
pub(super) const WITHIN: Duration = Duration::from_millis(2500);

/// The daemon a read is for: a reconnect or restart makes earlier reads
/// stale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fence {
    pub(crate) boot_id: String,
    pub(crate) generation: u64,
}

/// What a tile says about its agent, prepared each tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) host: Option<SharedString>,
    pub(crate) name: SharedString,
    pub(crate) place: SharedString,
    pub(crate) status: AgentStatus,
}

/// What a tile shows below its labels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Preview {
    /// Nothing read yet.
    #[default]
    Waiting,
    /// The last rows read, newest last.
    Rows { rev: u64, rows: Vec<SharedString> },
    /// This host cannot give previews; the tile shows its status only.
    Unavailable,
    /// Reading failed, before anything was read.
    Failed(Reason),
}

/// One tile's state.
#[derive(Debug)]
pub(crate) struct Tile {
    pub(crate) card: Card,
    due: Due,
    fence: Option<Fence>,
    pub(crate) preview: Preview,
    /// When the last read was asked for, whatever came of it.
    read_at: Option<Instant>,
    /// How the last read failed, so the tile waits behind the others.
    failing: Failing,
}

/// Whether a tile's last read failed, in the order passes take tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Failing {
    #[default]
    No,
    /// Its host had failed another read in the pass.
    Host,
    /// Its own read failed, so it may be the one that hangs.
    Own,
}

impl Tile {
    pub(crate) fn new(card: Card) -> Self {
        Self {
            card,
            due: Due::default(),
            fence: None,
            preview: Preview::Waiting,
            read_at: None,
            failing: Failing::No,
        }
    }
}

impl Tile {
    /// Notes a read that failed `how`, for `reason`. Rows read before stay;
    /// a tile with none says why. Whether it changed.
    fn failed(&mut self, reason: Reason, how: Failing) -> bool {
        self.failing = how;
        if !matches!(self.preview, Preview::Waiting | Preview::Failed(_))
            || self.preview == Preview::Failed(reason)
        {
            return false;
        }
        self.preview = Preview::Failed(reason);
        true
    }
}

/// How a tile on screen can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Through this API socket on this machine.
    Local(PathBuf),
    /// Not at all: another machine, or a socket with no known API beside it.
    None,
}

/// A tile on screen, as the UI thread sees it this pass.
#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub(crate) fence: Fence,
    pub(crate) key: TileKey,
    pub(crate) seq: u64,
    pub(crate) source: Source,
    pub(crate) status: AgentStatus,
}

/// A read the background thread makes.
#[derive(Clone, Debug)]
pub(crate) struct Ask {
    pub(crate) api: PathBuf,
    pub(crate) fence: Fence,
    pub(crate) key: TileKey,
    pub(crate) seq: u64,
    pub(crate) status: AgentStatus,
}

/// What one read came to.
#[derive(Debug)]
pub(crate) enum Outcome {
    Read(Peek),
    Failed(Reason),
    /// Not tried: its host failed another read in the pass, for `Reason`.
    HostDown(Reason),
    /// Not tried: the pass ran out of time.
    Skipped,
}

/// Picks the tiles to read among `candidates`, at most [`MAX_READS`], those
/// unread longest first. A tile of a daemon that restarted starts over; one
/// that cannot be read is marked so and never asked for. Whether a tile
/// changed.
pub(crate) fn plan(
    candidates: impl IntoIterator<Item = Candidate>,
    tiles: &mut HashMap<TileKey, Tile>,
    now: Instant,
) -> (Vec<Ask>, bool) {
    let mut changed = false;
    let mut due = Vec::new();
    let mut seen = HashSet::new();
    for candidate in candidates {
        if !seen.insert(candidate.key.clone()) {
            continue;
        }
        let Some(tile) = tiles.get_mut(&candidate.key) else {
            continue;
        };
        if tile.fence.as_ref() != Some(&candidate.fence) {
            tile.due = Due::default();
            tile.read_at = None;
            tile.failing = Failing::No;
            tile.fence = Some(candidate.fence.clone());
            if tile.preview != Preview::Waiting {
                tile.preview = Preview::Waiting;
                changed = true;
            }
        }
        let api = match candidate.source {
            Source::Local(api) => api,
            Source::None => {
                changed |= tile.preview != Preview::Unavailable;
                tile.preview = Preview::Unavailable;
                continue;
            }
        };
        let status = candidate.status;
        if tile.preview == Preview::Unavailable || !tile.due.is_due(status, candidate.seq, now) {
            continue;
        }
        due.push((
            (tile.failing, tile.read_at),
            Ask {
                api,
                fence: candidate.fence,
                key: candidate.key,
                seq: candidate.seq,
                status,
            },
        ));
    }
    // Failing tiles last, so a hung or broken one never holds up the rest;
    // then the longest unread. Stable: ties keep their order on screen.
    due.sort_by_key(|(order, _)| *order);
    let asks = due
        .into_iter()
        .take(MAX_READS)
        .map(|(_, ask)| ask)
        .collect();
    (asks, changed)
}

/// Reads `asks` one after another with `read`, which gets the pass's
/// deadline. A read that fails for its endpoint rather than its pane (no
/// answer, a garbled one, the deadline, no API socket) ends that endpoint's
/// reads for this pass. Blocking: off the UI thread.
pub(crate) fn run(
    asks: Vec<Ask>,
    deadline: Instant,
    mut read: impl FnMut(&Ask, Instant) -> agent_peek::Result<Peek>,
) -> Vec<(Ask, Outcome)> {
    let mut down: HashMap<String, Reason> = HashMap::new();
    asks.into_iter()
        .map(|ask| {
            if let Some(reason) = down.get(&ask.key.endpoint) {
                let reason = *reason;
                return (ask, Outcome::HostDown(reason));
            }
            if Instant::now() >= deadline {
                return (ask, Outcome::Skipped);
            }
            let outcome = match read(&ask, deadline) {
                Ok(peek) => Outcome::Read(peek),
                Err(error) => {
                    let reason = error.reason();
                    if reason == Reason::Unavailable || matches!(error, agent_peek::Error::NoSocket)
                    {
                        down.insert(ask.key.endpoint.clone(), reason);
                    }
                    Outcome::Failed(reason)
                }
            };
            (ask, outcome)
        })
        .collect()
}

/// Takes in `results`, asked for at `at`, for the tiles whose daemon is
/// still the one read: `current` names each endpoint's daemon now. Whether
/// a tile changed.
pub(crate) fn apply(
    tiles: &mut HashMap<TileKey, Tile>,
    results: Vec<(Ask, Outcome)>,
    current: impl Fn(&str) -> Option<Fence>,
    at: Instant,
) -> bool {
    let mut changed = false;
    for (ask, outcome) in results {
        let Some(tile) = tiles.get_mut(&ask.key) else {
            continue;
        };
        if current(&ask.key.endpoint).as_ref() != Some(&ask.fence)
            || tile.fence.as_ref() != Some(&ask.fence)
        {
            continue;
        }
        // Asked for, whatever came of it: the tile waits behind those not
        // asked for since. Only a read that worked moves its turn (`due`).
        tile.read_at = Some(at);
        match outcome {
            Outcome::Read(peek) => {
                tile.due.read(ask.status, ask.seq, at);
                tile.failing = Failing::No;
                if !matches!(&tile.preview, Preview::Rows { rev, .. } if *rev == peek.rev) {
                    tile.preview = rows(peek);
                    changed = true;
                }
            }
            Outcome::Failed(Reason::Unsupported) | Outcome::HostDown(Reason::Unsupported) => {
                changed |= tile.preview != Preview::Unavailable;
                tile.preview = Preview::Unavailable;
            }
            // Tried again on a later pass, behind the tiles that did not
            // fail.
            Outcome::Failed(reason) => changed |= tile.failed(reason, Failing::Own),
            Outcome::HostDown(reason) => changed |= tile.failed(reason, Failing::Host),
            Outcome::Skipped => {}
        }
    }
    changed
}

/// The last rows a tile has room for, ready to draw.
fn rows(peek: Peek) -> Preview {
    let skip = peek.rows.len().saturating_sub(TILE_ROWS);
    Preview::Rows {
        rev: peek.rev,
        rows: peek.rows.into_iter().skip(skip).map(Into::into).collect(),
    }
}

/// One pass's reads. Not through a shared cache: the read once an agent
/// stops must see what it drew last, never rows another reader kept.
pub(crate) struct Batch {
    asks: Vec<Ask>,
    at: Instant,
}

impl Batch {
    fn run(self) -> (Vec<(Ask, Outcome)>, Instant) {
        let Self { asks, at } = self;
        let results = run(asks, at + WITHIN, |ask, deadline| {
            agent_peek::read(&ask.api, &ask.key.pane, deadline)
        });
        (results, at)
    }
}

impl HerdrWindow {
    /// Keeps the refresh job running exactly while `wanted`.
    pub(super) fn sync_grid_job(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if !wanted {
            self.agents_grid.job = None;
        } else if self.agents_grid.job.is_none() {
            self.agents_grid.job = Some(self.grid_refresh_task(cx));
        }
    }

    /// Whether the refresh job runs.
    #[cfg(test)]
    pub(crate) fn grid_job_running(&self) -> bool {
        self.agents_grid.job.is_some()
    }

    /// The reads due now, if any. Nothing while the app is behind others.
    pub(super) fn grid_batch(&mut self, foreground: bool, cx: &mut Context<Self>) -> Option<Batch> {
        if !foreground {
            return None;
        }
        let now = Instant::now();
        let candidates = self.grid_candidates(cx);
        let (asks, changed) = plan(candidates, &mut self.agents_grid.tiles, now);
        if changed {
            cx.notify();
        }
        (!asks.is_empty()).then_some(Batch { asks, at: now })
    }

    fn apply_grid_results(
        &mut self,
        results: Vec<(Ask, Outcome)>,
        at: Instant,
        cx: &mut Context<Self>,
    ) {
        let fences: HashMap<String, Fence> = self
            .endpoints
            .iter()
            .filter_map(|endpoint| Some((endpoint.id.clone(), self.grid_fence(&endpoint.id)?)))
            .collect();
        if apply(
            &mut self.agents_grid.tiles,
            results,
            |endpoint| fences.get(endpoint).cloned(),
            at,
        ) {
            cx.notify();
        }
    }

    /// Every [`TICK`], power-scaled, reads what is due. Dropped with the
    /// grid's job.
    fn grid_refresh_task(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let timer = cx.background_executor().clone();
        let reader = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                let batch = this.update(cx, |this, cx| {
                    this.grid_batch(crate::power::foreground(), cx)
                });
                let Ok(batch) = batch else { break };
                if let Some(batch) = batch {
                    let (results, at) = reader.spawn(async move { batch.run() }).await;
                    if this
                        .update(cx, |this, cx| this.apply_grid_results(results, at, cx))
                        .is_err()
                    {
                        break;
                    }
                }
                timer.timer(crate::power::scale(TICK)).await;
            }
        })
    }
}
