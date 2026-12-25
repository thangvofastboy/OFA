//! Claude Code agents' sub-agents, for the rows under their sidebar rows:
//! which agents, when to read each (off the UI thread, one pass at a time,
//! each read bounded as one Claude drawer refresh), and which answer to
//! keep.
//!
//! Only the selected host's agents, and only on this machine, where their
//! transcripts are: the focused one, or every one while
//! `show_sub_agents_all` is on. Their status dots stay the daemon's; these
//! rows never feed them.
use crate::{
    HerdrWindow,
    claude_session::{
        Root, activity,
        activity::{Job, Stamp},
        allowed_roots,
        gather::{self, Pane},
        locate::Located,
    },
    pull_request::Origin,
};
use gpui::{Context, Task};
use herdr_client::protocol::{AgentStatus, ClientShellAgent, ClientShellSnapshot};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};

/// How often the poll looks whether to read: a focus or status change shows
/// within it.
const TICK: Duration = Duration::from_secs(1);
/// How often an agent that works, or has a sub-agent running, is read.
const BUSY: Duration = Duration::from_secs(5);
/// How often any other agent is read, so a teammate another one woke shows.
const IDLE: Duration = Duration::from_secs(15);
/// Rows listed under the focused agent; the rest are counted.
const ROWS: usize = 4;
/// Rows listed under each other agent.
const ROWS_OTHER: usize = 2;
/// Agents whose sub-agents are read, the focused one first.
pub(super) const MAX_AGENTS: usize = 12;

/// Which terminal a read belongs to. Herdr reuses pane ids, so the pane id
/// alone is not enough (as the drawer checks `terminal_id` and the boot).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadKey {
    pub(super) boot_id: String,
    /// The endpoint the read was asked of.
    pub(super) endpoint: String,
    pub(super) pane_id: String,
    /// From `pane.get`; `None` when it did not answer.
    pub(super) terminal_id: Option<String>,
}

impl ReadKey {
    fn is_for(&self, endpoint: &str, boot_id: &str, pane_id: &str) -> bool {
        self.endpoint == endpoint && self.boot_id == boot_id && self.pane_id == pane_id
    }
}

/// An agent whose sub-agents are shown, when every show gate holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Focus {
    pub(super) boot_id: String,
    /// Another Claude agent of the snapshot runs in the same folder, so the
    /// newest transcript there may be its.
    pub(super) cwd_shared: bool,
    pub(super) endpoint: String,
    pub(super) home: PathBuf,
    pub(super) pane_id: String,
    pub(super) socket: PathBuf,
    pub(super) status: AgentStatus,
}

impl Focus {
    fn owns(&self, key: &ReadKey) -> bool {
        key.is_for(&self.endpoint, &self.boot_id, &self.pane_id)
    }
}

/// The transcript a read parsed, its stamp then, and when.
pub(crate) type Parsed = (PathBuf, Stamp, Instant);

/// What was read for one agent.
#[derive(Debug)]
pub(super) struct Held {
    /// The last parse's, unfiltered; the rows filter them when drawn.
    pub(super) jobs: Vec<Job>,
    /// What `jobs` and `located` belong to.
    pub(super) key: ReadKey,
    /// The session the last read resolved, reused while Herdr names it.
    pub(super) located: Option<(String, Located)>,
    /// What the last parse read, so an unchanged session is not parsed.
    pub(super) parsed: Option<Parsed>,
    pub(super) read_at: Instant,
    /// How many jobs `shown` listed at the last tick, so an ended one
    /// passing its time repaints though nothing was read.
    pub(super) shown: usize,
    /// The agent's status when the last read was asked, so a change reads
    /// once at once.
    pub(super) status: AgentStatus,
}

#[derive(Debug, Default)]
pub(crate) struct SubAgents {
    /// By pane id; only the targets', so at most [`MAX_AGENTS`].
    pub(super) agents: HashMap<String, Held>,
    /// Panes the user opened while `show_sub_agents_expanded` is off.
    /// Window-local and never kept; only a held pane gets in, and it leaves
    /// with it.
    pub(super) open: HashSet<String>,
    /// Whether a pass runs; one at a time.
    pub(super) reading: bool,
}

/// What the UI thread hands the background read, for one agent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ask {
    pub(super) boot_id: String,
    pub(super) cached: Option<(String, Located)>,
    pub(super) cwd_shared: bool,
    pub(super) endpoint: String,
    pub(super) home: PathBuf,
    pub(super) pane_id: String,
    pub(super) parsed: Option<Parsed>,
    pub(super) socket: PathBuf,
    pub(super) status: AgentStatus,
    pub(super) terminal_id: Option<String>,
}

/// One read's answer, for the pane and status it was asked with.
#[derive(Debug)]
pub(crate) struct Read {
    /// `None` when the session did not change since the held parse.
    pub(super) jobs: Option<Vec<Job>>,
    pub(super) key: ReadKey,
    pub(super) located: Option<(String, Located)>,
    pub(super) parsed: Option<Parsed>,
    pub(super) status: AgentStatus,
}

impl SubAgents {
    /// The reads to run now, in one pass, and whether held rows were
    /// dropped. `targets` is empty when a show gate fails; `frozen` while a
    /// drag holds the sidebar's row heights; `foreground` while one of the
    /// app's windows is in front. An agent is read at once when new or its
    /// status changed, then every `busy` while it works or a sub-agent of
    /// it runs, else every `idle`.
    pub(crate) fn ask(
        &mut self,
        targets: &[Focus],
        frozen: bool,
        foreground: bool,
        now: Instant,
        (busy, idle): (Duration, Duration),
    ) -> (Vec<Ask>, bool) {
        if frozen {
            return (Vec::new(), false);
        }
        let before = self.agents.len();
        let mut cleared = false;
        self.agents.retain(|pane, held| {
            let kept = targets
                .iter()
                .any(|target| target.pane_id == *pane && target.owns(&held.key));
            cleared |= !kept && !held.jobs.is_empty();
            kept
        });
        if self.agents.len() != before {
            let agents = &self.agents;
            self.open.retain(|pane| agents.contains_key(pane));
        }
        if !foreground || self.reading {
            return (Vec::new(), cleared);
        }
        let asks: Vec<Ask> = targets
            .iter()
            .filter(|target| {
                self.agents.get(&target.pane_id).is_none_or(|held| {
                    let every = if target.status == AgentStatus::Working
                        || activity::running(&held.jobs) > 0
                    {
                        busy
                    } else {
                        idle
                    };
                    held.status != target.status
                        || now.saturating_duration_since(held.read_at) >= every
                })
            })
            .map(|target| {
                let held = self.agents.get(&target.pane_id);
                Ask {
                    boot_id: target.boot_id.clone(),
                    cached: held.and_then(|held| held.located.clone()),
                    cwd_shared: target.cwd_shared,
                    endpoint: target.endpoint.clone(),
                    home: target.home.clone(),
                    pane_id: target.pane_id.clone(),
                    parsed: held.and_then(|held| held.parsed.clone()),
                    socket: target.socket.clone(),
                    status: target.status,
                    terminal_id: held.and_then(|held| held.key.terminal_id.clone()),
                }
            })
            .collect();
        self.reading = !asks.is_empty();
        (asks, cleared)
    }

    /// Whether the jobs listed at `now`, in Unix seconds, are fewer or more
    /// than at the last call for any agent: an ended one aged out.
    pub(crate) fn expire(&mut self, now: i64) -> bool {
        let mut changed = false;
        for held in self.agents.values_mut() {
            let (_, listed) = summary(&held.jobs, now);
            changed |= std::mem::replace(&mut held.shown, listed) != listed;
        }
        changed
    }

    /// Takes in a pass's `reads`; whether to repaint. A read for an agent
    /// no target owns, or a pass landing mid-drag, is dropped.
    pub(crate) fn apply(
        &mut self,
        reads: Vec<Read>,
        targets: &[Focus],
        frozen: bool,
        now: Instant,
    ) -> bool {
        self.reading = false;
        if frozen {
            return false;
        }
        let mut repaint = false;
        for read in reads {
            if !targets.iter().any(|target| target.owns(&read.key)) {
                continue;
            }
            let pane = read.key.pane_id.clone();
            let (jobs, changed, shown) = match (read.jobs, self.agents.remove(&pane)) {
                (Some(jobs), Some(held)) => {
                    let changed = held.jobs != jobs;
                    (jobs, changed, held.shown)
                }
                (Some(jobs), None) => {
                    let changed = !jobs.is_empty();
                    (jobs, changed, 0)
                }
                (None, Some(held)) => (held.jobs, false, held.shown),
                (None, None) => continue,
            };
            // A running one's time moves on each read.
            repaint |= changed || activity::running(&jobs) > 0;
            self.agents.insert(
                pane,
                Held {
                    jobs,
                    key: read.key,
                    located: read.located,
                    parsed: read.parsed,
                    read_at: now,
                    shown,
                    status: read.status,
                },
            );
        }
        repaint
    }

    /// Opens or closes `pane_id`'s rows while they are collapsed; a pane
    /// not held is left alone. Whether anything changed.
    pub(crate) fn toggle(&mut self, pane_id: &str) -> bool {
        if !self.agents.contains_key(pane_id) {
            return false;
        }
        if !self.open.remove(pane_id) {
            self.open.insert(pane_id.to_owned());
        }
        true
    }

    pub(super) fn is_open(&self, pane_id: &str) -> bool {
        self.open.contains(pane_id)
    }
}

/// The jobs [`activity::listed`] at `now`, in Unix seconds, the first
/// `limit` of them in `jobs`' order, and how many more there are.
pub(super) fn shown(jobs: &[Job], now: i64, limit: usize) -> (Vec<&Job>, usize) {
    let mut listed = jobs.iter().filter(|job| activity::listed(job, now));
    let rows = listed.by_ref().take(limit).collect();
    (rows, listed.count())
}

/// How many of `jobs` run, and how many [`shown`] lists in all at `now`.
pub(super) fn summary(jobs: &[Job], now: i64) -> (usize, usize) {
    let (rows, hidden) = shown(jobs, now, usize::MAX);
    (activity::running(jobs), rows.len() + hidden)
}

/// The session to read for `info`, Herdr's `pane.get` object: `cached`
/// while Herdr names the same session in the same terminal, else looked up.
/// The session key comes back with it when it can be reused; a guess by
/// folder never can, and is refused when `cwd_shared`.
pub(crate) fn resolve(
    info: &Value,
    cached: Option<(String, Located)>,
    held_terminal: Option<&str>,
    roots: &[Root],
    cwd_shared: bool,
) -> Option<(Located, Option<String>)> {
    let key = gather::session_key(info);
    if let (Some(key), Some((held, located))) = (&key, cached)
        && *key == held
        && info["terminal_id"].as_str() == held_terminal
    {
        return Some((located, Some(held)));
    }
    let pane = Pane {
        cwd: info["cwd"].as_str(),
        info: Some(info),
        launch: None,
    };
    match gather::locate_pane(roots, pane).ok()? {
        (_, true) if cwd_shared => None,
        (located, true) => Some((located, None)),
        (located, false) => Some((located, key)),
    }
}

/// Runs `ask`. Blocks on Herdr's API and the session's files; any failure
/// reads as no sub-agents. A session whose files did not change since the
/// held parse, within a minute, is not parsed again.
pub(crate) fn read(ask: Ask) -> Read {
    let Ask {
        boot_id,
        cached,
        cwd_shared,
        endpoint,
        home,
        pane_id,
        parsed,
        socket,
        status,
        terminal_id,
    } = ask;
    let info = crate::remote::pane_get(&socket, &pane_id).ok();
    let terminal = info
        .as_ref()
        .and_then(|info| info["terminal_id"].as_str())
        .map(str::to_owned);
    let found = info.as_ref().and_then(|info| {
        let roots = allowed_roots(crate::cost::claude_roots(), &home);
        resolve(info, cached, terminal_id.as_deref(), &roots, cwd_shared)
    });
    let (jobs, parsed) = match &found {
        Some((located, _)) => parse(located, parsed, Instant::now()),
        None => (Some(Vec::new()), None),
    };
    Read {
        jobs,
        key: ReadKey {
            boot_id,
            endpoint,
            pane_id,
            terminal_id: terminal,
        },
        located: found.and_then(|(located, key)| Some((key?, located))),
        parsed,
        status,
    }
}

/// `located`'s sub-agents, or `None` when `held` still stands for it.
pub(super) fn parse(
    located: &Located,
    held: Option<Parsed>,
    now: Instant,
) -> (Option<Vec<Job>>, Option<Parsed>) {
    let transcript = &located.transcript;
    let Some(stamp) = activity::stamp(transcript) else {
        return (
            Some(activity::read_sub_agents(located).unwrap_or_default()),
            None,
        );
    };
    let kept = held
        .as_ref()
        .map(|(path, stamp, at)| (path.as_path(), *stamp, *at));
    if activity::unchanged(kept, transcript, stamp, now) {
        return (None, held);
    }
    match activity::read_sub_agents(located) {
        Ok(jobs) => (Some(jobs), Some((transcript.clone(), stamp, now))),
        Err(_) => (Some(Vec::new()), None),
    }
}

/// Whether `agent` is `snapshot`'s focused one: flagged so, in the focused
/// pane.
pub(crate) fn is_focused(snapshot: &ClientShellSnapshot, agent: &ClientShellAgent) -> bool {
    agent.focused && snapshot.focused_pane_id.as_deref() == Some(agent.pane_id.as_str())
}

/// Whether another Claude agent of `snapshot` than the one in `pane_id`
/// runs in the same folder.
pub(crate) fn cwd_shared(snapshot: &ClientShellSnapshot, pane_id: &str) -> bool {
    let cwd = |id: &str| {
        let pane = snapshot.panes.iter().find(|pane| pane.pane_id == id)?;
        pane.foreground_cwd.as_ref().or(pane.cwd.as_ref())
    };
    let Some(own) = cwd(pane_id) else {
        return false;
    };
    snapshot.agents.iter().any(|agent| {
        agent.pane_id != pane_id
            && agent.agent.as_deref() == Some("claude")
            && cwd(&agent.pane_id) == Some(own)
    })
}

impl HerdrWindow {
    /// The selected host's endpoint id and snapshot while the sidebar shows
    /// sub-agents: the setting is on, agent rows are drawn, and the host is
    /// this machine and connected. No I/O, so rows can check it as they
    /// draw.
    fn sub_agents_shown(&self) -> Option<(&str, &ClientShellSnapshot)> {
        let config = &self.config;
        let rows = config.show_agents || !config.layout.mode.lists_workspaces();
        if !config.show_sub_agents
            || !self.sidebar_visible
            || !rows
            || self.pr_origin() != Some(Origin::Local)
            || !self.live.status.is_connected()
        {
            return None;
        }
        let snapshot = self.live.snapshot.as_ref()?;
        Some((&self.endpoints[self.selected_endpoint].id, snapshot))
    }

    /// Whether the agent in `pane_id` of `snapshot` is one whose
    /// sub-agents show: a Claude Code agent, and the focused one unless
    /// `show_sub_agents_all` is on.
    fn sub_agents_for(&self, snapshot: &ClientShellSnapshot, pane_id: &str) -> bool {
        snapshot.agents.iter().any(|agent| {
            agent.pane_id == pane_id
                && agent.agent.as_deref() == Some("claude")
                && (self.config.show_sub_agents_all || is_focused(snapshot, agent))
        })
    }

    /// The agents whose sub-agents the sidebar shows, with what a read
    /// needs: the focused one first, then the others in the snapshot's
    /// order, at most [`MAX_AGENTS`]. Empty when a show gate fails.
    pub(crate) fn sub_agents_targets(&self) -> Vec<Focus> {
        let Some((endpoint, snapshot)) = self.sub_agents_shown() else {
            return Vec::new();
        };
        let (Ok(home), Ok(socket)) = (
            crate::config::home(),
            self.endpoints[self.selected_endpoint]
                .connection
                .target
                .socket_path(),
        ) else {
            return Vec::new();
        };
        let mut agents: Vec<_> = snapshot
            .agents
            .iter()
            .filter(|agent| self.sub_agents_for(snapshot, &agent.pane_id))
            .collect();
        // Stable: the others keep the snapshot's order.
        agents.sort_by_key(|agent| !is_focused(snapshot, agent));
        agents
            .into_iter()
            .take(MAX_AGENTS)
            .map(|agent| Focus {
                boot_id: snapshot.boot_id.clone(),
                cwd_shared: cwd_shared(snapshot, &agent.pane_id),
                endpoint: endpoint.to_owned(),
                home: home.clone(),
                pane_id: agent.pane_id.clone(),
                socket: socket.clone(),
                status: agent.agent_status,
            })
            .collect()
    }

    /// The jobs held for the selected host's agent in `pane_id`, when it is
    /// one whose sub-agents show and they were read for it, and how many
    /// rows it lists: [`ROWS`] for the focused agent, else [`ROWS_OTHER`].
    pub(super) fn sub_agents_held(&self, pane_id: &str) -> Option<(&[Job], usize)> {
        let (endpoint, snapshot) = self.sub_agents_shown()?;
        let held = self.sub_agents.agents.get(pane_id)?;
        if !held.key.is_for(endpoint, &snapshot.boot_id, pane_id)
            || !self.sub_agents_for(snapshot, pane_id)
        {
            return None;
        }
        let focused = snapshot
            .agents
            .iter()
            .any(|agent| agent.pane_id == pane_id && is_focused(snapshot, agent));
        Some((
            held.jobs.as_slice(),
            if focused { ROWS } else { ROWS_OTHER },
        ))
    }

    fn sub_agents_frozen(&self) -> bool {
        self.device_drag.is_some() || self.workspace_drag.is_some()
    }

    /// The reads the poll should run now, if any.
    fn sub_agents_ask(&mut self, now: Instant, cx: &mut Context<Self>) -> Vec<Ask> {
        let targets = self.sub_agents_targets();
        let frozen = self.sub_agents_frozen();
        let every = (crate::power::scale(BUSY), crate::power::scale(IDLE));
        let (asks, cleared) =
            self.sub_agents
                .ask(&targets, frozen, crate::power::foreground(), now, every);
        // Rows hold their height while a drag is lifted.
        let expired = !frozen && self.sub_agents.expire(chrono::Utc::now().timestamp());
        if cleared || expired {
            cx.notify();
        }
        asks
    }

    fn apply_sub_agents(&mut self, reads: Vec<Read>, cx: &mut Context<Self>) {
        let targets = self.sub_agents_targets();
        let frozen = self.sub_agents_frozen();
        if self
            .sub_agents
            .apply(reads, &targets, frozen, Instant::now())
        {
            cx.notify();
        }
    }

    /// Opens or closes the collapsed sub-agent rows under `pane_id`.
    pub(super) fn toggle_sub_agents(&mut self, pane_id: &str, cx: &mut Context<Self>) {
        if self.sub_agents.toggle(pane_id) {
            cx.notify();
        }
    }

    /// Looks every second which agents to read, and reads them one after
    /// another on the background executor.
    pub(crate) fn poll_sub_agents(cx: &mut Context<Self>) -> Task<()> {
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                executor.timer(crate::power::scale(TICK)).await;
                let Ok(asks) = this.update(cx, |this, cx| this.sub_agents_ask(Instant::now(), cx))
                else {
                    break;
                };
                if asks.is_empty() {
                    continue;
                }
                let reads = executor
                    .spawn(async move { asks.into_iter().map(read).collect::<Vec<_>>() })
                    .await;
                if this
                    .update(cx, |this, cx| this.apply_sub_agents(reads, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }
}
