//! The Claude session drawer on the window's right: the focused pane's
//! Claude Code session, its context use and estimated split, its plan,
//! sub-agents, shells and changed files, its MCP servers and the branch's
//! pull request. Everything is read off the UI thread by a refresh task that
//! runs only while the drawer is open and the app is in front; render draws
//! only what `apply` prepared.
mod activity;
mod cached;
mod read;
mod render;
mod rows;

pub(crate) use self::activity::job_mark;
pub(crate) use self::cached::DrawerView;
use self::read::{Ask, AskKind};
pub(crate) use self::read::{Found, NoSession, Read, Target};
use super::HerdrWindow;
use crate::{
    claude_session::{
        connectors::{self, Connector},
        context::{self, Context as SessionContext},
        gather::Gathered,
        launches,
        locate::Located,
        window_size::Window as ContextWindow,
    },
    extensions::{Place, Server},
    i18n::tr,
    pull_request::Origin,
    window::Flash,
};
use gpui::{prelude::*, *};
use std::{collections::VecDeque, path::PathBuf, time::Duration};

/// How often the open drawer reads the session's tail again.
const INTERVAL: Duration = Duration::from_secs(5);
/// The most sessions whose compaction and window are kept.
const MAX_KEPT: usize = 64;

/// Runs `claude mcp list` where it is told to, and returns what it printed.
pub(crate) type Runner = fn(Place<'_>) -> Result<String, crate::extensions::Error>;

/// How opening the drawer went, for the control command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    AlreadyOpen,
    /// Clean up runs a command as the administrator and keeps its drawer.
    CleanupBusy,
    /// Opened with the refusal: the window shows another computer.
    NotLocal,
    /// Opened now, reading the focused pane.
    Now,
}

/// What one session showed before, kept by its transcript so a pane switch
/// or a reopened drawer does not forget it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SessionSeen {
    /// A compaction showed in its tail once: the split stays off after the
    /// marker scrolls out of the tail.
    compacted: bool,
    /// Tells one session's bars from another's, so they grow in once.
    serial: u64,
    /// The model and largest window shown for it.
    window: Option<(String, ContextWindow)>,
}

/// What the drawer keeps across panes and reopening, on the window.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    /// The boot of the daemon the launch records were last pruned for.
    boot: Option<String>,
    /// The pane and folder `claude mcp list` runs for now: one at a time,
    /// even across a closed and reopened drawer.
    mcp: Option<Target>,
    /// The last read's serial, across drawers.
    next_read: u64,
    next_serial: u64,
    sessions: VecDeque<(PathBuf, SessionSeen)>,
}

impl Kept {
    fn seen(&mut self, transcript: &PathBuf) -> &mut SessionSeen {
        if let Some(at) = self
            .sessions
            .iter()
            .position(|(path, _)| path == transcript)
        {
            return &mut self.sessions[at].1;
        }
        if self.sessions.len() >= MAX_KEPT {
            self.sessions.pop_front();
        }
        self.next_serial += 1;
        self.sessions.push_back((
            transcript.clone(),
            SessionSeen {
                serial: self.next_serial,
                ..SessionSeen::default()
            },
        ));
        let last = self.sessions.len() - 1;
        &mut self.sessions[last].1
    }
}

/// The checkout the focused pane is in, as the snapshot names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Environment {
    pub(crate) branch: Option<String>,
    /// The checkout's folder name, once a read has found it.
    pub(crate) repo: Option<String>,
    /// The linked worktree's label, when the pane is in one.
    pub(crate) worktree: Option<String>,
}

/// The branch's pull request, copied from the window's cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrRow {
    pub(crate) additions: u64,
    pub(crate) changed_files: u64,
    pub(crate) checks: String,
    pub(crate) deletions: u64,
    pub(crate) number: u64,
    pub(crate) state: &'static str,
    pub(crate) title: String,
    pub(crate) url: String,
}

/// The session part of the drawer.
#[derive(Debug)]
pub(crate) enum Shown {
    Loading,
    /// The focused pane has no Claude Code session, or Herdr named none.
    None(NoSession),
    NotLocal,
    Session(Box<Gathered>),
}

/// The live status of the session's servers.
#[derive(Debug, Default)]
pub(crate) enum Mcp {
    /// Not asked since the session was found: rows show "…".
    #[default]
    Idle,
    Failed(crate::claude_session::Error),
    Listed(Vec<Server>),
}

/// Whether a read was for what the drawer shows now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Applied {
    Fresh,
    /// The pane changed while it ran; ask again at once.
    Stale,
}

pub(crate) struct ClaudeDrawer {
    pub(crate) chat: Vec<crate::remote::chat::ChatEntry>,
    pub(crate) connectors: Vec<Connector>,
    pub(crate) context: Option<SessionContext>,
    pub(crate) environment: Environment,
    focus: Option<FocusHandle>,
    pub(crate) mcp: Mcp,
    pub(crate) pr: Option<PrRow>,
    /// The read in flight for this drawer, by its serial: only that read's
    /// answer lets another start, so a late answer from a closed drawer's
    /// read cannot.
    reading: Option<u64>,
    /// Set by Refresh: the next read finds the session again from scratch.
    resolve_next: bool,
    runner: Runner,
    /// The bars' key for the session shown.
    serial: u64,
    pub(crate) session: Shown,
    pub(crate) target: Option<Target>,
    _task: Option<Task<()>>,
}

impl ClaudeDrawer {
    fn new(session: Shown) -> Self {
        Self {
            chat: Vec::new(),
            connectors: Vec::new(),
            context: None,
            environment: Environment::default(),
            focus: None,
            mcp: Mcp::Idle,
            pr: None,
            reading: None,
            resolve_next: false,
            runner: crate::extensions::mcp_list_text_at,
            serial: 0,
            session,
            target: None,
            _task: None,
        }
    }

    /// Takes in what a read found, if it was for the pane shown now.
    pub(crate) fn apply(&mut self, read: Read, kept: &mut Kept) -> Applied {
        if self.target.as_ref() != Some(&read.target) {
            return Applied::Stale;
        }
        match read.found {
            Found::Resolved(resolved) => {
                self.chat = resolved.chat;
                self.environment.repo = resolved
                    .repo
                    .as_deref()
                    .and_then(|repo| repo.file_name())
                    .map(|name| name.to_string_lossy().into_owned());
                match resolved.session {
                    Ok(gathered) => {
                        // A status belongs to one session under one config
                        // folder: a new transcript, folder or ambiguity drops it.
                        let same = matches!(&self.session, Shown::Session(old)
                            if old.located == gathered.located);
                        if !same {
                            self.mcp = Mcp::Idle;
                        }
                        self.session = Shown::Session(gathered);
                    }
                    Err(none) => {
                        self.session = Shown::None(none);
                        self.mcp = Mcp::Idle;
                    }
                }
            }
            Found::Tail {
                activity,
                chat,
                tail,
                transcript,
            } => {
                self.chat = chat;
                let Shown::Session(gathered) = &mut self.session else {
                    return Applied::Fresh;
                };
                if gathered.located.transcript != transcript {
                    return Applied::Stale;
                }
                if let Some(tail) = tail {
                    gathered.tail = tail;
                }
                if let Some(activity) = activity {
                    gathered.activity = activity;
                }
            }
        }
        self.prepare(kept);
        Applied::Fresh
    }

    /// The context and connector rows from the session, with what was seen
    /// of it before.
    fn prepare(&mut self, kept: &mut Kept) {
        let Shown::Session(gathered) = &self.session else {
            self.context = None;
            self.connectors.clear();
            return;
        };
        let seen = kept.seen(&gathered.located.transcript);
        seen.compacted |= gathered.tail.compacted;
        self.serial = seen.serial;
        let tail = context::Tail {
            compacted: seen.compacted,
            last: gathered.tail.last.clone(),
        };
        let before = seen
            .window
            .as_ref()
            .map(|(model, window)| (model.as_str(), *window));
        self.context = context::context(
            &gathered.head,
            &tail,
            gathered.memory.0,
            gathered.skills.0,
            before,
        );
        if let Some(context) = &self.context
            && let Some(window) = context.window
        {
            seen.window = Some((context.model.clone(), window));
        }
        let configured = gathered.configured.connectors.clone();
        self.connectors = match &self.mcp {
            Mcp::Listed(live) if !gathered.located.ambiguous => connectors::merge(configured, live),
            Mcp::Listed(_) | Mcp::Idle | Mcp::Failed(_) => configured,
        };
    }

    /// Starts showing `target`, forgetting the last pane's session.
    fn retarget(&mut self, target: Option<Target>) {
        self.target = target;
        self.session = if self.target.is_some() {
            Shown::Loading
        } else {
            Shown::None(NoSession::NoPane)
        };
        self.context = None;
        self.chat.clear();
        self.connectors.clear();
        self.mcp = Mcp::Idle;
    }

    /// Takes in what `claude mcp list` said for `target`, run under
    /// `located`'s config folder; dropped when the drawer shows another
    /// pane, session or config folder by now, or the folder became unknown.
    fn apply_mcp(
        &mut self,
        target: &Target,
        located: &Located,
        listed: crate::claude_session::Result<Vec<Server>>,
        kept: &mut Kept,
    ) {
        let current = matches!(&self.session, Shown::Session(gathered)
            if gathered.located == *located && !gathered.located.ambiguous);
        if self.target.as_ref() != Some(target) || !current {
            return;
        }
        self.mcp = match listed {
            Ok(live) => Mcp::Listed(live),
            Err(error) => Mcp::Failed(error),
        };
        self.prepare(kept);
    }

    /// Whether Refresh can check the servers: a session whose config
    /// folder is known, never `ConfigEnv::Default` standing in for an
    /// unknown one.
    pub(crate) fn can_check_servers(&self) -> bool {
        matches!(&self.session, Shown::Session(gathered) if !gathered.located.ambiguous)
            && self
                .target
                .as_ref()
                .is_some_and(|target| target.cwd.is_some())
    }
}

impl HerdrWindow {
    pub(super) fn toggle_claude_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.claude_drawer.is_some() {
            self.close_claude_drawer(cx);
            return;
        }
        self.open_claude_drawer(window, cx);
    }

    /// Opens the drawer on the focused pane, closing the Clean up drawer and
    /// the orchestrator popup: one drawer at a time. An open drawer is left
    /// as it is. `ofa claude open` calls this.
    pub(crate) fn open_claude_drawer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Opened {
        if self.claude_drawer.is_some() {
            return Opened::AlreadyOpen;
        }
        if !self.close_cleanup_drawer(cx) {
            self.show_flash(
                Flash::warning(tr(
                    "Clean up is running a command as the administrator. Wait for it to finish.",
                )),
                cx,
            );
            return Opened::CleanupBusy;
        }
        self.close_orchestrator_popup(window, cx);
        let local = self.pr_origin() == Some(Origin::Local);
        let mut drawer = ClaudeDrawer::new(if local {
            Shown::Loading
        } else {
            Shown::NotLocal
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        drawer.focus = Some(focus);
        self.claude_drawer = Some(drawer);
        if local {
            self.follow_focused_pane();
            let task = self.claude_refresh_task(cx);
            if let Some(drawer) = &mut self.claude_drawer {
                drawer._task = Some(task);
            }
        }
        cx.notify();
        if local { Opened::Now } else { Opened::NotLocal }
    }

    /// Closes the drawer, which stops its refresh. A `claude mcp list` run
    /// still going finishes on its own and is let go.
    pub(crate) fn close_claude_drawer(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.claude_drawer.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn claude_drawer_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_claude_drawer(cx) {
            window.focus(&self.focus, cx);
        }
    }

    /// The focused pane, its checkout and its pull request, from what the
    /// window already holds. Retargets the drawer when the pane or its
    /// folder changed, and says so. Before any snapshot has arrived the
    /// drawer is left as it is. Cheap: no I/O.
    fn follow_focused_pane(&mut self) -> bool {
        if self.claude_drawer.is_none() {
            return false;
        }
        let Some(snapshot) = self.live.snapshot.clone() else {
            return false;
        };
        self.prune_launches(&snapshot);
        let pr = self.claude_pr();
        let Some(drawer) = &mut self.claude_drawer else {
            return false;
        };
        let snapshot = Some(snapshot);
        drawer.pr = pr;
        let pane = snapshot.as_ref().and_then(|snapshot| {
            let id = snapshot.focused_pane_id.as_deref()?;
            snapshot.panes.iter().find(|pane| pane.pane_id == id)
        });
        let workspace = pane.and_then(|pane| {
            snapshot
                .as_ref()?
                .workspaces
                .iter()
                .find(|workspace| workspace.workspace_id == pane.workspace_id)
        });
        drawer.environment.branch = workspace.and_then(|workspace| workspace.branch.clone());
        drawer.environment.worktree = workspace
            .and_then(|workspace| workspace.worktree.as_ref())
            .filter(|worktree| worktree.is_linked_worktree)
            .map(|worktree| worktree.label.clone());
        let target = pane.map(|pane| Target {
            cwd: pane.foreground_cwd.clone().or_else(|| pane.cwd.clone()),
            pane_id: pane.pane_id.clone(),
        });
        if target == drawer.target {
            return false;
        }
        drawer.retarget(target);
        true
    }

    /// Drops launch records of panes this window's daemon no longer lists,
    /// and all of them when the daemon restarted.
    fn prune_launches(&mut self, snapshot: &herdr_client::protocol::ClientShellSnapshot) {
        let Ok(socket) = self.endpoints[self.selected_endpoint]
            .connection
            .target
            .socket_path()
        else {
            return;
        };
        let kept = &mut self.claude_kept;
        if kept.boot.as_deref() != Some(snapshot.boot_id.as_str()) {
            if kept.boot.is_some() {
                launches::forget(&socket);
            }
            kept.boot = Some(snapshot.boot_id.clone());
        }
        launches::retain(
            &socket,
            snapshot.panes.iter().map(|pane| pane.pane_id.as_str()),
        );
    }

    /// Reads the focused pane at once when it changed while the drawer's
    /// refresh runs, rather than at the next tick. Called on every
    /// notification of the window, as a snapshot or focus change makes one.
    pub(crate) fn follow_claude_pane(&mut self, cx: &mut Context<Self>) {
        self.follow_claude_pane_when(crate::power::foreground(), cx);
    }

    /// [`Self::follow_claude_pane`], reading only while `foreground`: the
    /// app in front, as the refresh task also asks.
    fn follow_claude_pane_when(&mut self, foreground: bool, cx: &mut Context<Self>) {
        let refreshing = self
            .claude_drawer
            .as_ref()
            .is_some_and(|drawer| drawer._task.is_some());
        if !self.follow_focused_pane() || !refreshing || !foreground {
            return;
        }
        let Some(ask) = self.claude_ask() else {
            return;
        };
        let reader = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let read = reader.spawn(async move { read::run(ask) }).await;
            this.update(cx, |this, cx| this.apply_claude_read(read, cx))
                .ok();
        })
        .detach();
    }

    /// The branch's pull request from the cache, as the phone reads it.
    fn claude_pr(&self) -> Option<PrRow> {
        self.pr_profile()?;
        let origin = self.pr_origin()?;
        let snapshot = self.live.snapshot.as_ref()?;
        let workspace = snapshot.workspaces.iter().find(|workspace| {
            Some(workspace.workspace_id.as_str()) == snapshot.focused_workspace_id.as_deref()
        })?;
        let input = crate::pull_request::workspace_input(workspace, &origin).ok()?;
        let pr = self.menu.pr_cache.get(&input)?;
        Some(rows::pr_row(&pr))
    }

    /// The next read the refresh should run, if the drawer is open, not
    /// reading already, and shows a pane.
    fn claude_ask(&mut self) -> Option<Ask> {
        self.follow_focused_pane();
        // Settled before the drawer is marked reading, so a window with no
        // socket asks nothing rather than waiting on a read never run.
        let socket = self.endpoints[self.selected_endpoint]
            .connection
            .target
            .socket_path()
            .ok()?;
        let home = crate::config::home().ok()?;
        let drawer = self.claude_drawer.as_mut()?;
        if drawer.reading.is_some() || matches!(drawer.session, Shown::NotLocal) {
            return None;
        }
        let target = drawer.target.clone()?;
        let kind = match &drawer.session {
            Shown::Session(gathered) if !std::mem::take(&mut drawer.resolve_next) => {
                AskKind::Tail {
                    located: gathered.located.clone(),
                    session: gathered.session_key.clone(),
                }
            }
            _ => AskKind::Resolve,
        };
        self.claude_kept.next_read += 1;
        let serial = self.claude_kept.next_read;
        drawer.reading = Some(serial);
        Some(Ask {
            serial,
            boot_id: self
                .live
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.boot_id.clone()),
            home,
            kind,
            socket,
            target,
        })
    }

    /// Takes in a read, and repaints.
    fn apply_claude_read(&mut self, read: Read, cx: &mut Context<Self>) -> Applied {
        let Some(drawer) = &mut self.claude_drawer else {
            return Applied::Fresh;
        };
        if drawer.reading != Some(read.serial) {
            // Not this drawer's read: one from a drawer closed since.
            return Applied::Fresh;
        }
        drawer.reading = None;
        let applied = drawer.apply(read, &mut self.claude_kept);
        cx.notify();
        applied
    }

    /// Reads the session now and every few seconds while the drawer is open
    /// and the app is in front. Dropped with the drawer.
    fn claude_refresh_task(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let timer = cx.background_executor().clone();
        let reader = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                let ask = this.update(cx, |this, _| {
                    crate::power::foreground()
                        .then(|| this.claude_ask())
                        .flatten()
                });
                let Ok(ask) = ask else { break };
                let mut again = false;
                if let Some(ask) = ask {
                    let read = reader.spawn(async move { read::run(ask) }).await;
                    match this.update(cx, |this, cx| this.apply_claude_read(read, cx)) {
                        Ok(applied) => again = applied == Applied::Stale,
                        Err(_) => break,
                    }
                }
                if !again {
                    timer.timer(crate::power::scale(INTERVAL)).await;
                }
            }
        })
    }

    /// Refresh: finds the session again on the next read and, when its
    /// config folder is known, checks its servers with `claude mcp list`.
    /// One run at a time; a pane switch never runs it again.
    pub(crate) fn refresh_claude_drawer(&mut self, cx: &mut Context<Self>) {
        // Refresh is for the pane focused now, never the one before it.
        self.follow_focused_pane();
        let Some(drawer) = &mut self.claude_drawer else {
            return;
        };
        drawer.resolve_next = true;
        if self.claude_kept.mcp.is_some() || !drawer.can_check_servers() {
            cx.notify();
            return;
        }
        let (Some(target), Shown::Session(gathered)) = (drawer.target.clone(), &drawer.session)
        else {
            return;
        };
        let Some(cwd) = target.cwd.clone().map(PathBuf::from) else {
            return;
        };
        let located = gathered.located.clone();
        let config = located.config.clone();
        let runner = drawer.runner;
        self.claude_kept.mcp = Some(target.clone());
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let listed = executor
                .spawn(async move { connectors::live(&config, &cwd, runner) })
                .await;
            this.update(cx, |this, cx| {
                this.claude_kept.mcp = None;
                if let Some(drawer) = &mut this.claude_drawer {
                    drawer.apply_mcp(&target, &located, listed, &mut this.claude_kept);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Whether `claude mcp list` runs now.
    pub(crate) fn claude_mcp_running(&self) -> bool {
        self.claude_kept.mcp.is_some()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
