//! The Remote PC drawer on the window's right: picks a paired peer computer
//! and a section (Status, Tasks, Clean up, Claude), fetches snapshots off the
//! UI thread through `remote::peer::source`, and renders strictly from
//! prepared state. Destructive or outward peer actions open an in-drawer
//! confirmation naming the peer host and the exact bounded, sanitized text;
//! they are never confirmed through the control socket or CLI flags.
mod claude;
mod cleanup;
mod shell;
mod status;
mod tasks;

use super::HerdrWindow;
use crate::{
    i18n::{tr, trf, trk},
    remote::peer::{
        self,
        secret::{Secret, Secrets},
        source::{
            self, PeerAgentPane, PeerClaudeCommand, PeerCleanup, PeerCleanupScan, PeerHealth,
            PeerOverview, PeerPr, PeerTasksView,
        },
        store::Peer,
    },
};
use gpui::{prelude::*, *};
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// Fraction of the window width the Remote PC drawer occupies.
const DRAWER_WIDTH: f32 = 0.48;
/// Slide-in animation duration matching the other right-side drawers.
const SLIDE: Duration = Duration::from_millis(180);

/// Which panel of a paired peer the drawer shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PeerSection {
    #[default]
    Status,
    Tasks,
    Cleanup,
    Claude,
}

impl PeerSection {
    pub(crate) const ALL: &[Self] = &[Self::Status, Self::Tasks, Self::Cleanup, Self::Claude];

    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Tasks => "tasks",
            Self::Cleanup => "cleanup",
            Self::Claude => "claude",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Status => trk("Status"),
            Self::Tasks => trk("Tasks"),
            Self::Cleanup => trk("Clean up"),
            Self::Claude => trk("Claude"),
        }
    }
}

/// Which confirmed write action waits for the user's click inside the drawer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConfirmKind {
    CleanupRemove {
        ids: Vec<usize>,
        scan: PeerCleanupScan,
    },
    ClaudeSend {
        confirmed: bool,
        token: String,
    },
    PrMerge {
        head_oid: String,
        method: String,
    },
    TaskAction(source::TaskAction),
}

/// An in-drawer confirmation prompt bound to one peer action.
/// All display text is stripped of control characters and bounded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingConfirm {
    pub(crate) action: ConfirmKind,
    pub(crate) detail: String,
    pub(crate) host: String,
    pub(crate) title: String,
}

impl PendingConfirm {
    pub(crate) fn new(host: &str, title: &str, action_text: &str, action: ConfirmKind) -> Self {
        let host = source::sanitize_text(host.trim(), 80);
        let title = source::sanitize_text(title.trim(), source::MAX_LABEL);
        let detail = source::format_confirm(&host, action_text);
        Self {
            action,
            detail,
            host,
            title,
        }
    }
}

/// Cached snapshot fetched off the UI thread for the selected peer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PeerSnapshot {
    pub(crate) agents: Vec<PeerAgentPane>,
    pub(crate) claude_commands: Vec<PeerClaudeCommand>,
    pub(crate) cleanup: Option<PeerCleanup>,
    pub(crate) health: Option<PeerHealth>,
    pub(crate) overview: Option<PeerOverview>,
    pub(crate) pr: Option<PeerPr>,
    pub(crate) tasks: PeerTasksView,
}

/// Prepared state rendered by the Remote PC drawer.
pub(crate) struct PeerDrawer {
    cancelled: Arc<AtomicBool>,
    pub(crate) error: Option<String>,
    pub(crate) focus: Option<FocusHandle>,
    generation: u64,
    pub(crate) loading: bool,
    pub(crate) notice: Option<String>,
    pub(crate) peers: Vec<Peer>,
    pub(crate) pending_confirm: Option<PendingConfirm>,
    pub(crate) section: PeerSection,
    pub(crate) selected_claude_pane: Option<String>,
    pub(crate) selected_cleanup_ids: HashSet<usize>,
    pub(crate) selected_host: Option<String>,
    pub(crate) snapshot: PeerSnapshot,
    _task: Option<Task<()>>,
}

impl PeerDrawer {
    pub(crate) fn new(peers: Vec<Peer>, selected_host: Option<String>) -> Self {
        let selected_host = selected_host
            .filter(|host| peers.iter().any(|peer| &peer.host == host))
            .or_else(|| peers.first().map(|peer| peer.host.clone()));
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            error: None,
            focus: None,
            generation: 0,
            loading: false,
            notice: None,
            peers,
            pending_confirm: None,
            section: PeerSection::default(),
            selected_claude_pane: None,
            selected_cleanup_ids: HashSet::new(),
            selected_host,
            snapshot: PeerSnapshot::default(),
            _task: None,
        }
    }

    pub(crate) fn selected_peer(&self) -> Option<&Peer> {
        let host = self.selected_host.as_deref()?;
        self.peers.iter().find(|peer| peer.host == host)
    }

    /// Cancels any active fetch and returns a fresh generation + cancel flag.
    pub(crate) fn begin_fetch(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel_in_flight();
        self.generation = self.generation.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancelled = Arc::clone(&cancel);
        self.error = None;
        self.loading = true;
        (self.generation, cancel)
    }

    /// Signals cancellation to the current background fetch and drops its task.
    pub(crate) fn cancel_in_flight(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.generation = self.generation.wrapping_add(1);
        self._task = None;
        self.loading = false;
    }

    /// Updates the peer list loaded off-thread, preserving selection if still
    /// present or falling back to `preferred` / the first peer.
    pub(crate) fn set_peers(&mut self, peers: Vec<Peer>, preferred: Option<&str>) {
        let keep = self
            .selected_host
            .as_deref()
            .filter(|host| peers.iter().any(|peer| peer.host == *host))
            .or_else(|| preferred.filter(|host| peers.iter().any(|peer| peer.host == *host)))
            .or_else(|| peers.first().map(|peer| peer.host.as_str()))
            .map(str::to_owned);
        let changed = keep != self.selected_host;
        self.peers = peers;
        self.selected_host = keep;
        if changed {
            self.cancel_in_flight();
            self.snapshot = PeerSnapshot::default();
            self.selected_claude_pane = None;
            self.selected_cleanup_ids.clear();
            self.error = None;
            self.notice = None;
            self.pending_confirm = None;
        }
    }

    /// Selects another paired peer, cancelling the prior request and clearing
    /// stale data and confirmations from the previous peer.
    pub(crate) fn select_peer(&mut self, host: String) -> bool {
        if self.selected_host.as_deref() == Some(host.as_str()) {
            return false;
        }
        if !self.peers.iter().any(|peer| peer.host == host) {
            return false;
        }
        self.cancel_in_flight();
        self.selected_host = Some(host);
        self.snapshot = PeerSnapshot::default();
        self.selected_claude_pane = None;
        self.selected_cleanup_ids.clear();
        self.error = None;
        self.notice = None;
        self.pending_confirm = None;
        true
    }

    /// Switches the active section, cancelling the prior request and clearing
    /// any pending confirmation from the previous section.
    pub(crate) fn select_section(&mut self, section: PeerSection) -> bool {
        if self.section == section {
            return false;
        }
        self.cancel_in_flight();
        self.section = section;
        self.error = None;
        self.pending_confirm = None;
        true
    }

    pub(crate) fn apply_status(
        &mut self,
        serial: u64,
        result: peer::Result<(Option<PeerHealth>, PeerOverview, Option<PeerPr>)>,
    ) {
        if serial != self.generation {
            return;
        }
        self.loading = false;
        match result {
            Ok((health, overview, pr)) => {
                self.snapshot.health = health;
                self.snapshot.overview = Some(overview);
                self.snapshot.pr = pr;
                self.error = None;
            }
            Err(peer::Error::Cancelled) => {}
            Err(error) => self.error = Some(error_text(&error)),
        }
    }

    pub(crate) fn apply_tasks(&mut self, serial: u64, result: peer::Result<PeerTasksView>) {
        if serial != self.generation {
            return;
        }
        self.loading = false;
        match result {
            Ok(tasks) => {
                self.snapshot.tasks = tasks;
                self.error = None;
            }
            Err(peer::Error::Cancelled) => {}
            Err(error) => self.error = Some(error_text(&error)),
        }
    }

    pub(crate) fn apply_cleanup(&mut self, serial: u64, result: peer::Result<PeerCleanup>) {
        if serial != self.generation {
            return;
        }
        self.loading = false;
        match result {
            Ok(cleanup) => {
                let prev_scan = self.snapshot.cleanup.as_ref().and_then(|c| c.scan.as_ref());
                if prev_scan != cleanup.scan.as_ref() {
                    self.selected_cleanup_ids = cleanup
                        .items
                        .iter()
                        .filter(|item| item.ticked && item.phone && cleanup.host.is_none())
                        .map(|item| item.id)
                        .collect();
                } else {
                    self.selected_cleanup_ids.retain(|id| {
                        cleanup
                            .items
                            .iter()
                            .any(|item| item.id == *id && item.phone && cleanup.host.is_none())
                    });
                }
                self.snapshot.cleanup = Some(cleanup);
                self.error = None;
            }
            Err(peer::Error::Cancelled) => {}
            Err(error) => self.error = Some(error_text(&error)),
        }
    }

    pub(crate) fn apply_claude(
        &mut self,
        serial: u64,
        result: peer::Result<(Vec<PeerAgentPane>, Vec<PeerClaudeCommand>)>,
    ) {
        if serial != self.generation {
            return;
        }
        self.loading = false;
        match result {
            Ok((agents, commands)) => {
                let valid = self
                    .selected_claude_pane
                    .as_deref()
                    .is_some_and(|pane| agents.iter().any(|agent| agent.pane_id == pane));
                if !valid {
                    self.selected_claude_pane = agents.first().map(|agent| agent.pane_id.clone());
                }
                self.snapshot.agents = agents;
                self.snapshot.claude_commands = commands;
                self.error = None;
            }
            Err(peer::Error::Cancelled) => {}
            Err(error) => self.error = Some(error_text(&error)),
        }
    }

    pub(crate) fn request_confirm(&mut self, confirm: PendingConfirm) {
        self.pending_confirm = Some(confirm);
    }

    pub(crate) fn cancel_confirm(&mut self) {
        self.pending_confirm = None;
    }

    pub(crate) fn take_confirm(&mut self) -> Option<PendingConfirm> {
        self.pending_confirm.take()
    }
}

fn error_text(error: &peer::Error) -> String {
    source::sanitize_text(&error.to_string(), source::MAX_LABEL)
}

type FetchedStatus = (Option<PeerHealth>, PeerOverview, Option<PeerPr>);

enum FetchedSection {
    Claude(peer::Result<(Vec<PeerAgentPane>, Vec<PeerClaudeCommand>)>),
    Cleanup(peer::Result<PeerCleanup>),
    Status(Box<peer::Result<FetchedStatus>>),
    Tasks(peer::Result<PeerTasksView>),
}

fn fetch_section(
    peer: &Peer,
    section: PeerSection,
    secret: Option<&Secret>,
    cancel: &AtomicBool,
) -> FetchedSection {
    match section {
        PeerSection::Status => FetchedSection::Status(Box::new(source::with_peer(
            peer,
            cancel,
            |client, token| {
                let health = match source::fetch_health(client, token, cancel) {
                    Ok(health) => Some(health),
                    Err(peer::Error::Refused { status: 503 }) => None,
                    Err(error) => return Err(error),
                };
                let overview = source::fetch_overview(client, token, cancel)?;
                let pr = source::fetch_pr(client, token, cancel)?;
                Ok((health, overview, pr))
            },
        ))),
        PeerSection::Tasks => {
            FetchedSection::Tasks(source::with_peer(peer, cancel, |client, token| {
                source::fetch_tasks(client, token, secret, cancel)
            }))
        }
        PeerSection::Cleanup => {
            FetchedSection::Cleanup(source::with_peer(peer, cancel, |client, token| {
                source::fetch_cleanup(client, token, secret, cancel)
            }))
        }
        PeerSection::Claude => {
            FetchedSection::Claude(source::with_peer(peer, cancel, |client, token| {
                let agents = source::fetch_agents(client, token, cancel)?;
                let commands = source::fetch_claude_commands(client, token, secret, cancel)?;
                Ok((agents, commands))
            }))
        }
    }
}

impl HerdrWindow {
    /// Opens the Remote PC drawer and loads paired peers off the UI thread.
    pub(crate) fn open_peer_drawer(
        &mut self,
        preferred_host: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        let mut drawer = PeerDrawer::new(Vec::new(), preferred_host.clone());
        drawer.focus = Some(focus.clone());
        drawer.loading = true;
        let (serial, cancel) = drawer.begin_fetch();
        self.peer_drawer = Some(drawer);
        window.focus(&focus, cx);

        let state_dir = crate::preferences::state_dir();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let loaded = executor
                .spawn(async move {
                    if cancel.load(Ordering::Acquire) {
                        return Err(peer::Error::Cancelled);
                    }
                    let Some(dir) = state_dir else {
                        return Ok(Vec::new());
                    };
                    peer::store::load(&dir)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(drawer) = &mut this.peer_drawer else {
                    return;
                };
                if drawer.generation != serial {
                    return;
                }
                drawer.loading = false;
                match loaded {
                    Ok(peers) => {
                        drawer.set_peers(peers, preferred_host.as_deref());
                        if drawer.selected_peer().is_some() {
                            this.refresh_peer_drawer(cx);
                        }
                    }
                    Err(peer::Error::Cancelled) => {}
                    Err(error) => drawer.error = Some(error_text(&error)),
                }
                cx.notify();
            });
        });
        if let Some(drawer) = &mut self.peer_drawer {
            drawer._task = Some(task);
        }
        cx.notify();
    }

    pub(crate) fn close_peer_drawer(&mut self, cx: &mut Context<Self>) {
        if let Some(mut drawer) = self.peer_drawer.take() {
            drawer.cancel_in_flight();
            cx.notify();
        }
    }

    pub(crate) fn peer_drawer_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drawer) = &mut self.peer_drawer
            && drawer.pending_confirm.is_some()
        {
            drawer.cancel_confirm();
            cx.notify();
            return;
        }
        self.close_peer_drawer(cx);
        window.focus(&self.focus, cx);
    }

    pub(crate) fn select_peer_host(&mut self, host: String, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        if drawer.select_peer(host) {
            self.refresh_peer_drawer(cx);
        }
    }

    pub(crate) fn select_peer_section(&mut self, section: PeerSection, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        if drawer.select_section(section) {
            self.refresh_peer_drawer(cx);
        }
    }

    /// Fetches the active section for the selected peer off the UI thread.
    pub(crate) fn refresh_peer_drawer(&mut self, cx: &mut Context<Self>) {
        let secret = self
            .peer_drawer
            .as_ref()
            .and_then(|drawer| drawer.selected_peer())
            .and_then(|peer| {
                cx.try_global::<Secrets>()
                    .and_then(|secrets| secrets.get(&peer.host))
                    .cloned()
            });
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(peer) = drawer.selected_peer().cloned() else {
            drawer.loading = false;
            cx.notify();
            return;
        };
        let section = drawer.section;
        let (serial, cancel) = drawer.begin_fetch();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let fetched = executor
                .spawn(async move { fetch_section(&peer, section, secret.as_ref(), &cancel) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(drawer) = &mut this.peer_drawer else {
                    return;
                };
                match fetched {
                    FetchedSection::Status(result) => drawer.apply_status(serial, *result),
                    FetchedSection::Tasks(result) => drawer.apply_tasks(serial, result),
                    FetchedSection::Cleanup(result) => drawer.apply_cleanup(serial, result),
                    FetchedSection::Claude(result) => drawer.apply_claude(serial, result),
                }
                cx.notify();
            });
        });
        if let Some(drawer) = &mut self.peer_drawer {
            drawer._task = Some(task);
        }
        cx.notify();
    }

    /// Runs a confirmed peer write off the UI thread with the session terminal
    /// secret, updating `Secrets` acceptance/refusal counters and refreshing
    /// the active section on success.
    pub(super) fn run_peer_write<F>(
        &mut self,
        host: String,
        notice: String,
        cx: &mut Context<Self>,
        op: F,
    ) where
        F: FnOnce(
                &peer::link::Client,
                &peer::store::Token,
                &Secret,
                &AtomicBool,
            ) -> peer::Result<serde_json::Value>
            + Send
            + 'static,
    {
        let secret = cx
            .try_global::<Secrets>()
            .and_then(|secrets| secrets.get(&host))
            .cloned();
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(secret) = secret else {
            drawer.error = Some(
                tr("Enter this peer's terminal secret in Settings before running confirmed actions.")
                    .to_owned(),
            );
            cx.notify();
            return;
        };
        let Some(peer) = drawer.peers.iter().find(|p| p.host == host).cloned() else {
            return;
        };
        let (serial, cancel) = drawer.begin_fetch();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move {
                    source::with_peer(&peer, &cancel, |client, token| {
                        op(client, token, &secret, &cancel)
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(drawer) = &mut this.peer_drawer else {
                    return;
                };
                if drawer.generation != serial {
                    return;
                }
                drawer.loading = false;
                match outcome {
                    Ok(_) => {
                        cx.default_global::<Secrets>().accepted(&host);
                        drawer.notice = Some(notice);
                        drawer.error = None;
                        this.refresh_peer_drawer(cx);
                    }
                    Err(peer::Error::SecretRefused) => {
                        let dropped = cx.default_global::<Secrets>().refused(&host);
                        drawer.error = Some(if dropped {
                            tr("That computer refused its terminal secret three times; type it again.")
                                .to_owned()
                        } else {
                            error_text(&peer::Error::SecretRefused)
                        });
                    }
                    Err(peer::Error::Cancelled) => {}
                    Err(error) => {
                        drawer.error = Some(error_text(&error));
                    }
                }
                cx.notify();
            });
        });
        if let Some(drawer) = &mut self.peer_drawer {
            drawer._task = Some(task);
        }
        cx.notify();
    }

    fn confirm_peer_action(&mut self, cx: &mut Context<Self>) {
        let Some(confirm) = self.peer_drawer.as_mut().and_then(PeerDrawer::take_confirm) else {
            return;
        };
        let notice = trf("Confirmed for {}: {}", &[&confirm.host, &confirm.title]);
        match confirm.action {
            ConfirmKind::TaskAction(action) => {
                self.run_peer_write(
                    confirm.host,
                    notice,
                    cx,
                    move |client, token, secret, cancel| {
                        source::send_task_action(client, token, secret, &action, cancel)
                    },
                );
            }
            ConfirmKind::CleanupRemove { ids, scan } => {
                self.run_peer_write(
                    confirm.host,
                    notice,
                    cx,
                    move |client, token, secret, cancel| {
                        source::cleanup_remove(client, token, secret, &scan, &ids, cancel)
                    },
                );
            }
            ConfirmKind::ClaudeSend { confirmed, token } => {
                self.run_peer_write(
                    confirm.host,
                    notice,
                    cx,
                    move |client, peer_token, secret, cancel| {
                        source::claude_command_send(
                            client, peer_token, secret, &token, confirmed, cancel,
                        )
                    },
                );
            }
            ConfirmKind::PrMerge { head_oid, method } => {
                self.run_peer_pr_merge(confirm.host, head_oid, method, notice, cx);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
