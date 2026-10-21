//! The app's side of remote control. At start it reads the settings off the UI
//! thread; when they say enabled it binds the listener, serves it on a thread
//! of its own, and answers the web app's calls on the UI thread, a few every
//! tick, from the autopilot's global: the HTTP threads never touch app state,
//! they queue a [`Job`] on a bounded channel and wait up to five seconds.
use super::{
    api::{Api, Backend, Failure},
    config::{self, Settings},
    devices::Store,
    http::{self, Handler},
};
use gpui::{App, Global};
use serde_json::Value;
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Calls waiting for the UI thread; more are refused as busy.
const QUEUE: usize = 16;
/// Calls answered per tick.
const PER_TICK: usize = 8;
const TICK: Duration = Duration::from_millis(100);
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

enum Op {
    Agents,
    Decide { ids: Vec<i64>, approve: bool },
    Overview,
    Queue,
    Stop,
}

struct Job {
    op: Op,
    reply: SyncSender<Result<Value, Failure>>,
}

/// Remote control as the app knows it, for the window that shows it.
#[derive(Debug)]
pub(crate) struct Remote {
    /// Why it is not serving, when enabled but unable to.
    pub(crate) error: Option<String>,
    pub(crate) listening: Option<SocketAddr>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) settings: Settings,
    pub(crate) store: Arc<Store>,
}

impl Global for Remote {}

/// Asks the UI thread through the channel.
struct AppBackend {
    jobs: SyncSender<Job>,
}

impl AppBackend {
    fn call(&self, op: Op) -> Result<Value, Failure> {
        let (reply, wait) = mpsc::sync_channel(1);
        self.jobs
            .try_send(Job { op, reply })
            .map_err(|_| Failure::Busy)?;
        wait.recv_timeout(ANSWER_WITHIN)
            .map_err(|_| Failure::Unavailable)?
    }
}

impl Backend for AppBackend {
    fn agents(&self) -> Result<Value, Failure> {
        self.call(Op::Agents)
    }

    fn decide(&self, ids: &[i64], approve: bool) -> Result<Value, Failure> {
        self.call(Op::Decide {
            ids: ids.to_vec(),
            approve,
        })
    }

    fn overview(&self) -> Result<Value, Failure> {
        self.call(Op::Overview)
    }

    fn queue(&self) -> Result<Value, Failure> {
        self.call(Op::Queue)
    }

    fn stop(&self) -> Result<Value, Failure> {
        self.call(Op::Stop)
    }
}

/// Answers one call on the UI thread.
fn run(op: Op, cx: &mut App) -> Result<Value, Failure> {
    let refused = |text: String| Failure::Refused(text);
    match op {
        Op::Agents => Ok(crate::autopilot::agents(cx)),
        Op::Overview => Ok(crate::autopilot::overview(cx)),
        Op::Queue => Ok(crate::autopilot::queue(cx)),
        Op::Decide { ids, approve } => {
            crate::autopilot::decide_waiting(&ids, approve, cx).map_err(refused)
        }
        Op::Stop => crate::autopilot::stop(cx).map_err(refused),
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
                error,
                listening: None,
                path,
                settings: settings.clone(),
                store: store.clone(),
            };
            if settings.enabled && remote.error.is_none() {
                match start(settings, store, cx) {
                    Ok(address) => remote.listening = Some(address),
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

/// Binds the listener, serves it, and answers its calls. The address it
/// listens on.
fn start(settings: Settings, store: Arc<Store>, cx: &mut App) -> super::Result<SocketAddr> {
    let listener = http::bind(settings.address())?;
    let address = settings.address();
    let (jobs, calls) = mpsc::sync_channel::<Job>(QUEUE);
    let api = Arc::new(Api::new(settings, store, Arc::new(AppBackend { jobs })));
    let handler: Handler = Arc::new(move |request| api.handle(request, Instant::now(), unix_now()));
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let spawned = std::thread::Builder::new()
        .name("ofa-remote".into())
        .spawn(move || http::serve(&listener, &handler, &serving));
    if let Err(source) = spawned {
        return Err(super::Error::Bind {
            addr: address,
            source,
        });
    }
    cx.on_app_quit(move |_| {
        stop.store(true, Ordering::Release);
        async {}
    })
    .detach();
    tracing::info!(%address, "Remote control listening");
    pump(calls, cx);
    Ok(address)
}

fn pump(calls: Receiver<Job>, cx: &mut App) {
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        loop {
            timer.timer(TICK).await;
            cx.update(|cx| {
                for _ in 0..PER_TICK {
                    let Ok(job) = calls.try_recv() else { break };
                    let result = run(job.op, cx);
                    // The HTTP thread may have given up already.
                    let _ = job.reply.send(result);
                }
            });
        }
    })
    .detach();
}

/// The link a phone's camera opens to pair: the address with the code in the
/// fragment, which a browser never sends to the server and which is gone from
/// the address bar as soon as the page pairs.
pub(crate) fn pairing_url(settings: &Settings, digits: &str) -> String {
    format!("{}/#code={digits}", url(settings))
}

/// A phone-readable description of where remote control listens.
pub(crate) fn url(settings: &Settings) -> String {
    match settings.address() {
        SocketAddr::V4(address) => format!("http://{address}"),
        SocketAddr::V6(address) => format!("http://[{}]:{}", address.ip(), address.port()),
    }
}
