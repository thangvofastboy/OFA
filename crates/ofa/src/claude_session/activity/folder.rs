//! One job per sub-agent of the session's `subagents/` folder, so one
//! spawned before the transcript's tail still lists, and the stamp that
//! says whether any of those files changed.
//!
//! Checked on this machine (Claude Code 2.1.x, 2026-12-23, 1,894 files):
//! - Each `agent-<id>.jsonl` has an `agent-<id>.meta.json`, `<id>` being
//!   the `toolUseResult.agentId` of the session's transcript. The meta
//!   names it (`description`, `name`, `agentType`). A teammate's has
//!   `taskKind: "in_process_teammate"`; another's has `toolUseId` and,
//!   since 2.1.303, `finished: true` once it ended.
//! - A teammate's own transcript ends on an `assistant` line whose
//!   `stop_reason` is `end_turn` or `stop_sequence` while it idles, or on
//!   an approved `shutdown_response` it sent; anything else means it works.
//!   Another sub-agent's ends on a tool result either way, so only
//!   `finished` and the files' age tell.
//! - No busy sub-agent was silent for 30 min (the longest was 18 min).
use super::{
    Job, Kind, MAX_ITEMS, MAX_SUB_AGENT_ENTRIES, MAX_TEXT, Parser, State, clean, is_own_dir,
};
use crate::claude_session::locate;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// Folder pairs read, newest first, besides the ones the session's
/// transcript says still run.
pub(crate) const MAX_JOB_FILES: usize = 16;
/// How long a sub-agent that seems busy may write nothing before it counts
/// as stopped, in seconds.
pub(crate) const STALE: i64 = 30 * 60;
/// How long an unchanged stamp spares a read; past it, staleness moves on.
const FORCE: Duration = Duration::from_secs(60);
const META_HEAD: u64 = 16 * 1024;
const START_HEAD: u64 = 16 * 1024;
/// A teammate's transcript end read first, then, without a conversational
/// line in it, the longer one.
const TEAMMATE_TAILS: [u64; 2] = [64 * 1024, 256 * 1024];

/// What a regular file of the folder measured.
struct Stat {
    len: u64,
    modified: Option<SystemTime>,
    path: PathBuf,
}

#[derive(Default)]
struct Pair {
    jsonl: Option<Stat>,
    meta: Option<Stat>,
}

/// The folder's `agent-*.jsonl` and `agent-*.meta.json` entries that are
/// regular files, links not followed, by sub-agent id. Nothing is opened,
/// so a FIFO cannot block.
fn sweep(transcript: &Path) -> HashMap<String, Pair> {
    let mut pairs: HashMap<String, Pair> = HashMap::new();
    let session = transcript.with_extension("");
    let folder = session.join("subagents");
    if !is_own_dir(&session) || !is_own_dir(&folder) {
        return pairs;
    }
    let Ok(entries) = fs::read_dir(&folder) else {
        return pairs;
    };
    for entry in entries.flatten().take(MAX_SUB_AGENT_ENTRIES) {
        let name = entry.file_name();
        let Some(rest) = name.to_str().and_then(|name| name.strip_prefix("agent-")) else {
            continue;
        };
        let (id, meta) = match (rest.strip_suffix(".meta.json"), rest.strip_suffix(".jsonl")) {
            (Some(id), _) => (id, true),
            (None, Some(id)) => (id, false),
            (None, None) => continue,
        };
        if id.is_empty() || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let Ok(info) = entry.metadata() else {
            continue;
        };
        let stat = Stat {
            len: info.len(),
            modified: info.modified().ok(),
            path: entry.path(),
        };
        let pair = pairs.entry(id.to_owned()).or_default();
        if meta {
            pair.meta = Some(stat);
        } else {
            pair.jsonl = Some(stat);
        }
    }
    pairs
}

fn unix(time: Option<SystemTime>) -> Option<i64> {
    let since = time?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// Whether anything a read looks at changed: the transcript, or any
/// sub-agent file of its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    files: usize,
    main_len: u64,
    main_mtime: Option<SystemTime>,
    newest: Option<SystemTime>,
    total_len: u64,
}

/// `transcript`'s stamp; `None` when it cannot be looked at. Blocking.
// shortcut: whole-session stamp; any change re-reads every picked tail.
// Upgrade to a per-file (mtime, len) cache if busy teams show up in profiles.
pub(crate) fn stamp(transcript: &Path) -> Option<Stamp> {
    let main = fs::metadata(transcript).ok()?;
    let stats = sweep(transcript);
    let stats = stats
        .values()
        .flat_map(|pair| [&pair.jsonl, &pair.meta])
        .flatten();
    let mut stamp = Stamp {
        files: 0,
        main_len: main.len(),
        main_mtime: main.modified().ok(),
        newest: None,
        total_len: 0,
    };
    for stat in stats {
        stamp.files += 1;
        stamp.total_len = stamp.total_len.wrapping_add(stat.len);
        stamp.newest = stamp.newest.max(stat.modified);
    }
    Some(stamp)
}

/// Whether the read held for `held`'s transcript, at its stamp and parse
/// time, still stands for `transcript` at `stamp` and `now`.
pub(crate) fn unchanged(
    held: Option<(&Path, Stamp, Instant)>,
    transcript: &Path,
    stamp: Stamp,
    now: Instant,
) -> bool {
    held.is_some_and(|(path, held, parsed)| {
        path == transcript && held == stamp && now.saturating_duration_since(parsed) < FORCE
    })
}

/// The fields of a meta file this reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    agent_type: Option<String>,
    description: Option<String>,
    finished: Option<bool>,
    name: Option<String>,
    task_kind: Option<String>,
    tool_use_id: Option<String>,
}

/// A line of a teammate's own transcript, as far as its state needs.
#[derive(Deserialize)]
struct OwnLine {
    message: Option<OwnBody>,
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct OwnBody {
    content: Option<Value>,
    stop_reason: Option<String>,
}

impl OwnLine {
    /// Whether this conversational line says the teammate is idle or gone.
    fn rests(&self) -> bool {
        let Some(body) = self
            .message
            .as_ref()
            .filter(|_| self.kind.as_deref() == Some("assistant"))
        else {
            return false;
        };
        if matches!(
            body.stop_reason.as_deref(),
            Some("end_turn" | "stop_sequence")
        ) {
            return true;
        }
        let last_use = body
            .content
            .as_ref()
            .and_then(Value::as_array)
            .and_then(|blocks| {
                blocks
                    .iter()
                    .rev()
                    .find(|block| block["type"] == "tool_use")
            });
        last_use.is_some_and(|block| {
            let message = &block["input"]["message"];
            block["name"] == "SendMessage"
                && message["type"] == "shutdown_response"
                && message["approve"] == true
        })
    }
}

/// What a teammate's transcript end says.
#[derive(Default)]
struct Own {
    /// `Some` with that line's time when its last conversational line says
    /// it rests; `None` when it works or no such line was found.
    idle_at: Option<Option<i64>>,
    /// The newest time of any line.
    last: Option<i64>,
    /// Whether a conversational line was found.
    spoke: bool,
}

fn own(bytes: &[u8]) -> Own {
    let mut own = Own::default();
    for line in bytes.split(|b| *b == b'\n').rev() {
        let Ok(line) = serde_json::from_slice::<OwnLine>(line) else {
            continue;
        };
        let at = line.timestamp.as_deref().and_then(super::seconds);
        own.last = own.last.or(at);
        if !own.spoke && matches!(line.kind.as_deref(), Some("assistant" | "user")) {
            own.spoke = true;
            own.idle_at = line.rests().then_some(at);
        }
        if own.spoke && own.last.is_some() {
            break;
        }
    }
    own
}

/// One sub-agent as its folder pair tells it.
struct FolderJob {
    agent_id: String,
    finished: bool,
    idle_at: Option<Option<i64>>,
    jsonl: PathBuf,
    label: String,
    meta_mtime: Option<i64>,
    teammate: bool,
    tool_use_id: Option<String>,
    /// When it last wrote, in Unix seconds.
    touched: Option<i64>,
}

impl FolderJob {
    /// `None` without a meta that reads and parses.
    fn read(agent_id: String, jsonl: &Stat, meta: &Stat) -> Option<Self> {
        let bytes = locate::head(&meta.path, META_HEAD).ok()?;
        let parsed: Meta = serde_json::from_slice(&bytes).ok()?;
        let label = [&parsed.description, &parsed.name, &parsed.agent_type]
            .into_iter()
            .flatten()
            .map(|text| clean(text, MAX_TEXT))
            .find(|text| !text.is_empty())
            .unwrap_or_default();
        let teammate = parsed.task_kind.as_deref() == Some("in_process_teammate");
        let meta_mtime = unix(meta.modified);
        let (idle_at, touched) = if teammate {
            let mut found = Own::default();
            for limit in TEAMMATE_TAILS {
                found = own(&locate::tail(&jsonl.path, limit).unwrap_or_default());
                if found.spoke {
                    break;
                }
            }
            // The file's time says when it was touched, which a copy also
            // does; the lines say when it last wrote.
            (found.idle_at, found.last.max(meta_mtime))
        } else {
            (None, unix(jsonl.modified).max(meta_mtime))
        };
        Some(Self {
            agent_id,
            finished: parsed.finished == Some(true),
            idle_at,
            jsonl: jsonl.path.clone(),
            label,
            meta_mtime,
            teammate,
            tool_use_id: parsed.tool_use_id,
            touched,
        })
    }

    /// The first line time in its transcript, read raw, so a key within the
    /// bound is found even when the bound cuts its line. Claude Code writes
    /// `timestamp` after `message`, so a first line longer than the bound
    /// gives none. Escaped prompt text cannot hold the unescaped key.
    fn started(&self) -> Option<i64> {
        let mut bytes = Vec::new();
        locate::open(&self.jsonl)
            .ok()?
            .take(START_HEAD)
            .read_to_end(&mut bytes)
            .ok()?;
        const KEY: &[u8] = b"\"timestamp\":\"";
        let from = bytes.windows(KEY.len()).position(|w| w == KEY)? + KEY.len();
        let len = bytes[from..].iter().position(|b| *b == b'"')?;
        super::seconds(std::str::from_utf8(&bytes[from..from + len]).ok()?)
    }

    /// Its state and end at `now`, given the session transcript's view.
    fn state(&self, parsed: Option<&Job>, now: i64) -> (State, Option<i64>) {
        // A time ahead of the clock counts within STALE of it, so a skewed
        // clock cannot keep a sub-agent running for ever.
        let fresh = self
            .touched
            .is_some_and(|at| now.saturating_sub(at).saturating_abs() < STALE);
        // Far ahead: no end, so the row hides rather than stays listed.
        let stale = (State::Stopped, self.touched.filter(|at| *at <= now));
        if self.teammate {
            return match self.idle_at {
                Some(at) => (State::Done, at),
                None if fresh => (State::Running, None),
                None => stale,
            };
        }
        match parsed.map(|job| (job.state, job.ended)) {
            Some(kept @ (State::Failed | State::Stopped, _)) => kept,
            Some((_, ended)) if self.finished => (State::Done, ended.or(self.meta_mtime)),
            None if self.finished => (State::Done, self.meta_mtime),
            Some(kept @ (State::Done, _)) => kept,
            _ if fresh => (State::Running, None),
            _ => stale,
        }
    }
}

impl Parser {
    /// The sub-agent job the session's transcript knows by `id`.
    fn sub_agent(&self, id: &str) -> Option<usize> {
        match self.jobs.get(id) {
            Some(&(Kind::SubAgent, index)) => Some(index),
            _ => None,
        }
    }

    /// Takes in the folder's sub-agents at `now`, in Unix seconds: the
    /// [`MAX_JOB_FILES`] newest pairs and each the transcript says runs,
    /// each updating the job the transcript has for it or added.
    // shortcut: a running foreground `Agent` is known here by its call's id
    // only (its agent id comes with its result), so it is kept only while
    // among the newest. Upgrade: index metas by `toolUseId` if that shows up.
    pub(super) fn adopt(&mut self, transcript: &Path, now: i64) {
        let mut pairs: Vec<(String, Stat, Stat)> = sweep(transcript)
            .into_iter()
            .filter_map(|(id, pair)| Some((id, pair.jsonl?, pair.meta?)))
            .collect();
        // Newest first; the id settles a tie, whatever order the folder had.
        pairs.sort_by(|(a, a_jsonl, _), (b, b_jsonl, _)| {
            b_jsonl
                .modified
                .cmp(&a_jsonl.modified)
                .then_with(|| a.cmp(b))
        });
        let older = pairs.split_off(pairs.len().min(MAX_JOB_FILES));
        let running = older.into_iter().filter(|(id, ..)| {
            self.sub_agent(id)
                .is_some_and(|index| self.activity.sub_agents[index].state == State::Running)
        });
        let found: Vec<FolderJob> = pairs
            .into_iter()
            .chain(running.take(MAX_ITEMS))
            .filter_map(|(id, jsonl, meta)| FolderJob::read(id, &jsonl, &meta))
            .collect();
        for job in found {
            let index = self
                .sub_agent(&job.agent_id)
                .or_else(|| job.tool_use_id.as_deref().and_then(|id| self.sub_agent(id)));
            let parsed = index.and_then(|index| self.activity.sub_agents.get(index));
            let (state, ended) = job.state(parsed, now);
            let started = match parsed.and_then(|job| job.started) {
                Some(at) => Some(at),
                None => job.started(),
            };
            match index.and_then(|index| self.activity.sub_agents.get_mut(index)) {
                Some(held) => {
                    held.state = state;
                    held.ended = ended;
                    held.started = started;
                }
                None => {
                    self.activity.sub_agents.push(Job {
                        ended,
                        label: job.label,
                        started,
                        state,
                    });
                    let index = self.activity.sub_agents.len() - 1;
                    self.jobs.insert(job.agent_id, (Kind::SubAgent, index));
                }
            }
        }
    }
}
