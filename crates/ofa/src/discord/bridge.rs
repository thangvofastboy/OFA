//! The gateway and the HTTP posts on threads of their own, behind one handle
//! the UI thread polls. Nothing here touches app state: the UI thread takes
//! what arrived with [`Bridge::drain`] and hands over what to say with
//! [`Bridge::post`].
use super::{Error, gateway, rest, wire::Inbound};
use secrecy::SecretString;
use std::{
    io::{Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};
use tungstenite::WebSocket;

/// Messages and posts waiting; more are dropped rather than queued without end.
const QUEUE: usize = 64;
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    Connecting,
    Online,
    /// Stopped for good, with why: the token or the intents are wrong.
    Failed(String),
}

#[derive(Debug, Default)]
struct Shared {
    status: Mutex<Status>,
    stop: AtomicBool,
}

impl Shared {
    fn set(&self, status: Status) {
        if let Ok(mut current) = self.status.lock() {
            *current = status;
        }
    }
}

#[derive(Debug)]
pub(crate) struct Bridge {
    inbound: Receiver<Inbound>,
    outbound: SyncSender<(String, String)>,
    shared: Arc<Shared>,
}

impl Bridge {
    /// Starts the gateway and posting threads. Both end when the handle drops.
    pub(crate) fn start(token: SecretString) -> Self {
        Self::start_with(token, || gateway::connect(gateway::HOST))
    }

    fn start_with<S: Read + Write + Send + 'static>(
        token: SecretString,
        connect: impl FnMut() -> Result<WebSocket<S>, Error> + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared::default());
        let (inbound_tx, inbound) = mpsc::sync_channel(QUEUE);
        let (outbound, posts) = mpsc::sync_channel::<(String, String)>(QUEUE);
        let gateway_token = token.clone();
        let gateway_shared = shared.clone();
        thread::spawn(move || {
            keep_connected(&gateway_token, &gateway_shared, &inbound_tx, connect)
        });
        let poster_shared = shared.clone();
        thread::spawn(move || {
            while !poster_shared.stop.load(Ordering::Relaxed) {
                if let Ok((channel, text)) = posts.recv_timeout(Duration::from_millis(500))
                    && let Err(error) = rest::post(&token, &channel, &text)
                {
                    tracing::warn!(%error, "Discord post failed");
                }
            }
        });
        Self {
            inbound,
            outbound,
            shared,
        }
    }

    /// What arrived since the last call.
    pub(crate) fn drain(&self) -> Vec<Inbound> {
        self.inbound.try_iter().take(QUEUE).collect()
    }

    /// Queues `text` for `channel`; false when the queue is full.
    pub(crate) fn post(&self, channel: &str, text: &str) -> bool {
        self.outbound
            .try_send((channel.to_owned(), text.to_owned()))
            .is_ok()
    }

    pub(crate) fn status(&self) -> Status {
        self.shared
            .status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_default()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// Connects, runs a session, and connects again after a pause that doubles up
/// to a minute, until stopped or until Discord rejects the bot.
fn keep_connected<S: Read + Write>(
    token: &SecretString,
    shared: &Shared,
    inbound: &SyncSender<Inbound>,
    mut connect: impl FnMut() -> Result<WebSocket<S>, Error>,
) {
    let mut pause = FIRST_RETRY;
    while !shared.stop.load(Ordering::Relaxed) {
        shared.set(Status::Connecting);
        let result = connect().and_then(|mut socket| {
            gateway::session(
                &mut socket,
                token,
                &shared.stop,
                || {
                    shared.set(Status::Online);
                    pause = FIRST_RETRY;
                },
                // A full queue drops the message: flooding cannot grow memory.
                |message| {
                    let _ = inbound.try_send(message);
                },
            )
        });
        match result {
            Ok(()) => return,
            Err(error @ Error::Rejected { .. }) => {
                shared.set(Status::Failed(error.to_string()));
                return;
            }
            Err(error) => tracing::info!(%error, "Discord session ended"),
        }
        let mut waited = Duration::ZERO;
        while waited < pause && !shared.stop.load(Ordering::Relaxed) {
            thread::sleep(STEP);
            waited += STEP;
        }
        pause = (pause * 2).min(LAST_RETRY);
    }
}

#[cfg(test)]
pub(super) fn start_for_test<S: Read + Write + Send + 'static>(
    token: SecretString,
    connect: impl FnMut() -> Result<WebSocket<S>, Error> + Send + 'static,
) -> Bridge {
    Bridge::start_with(token, connect)
}
