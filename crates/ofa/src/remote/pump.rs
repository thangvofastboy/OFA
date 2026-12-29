//! The app's side of remote control. At start it reads the settings off the UI
//! thread; when they say enabled it binds the listener, serves it on a thread
//! of its own, and answers the web app's calls on the UI thread, a few every
//! tick, from the autopilot's global: the HTTP threads never touch app state,
//! they queue a [`Job`] on a bounded channel and wait up to five seconds.
//! [`apply`] changes the running configuration from the window without a
//! restart: it saves the settings, stops the listener, and starts it again.
pub(super) mod auto_run;
mod jobs;
mod ops;
pub(super) mod peek;

pub(super) use ops::{Answer, Op};

use super::{
    api::{Api, Backend, ClaudeAnswer, ClaudeCall, ClaudeFailure, Failure, Image},
    chat::ChatFeed,
    cleanup, cleanup_auto,
    config::{self, Settings},
    devices::Store,
    devloop,
    http::{self, Handler, Listener},
    last_reply::LastReply,
    pane_attach::Attachable,
    peer_consent::{self, PeerListener},
    phone_profiles::{self, Target},
    pr, tasks,
    terminal::{Input, Screen},
};
use crate::{
    agent_prompt::{Choose, Prompt},
    cleanup::{PhoneRequest, ScanRef},
    controls::Command,
    housekeeping::{
        run::RunId,
        state::{self, SkipReason},
    },
    i18n::tr,
    navigation::OwnedNavigationTarget,
    pull_request::MergeMethod,
};
use gpui::{App, BackgroundExecutor, Global};
use serde_json::Value;
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Calls waiting for the UI thread; more are refused as busy.
const QUEUE: usize = 16;
/// Calls answered in one go on the UI thread.
const PER_TICK: usize = 8;
/// The pause between full batches, so a frame can draw while a burst of calls
/// (typing, a scroll) is answered. An idle pump waits for a call, not a timer.
const BATCH_GAP: Duration = Duration::from_millis(4);
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// How much longer the HTTP thread waits than a job's deadline, so a job the
/// UI thread started in time still has its answer heard.
const ANSWER_GRACE: Duration = Duration::from_millis(500);
/// How long a change waits for the old listener's thread to release its port.
const SETTLE_STEP: Duration = Duration::from_millis(20);
const SETTLE_WITHIN: Duration = Duration::from_secs(3);

/// Where a queued job's answer arrives.
pub(in crate::remote) type Answered = Receiver<Result<Answer, Failure>>;

pub(super) struct Job {
    pub(super) op: Op,
    pub(super) reply: SyncSender<Result<Answer, Failure>>,
    /// After it the phone has been told the app did not answer, so the job is
    /// dropped unrun: a retried request must not type or approve twice.
    pub(super) deadline: Instant,
}

/// The listeners that are serving: their addresses, the flag that stops
/// them, and how many of their threads still hold a port.
#[derive(Debug)]
pub(crate) struct Running {
    pub(crate) address: SocketAddr,
    /// Whether the peer listener serves, or why it does not.
    pub(crate) peer: PeerListener,
    stop: Arc<AtomicBool>,
    live: Arc<AtomicUsize>,
    threads: usize,
}

impl Running {
    /// Whether every one of its threads still serves its port.
    pub(super) fn serving(&self) -> bool {
        self.live.load(Ordering::Acquire) == self.threads && !self.stop.load(Ordering::Acquire)
    }
}

/// Remote control as the app knows it, for the window that shows it.
#[derive(Debug)]
pub(crate) struct Remote {
    /// Saving the last change failed; the watchdog leaves it alone until a
    /// change saves.
    pub(crate) apply_failed: bool,
    /// Why it is not serving, when enabled but unable to.
    pub(crate) error: Option<String>,
    pub(crate) generation: u64,
    pub(crate) path: Option<PathBuf>,
    /// Whether the Settings dialog confirmed the peer link (`peer_consent`).
    pub(crate) peer_confirmed: bool,
    pub(crate) running: Option<Running>,
    pub(crate) settings: Settings,
    pub(crate) store: Arc<Store>,
}

impl Global for Remote {}

impl Remote {
    /// What the peer listener is doing, or that it waits for its confirm.
    pub(crate) fn peer_state(&self) -> PeerListener {
        peer_consent::state(
            &self.settings,
            self.peer_confirmed,
            self.running.as_ref().map(|running| running.peer),
        )
    }
}

/// Binds the listeners again after the peer listener's port failed, as the
/// Settings row's Retry asks. The phones' listener restarts with it, as a
/// watchdog restart does; nothing happens unless the peer listener failed.
pub(crate) fn retry_peer(cx: &mut App) {
    let Some(remote) = cx.try_global::<Remote>() else {
        return;
    };
    if !remote.peer_state().retryable() {
        return;
    }
    let (settings, generation, confirmed) = (
        remote.settings.clone(),
        remote.generation,
        remote.peer_confirmed,
    );
    restart(
        settings.clone(),
        settings,
        generation,
        (Ok(true), confirmed),
        cx,
    );
}

/// Asks the UI thread through the channel.
pub(super) struct AppBackend {
    jobs: SyncSender<Job>,
    /// Tells the pump a call is queued. One pending wake stands for every call
    /// queued before the pump drains, and dropping it with `jobs` ends the pump.
    wake: async_channel::Sender<()>,
    /// claude-swap's profiles and the agents', as last read: the live feed
    /// asks every second, and these are files and Herdr API calls.
    profiles: Arc<std::sync::Mutex<phone_profiles::Cache>>,
}

impl AppBackend {
    pub(super) fn new(jobs: SyncSender<Job>, wake: async_channel::Sender<()>) -> Self {
        Self {
            jobs,
            wake,
            profiles: Arc::default(),
        }
    }

    fn call(&self, op: Op) -> Result<Answer, Failure> {
        self.send(op)?
            .recv_timeout(ANSWER_WITHIN + ANSWER_GRACE)
            .map_err(|_| Failure::Unavailable)?
    }

    /// Queues `op` for the UI thread; its answer comes on the receiver, or
    /// the receiver disconnects when the job is dropped unrun.
    fn send(&self, op: Op) -> Result<Answered, Failure> {
        let (reply, wait) = mpsc::sync_channel(1);
        let deadline = Instant::now() + ANSWER_WITHIN;
        self.jobs
            .try_send(Job {
                op,
                reply,
                deadline,
            })
            .map_err(|_| Failure::Busy)?;
        // Full: a wake is already pending. Closed: the caller's wait says unavailable.
        let _ = self.wake.try_send(());
        Ok(wait)
    }

    /// `op`'s JSON and the Claude agents whose profiles it may carry.
    fn panes(&self, op: Op) -> Result<(Value, Vec<Target>), Failure> {
        match self.call(op)? {
            Answer::Panes(value, targets) => Ok((value, targets)),
            _ => Err(Failure::Unavailable),
        }
    }

    fn json(&self, op: Op) -> Result<Value, Failure> {
        match self.call(op)? {
            Answer::Json(value) => Ok(value),
            _ => Err(Failure::Unavailable),
        }
    }
}

impl Backend for AppBackend {
    fn agents(&self) -> Result<Value, Failure> {
        jobs::agents(self)
    }

    fn decide(&self, ids: &[i64], approve: bool) -> Result<Value, Failure> {
        jobs::decide(self, ids, approve)
    }

    fn overview(&self) -> Result<Value, Failure> {
        jobs::overview(self)
    }

    fn queue(&self) -> Result<Value, Failure> {
        self.json(Op::Queue)
    }

    fn stop(&self) -> Result<Value, Failure> {
        self.json(Op::Stop)
    }

    fn screen(&self, known: Option<&str>, pane_only: bool) -> Result<Option<Screen>, Failure> {
        jobs::screen(self, known, pane_only)
    }

    fn type_in(&self, input: Input, pane: Option<String>) -> Result<Value, Failure> {
        self.type_all_on(vec![input], pane, None)
    }

    fn type_all_on(
        &self,
        inputs: Vec<Input>,
        pane: Option<String>,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        jobs::type_all_on(self, inputs, pane, host)
    }

    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure> {
        self.focus_on(target, None)
    }

    fn focus_on(
        &self,
        target: OwnedNavigationTarget,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        jobs::focus_on(self, target, host)
    }

    fn run(&self, command: Command) -> Result<Value, Failure> {
        self.json(Op::Run(command))
    }

    fn create_tab(&self, name: Option<&str>) -> Result<Value, Failure> {
        jobs::create_tab(self, name)
    }

    fn ask_cleanup(&self) -> Result<Value, Failure> {
        self.json(Op::AskCleanup)
    }

    fn cleanup_view(&self) -> Result<Value, Failure> {
        self.json(Op::CleanupView)
    }

    fn cleanup_remove(&self, request: PhoneRequest) -> Result<u64, cleanup::Error> {
        jobs::cleanup_remove(self, request)
    }

    fn cleanup_cancel(&self, scan: ScanRef) -> Result<(), cleanup::Error> {
        jobs::cleanup_cancel(self, scan)
    }

    fn cleanup_ai_pick(&self) -> Result<Value, cleanup::Error> {
        jobs::cleanup_ai_pick(self)
    }

    fn cleanup_auto_config(&self) -> Result<crate::config::Cleanup, Failure> {
        jobs::cleanup_auto_config()
    }

    fn cleanup_auto_read(&self) -> Result<state::Read, Failure> {
        jobs::cleanup_auto_read()
    }

    fn cleanup_auto_update(
        &self,
        change: &mut dyn FnMut(&mut state::State),
    ) -> cleanup_auto::Saved {
        jobs::cleanup_auto_update(change)
    }

    fn cleanup_auto_write(&self, change: crate::config::AutoChange) -> cleanup_auto::Saved {
        jobs::cleanup_auto_write(change)
    }

    fn cleanup_auto_run(&self, device: &str) -> Result<Result<RunId, SkipReason>, Failure> {
        jobs::cleanup_auto_run(self, device)
    }

    fn cleanup_auto_cancel(&self, run: RunId) -> Result<bool, Failure> {
        jobs::cleanup_auto_cancel(self, run)
    }

    fn cleanup_junk_write(&self, change: crate::config::JunkChange) -> cleanup_auto::Saved {
        jobs::cleanup_junk_write(change)
    }

    fn cleanup_junk_run(&self, device: &str) -> Result<Result<(), SkipReason>, Failure> {
        jobs::cleanup_junk_run(self, device)
    }

    fn peek_targets(
        &self,
        entries: &[super::peek::Entry],
    ) -> Result<Vec<super::peek::Resolved>, Failure> {
        jobs::peek_targets(self, entries)
    }

    fn claude(&self, call: ClaudeCall) -> Result<ClaudeAnswer, ClaudeFailure> {
        jobs::claude(self, call)
    }

    fn tasks(&self, call: tasks::Call) -> Result<Value, tasks::Error> {
        jobs::tasks(self, call)
    }

    fn devloop(&self, call: devloop::Call) -> Result<Value, Failure> {
        jobs::devloop(self, call)
    }

    fn favorite(&self, pane_id: &str, favorite: bool) -> Result<bool, Failure> {
        self.favorite_on(pane_id, favorite, None)
    }

    fn favorite_on(
        &self,
        pane_id: &str,
        favorite: bool,
        host: Option<&str>,
    ) -> Result<bool, Failure> {
        jobs::favorite_on(self, pane_id, favorite, host)
    }

    fn prompt(&self, pane_id: &str) -> Result<Option<Prompt>, Failure> {
        jobs::prompt(self, pane_id)
    }

    fn choose(&self, pane_id: &str, choose: Choose) -> Result<Value, Failure> {
        jobs::choose(self, pane_id, choose)
    }

    fn rename_tab(&self, tab_id: &str, name: &str) -> Result<Value, Failure> {
        self.rename_tab_on(tab_id, name, None)
    }

    fn rename_tab_on(
        &self,
        tab_id: &str,
        name: &str,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        jobs::rename_tab_on(self, tab_id, name, host)
    }

    fn new_worktree(&self, workspace: &str, branch: &str) -> Result<Value, Failure> {
        self.json(Op::NewWorktree {
            branch: branch.to_owned(),
            workspace: workspace.to_owned(),
        })
    }

    fn rename_on(
        &self,
        what: super::tab_rename::Renamed,
        id: &str,
        name: &str,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        jobs::rename_on(self, what, id, name, host)
    }

    fn scroll(&self, lines: i16) -> Result<Value, Failure> {
        self.json(Op::Scroll(lines))
    }

    fn click(
        &self,
        row: u16,
        offset: u32,
        text: &str,
        revision: &str,
        pane_only: bool,
    ) -> Result<Value, Failure> {
        jobs::click(self, row, offset, text, revision, pane_only)
    }

    fn refresh_usage(&self) -> Result<Value, Failure> {
        self.json(Op::RefreshUsage)
    }

    fn paste_file(&self, path: PathBuf, pane: Option<String>) -> Result<Value, Failure> {
        self.json(Op::PasteFile { path, pane })
    }

    fn ports(&self) -> Result<Value, Failure> {
        self.json(Op::Ports)
    }

    fn resolve_confirm(
        &self,
        action: crate::control::Action,
    ) -> Result<Result<super::confirmed::Resolved, super::confirmed::Unconfirmable>, Failure> {
        match self.call(Op::ResolveConfirm(action))? {
            Answer::Confirm(resolved) => Ok(resolved),
            _ => Err(Failure::Unavailable),
        }
    }

    fn run_confirmed(
        &self,
        target: super::confirmed::Confirmed,
        device: &str,
    ) -> Result<Result<(), super::confirmed::Unconfirmable>, Failure> {
        let op = Op::RunConfirmed {
            device: device.to_owned(),
            target,
        };
        match self.call(op)? {
            Answer::RanConfirmed(ran) => Ok(ran),
            _ => Err(Failure::Unavailable),
        }
    }

    fn open_folders(&self) -> Result<Vec<PathBuf>, Failure> {
        let value = self.json(Op::OpenFolders)?;
        serde_json::from_value(value).map_err(|_| Failure::Unavailable)
    }

    fn control(
        &self,
        command: crate::cli::control::ControlCommand,
        context: &crate::control::Context,
        device: &str,
    ) -> crate::Result<crate::control::Output> {
        crate::control::relay_as(Some(crate::control::Via::Remote {
            device: device.to_owned(),
        }));
        let output = crate::control::dispatch(command, context);
        crate::control::relay_as(None);
        output
    }

    fn pull_request(&self) -> Result<Value, Failure> {
        self.json(Op::PullRequest)
    }

    fn pr_log(&self, index: usize) -> Result<Value, pr::Error> {
        jobs::pr_log(self, index)
    }

    fn pr_merge(&self, head: &str, method: MergeMethod, device: &str) -> Result<Value, pr::Error> {
        jobs::pr_merge(self, head, method, device)
    }

    fn attachable(&self) -> Option<Attachable> {
        jobs::attachable(self)
    }

    fn last_reply(&self, pane_id: &str) -> Result<Option<LastReply>, Failure> {
        jobs::last_reply(self, pane_id)
    }

    fn chat(&self, pane_id: &str) -> Result<Option<ChatFeed>, Failure> {
        jobs::chat(self, pane_id)
    }

    fn changes(&self) -> Result<Value, Failure> {
        jobs::changes(self)
    }

    fn send_image(&self, image: Image) -> Result<Value, Failure> {
        self.json(Op::Picture(image))
    }

    fn switch_profile(&self, name: &str) -> Result<Value, Failure> {
        jobs::switch_profile(self, name)
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// Where the settings file is: beside `config-gpui.toml`.
pub(crate) fn settings_path() -> Option<PathBuf> {
    crate::config::Config::path()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.join(config::FILE)))
}

/// Starts remote control once the settings are read. Only the normal app
/// calls it. Without `enabled = true` nothing listens; the window still says
/// how to turn it on.
pub(crate) fn install(cx: &mut App) {
    let path = settings_path();
    let state = crate::preferences::state_dir();
    let loading = path.clone();
    let task = cx.background_executor().spawn(async move {
        let settings = match &loading {
            Some(path) => Settings::load(path),
            None => Ok(Settings::default()),
        };
        let confirmed = match (&settings, &state) {
            (Ok(settings), Some(dir)) => {
                super::remote_confirm_consent::reconcile(settings, dir);
                peer_consent::reconcile(settings, dir)
            }
            _ => false,
        };
        (settings, confirmed, Store::open(state))
    });
    cx.spawn(async move |cx| {
        let (settings, peer_confirmed, store) = task.await;
        let store = Arc::new(store);
        cx.update(|cx| {
            let (settings, error) = match settings {
                Ok(settings) => (settings, None),
                Err(error) => {
                    tracing::warn!(%error, "Remote control settings are not usable");
                    (Settings::default(), Some(error.to_string()))
                }
            };
            let mut remote = Remote {
                apply_failed: false,
                error,
                generation: 0,
                path,
                peer_confirmed,
                running: None,
                settings: settings.clone(),
                store: store.clone(),
            };
            if settings.enabled && remote.error.is_none() {
                match start(settings.clone(), peer_confirmed, store.clone(), cx) {
                    Ok(running) => remote.running = Some(running),
                    Err(error) => {
                        let shown =
                            super::boot_wait::failed(error, settings, peer_confirmed, store, 0, cx);
                        remote.error = Some(shown);
                    }
                }
            }
            cx.set_global(remote);
            super::watchdog::watch(cx);
        });
    })
    .detach();
}

/// Serializes writes of the settings file, so two quick changes cannot land
/// in the wrong order.
static SAVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// The newest change asked for; an older write that waited skips itself.
static LATEST: AtomicU64 = AtomicU64::new(0);

/// Makes `next` the running configuration. It saves `next` to the settings
/// file on a worker, then stops the listener if one runs, and starts again
/// once that thread has let go of the port. A failed save changes nothing
/// that runs, and a newer change supersedes one still saving.
pub(crate) fn apply(next: Settings, cx: &mut App) {
    if !cx.has_global::<Remote>() {
        return;
    }
    let remote = cx.global_mut::<Remote>();
    let Some(path) = remote.path.clone() else {
        remote.error = Some(tr("The settings file could not be located.").to_owned());
        return;
    };
    remote.generation += 1;
    let generation = remote.generation;
    // Shown at once, so a second change made before this one is saved
    // builds on it; put back if the save fails.
    let previous = std::mem::replace(&mut remote.settings, next.clone());
    LATEST.store(generation, Ordering::Release);
    let to_save = next.clone();
    let state = crate::preferences::state_dir();
    let saved = cx.background_executor().spawn(async move {
        let _turn = SAVING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if LATEST.load(Ordering::Acquire) != generation {
            return (Ok(false), false);
        }
        let saved = to_save.save(&path).map(|()| true);
        // Read after the save, so a turn-off clears the confirmation and a
        // confirm the dialog wrote first is seen.
        let confirmed = state
            .as_deref()
            .is_some_and(|dir| peer_consent::reconcile(&to_save, dir));
        // A turn-off, or an unset secret, clears the remote confirm consent.
        if let Some(dir) = state.as_deref() {
            super::remote_confirm_consent::reconcile(&to_save, dir);
        }
        (saved, confirmed)
    });
    cx.spawn(async move |cx| {
        let (outcome, confirmed) = saved.await;
        cx.update(|cx| restart(next, previous, generation, (outcome, confirmed), cx));
    })
    .detach();
}

/// The Settings dialog's confirm of the peer link: keeps the confirmation
/// off the UI thread, then applies `next`. A config edit alone never turns
/// the peer listener on, as only this writes the confirmation.
/// Keeps the Settings dialog's confirmation of `allow_remote_confirm` off
/// the UI thread, then applies `next`. Only this writes it, so a config edit
/// alone never turns remote confirms on.
pub(crate) fn confirm_remote_confirm(next: Settings, cx: &mut App) {
    let Some(dir) = crate::preferences::state_dir() else {
        if cx.has_global::<Remote>() {
            cx.global_mut::<Remote>().error = Some(super::Error::NoStateDirectory.to_string());
        }
        return;
    };
    let kept = cx
        .background_executor()
        .spawn(async move { super::remote_confirm_consent::set_confirmed(&dir, true) });
    cx.spawn(async move |cx| {
        let kept = kept.await;
        cx.update(|cx| match kept {
            Ok(()) => apply(next, cx),
            Err(error) => {
                tracing::warn!(%error, "The remote confirm switch's confirmation was not kept");
                if cx.has_global::<Remote>() {
                    cx.global_mut::<Remote>().error = Some(error.to_string());
                }
            }
        });
    })
    .detach();
}

pub(crate) fn confirm_peer_link(next: Settings, cx: &mut App) {
    let Some(dir) = crate::preferences::state_dir() else {
        if cx.has_global::<Remote>() {
            cx.global_mut::<Remote>().error = Some(super::Error::NoStateDirectory.to_string());
        }
        return;
    };
    let kept = cx
        .background_executor()
        .spawn(async move { peer_consent::set_confirmed(&dir, true) });
    cx.spawn(async move |cx| {
        let kept = kept.await;
        cx.update(|cx| match kept {
            Ok(()) => apply(next, cx),
            Err(error) => {
                tracing::warn!(%error, "The peer link's confirmation was not kept");
                if cx.has_global::<Remote>() {
                    cx.global_mut::<Remote>().error = Some(error.to_string());
                }
            }
        });
    })
    .detach();
}

/// Once `next` is saved, restarts the listener with it, unless a newer
/// change came meanwhile.
pub(super) fn restart(
    next: Settings,
    previous: Settings,
    generation: u64,
    (saved, peer_confirmed): (super::Result<bool>, bool),
    cx: &mut App,
) {
    if !cx.has_global::<Remote>() {
        return;
    }
    let remote = cx.global_mut::<Remote>();
    if remote.generation != generation {
        return;
    }
    match saved {
        Ok(true) => {}
        Ok(false) => return,
        Err(error) => {
            tracing::warn!(%error, "Remote control settings were not saved");
            remote.apply_failed = true;
            remote.error = Some(error.to_string());
            remote.settings = previous;
            return;
        }
    }
    remote.apply_failed = false;
    remote.error = None;
    remote.peer_confirmed = peer_confirmed;
    let previous = remote.running.take().map(|running| {
        running.stop.store(true, Ordering::Release);
        running.live
    });
    let store = remote.store.clone();
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        settle(previous, &timer).await;
        cx.update(|cx| bring_up(next, store, generation, cx));
    })
    .detach();
}

/// Waits until the old listeners' threads have ended, so their ports can be
/// bound. Bounded: past the limit the bind is tried anyway and its error is
/// shown.
async fn settle(live: Option<Arc<AtomicUsize>>, timer: &BackgroundExecutor) {
    let Some(live) = live else {
        return;
    };
    let mut waited = Duration::ZERO;
    while live.load(Ordering::Acquire) > 0 && waited < SETTLE_WITHIN {
        timer.timer(SETTLE_STEP).await;
        waited += SETTLE_STEP;
    }
}

/// Starts the listener for `next`, unless a newer change has superseded it.
fn bring_up(next: Settings, store: Arc<Store>, generation: u64, cx: &mut App) {
    let Some(confirmed) = cx
        .try_global::<Remote>()
        .filter(|remote| remote.generation == generation)
        .map(|remote| remote.peer_confirmed)
    else {
        return;
    };
    if !next.enabled {
        return;
    }
    let started = start(next.clone(), confirmed, store.clone(), cx);
    let started = started
        .map_err(|error| super::boot_wait::failed(error, next, confirmed, store, generation, cx));
    if !cx.has_global::<Remote>() {
        return;
    }
    let remote = cx.global_mut::<Remote>();
    match started {
        Ok(running) => remote.running = Some(running),
        Err(shown) => remote.error = Some(shown),
    }
}

/// The listeners bound so far, each with its address and tag.
type Bound = Vec<(std::net::TcpListener, SocketAddr, Listener)>;

/// Binds `wanted`. The phone listener failing fails it all; the peer
/// listener failing is logged, said in its state, and leaves the phones'.
pub(super) fn bind_all(
    wanted: Vec<(SocketAddr, Listener)>,
) -> super::Result<(Bound, PeerListener)> {
    let mut bound = Vec::new();
    let mut peer = PeerListener::Off;
    for (at, tag) in wanted {
        match (http::bind(at), tag) {
            (Ok(listener), _) => {
                if tag == Listener::Peer {
                    peer = PeerListener::Serving { address: at };
                }
                bound.push((listener, at, tag));
            }
            (Err(error), Listener::Peer) => {
                tracing::warn!(%error, "The peer listener did not start");
                let kind = match &error {
                    super::Error::Bind { source, .. } => source.kind(),
                    _ => std::io::ErrorKind::Other,
                };
                peer = PeerListener::Failed {
                    address: at,
                    reason: kind.into(),
                };
            }
            (Err(error), Listener::Main) => return Err(error),
        }
    }
    Ok((bound, peer))
}

/// Binds the listeners, serves each on a thread of its own, and answers
/// their calls. The phone listener failing fails the start; the peer
/// listener failing leaves the phones served and is said in `Running`.
pub(super) fn start(
    settings: Settings,
    peer_confirmed: bool,
    store: Arc<Store>,
    cx: &mut App,
) -> super::Result<Running> {
    let address = settings.address();
    let (bound, mut peer) = bind_all(peer_consent::listeners(&settings, peer_confirmed))?;
    let (jobs, calls) = mpsc::sync_channel::<Job>(QUEUE);
    let (wake, woken) = async_channel::bounded(1);
    let typing = cx
        .default_global::<crate::claude_commands::TypingLock>()
        .clone();
    let backend = Arc::new(AppBackend::new(jobs, wake));
    let api = Api::new(settings, store, backend).sharing_typing(typing);
    // Only a headless launch has a login to wait for.
    #[cfg(target_os = "linux")]
    let api = api.waiting_on(cx.try_global::<super::headless::Login>().cloned());
    let api = Arc::new(api);
    let answering = api.clone();
    let handler = Handler::new(move |request| answering.reply(request, Instant::now(), unix_now()))
        .admitting(move |request| api.admit(request, Instant::now()));
    let stop = Arc::new(AtomicBool::new(false));
    let live = Arc::new(AtomicUsize::new(0));
    // The phone listener comes first, so its failure stops before the peer's.
    for (listener, at, tag) in bound {
        let (handler, serving, finished) = (handler.clone(), stop.clone(), live.clone());
        // Each listener counts its own connections per address.
        let peers = Arc::new(http::Peers::default());
        live.fetch_add(1, Ordering::AcqRel);
        let name = match tag {
            Listener::Main => "ofa-remote",
            Listener::Peer => "ofa-remote-peer",
        };
        let spawned = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                http::serve(&listener, tag, &peers, &handler, &serving);
                finished.fetch_sub(1, Ordering::AcqRel);
            });
        match (spawned, tag) {
            (Ok(_), Listener::Main) => tracing::info!(address = %at, "Remote control listening"),
            (Ok(_), Listener::Peer) => {
                tracing::info!(address = %at, "Remote control listening for a peer");
            }
            (Err(source), Listener::Main) => {
                live.fetch_sub(1, Ordering::AcqRel);
                stop.store(true, Ordering::Release);
                return Err(super::Error::Bind { addr: at, source });
            }
            (Err(error), Listener::Peer) => {
                live.fetch_sub(1, Ordering::AcqRel);
                tracing::warn!(%error, "The peer listener did not start");
                peer = PeerListener::Failed {
                    address: at,
                    reason: error.kind().into(),
                };
            }
        }
    }
    let quit = stop.clone();
    cx.on_app_quit(move |_| {
        quit.store(true, Ordering::Release);
        async {}
    })
    .detach();
    pump(calls, woken, cx);
    let threads = live.load(Ordering::Acquire);
    Ok(Running {
        address,
        peer,
        stop,
        live,
        threads,
    })
}

/// Answers calls on the UI thread as they are queued. It sleeps until a call
/// wakes it, so an idle phone, or none, costs the UI thread nothing.
pub(super) fn pump(calls: Receiver<Job>, woken: async_channel::Receiver<()>, cx: &mut App) {
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let mut backlog = false;
        loop {
            if backlog {
                // A full batch may leave calls whose wake it already took.
                timer.timer(BATCH_GAP).await;
            } else if woken.recv().await.is_err() {
                // The backend, and every caller with it, is gone.
                break;
            }
            // Once the listener has stopped, its sender is gone and so is our work.
            match cx.update(|cx| drain(&calls, cx)) {
                None => break,
                Some(answered) => backlog = answered == PER_TICK,
            }
        }
    })
    .detach();
}

/// Answers the calls queued for this tick, and says how many. None once the
/// listener that sent them has gone.
fn drain(calls: &Receiver<Job>, cx: &mut App) -> Option<usize> {
    for answered in 0..PER_TICK {
        match next_job(calls, Instant::now()) {
            Ok(job) => {
                let result = ops::run(job.op, cx);
                // The HTTP thread may have given up already.
                let _ = job.reply.send(result);
            }
            Err(TryRecvError::Empty) => return Some(woke(answered, cx)),
            Err(TryRecvError::Disconnected) => return None,
        }
    }
    Some(woke(PER_TICK, cx))
}

/// A phone reads what the windows' ticks refresh, such as the terminal, so
/// a call keeps them at their fast pace even with no frames drawn.
fn woke(answered: usize, cx: &App) -> usize {
    if answered > 0 {
        crate::window::wake_ticks(cx);
    }
    answered
}

/// The next job still worth running; ones past their deadline are dropped
/// unrun, since the phone was already told the app did not answer.
pub(super) fn next_job(calls: &Receiver<Job>, now: Instant) -> Result<Job, TryRecvError> {
    loop {
        let job = calls.try_recv()?;
        if now < job.deadline {
            return Ok(job);
        }
    }
}

/// The link a phone's camera opens to pair: the address with the code in the
/// fragment, which a browser never sends to the server and which is gone from
/// the address bar as soon as the page pairs.
pub(crate) fn pairing_url(address: SocketAddr, digits: &str) -> String {
    format!("{}/#code={digits}", url(address))
}

/// A phone-readable description of where remote control listens.
pub(crate) fn url(address: SocketAddr) -> String {
    match address {
        SocketAddr::V4(address) => format!("http://{address}"),
        SocketAddr::V6(address) => format!("http://[{}]:{}", address.ip(), address.port()),
    }
}
