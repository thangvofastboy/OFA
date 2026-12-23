//! The focused Claude Code agent's sub-agents, for the rows under its
//! sidebar row: when to read them, the read itself (off the UI thread,
//! bounded as one Claude drawer refresh), and which answer to keep.
//!
//! Only the selected host's focused agent, and only on this machine, where
//! its transcripts are. Its status dot stays the daemon's; these rows never
//! feed it.
use crate::{
    HerdrWindow,
    claude_session::{
        Root, activity,
        activity::{Job, State},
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
    path::PathBuf,
    time::{Duration, Instant},
};

/// How often the poll looks whether to read: a focus or status change shows
/// within it. Reads themselves come at most every `claude_status::INTERVAL`.
const TICK: Duration = Duration::from_secs(1);
/// How long an ended sub-agent stays listed, in seconds.
const ENDED_FOR: i64 = 10 * 60;
/// Rows listed under the agent; the rest are counted.
const ROWS: usize = 4;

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

/// The agent whose sub-agents are shown, when every show gate holds.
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

#[derive(Debug, Default)]
pub(crate) struct SubAgents {
    /// The last read's, unfiltered; the rows filter them when drawn.
    pub(super) jobs: Vec<Job>,
    /// What `jobs` and `located` belong to.
    pub(super) key: Option<ReadKey>,
    /// The session the last read resolved, reused while Herdr names it.
    pub(super) located: Option<(String, Located)>,
    pub(super) read_at: Option<Instant>,
    pub(super) reading: bool,
    /// How many jobs `shown` listed at the last tick, so an ended one
    /// passing its time repaints though nothing was read.
    pub(super) shown: usize,
    /// The focused agent's status when the last read was asked, so a
    /// change reads once at once.
    pub(super) status: Option<AgentStatus>,
}

/// What the UI thread hands the background read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ask {
    pub(super) boot_id: String,
    pub(super) cached: Option<(String, Located)>,
    pub(super) cwd_shared: bool,
    pub(super) endpoint: String,
    pub(super) home: PathBuf,
    pub(super) pane_id: String,
    pub(super) socket: PathBuf,
    pub(super) status: AgentStatus,
    pub(super) terminal_id: Option<String>,
}

/// One read's answer, for the pane and status it was asked with.
#[derive(Debug)]
pub(crate) struct Read {
    pub(super) jobs: Vec<Job>,
    pub(super) key: ReadKey,
    pub(super) located: Option<(String, Located)>,
    pub(super) status: AgentStatus,
}

impl SubAgents {
    /// Forgets what was read; whether rows were held, to repaint.
    fn clear(&mut self) -> bool {
        let held = !self.jobs.is_empty();
        self.jobs.clear();
        self.key = None;
        self.located = None;
        self.read_at = None;
        self.shown = 0;
        self.status = None;
        held
    }

    /// The read to run now, if any, and whether held rows were dropped.
    /// `focus` is `None` when a show gate fails; `frozen` while a drag
    /// holds the sidebar's row heights; `foreground` while one of the app's
    /// windows is in front.
    pub(crate) fn ask(
        &mut self,
        focus: Option<Focus>,
        frozen: bool,
        foreground: bool,
        now: Instant,
        interval: Duration,
    ) -> (Option<Ask>, bool) {
        if frozen {
            return (None, false);
        }
        let Some(focus) = focus else {
            return (None, self.clear());
        };
        let cleared = self.key.as_ref().is_some_and(|key| !focus.owns(key)) && self.clear();
        let due = match (&self.key, self.read_at) {
            (Some(_), Some(at)) => {
                self.status != Some(focus.status)
                    || (now.saturating_duration_since(at) >= interval
                        && (focus.status == AgentStatus::Working
                            || activity::running(&self.jobs) > 0))
            }
            _ => true,
        };
        if !foreground || self.reading || !due {
            return (None, cleared);
        }
        self.reading = true;
        let ask = Ask {
            cached: self.located.clone(),
            terminal_id: self.key.as_ref().and_then(|key| key.terminal_id.clone()),
            boot_id: focus.boot_id,
            cwd_shared: focus.cwd_shared,
            endpoint: focus.endpoint,
            home: focus.home,
            pane_id: focus.pane_id,
            socket: focus.socket,
            status: focus.status,
        };
        (Some(ask), cleared)
    }

    /// Whether the jobs listed at `now`, in Unix seconds, are fewer or more
    /// than at the last call: an ended one aged out.
    pub(crate) fn expire(&mut self, now: i64) -> bool {
        let (rows, hidden) = shown(&self.jobs, now);
        let listed = rows.len() + hidden;
        std::mem::replace(&mut self.shown, listed) != listed
    }

    /// Takes in `read`; whether to repaint. A read for another agent than
    /// `focus`, or one landing mid-drag, is dropped.
    pub(crate) fn apply(
        &mut self,
        read: Read,
        focus: Option<&Focus>,
        frozen: bool,
        now: Instant,
    ) -> bool {
        self.reading = false;
        if frozen || !focus.is_some_and(|focus| focus.owns(&read.key)) {
            return false;
        }
        let changed = self.jobs != read.jobs;
        self.jobs = read.jobs;
        self.key = Some(read.key);
        self.located = read.located;
        self.read_at = Some(now);
        self.status = Some(read.status);
        // A running one's time moves on each read.
        changed || activity::running(&self.jobs) > 0
    }
}

/// The jobs listed at `now`, in Unix seconds: each running one and each
/// that ended within [`ENDED_FOR`] (one with no end time counts as old),
/// the first [`ROWS`] of them in `jobs`' order, and how many more there are.
pub(super) fn shown(jobs: &[Job], now: i64) -> (Vec<&Job>, usize) {
    let mut listed = jobs.iter().filter(|job| {
        job.state == State::Running
            || job
                .ended
                .is_some_and(|ended| now.saturating_sub(ended) <= ENDED_FOR)
    });
    let rows = listed.by_ref().take(ROWS).collect();
    (rows, listed.count())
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
/// reads as no sub-agents.
pub(crate) fn read(ask: Ask) -> Read {
    let Ask {
        boot_id,
        cached,
        cwd_shared,
        endpoint,
        home,
        pane_id,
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
    let jobs = found
        .as_ref()
        .and_then(|(located, _)| activity::read(located).ok())
        .map(|activity| activity.sub_agents)
        .unwrap_or_default();
    Read {
        jobs,
        key: ReadKey {
            boot_id,
            endpoint,
            pane_id,
            terminal_id: terminal,
        },
        located: found.and_then(|(located, key)| Some((key?, located))),
        status,
    }
}

/// Whether another Claude agent of `snapshot` than the one in `pane_id`
/// runs in the same folder.
fn cwd_shared(snapshot: &ClientShellSnapshot, pane_id: &str) -> bool {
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
    /// The agent whose sub-agents the sidebar shows: the selected, local,
    /// connected host's focused Claude Code agent, while the setting is on
    /// and agent rows are drawn; with its endpoint's id and snapshot. No
    /// I/O, so rows can check it as they draw.
    fn sub_agents_target(&self) -> Option<(&str, &ClientShellSnapshot, &ClientShellAgent)> {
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
        let agent = snapshot.agents.iter().find(|agent| {
            agent.focused
                && agent.agent.as_deref() == Some("claude")
                && snapshot.focused_pane_id.as_deref() == Some(agent.pane_id.as_str())
        })?;
        Some((&self.endpoints[self.selected_endpoint].id, snapshot, agent))
    }

    /// [`Self::sub_agents_target`], with what a read needs.
    pub(crate) fn sub_agents_focus(&self) -> Option<Focus> {
        let (endpoint, snapshot, agent) = self.sub_agents_target()?;
        Some(Focus {
            boot_id: snapshot.boot_id.clone(),
            cwd_shared: cwd_shared(snapshot, &agent.pane_id),
            endpoint: endpoint.to_owned(),
            home: crate::config::home().ok()?,
            pane_id: agent.pane_id.clone(),
            socket: self.endpoints[self.selected_endpoint]
                .connection
                .target
                .socket_path()
                .ok()?,
            status: agent.agent_status,
        })
    }

    /// The jobs held for the selected host's agent in `pane_id`, when it is
    /// the one whose sub-agents show and they were read for it.
    pub(super) fn sub_agents_held(&self, pane_id: &str) -> Option<&[Job]> {
        let (endpoint, snapshot, agent) = self.sub_agents_target()?;
        let key = self.sub_agents.key.as_ref()?;
        (agent.pane_id == pane_id && key.is_for(endpoint, &snapshot.boot_id, pane_id))
            .then_some(self.sub_agents.jobs.as_slice())
    }

    fn sub_agents_frozen(&self) -> bool {
        self.device_drag.is_some() || self.workspace_drag.is_some()
    }

    /// The read the poll should run now, if any.
    fn sub_agents_ask(&mut self, now: Instant, cx: &mut Context<Self>) -> Option<Ask> {
        let focus = self.sub_agents_focus();
        let frozen = self.sub_agents_frozen();
        let interval = crate::power::scale(crate::claude_status::INTERVAL);
        let (ask, cleared) =
            self.sub_agents
                .ask(focus, frozen, crate::power::foreground(), now, interval);
        // Rows hold their height while a drag is lifted.
        let expired = !frozen && self.sub_agents.expire(chrono::Utc::now().timestamp());
        if cleared || expired {
            cx.notify();
        }
        ask
    }

    fn apply_sub_agents(&mut self, read: Read, cx: &mut Context<Self>) {
        let focus = self.sub_agents_focus();
        let frozen = self.sub_agents_frozen();
        if self
            .sub_agents
            .apply(read, focus.as_ref(), frozen, Instant::now())
        {
            cx.notify();
        }
    }

    /// Looks every second whether to read the focused agent's sub-agents,
    /// and reads them on the background executor.
    pub(crate) fn poll_sub_agents(cx: &mut Context<Self>) -> Task<()> {
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                executor.timer(crate::power::scale(TICK)).await;
                let Ok(ask) = this.update(cx, |this, cx| this.sub_agents_ask(Instant::now(), cx))
                else {
                    break;
                };
                let Some(ask) = ask else {
                    continue;
                };
                let found = executor.spawn(async move { read(ask) }).await;
                if this
                    .update(cx, |this, cx| this.apply_sub_agents(found, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }
}
