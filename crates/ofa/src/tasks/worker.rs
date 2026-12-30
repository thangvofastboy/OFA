//! The app-level worker that runs the task watcher: one per app, not per
//! window. Every [`TICK`] it reads the agents the windows' connections
//! already show, on the UI thread from prepared state, and when they
//! changed or [`EVERY`] passed, runs one watcher pass on the background
//! executor, waiting for it before the next. A task a pass starts is
//! launched on a thread of its own, one launch at a time, which the passes
//! do not wait for. All ledger and `herdr` work happens there.
use super::{Env, watch, watch::LAUNCH_DEADLINE, watch::Observed, watch::Watcher};
use crate::HerdrWindow;
use crate::state::LiveState;
use crate::teleport::AgentKind;
use gpui::{App, AsyncApp};
use herdr_client::ConnectTarget;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

/// How often the windows' agents are looked at.
const TICK: Duration = Duration::from_secs(2);
/// The longest between passes while the agents stay the same.
pub(super) const EVERY: Duration = Duration::from_secs(10);

/// Starts the watcher. Only the normal app calls it, after the ledger.
pub(crate) fn install(cx: &mut App) {
    let Some(ledger) = crate::ledger::global().map(|ledger| ledger.path().to_owned()) else {
        tracing::info!("No ledger; the task watcher is off");
        return;
    };
    cx.spawn(async move |cx| run(ledger, cx).await).detach();
}

async fn run(ledger: PathBuf, cx: &mut AsyncApp) {
    let mut watcher = Watcher::default();
    let mut launches = InFlight::default();
    // One connection for every pass, opened again after a pass fails.
    let mut store: Option<crate::ledger::Store> = None;
    let mut last: Option<(Observed, Instant)> = None;
    loop {
        let observed = cx.update(observe);
        let due = last
            .as_ref()
            .is_none_or(|(seen, at)| *seen != observed || at.elapsed() >= EVERY);
        if due {
            last = Some((observed.clone(), Instant::now()));
            let ledger = ledger.clone();
            (watcher, launches, store) = cx
                .background_executor()
                .spawn(async move {
                    let store = pass(&ledger, store, &mut watcher, &observed, &mut launches);
                    (watcher, launches, store)
                })
                .await;
        }
        cx.background_executor().timer(TICK).await;
    }
}

/// The agents of every connected connection of every window that
/// [`place`] can key.
fn observe(cx: &mut App) -> Observed {
    let var = |name: &str| std::env::var_os(name);
    let mut observed = Observed::default();
    for handle in cx.windows() {
        let Some(view) = handle
            .downcast::<HerdrWindow>()
            .and_then(|handle| handle.read(cx).ok())
        else {
            continue;
        };
        let endpoints = view
            .endpoints
            .iter()
            .map(|endpoint| (&endpoint.connection.target, &endpoint.live));
        record(
            &mut observed,
            endpoints,
            view.selected_endpoint,
            &view.live,
            &var,
        );
    }
    observed
}

/// Adds what one window's `endpoints` show to `observed`, each under the
/// place [`place`] gives its target. The selected one, at index
/// `selected`, reads `selected_live`, the state the window keeps current;
/// the others their own. `var` reads the environment.
pub(super) fn record<'a>(
    observed: &mut Observed,
    endpoints: impl IntoIterator<Item = (&'a ConnectTarget, &'a LiveState)>,
    selected: usize,
    selected_live: &LiveState,
    var: &impl Fn(&str) -> Option<OsString>,
) {
    for (index, (target, live)) in endpoints.into_iter().enumerate() {
        let Some((host, session)) = place(target, var) else {
            continue;
        };
        let live = if index == selected {
            selected_live
        } else {
            live
        };
        let Some(snapshot) = live
            .snapshot
            .as_deref()
            .filter(|_| live.status.is_connected())
        else {
            continue;
        };
        observed.connected(
            host.as_deref(),
            session.as_deref(),
            snapshot.agents.iter().map(|agent| {
                let kind = agent.agent.as_deref().and_then(AgentKind::parse);
                (agent.pane_id.clone(), kind, agent.agent_status)
            }),
        );
    }
}

/// The SSH destination (`None` for this machine) and Herdr session
/// `target` connects to. `None` for development sessions, sockets and WSL,
/// where tasks are never launched and an id would be read as another
/// session's, and for `Local` when the environment points its socket
/// elsewhere: `Local` follows `HERDR_SOCKET_PATH`,
/// `HERDR_CLIENT_SOCKET_PATH` and `HERDR_SESSION` as herdr-client's
/// discovery does, and only the last names a session.
fn place(
    target: &ConnectTarget,
    var: impl Fn(&str) -> Option<OsString>,
) -> Option<(Option<String>, Option<String>)> {
    match target {
        ConnectTarget::Local => {
            if var("HERDR_SOCKET_PATH").is_some() || var("HERDR_CLIENT_SOCKET_PATH").is_some() {
                return None;
            }
            let session = var("HERDR_SESSION").and_then(|name| name.into_string().ok());
            Some((None, session))
        }
        ConnectTarget::Session {
            name,
            development: false,
        } => Some((None, Some(name.clone()))),
        ConnectTarget::Ssh { target, session } => {
            Some((Some(target.clone()), Some(session.clone())))
        }
        _ => None,
    }
}

/// One watcher pass on `store`, the ledger's connection the last pass kept
/// (opened when `None`), when the ledger has a task to watch, handing a task
/// it starts to [`hand_off`] unless `launches` says a launch is in flight;
/// one past [`LAUNCH_DEADLINE`] is cancelled. Returns the connection for the
/// next pass, none after a failure so that pass opens a fresh one. Blocks.
fn pass(
    ledger: &Path,
    store: Option<crate::ledger::Store>,
    watcher: &mut Watcher,
    observed: &Observed,
    launches: &mut InFlight,
) -> Option<crate::ledger::Store> {
    let mut store = match store.map_or_else(|| crate::ledger::Store::open(ledger), Ok) {
        Ok(store) => store,
        Err(error) => {
            tracing::warn!(%error, "The task watcher cannot open the ledger");
            return None;
        }
    };
    // Nothing open and nothing owed: the watcher's timers and pace are of
    // ended tasks, whose ids never return; the next pass drops them.
    match store.tasks_to_watch() {
        Ok(true) => {}
        Ok(false) => return Some(store),
        Err(error) => {
            tracing::warn!(%error, "The task watcher cannot read the ledger");
            return None;
        }
    }
    let may_launch = launches.may_launch(Instant::now());
    // Passes come at least every `EVERY` while the app runs; one more than
    // twice that apart missed what happened in between. Each `herdr` call a
    // pass makes gives up after `report::STALL`, but a pass with several
    // stalled ones can still run past that bound and restart the graces.
    let now = (Instant::now(), SystemTime::now());
    let started = with_env(ledger, &AtomicBool::new(false), |env| {
        watcher.tick(env, &mut store, observed, now, EVERY * 2, may_launch)
    });
    match started {
        Ok(Some(id)) => hand_off(ledger, &mut store, id, launches.begin(Instant::now())),
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(%error, "A task watcher pass failed");
            return None;
        }
    }
    Some(store)
}

/// The launch a pass handed off, if one is in flight: when it was handed
/// off and the flag that cancels it. Only passes use it, one at a time.
#[derive(Debug, Default)]
pub(super) struct InFlight {
    /// Set from [`InFlight::begin`] until the launch's [`Landed`] drops.
    busy: Arc<AtomicBool>,
    /// The last launch handed off: when, and its cancel flag.
    last: Option<(Instant, Arc<AtomicBool>)>,
}

impl InFlight {
    /// Whether a pass at `now` may start a launch: none is in flight. One
    /// in flight past [`LAUNCH_DEADLINE`] is cancelled; its failure path
    /// then cleans up and its [`Landed`] frees the slot.
    pub(super) fn may_launch(&mut self, now: Instant) -> bool {
        if !self.busy.load(Ordering::Acquire) {
            self.last = None;
            return true;
        }
        if let Some((since, cancel)) = &self.last
            && now.saturating_duration_since(*since) >= LAUNCH_DEADLINE
        {
            cancel.store(true, Ordering::Release);
        }
        false
    }

    /// Marks a launch handed off at `now` in flight; returns what its
    /// thread holds.
    pub(super) fn begin(&mut self, now: Instant) -> Handed {
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy.store(true, Ordering::Release);
        self.last = Some((now, Arc::clone(&cancel)));
        Handed {
            cancel,
            landed: Landed(Arc::clone(&self.busy)),
        }
    }
}

/// What a handed-off launch holds: its cancel flag, and the guard that
/// frees the [`InFlight`] slot however the launch ends.
#[derive(Debug)]
pub(super) struct Handed {
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) landed: Landed,
}

/// Clears the in-flight flag when dropped.
#[derive(Debug)]
pub(super) struct Landed(Arc<AtomicBool>);

impl Drop for Landed {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Launches task `id` on a thread of its own, holding `handed` until it
/// ends; a pass past the deadline sets its cancel flag. When the launch's
/// ledger connection or its thread cannot start, fails the task through
/// `store` at once, as a failed launch.
fn hand_off(ledger: &Path, store: &mut crate::ledger::Store, id: i64, handed: Handed) {
    // Opened here, so a failure is the pass's to record, not the grace's.
    let mut launch_store = match crate::ledger::Store::open(ledger) {
        Ok(opened) => opened,
        Err(error) => {
            watch::not_launched(store, id, error.into());
            return;
        }
    };
    let ledger = ledger.to_owned();
    let spawned = std::thread::Builder::new()
        .name("ofa-task-launch".into())
        .spawn(move || {
            let Handed {
                cancel,
                landed: _landed,
            } = handed;
            with_env(&ledger, &cancel, |env| {
                watch::launch(env, &mut launch_store, id);
            });
        });
    // The closure, and with it the flag's guard, is dropped with the error.
    if let Err(error) = spawned {
        watch::not_launched(store, id, super::Error::LaunchThread(error));
    }
}

/// Runs `run` with the environment the watcher and its launches work in:
/// the startup config's `[tasks]`, this user's home, and `cancelled`.
fn with_env<T>(ledger: &Path, cancelled: &AtomicBool, run: impl FnOnce(&Env<'_>) -> T) -> T {
    let config = crate::config::Config::load_startup()
        .map(|config| config.tasks)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "The task watcher cannot read the config; using defaults");
            crate::config::Tasks::default()
        });
    let home = crate::config::home().ok();
    let connect = |target: &ConnectTarget| {
        crate::teleport::host_for(target)
            .inspect_err(|error| {
                tracing::warn!(%error, "The task watcher cannot reach a task's host");
            })
            .ok()
    };
    run(&Env {
        cancelled,
        config: &config,
        connect: &connect,
        guard: &crate::guard::install_for_dispatch,
        home: home.as_deref(),
        ledger,
        policy_home: home.as_deref(),
    })
}
