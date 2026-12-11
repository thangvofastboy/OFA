//! The app's side of remote control. At start it reads the settings off the UI
//! thread; when they say enabled it binds the listener, serves it on a thread
//! of its own, and answers the web app's calls on the UI thread, a few every
//! tick, from the autopilot's global: the HTTP threads never touch app state,
//! they queue a [`Job`] on a bounded channel and wait up to five seconds.
//! [`apply`] changes the running configuration from the window without a
//! restart: it saves the settings, stops the listener, and starts it again.
use super::{
    api::{Api, Backend, Failure, Image},
    chat::{self, ChatFeed},
    config::{self, Settings},
    desk,
    devices::Store,
    http::{self, Handler},
    last_reply::{self, LastReply},
    pane_attach::{Attachable, pane_get},
    pr::{CheckLogTarget, PhoneMergeTarget, parse_merge_method},
    screen,
    terminal::{Input, Screen},
    watchdog::{Action, POLL_INTERVAL, Watchdog, probe},
};
use crate::{
    agent_prompt::{Choose, Prompt},
    controls::Command,
    i18n::{tr, trf},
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
/// Calls answered per tick.
const PER_TICK: usize = 8;
const TICK: Duration = Duration::from_millis(50);
/// The tick while a phone is asking, and how long after its last call that
/// lasts: long enough to answer a burst (typing, a scroll) within a frame,
/// short enough that the live feed's call each second does not keep the UI
/// thread waking a hundred times a second.
const BUSY_TICK: Duration = Duration::from_millis(10);
const BUSY_FOR: Duration = Duration::from_millis(1500);
/// How long claude-swap's profiles are reused before they are read again.
const PROFILES_FOR: Duration = Duration::from_secs(10);
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// How much longer the HTTP thread waits than a job's deadline, so a job the
/// UI thread started in time still has its answer heard.
const ANSWER_GRACE: Duration = Duration::from_millis(500);
/// How long a change waits for the old listener's thread to release its port.
const SETTLE_STEP: Duration = Duration::from_millis(20);
const SETTLE_WITHIN: Duration = Duration::from_secs(3);

pub(super) enum Op {
    Agents,
    AnswerPrompt {
        pane: String,
        choose: Choose,
    },
    AskCleanup,
    Attachable,
    Checkout,
    Click {
        row: u16,
        offset: u32,
        text: String,
        revision: String,
        pane_only: bool,
    },
    Decide {
        ids: Vec<i64>,
        approve: bool,
    },
    Favorite {
        pane_id: String,
        favorite: bool,
    },
    Flash(String),
    Focus(OwnedNavigationTarget),
    Overview,
    PrCheckTarget(usize),
    PrMergeTarget {
        head: String,
        method: MergeMethod,
    },
    Prompt(String),
    Queue,
    PasteFile {
        path: PathBuf,
        pane: Option<String>,
    },
    Picture(Image),
    Ports,
    PullRequest,
    RefreshUsage,
    RenameTab {
        name: String,
        tab_id: String,
    },
    Run(Command),
    Screen {
        known: Option<String>,
        pane_only: bool,
    },
    Scroll(i16),
    Stop,
    TypeIn {
        input: Input,
        pane: Option<String>,
    },
}

/// What the UI thread answers: JSON for most calls, the terminal for screens.
pub(super) enum Answer {
    Attachable(Option<Attachable>),
    CheckTarget(CheckLogTarget),
    /// The focused workspace's checkout, when this client may run Git in it.
    Checkout(Option<crate::pull_request::Input>),
    Json(Value),
    MergeTarget(Box<PhoneMergeTarget>),
    Prompt(Option<Prompt>),
    Screen(Option<Screen>),
}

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

/// Remote control as the app knows it, for the window that shows it.
#[derive(Debug)]
pub(crate) struct Remote {
    /// Why it is not serving, when enabled but unable to.
    pub(crate) error: Option<String>,
    pub(crate) generation: u64,
    pub(crate) path: Option<PathBuf>,
    pub(crate) running: Option<Running>,
    pub(crate) settings: Settings,
    pub(crate) store: Arc<Store>,
    pub(super) watchdog: Watchdog,
}

impl Global for Remote {}

/// Asks the UI thread through the channel.
pub(super) struct AppBackend {
    jobs: SyncSender<Job>,
    /// claude-swap's profiles as last read, and when: the live feed asks for
    /// the overview every second, and these are files.
    profiles: std::sync::Mutex<Option<(Instant, Value)>>,
}

impl AppBackend {
    pub(super) fn new(jobs: SyncSender<Job>) -> Self {
        Self {
            jobs,
            profiles: std::sync::Mutex::new(None),
        }
    }

    fn call(&self, op: Op) -> Result<Answer, Failure> {
        let (reply, wait) = mpsc::sync_channel(1);
        let deadline = Instant::now() + ANSWER_WITHIN;
        self.jobs
            .try_send(Job {
                op,
                reply,
                deadline,
            })
            .map_err(|_| Failure::Busy)?;
        wait.recv_timeout(ANSWER_WITHIN + ANSWER_GRACE)
            .map_err(|_| Failure::Unavailable)?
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
        self.json(Op::Agents)
    }

    fn decide(&self, ids: &[i64], approve: bool) -> Result<Value, Failure> {
        self.json(Op::Decide {
            ids: ids.to_vec(),
            approve,
        })
    }

    fn favorite(&self, pane_id: &str, favorite: bool) -> Result<Value, Failure> {
        self.json(Op::Favorite {
            pane_id: pane_id.to_owned(),
            favorite,
        })
    }

    fn prompt(&self, pane_id: &str) -> Result<Option<Prompt>, Failure> {
        match self.call(Op::Prompt(pane_id.to_owned()))? {
            Answer::Prompt(prompt) => Ok(prompt),
            _ => Err(Failure::Unavailable),
        }
    }

    fn answer_prompt(&self, pane_id: &str, choose: Choose) -> Result<Value, Failure> {
        self.json(Op::AnswerPrompt {
            pane: pane_id.to_owned(),
            choose,
        })
    }

    fn pr_log(&self, index: usize) -> Result<Value, Failure> {
        let Answer::CheckTarget(target) = self.call(Op::PrCheckTarget(index))? else {
            return Err(Failure::Unavailable);
        };
        let raw = crate::github::check_log::job_log(
            &target.token,
            &target.owner,
            &target.repo,
            target.job,
        )
        .map_err(|error| Failure::Refused(error.to_string()))?;
        let (excerpt, truncated) = crate::github::check_log::excerpt(&raw);
        Ok(serde_json::json!({
            "check": target.check,
            "excerpt": excerpt,
            "truncated": truncated,
        }))
    }

    fn pr_merge(&self, head: &str, method: &str, device: &str) -> Result<Value, Failure> {
        let method = parse_merge_method(method)
            .ok_or_else(|| Failure::Refused("Unsupported merge method".to_owned()))?;
        let Answer::MergeTarget(target) = self.call(Op::PrMergeTarget {
            head: head.to_owned(),
            method,
        })?
        else {
            return Err(Failure::Unavailable);
        };
        let outcome =
            crate::pr_actions::merge_blocking(&target.target, method, &target.token, &target.gate)
                .map_err(|error| Failure::Refused(error.to_string()))?;
        let number = target.number.to_string();
        let _ = self.call(Op::Flash(trf("Merged #{} from {}", &[&number, &device])));
        Ok(serde_json::json!({
            "merged": true,
            "message": outcome.message,
        }))
    }

    /// The overview, with claude-swap's profiles read here on the HTTP
    /// thread: they are files, which the UI thread must not wait on.
    fn overview(&self) -> Result<Value, Failure> {
        let mut overview = self.json(Op::Overview)?;
        let mut cached = self
            .profiles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let fresh = cached
            .as_ref()
            .filter(|(at, _)| at.elapsed() < PROFILES_FOR)
            .map(|(_, value)| value.clone());
        overview["profiles"] = fresh.unwrap_or_else(|| {
            let value = profiles();
            *cached = Some((Instant::now(), value.clone()));
            value
        });
        Ok(overview)
    }

    fn queue(&self) -> Result<Value, Failure> {
        self.json(Op::Queue)
    }

    fn stop(&self) -> Result<Value, Failure> {
        self.json(Op::Stop)
    }

    fn screen(&self, known: Option<&str>, pane_only: bool) -> Result<Option<Screen>, Failure> {
        let known = known.map(str::to_owned);
        match self.call(Op::Screen { known, pane_only })? {
            Answer::Screen(screen) => Ok(screen),
            _ => Err(Failure::Unavailable),
        }
    }

    fn type_in(&self, input: Input, pane: Option<String>) -> Result<Value, Failure> {
        self.json(Op::TypeIn { input, pane })
    }

    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure> {
        self.json(Op::Focus(target))
    }

    fn run(&self, command: Command) -> Result<Value, Failure> {
        self.json(Op::Run(command))
    }

    fn ask_cleanup(&self) -> Result<Value, Failure> {
        self.json(Op::AskCleanup)
    }

    fn rename_tab(&self, tab_id: &str, name: &str) -> Result<Value, Failure> {
        self.json(Op::RenameTab {
            name: name.to_owned(),
            tab_id: tab_id.to_owned(),
        })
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
        self.json(Op::Click {
            row,
            offset,
            text: text.to_owned(),
            revision: revision.to_owned(),
            pane_only,
        })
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

    fn attachable(&self) -> Option<Attachable> {
        match self.call(Op::Attachable) {
            Ok(Answer::Attachable(attachable)) => attachable,
            _ => None,
        }
    }

    /// Asks the UI thread only for the focused window's daemon socket; the
    /// daemon and the transcript are read here, off it.
    fn last_reply(&self, pane_id: &str) -> Result<Option<LastReply>, Failure> {
        // Busy or unanswered is said as such, not as a pane that is not here.
        let Answer::Attachable(Some(focus)) = self.call(Op::Attachable)? else {
            return Err(Failure::Refused(
                "Only an agent on this computer can be read aloud".to_owned(),
            ));
        };
        let pane = pane_get(&focus.socket, pane_id)?;
        let Ok(home) = crate::config::home() else {
            return Ok(None);
        };
        let roots = crate::claude_session::allowed_roots(crate::cost::claude_roots(), &home);
        let read = crate::claude_session::session_of(&pane)
            .map_err(last_reply::Error::from)
            .and_then(|session| last_reply::read(&roots, &session));
        last_reply::answer(read)
    }

    fn chat(&self, pane_id: &str) -> Result<Option<ChatFeed>, Failure> {
        let Answer::Attachable(Some(focus)) = self.call(Op::Attachable)? else {
            return Err(Failure::Refused(
                "Only an agent on this computer can be read".to_owned(),
            ));
        };
        let pane = pane_get(&focus.socket, pane_id)?;
        let Ok(home) = crate::config::home() else {
            return Ok(None);
        };
        let roots = crate::claude_session::allowed_roots(crate::cost::claude_roots(), &home);
        let read = crate::claude_session::session_of(&pane)
            .map_err(last_reply::Error::from)
            .and_then(|session| chat::read(&roots, &session));
        chat::answer(read)
    }

    /// Asks the UI thread only for the checkout; Git runs here, off it.
    fn changes(&self) -> Result<Value, Failure> {
        let Answer::Checkout(Some(input)) = self.call(Op::Checkout)? else {
            return Err(Failure::Refused(
                tr("No local Git checkout is focused.").into(),
            ));
        };
        let changes =
            crate::review::changes(&input).map_err(|error| Failure::Refused(error.to_string()))?;
        serde_json::to_value(changes).map_err(|_| Failure::Unavailable)
    }

    fn send_image(&self, image: Image) -> Result<Value, Failure> {
        self.json(Op::Picture(image))
    }

    /// Runs claude-swap here, off the UI thread: it starts a process and waits.
    fn switch_profile(&self, name: &str) -> Result<Value, Failure> {
        let home = crate::config::home().map_err(|error| Failure::Refused(error.to_string()))?;
        let swap_js = crate::claude_swap::find_swap_js(
            &home,
            std::env::var_os("CLAUDE_SWAP_JS")
                .as_deref()
                .map(std::path::Path::new),
        );
        crate::claude_swap::switch(&home, name, swap_js.as_deref())
            .map_err(|error| Failure::Refused(error.to_string()))?;
        // The next overview shows the switch, not the cached profile list.
        *self
            .profiles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        Ok(serde_json::json!({ "current": name }))
    }
}

/// claude-swap's profiles and the one in use, or null without claude-swap.
/// Names, quota and remarks only; a profile's credentials are never read.
fn profiles() -> Value {
    let Ok(home) = crate::config::home() else {
        return Value::Null;
    };
    let profiles = crate::claude_swap::profiles(&home);
    if profiles.is_empty() {
        return Value::Null;
    }
    let list: Vec<Value> = profiles
        .iter()
        .map(|profile| {
            serde_json::json!({
                "name": profile.name,
                "disabled": profile.disabled,
                "five_hour": profile.five_hour,
                "seven_day": profile.seven_day,
                "note": profile.note,
            })
        })
        .collect();
    serde_json::json!({ "current": crate::claude_swap::current(&home), "list": list })
}

/// Answers one call on the UI thread.
fn run(op: Op, cx: &mut App) -> Result<Answer, Failure> {
    let refused = |text: String| Failure::Refused(text);
    match op {
        Op::Agents => Ok(Answer::Json(crate::autopilot::agents(cx))),
        Op::Overview => {
            let mut overview = crate::autopilot::overview(cx);
            overview["usage"] = screen::usage(cx);
            overview["claude"] = screen::claude(cx);
            Ok(Answer::Json(overview))
        }
        Op::Queue => Ok(Answer::Json(crate::autopilot::queue(cx))),
        Op::Decide { ids, approve } => crate::autopilot::decide_waiting(&ids, approve, cx)
            .map(Answer::Json)
            .map_err(refused),
        Op::Favorite { pane_id, favorite } => set_favorite(&pane_id, favorite, cx),
        Op::Flash(text) => {
            super::pr::flash(cx, text);
            Ok(Answer::Json(Value::Null))
        }
        Op::PrCheckTarget(index) => super::pr::check_target(cx, index).map(Answer::CheckTarget),
        Op::PrMergeTarget { head, method } => super::pr::merge_target(cx, &head, method)
            .map(Box::new)
            .map(Answer::MergeTarget),
        Op::Prompt(pane_id) => screen::prompt(cx, &pane_id).map(Answer::Prompt),
        Op::AnswerPrompt { pane, choose } => {
            screen::answer_prompt(cx, &pane, choose).map(Answer::Json)
        }
        Op::Stop => crate::autopilot::stop(cx)
            .map(Answer::Json)
            .map_err(refused),
        Op::Screen { known, pane_only } => {
            screen::screen(cx, known.as_deref(), pane_only).map(Answer::Screen)
        }
        Op::TypeIn { input, pane: None } => screen::type_in(cx, input).map(Answer::Json),
        Op::TypeIn {
            input,
            pane: Some(pane),
        } => desk::type_into(cx, &pane, input).map(Answer::Json),
        Op::Focus(target) => desk::navigate(cx, target).map(Answer::Json),
        Op::AskCleanup => desk::ask_cleanup(cx).map(Answer::Json),
        Op::RenameTab { name, tab_id } => desk::rename_tab(cx, &tab_id, &name).map(Answer::Json),
        Op::Run(command) => desk::run(cx, command).map(Answer::Json),
        Op::Picture(image) => desk::send_image(cx, image).map(Answer::Json),
        Op::Ports => Ok(Answer::Json(screen::ports(cx))),
        Op::PullRequest => Ok(Answer::Json(super::pr::read(cx))),
        Op::Checkout => Ok(Answer::Checkout(screen::checkout(cx))),
        Op::Attachable => Ok(Answer::Attachable(screen::attachable(cx))),
        Op::PasteFile { path, pane } => desk::paste_file(cx, path, pane).map(Answer::Json),
        Op::Scroll(lines) => screen::scroll(cx, lines).map(Answer::Json),
        Op::Click {
            row,
            offset,
            text,
            revision,
            pane_only,
        } => screen::click(cx, row, offset, &text, &revision, pane_only)
            .map(|clicked| Answer::Json(screen::click_answer(clicked))),
        Op::RefreshUsage => screen::refresh_usage(cx).map(Answer::Json),
    }
}

fn set_favorite(pane_id: &str, favorite: bool, cx: &mut App) -> Result<Answer, Failure> {
    let found = crate::autopilot::windows(cx)
        .into_iter()
        .find_map(|handle| {
            handle.read(cx).ok().and_then(|view| {
                for (index, endpoint) in view.endpoints.iter().enumerate() {
                    if !matches!(
                        endpoint.connection.target,
                        herdr_client::ConnectTarget::Local
                            | herdr_client::ConnectTarget::Session { .. }
                    ) {
                        continue;
                    }
                    let live = if index == view.selected_endpoint {
                        &view.live
                    } else {
                        &endpoint.live
                    };
                    if let Some(snapshot) = live.snapshot.as_deref()
                        && snapshot.agents.iter().any(|agent| agent.pane_id == pane_id)
                    {
                        return Some((endpoint.id.clone(), snapshot.boot_id.clone()));
                    }
                }
                None
            })
        });
    let Some((endpoint_id, boot_id)) = found else {
        return Err(Failure::NotFound(format!("Agent pane {pane_id} not found")));
    };
    let result =
        crate::agent_favorites::AgentFavorites::set(cx, &endpoint_id, &boot_id, pane_id, favorite);
    Ok(Answer::Json(serde_json::json!({
        "pane_id": pane_id,
        "favorite": result,
    })))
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
                error,
                generation: 0,
                path,
                running: None,
                settings: settings.clone(),
                store: store.clone(),
                watchdog: Watchdog::new(Instant::now()),
            };
            if settings.enabled && remote.error.is_none() {
                match start(settings, store, 0, cx) {
                    Ok(running) => remote.running = Some(running),
                    Err(error) => {
                        tracing::warn!(%error, "Remote control did not start");
                        remote.error = Some(error.to_string());
                    }
                }
            }
            cx.set_global(remote);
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
    remote.watchdog = Watchdog::new(Instant::now());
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
fn restart(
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
            remote.error = Some(error.to_string());
            remote.settings = previous;
            return;
        }
    }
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
    let started = start(next, store, generation, cx);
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
fn start(
    settings: Settings,
    store: Arc<Store>,
    generation: u64,
    cx: &mut App,
) -> super::Result<Running> {
    let address = settings.address();
    let listener = http::bind(address)?;
    let (jobs, calls) = mpsc::sync_channel::<Job>(QUEUE);
    let api = Arc::new(Api::new(settings, store, Arc::new(AppBackend::new(jobs))));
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
    pump(calls, cx);
    watch(address, generation, stop.clone(), done.clone(), cx);
    Ok(Running {
        address,
        stop,
        done,
    })
}

fn watch(
    address: SocketAddr,
    generation: u64,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    cx: &mut App,
) {
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        loop {
            executor.timer(POLL_INTERVAL).await;
            if stop.load(Ordering::Acquire) {
                break;
            }
            let alive = !done.load(Ordering::Acquire);
            let probe_ok = if alive {
                executor.spawn(async move { probe(address) }).await
            } else {
                false
            };
            let action = cx.update(|cx| {
                let current = cx
                    .try_global::<Remote>()
                    .is_some_and(|r| r.generation == generation && r.settings.enabled);
                if !current || stop.load(Ordering::Acquire) {
                    return None;
                }
                let paused = super::panel::is_open(cx);
                let action = cx
                    .global_mut::<Remote>()
                    .watchdog
                    .observe(probe_ok, paused, Instant::now());
                Some(action)
            });
            match action {
                None => break,
                Some(Action::Keep) => {}
                Some(Action::Restart { attempt }) => {
                    tracing::warn!(attempt, %address, "Remote control listener stalled; restarting");
                    let settled = cx.update(|cx| {
                        if !cx.has_global::<Remote>() {
                            return None;
                        }
                        let current = {
                            let remote = cx.global::<Remote>();
                            remote.generation == generation && remote.settings.enabled
                        };
                        if !current {
                            return None;
                        }
                        let remote = cx.global_mut::<Remote>();
                        let next = remote.settings.clone();
                        let store = remote.store.clone();
                        let previous = remote.running.take().map(|running| {
                            running.stop.store(true, Ordering::Release);
                            running.done
                        });
                        Some((next, store, previous))
                    });
                    if let Some((next, store, previous)) = settled {
                        settle(previous, &executor).await;
                        cx.update(|cx| {
                            bring_up(next, store, generation, cx);
                            if cx
                                .try_global::<Remote>()
                                .is_some_and(|r| r.running.is_some())
                            {
                                super::pr::flash(cx, tr("Remote server restarted").to_owned());
                            }
                        });
                    }
                    break;
                }
                Some(Action::GiveUp) => {
                    tracing::error!(%address, "Remote control listener failed repeatedly; stopping watchdog");
                    cx.update(|cx| {
                        if cx.has_global::<Remote>() {
                            let remote = cx.global_mut::<Remote>();
                            if remote.generation == generation {
                                if let Some(running) = remote.running.take() {
                                    running.stop.store(true, Ordering::Release);
                                }
                                remote.error =
                                    Some(tr("Remote server stopped responding").to_owned());
                            }
                        }
                    });
                    break;
                }
            }
        }
    })
    .detach();
}

fn pump(calls: Receiver<Job>, cx: &mut App) {
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let mut last_job: Option<Instant> = None;
        loop {
            // A phone in use asks several times a second (the live feed's
            // terminal); answering within a frame then matters more than the
            // wakeups, which stop once it has been quiet for a moment.
            let busy = last_job.is_some_and(|at| at.elapsed() < BUSY_FOR);
            timer.timer(if busy { BUSY_TICK } else { TICK }).await;
            // Once the listener has stopped, its sender is gone and so is our work.
            match cx.update(|cx| drain(&calls, cx)) {
                None => break,
                Some(0) => {}
                Some(_) => last_job = Some(Instant::now()),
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
                let result = run(job.op, cx);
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
