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
    http::{self, Handler},
    last_reply::LastReply,
    pane_attach::Attachable,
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
        atomic::{AtomicBool, AtomicU64, Ordering},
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

/// A listener that is serving: its address, the flag that stops it, and the
/// flag its thread sets once it has let go of the port.
#[derive(Debug)]
pub(crate) struct Running {
    pub(crate) address: SocketAddr,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

impl Running {
    /// Whether its thread still serves the port.
    pub(super) fn serving(&self) -> bool {
        !self.done.load(Ordering::Acquire) && !self.stop.load(Ordering::Acquire)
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
    pub(crate) running: Option<Running>,
    pub(crate) settings: Settings,
    pub(crate) store: Arc<Store>,
}

impl Global for Remote {}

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
        (settings, Store::open(state))
    });
    cx.spawn(async move |cx| {
        let (settings, store) = task.await;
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
                running: None,
                settings: settings.clone(),
                store: store.clone(),
            };
            if settings.enabled && remote.error.is_none() {
                match start(settings, store, cx) {
                    Ok(running) => remote.running = Some(running),
                    Err(error) => {
                        tracing::warn!(%error, "Remote control did not start");
                        remote.error = Some(error.to_string());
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
    let saved = cx.background_executor().spawn(async move {
        let _turn = SAVING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if LATEST.load(Ordering::Acquire) != generation {
            return Ok(false);
        }
        to_save.save(&path).map(|()| true)
    });
    cx.spawn(async move |cx| {
        let outcome = saved.await;
        cx.update(|cx| restart(next, previous, generation, outcome, cx));
    })
    .detach();
}

/// Once `next` is saved, restarts the listener with it, unless a newer
/// change came meanwhile.
pub(super) fn restart(
    next: Settings,
    previous: Settings,
    generation: u64,
    saved: super::Result<bool>,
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
    let previous = remote.running.take().map(|running| {
        running.stop.store(true, Ordering::Release);
        running.done
    });
    let store = remote.store.clone();
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        settle(previous, &timer).await;
        cx.update(|cx| bring_up(next, store, generation, cx));
    })
    .detach();
}

/// Waits until the old listener's thread has ended, so its port can be bound.
/// Bounded: past the limit the bind is tried anyway and its error is shown.
async fn settle(done: Option<Arc<AtomicBool>>, timer: &BackgroundExecutor) {
    let Some(done) = done else {
        return;
    };
    let mut waited = Duration::ZERO;
    while !done.load(Ordering::Acquire) && waited < SETTLE_WITHIN {
        timer.timer(SETTLE_STEP).await;
        waited += SETTLE_STEP;
    }
}

/// Starts the listener for `next`, unless a newer change has superseded it.
fn bring_up(next: Settings, store: Arc<Store>, generation: u64, cx: &mut App) {
    let current = cx
        .try_global::<Remote>()
        .is_some_and(|remote| remote.generation == generation);
    if !current || !next.enabled {
        return;
    }
    let started = start(next, store, cx);
    if !cx.has_global::<Remote>() {
        return;
    }
    let remote = cx.global_mut::<Remote>();
    match started {
        Ok(running) => remote.running = Some(running),
        Err(error) => {
            tracing::warn!(%error, "Remote control did not start");
            remote.error = Some(error.to_string());
        }
    }
}

/// Binds the listener, serves it, and answers its calls.
fn start(settings: Settings, store: Arc<Store>, cx: &mut App) -> super::Result<Running> {
    let address = settings.address();
    let listener = http::bind(address)?;
    let (jobs, calls) = mpsc::sync_channel::<Job>(QUEUE);
    let (wake, woken) = async_channel::bounded(1);
    let typing = cx
        .default_global::<crate::claude_commands::TypingLock>()
        .clone();
    let backend = Arc::new(AppBackend::new(jobs, wake));
    let api = Arc::new(Api::new(settings, store, backend).sharing_typing(typing));
    let answering = api.clone();
    let handler = Handler::new(move |request| answering.reply(request, Instant::now(), unix_now()))
        .admitting(move |request| api.admit(request, Instant::now()));
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let (serving, finished) = (stop.clone(), done.clone());
    let spawned = std::thread::Builder::new()
        .name("ofa-remote".into())
        .spawn(move || {
            http::serve(&listener, &handler, &serving);
            finished.store(true, Ordering::Release);
        });
    if let Err(source) = spawned {
        return Err(super::Error::Bind {
            addr: address,
            source,
        });
    }
    let quit = stop.clone();
    cx.on_app_quit(move |_| {
        quit.store(true, Ordering::Release);
        async {}
    })
    .detach();
    tracing::info!(%address, "Remote control listening");
    pump(calls, woken, cx);
    Ok(Running {
        address,
        stop,
        done,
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
            Err(TryRecvError::Empty) => return Some(answered),
            Err(TryRecvError::Disconnected) => return None,
        }
    }
    Some(PER_TICK)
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
