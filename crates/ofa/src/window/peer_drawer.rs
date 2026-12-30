//! The Remote PC drawer on the window's right: picks a paired peer computer
//! and a section (Status, Tasks, Clean up, Claude), fetches snapshots off the
//! UI thread through `remote::peer::source`, and renders strictly from
//! prepared state. Destructive or outward peer actions open an in-drawer
//! confirmation naming the peer host and the exact bounded, sanitized text;
//! they are never confirmed through the control socket or CLI flags.
mod cached;
mod claude;
mod cleanup;
mod display;
mod shell;
mod status;
mod tasks;
mod write;

use super::HerdrWindow;
use crate::{
    i18n::{tr, trk},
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
pub(crate) use cached::DrawerView;
use display::error_text;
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
    /// The button that closes the prompt without acting.
    pub(crate) cancel_label: &'static str,
    /// The button that runs the action.
    pub(crate) confirm_label: &'static str,
    pub(crate) detail: String,
    pub(crate) host: String,
    pub(crate) title: String,
    /// Set for a destructive action: the prompt turns the danger colour and
    /// shows this line.
    pub(crate) warning: Option<String>,
}

impl PendingConfirm {
    pub(crate) fn new(host: &str, title: &str, action_text: &str, action: ConfirmKind) -> Self {
        let host = source::sanitize_text(host.trim(), 80);
        let title = source::sanitize_text(title.trim(), source::MAX_LABEL);
        let detail = source::format_confirm(&host, action_text);
        Self {
            action,
            cancel_label: tr("Cancel"),
            confirm_label: tr("Confirm"),
            detail,
            host,
            title,
            warning: None,
        }
    }

    /// Names the two buttons after what they do.
    pub(crate) fn labels(mut self, cancel: &'static str, confirm: &'static str) -> Self {
        self.cancel_label = cancel;
        self.confirm_label = confirm;
        self
    }

    /// Marks the action destructive, with the line that says why.
    pub(crate) fn warn(mut self, warning: &str) -> Self {
        self.warning = Some(source::sanitize_text(warning.trim(), source::MAX_LABEL));
        self
    }

    pub(crate) fn danger(&self) -> bool {
        self.warning.is_some()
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

/// A confirmed write running on a peer. Fetches, refreshes and section
/// switches never drop it; the drawer's other actions wait while it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunningWrite {
    pub(crate) host: String,
    pub(crate) title: String,
}

/// How the last confirmed write ended. It stays shown until another write
/// starts or another peer is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WriteOutcome {
    Done(String),
    Failed(String),
}

/// Prepared state rendered by the Remote PC drawer.
pub(crate) struct PeerDrawer {
    cancelled: Arc<AtomicBool>,
    pub(crate) error: Option<String>,
    pub(crate) focus: Option<FocusHandle>,
    generation: u64,
    /// Sections whose data came in at least once for the selected peer.
    pub(crate) loaded: HashSet<PeerSection>,
    pub(crate) loading: bool,
    /// Peer chip labels, sanitized once when the list arrives.
    pub(crate) peer_labels: Vec<String>,
    pub(crate) peers: Vec<Peer>,
    pub(crate) pending_confirm: Option<PendingConfirm>,
    /// A Scan asked of the peer has not answered yet.
    pub(crate) scanning: bool,
    pub(crate) section: PeerSection,
    pub(crate) selected_claude_pane: Option<String>,
    pub(crate) selected_cleanup_ids: HashSet<usize>,
    pub(crate) selected_host: Option<String>,
    pub(crate) snapshot: PeerSnapshot,
    /// The last refresh failed, so the data shown is from before it.
    pub(crate) stale: bool,
    pub(crate) write: Option<RunningWrite>,
    pub(crate) write_outcome: Option<WriteOutcome>,
    _task: Option<Task<()>>,
}

fn peer_labels(peers: &[Peer]) -> Vec<String> {
    peers
        .iter()
        .map(|peer| {
            let label = source::sanitize_text(&peer.name, 48);
            if label.trim().is_empty() {
                source::sanitize_text(&peer.host, 48)
            } else {
                label
            }
        })
        .collect()
}

impl PeerDrawer {
    pub(crate) fn new(peers: Vec<Peer>, selected_host: Option<String>) -> Self {
        let selected_host = selected_host
            .filter(|host| peers.iter().any(|peer| &peer.host == host))
            .or_else(|| peers.first().map(|peer| peer.host.clone()));
        let peer_labels = peer_labels(&peers);
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            error: None,
            focus: None,
            generation: 0,
            loaded: HashSet::new(),
            loading: false,
            peer_labels,
            peers,
            pending_confirm: None,
            scanning: false,
            section: PeerSection::default(),
            selected_claude_pane: None,
            selected_cleanup_ids: HashSet::new(),
            selected_host,
            snapshot: PeerSnapshot::default(),
            stale: false,
            write: None,
            write_outcome: None,
            _task: None,
        }
    }

    pub(crate) fn selected_peer(&self) -> Option<&Peer> {
        let host = self.selected_host.as_deref()?;
        self.peers.iter().find(|peer| peer.host == host)
    }

    /// Whether a confirmed write runs; the drawer's other actions wait.
    pub(crate) fn writing(&self) -> bool {
        self.write.is_some()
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

    /// Signals cancellation to the current background fetch and drops its
    /// task. A running write is not a fetch and keeps going.
    pub(crate) fn cancel_in_flight(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.generation = self.generation.wrapping_add(1);
        self._task = None;
        self.loading = false;
        self.scanning = false;
    }

    /// Forgets everything shown for the previous peer.
    fn clear_peer_state(&mut self) {
        self.cancel_in_flight();
        self.snapshot = PeerSnapshot::default();
        self.loaded.clear();
        self.stale = false;
        self.selected_claude_pane = None;
        self.selected_cleanup_ids.clear();
        self.error = None;
        self.write_outcome = None;
        self.pending_confirm = None;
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
        self.peer_labels = peer_labels(&peers);
        self.peers = peers;
        self.selected_host = keep;
        if changed {
            self.clear_peer_state();
        }
    }

    /// Selects another paired peer, cancelling the prior request and clearing
    /// stale data and confirmations from the previous peer. Refused while a
    /// write runs.
    pub(crate) fn select_peer(&mut self, host: String) -> bool {
        if self.writing() || self.selected_host.as_deref() == Some(host.as_str()) {
            return false;
        }
        if !self.peers.iter().any(|peer| peer.host == host) {
            return false;
        }
        self.selected_host = Some(host);
        self.clear_peer_state();
        true
    }

    /// Switches the active section, cancelling the prior request and clearing
    /// any pending confirmation from the previous section. Refused while a
    /// write runs.
    pub(crate) fn select_section(&mut self, section: PeerSection) -> bool {
        if self.writing() || self.section == section {
            return false;
        }
        self.cancel_in_flight();
        self.section = section;
        self.error = None;
        self.stale = false;
        self.pending_confirm = None;
        true
    }

    /// Takes a fetch's result when it is still the current one, keeping the
    /// data shown before a failed refresh and marking it stale.
    fn settle<T>(
        &mut self,
        serial: u64,
        section: PeerSection,
        result: peer::Result<T>,
    ) -> Option<T> {
        if serial != self.generation {
            return None;
        }
        self.loading = false;
        self.scanning = false;
        match result {
            Ok(value) => {
                self.loaded.insert(section);
                self.error = None;
                self.stale = false;
                Some(value)
            }
            Err(peer::Error::Cancelled) => None,
            Err(error) => {
                self.error = Some(error_text(&error));
                self.stale = self.loaded.contains(&section);
                None
            }
        }
    }

    pub(crate) fn apply_status(
        &mut self,
        serial: u64,
        result: peer::Result<(Option<PeerHealth>, PeerOverview, Option<PeerPr>)>,
    ) {
        let Some((health, overview, pr)) = self.settle(serial, PeerSection::Status, result) else {
            return;
        };
        self.snapshot.health = health;
        self.snapshot.overview = Some(overview);
        self.snapshot.pr = pr;
    }

    pub(crate) fn apply_tasks(&mut self, serial: u64, result: peer::Result<PeerTasksView>) {
        if let Some(tasks) = self.settle(serial, PeerSection::Tasks, result) {
            self.snapshot.tasks = tasks;
        }
    }

    pub(crate) fn apply_cleanup(&mut self, serial: u64, result: peer::Result<PeerCleanup>) {
        let Some(cleanup) = self.settle(serial, PeerSection::Cleanup, result) else {
            return;
        };
        let removable = cleanup.host.is_none();
        let prev_scan = self.snapshot.cleanup.as_ref().and_then(|c| c.scan.as_ref());
        if prev_scan != cleanup.scan.as_ref() {
            self.selected_cleanup_ids = cleanup
                .items
                .iter()
                .filter(|item| item.ticked && item.phone && removable)
                .map(|item| item.id)
                .collect();
        } else {
            self.selected_cleanup_ids.retain(|id| {
                removable
                    && cleanup
                        .items
                        .iter()
                        .any(|item| item.id == *id && item.phone)
            });
        }
        self.snapshot.cleanup = Some(cleanup);
    }

    pub(crate) fn apply_claude(
        &mut self,
        serial: u64,
        result: peer::Result<(Vec<PeerAgentPane>, Vec<PeerClaudeCommand>)>,
    ) {
        let Some((agents, commands)) = self.settle(serial, PeerSection::Claude, result) else {
            return;
        };
        let valid = self
            .selected_claude_pane
            .as_deref()
            .is_some_and(|pane| agents.iter().any(|agent| agent.pane_id == pane));
        if !valid {
            self.selected_claude_pane = agents.first().map(|agent| agent.pane_id.clone());
        }
        self.snapshot.agents = agents;
        self.snapshot.claude_commands = commands;
    }

    /// Opens a confirmation, unless a write already runs.
    pub(crate) fn request_confirm(&mut self, confirm: PendingConfirm) {
        if !self.writing() {
            self.pending_confirm = Some(confirm);
        }
    }

    pub(crate) fn cancel_confirm(&mut self) {
        self.pending_confirm = None;
    }

    pub(crate) fn take_confirm(&mut self) -> Option<PendingConfirm> {
        self.pending_confirm.take()
    }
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
        if drawer.writing() {
            return;
        }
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
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
