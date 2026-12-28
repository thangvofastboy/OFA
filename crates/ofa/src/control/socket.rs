//! The Unix socket behind `OFA <command>`. A worker accepts
//! connections and serves each on a thread of its own, up to a bound: it
//! reads one bounded request, hands it to the UI through a bounded queue,
//! and writes back the answer the UI gives it. A feedback request may wait
//! minutes for the user, so connections cannot share one thread.
use super::protocol::{ErrorCode, FeedbackRequest, MAX_MESSAGE, Request, Response};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a client has to send its whole request line. `IO_TIMEOUT` alone
/// restarts with every byte, so a client sending one byte at a time could hold
/// a connection slot open for as long as it liked.
const REQUEST_DEADLINE: Duration = Duration::from_secs(5);
/// How long a caller waits for the UI, which may be busy or have no window.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// Requests waiting for the UI. Each connection holds one, so this bounds
/// how many callers are answered `busy` rather than queued.
const QUEUE: usize = 4;
/// Connections served at once, waiting ones included.
const CONNECTIONS: usize = 8;

/// How long the UI may take to answer `request`: one that waits for the
/// user, a page, or an event on purpose gets as long as it asked for.
fn answer_timeout(request: &Request) -> Duration {
    ANSWER_TIMEOUT + Duration::from_secs(request.wait_seconds())
}

/// A request waiting for the UI's answer.
pub(crate) struct Incoming {
    pub request: Request,
    /// The process that connected, as `SO_PEERCRED` recorded it at accept,
    /// on Linux. Its pid can be reused once that process ends, so whoever
    /// trusts it checks `pidfd`, or the start time and uid, first.
    connected: Option<Connected>,
    /// On Linux 6.5 and later, a pidfd of that process (`SO_PEERPIDFD`):
    /// it names that process, never a later one with the same pid.
    pidfd: Option<OwnedFd>,
    reply: Arc<Mutex<Reply>>,
}

/// The process at the other end of a connection, as the kernel recorded it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Connected {
    /// Unix seconds when the connection was accepted.
    pub(crate) accepted: u64,
    pub(crate) pid: u32,
    pub(crate) uid: u32,
}

struct Reply {
    live: bool,
    sender: SyncSender<Response>,
}

pub(crate) enum Event {
    Request(Box<Incoming>),
    Undelivered {
        request: FeedbackRequest,
        text: String,
    },
}

impl Incoming {
    pub(crate) fn connected(&self) -> Option<Connected> {
        self.connected
    }

    /// The pidfd of the process that connected, taken to check it later.
    pub(crate) fn take_pidfd(&mut self) -> Option<OwnedFd> {
        self.pidfd.take()
    }

    pub(crate) fn respond(self, response: Response) {
        let _ = self.try_respond(response);
    }

    pub(crate) fn is_live(&self) -> bool {
        self.reply
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .live
    }

    /// Return ownership if the worker stopped waiting, so notes can be kept.
    pub(crate) fn try_respond(self, response: Response) -> Result<(), Response> {
        let reply = self
            .reply
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !reply.live {
            return Err(response);
        }
        reply
            .sender
            .try_send(response)
            .map_err(|error| match error {
                TrySendError::Full(response) | TrySendError::Disconnected(response) => response,
            })
    }
}

/// An exclusive advisory lock on a file beside the socket. The file stays on
/// disk: removing it would let two instances lock different files.
struct SocketLock(std::fs::File);

impl SocketLock {
    /// Takes the lock without waiting: `bind` runs on the UI thread, and an
    /// instance that finds another one binding should not serve anyway.
    fn acquire(socket: &Path) -> crate::Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut name = socket.file_name().unwrap_or_default().to_owned();
        name.push(".lock");
        let path = socket.with_file_name(name);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(&path)
            .map_err(|source| crate::Error::ControlSocketLock {
                path: path.clone(),
                source,
            })?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(std::fs::TryLockError::WouldBlock) => {
                Err(crate::Error::ControlSocketBinding { path })
            }
            Err(std::fs::TryLockError::Error(source)) => {
                Err(crate::Error::ControlSocketLock { path, source })
            }
        }
    }
}

impl Drop for SocketLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(crate) struct Server {
    path: PathBuf,
    requests: Receiver<Event>,
}

impl Server {
    /// Binds `path`, replacing a socket no process answers on. Another live
    /// server keeps its socket and this one does not start.
    pub(crate) fn bind(path: &Path) -> crate::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        }
        // Probing, removing, and rebinding must not interleave with another
        // instance doing the same, or each could delete the socket the other
        // just bound. The lock is released when this returns.
        let _lock = SocketLock::acquire(path)?;
        let listener = match UnixListener::bind(path) {
            Ok(listener) => listener,
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                if UnixStream::connect(path).is_ok() {
                    return Err(crate::Error::ControlSocketInUse {
                        path: path.to_owned(),
                    });
                }
                std::fs::remove_file(path)?;
                UnixListener::bind(path)?
            }
            Err(error) => return Err(error.into()),
        };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let (sender, requests) = mpsc::sync_channel(QUEUE);
        // The worker blocks in accept for the life of the process. Nothing
        // joins it: the UI must never wait on it, and exit reclaims it.
        thread::Builder::new()
            .name("control-socket".into())
            .spawn(move || {
                let open = Arc::new(AtomicUsize::new(0));
                for stream in listener.incoming() {
                    let stream = match stream {
                        Ok(stream) => stream,
                        Err(error) => {
                            tracing::debug!(%error, "Control accept failed");
                            continue;
                        }
                    };
                    let Some(slot) = ConnectionSlot::take(&open, CONNECTIONS) else {
                        refuse(&stream);
                        continue;
                    };
                    let queue = sender.clone();
                    let (who, pidfd) = connected(&stream);
                    // The slot moves into the thread and is freed when it
                    // ends, panics, or is never spawned.
                    let spawned = thread::Builder::new()
                        .name("control-connection".into())
                        .spawn(move || {
                            let _slot = slot;
                            serve(stream, (who, pidfd), &queue);
                        });
                    if let Err(error) = spawned {
                        tracing::debug!(%error, "Control connection thread failed");
                    }
                }
            })?;
        Ok(Self {
            path: path.to_owned(),
            requests,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Requests that arrived since the last call.
    pub(crate) fn drain(&self) -> impl Iterator<Item = Event> + '_ {
        self.requests.try_iter()
    }

    #[cfg(test)]
    pub(super) fn next(&self) -> Option<Incoming> {
        match self.requests.recv_timeout(Duration::from_secs(5)).ok()? {
            Event::Request(incoming) => Some(*incoming),
            Event::Undelivered { .. } => None,
        }
    }
}

/// Reads one line of at most `MAX_MESSAGE` bytes, without its newline.
fn read_line(reader: impl Read) -> crate::Result<Vec<u8>> {
    let mut line = Vec::new();
    BufReader::new(reader.take(MAX_MESSAGE as u64 + 1)).read_until(b'\n', &mut line)?;
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if line.len() > MAX_MESSAGE {
        return Err(crate::Error::ControlMessageSize { limit: MAX_MESSAGE });
    }
    Ok(line)
}

/// Reads from a stream that must deliver a whole request before `deadline`,
/// however the peer paces its bytes.
struct DeadlineReader<'a> {
    stream: &'a UnixStream,
    deadline: Instant,
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // A zero timeout is an error to set, so an expired deadline stops here.
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream
            .set_read_timeout(Some(remaining.min(IO_TIMEOUT)))?;
        self.stream.read(buf)
    }
}

/// Reads and parses the request line, taking at most `within` in total.
fn read_request(stream: &UnixStream, within: Duration) -> crate::Result<Request> {
    let deadline = Instant::now() + within;
    let line = read_line(DeadlineReader { stream, deadline }).map_err(|error| match error {
        crate::Error::Io(io_error)
            if matches!(
                io_error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) && Instant::now() >= deadline =>
        {
            crate::Error::ControlRequestTimeout
        }
        other => other,
    })?;
    Ok(serde_json::from_slice(&line)?)
}

fn write_line(mut writer: impl Write, message: &impl serde::Serialize) -> crate::Result<()> {
    let mut bytes = serde_json::to_vec(message)?;
    bytes.push(b'\n');
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(())
}

fn answer(
    request: Request,
    (connected, pidfd): Who,
    queue: &SyncSender<Event>,
    stream: &UnixStream,
) -> Response {
    let timeout = answer_timeout(&request);
    let (sender, answer) = mpsc::sync_channel(1);
    let reply = Arc::new(Mutex::new(Reply { live: true, sender }));
    match queue.try_send(Event::Request(Box::new(Incoming {
        request,
        connected,
        pidfd,
        reply: reply.clone(),
    }))) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) => {
            return Response::error(ErrorCode::Busy, "OFA is handling other requests");
        }
        Err(TrySendError::Disconnected(_)) => {
            return Response::error(ErrorCode::NoWindow, "OFA is shutting down");
        }
    }
    let until = Instant::now() + timeout;
    loop {
        if let Ok(response) = answer.recv_timeout(Duration::from_millis(50)) {
            return response;
        }
        if Instant::now() >= until || peer_closed(stream) {
            // No I/O under this lock. Serialize cancellation with try_respond,
            // retaining a response that raced the disconnect instead of dropping it.
            let mut reply = reply
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            reply.live = false;
            return answer.try_recv().unwrap_or_else(|_| {
                Response::error(ErrorCode::Timeout, "OFA did not answer in time")
            });
        }
    }
}

/// A request is one line only. EOF, another byte, or an I/O error ends it;
/// WouldBlock means the peer is still waiting. Runs only on the socket worker.
fn peer_closed(mut stream: &UnixStream) -> bool {
    !matches!(stream.read(&mut [0]), Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted))
}

/// Answers a connection over the bound without reading it.
fn refuse(stream: &UnixStream) {
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let busy = Response::error(ErrorCode::Busy, "OFA is handling other requests");
    if let Err(error) = write_line(stream, &busy) {
        tracing::debug!(%error, "Control refusal failed");
    }
}

/// The process at the other end, read when the connection was accepted:
/// its pid and uid from `SO_PEERCRED`, and its pidfd where the kernel has
/// `SO_PEERPIDFD` (Linux 6.5 and later).
#[cfg(target_os = "linux")]
pub(crate) fn connected(stream: &UnixStream) -> (Option<Connected>, Option<OwnedFd>) {
    use nix::sys::socket::{
        getsockopt,
        sockopt::{PeerCredentials, PeerPidfd},
    };
    let accepted = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let who = getsockopt(stream, PeerCredentials)
        .ok()
        .and_then(|credentials| {
            Some(Connected {
                accepted,
                pid: u32::try_from(credentials.pid()).ok()?,
                uid: credentials.uid(),
            })
        });
    (who, getsockopt(stream, PeerPidfd).ok())
}

/// Other systems give no process here, so `remote pair-code` refuses there.
#[cfg(not(target_os = "linux"))]
pub(crate) fn connected(_: &UnixStream) -> (Option<Connected>, Option<OwnedFd>) {
    (None, None)
}

/// The process at the other end and its pidfd, carried to the request.
type Who = (Option<Connected>, Option<OwnedFd>);

fn serve(stream: UnixStream, who: Who, queue: &SyncSender<Event>) {
    let prepared = stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(IO_TIMEOUT)));
    if let Err(error) = prepared {
        tracing::debug!(%error, "Control connection setup failed");
        return;
    }
    let request = read_request(&stream, REQUEST_DEADLINE);
    let (request, response) = match request {
        Ok(request) => {
            if let Err(error) = stream.set_nonblocking(true) {
                tracing::debug!(%error, "Control disconnect monitoring failed");
                return;
            }
            let response = answer(request.clone(), who, queue, &stream);
            (Some(request), response)
        }
        Err(error) => (
            None,
            Response::error(ErrorCode::InvalidRequest, error.to_string()),
        ),
    };
    finish_response(&stream, queue, request, response);
}

fn finish_response(
    stream: &UnixStream,
    queue: &SyncSender<Event>,
    request: Option<Request>,
    response: Response,
) {
    // Every answer must fit the bound the caller reads with. A feature that
    // would send more is refused here rather than cut off mid-line; notes
    // that cannot go out are kept again, as on any failed write.
    let fits = serde_json::to_vec(&response).is_ok_and(|bytes| bytes.len() < MAX_MESSAGE);
    let response = if fits {
        response
    } else {
        if let (Some(Request::Feedback(request)), Response::Feedback { text: Some(text) }) =
            (&request, &response)
        {
            let _ = queue.send(Event::Undelivered {
                request: request.clone(),
                text: text.clone(),
            });
        }
        tracing::warn!("Control answer over {MAX_MESSAGE} bytes refused");
        Response::error(
            ErrorCode::Failed,
            format!("OFA's answer is larger than {MAX_MESSAGE} bytes"),
        )
    };
    let written = stream
        .set_nonblocking(false)
        .map_err(crate::Error::from)
        .and_then(|()| write_line(stream, &response));
    if let Err(error) = written {
        tracing::debug!(%error, "Control response failed");
        if let (Some(Request::Feedback(request)), Response::Feedback { text: Some(text) }) =
            (request, response)
        {
            // Bounded backpressure is safe here, off the UI thread. The queue
            // and connection limits also bound notes awaiting their return.
            let _ = queue.send(Event::Undelivered { request, text });
        }
    }
}

/// Sends one request to the server at `path` and returns its answer.
pub(crate) fn call(path: &Path, request: &Request) -> crate::Result<Response> {
    let stream = UnixStream::connect(path).map_err(|source| crate::Error::ControlUnavailable {
        path: path.to_owned(),
        source,
    })?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    // The server waits this long for the UI before answering.
    stream.set_read_timeout(Some(answer_timeout(request) + IO_TIMEOUT))?;
    write_line(&stream, request)?;
    let line = read_line(&stream)?;
    if line.is_empty() {
        return Err(crate::Error::ControlNoResponse);
    }
    Ok(serde_json::from_slice(&line)?)
}

/// One connection's place among at most `max` counted by `open`, freed when
/// dropped, so a panicking connection cannot leak it.
struct ConnectionSlot(Arc<AtomicUsize>);

impl ConnectionSlot {
    fn take(open: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        if open.fetch_add(1, Ordering::AcqRel) >= max {
            open.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self(open.clone()))
    }
}

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::super::protocol::{
        BrowserOpen, Caller, FeedbackRequest, MAX_WAIT_SECONDS, OpenedIn, Page,
    };
    use super::*;

    mod bind_lock;
    mod cancellation;
    mod connection_slot;
    mod request_deadline;

    fn open(url: &str) -> Request {
        Request::Open(BrowserOpen {
            page: Page::Url(url.into()),
            caller: Caller::default(),
            focus: true,
            placement: crate::cli::control::Placement::Tab,
        })
    }

    /// A short private directory: socket paths are limited to about 100 bytes.
    fn socket_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("hgc")
            .tempdir_in("/tmp")
            .unwrap()
    }

    #[test]
    fn a_request_reaches_the_ui_and_its_answer_reaches_the_caller() {
        let dir = socket_dir();
        let path = dir.path().join("control.sock");
        let server = Server::bind(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let caller = thread::spawn({
            let path = path.clone();
            move || call(&path, &open("https://a.test/"))
        });
        let incoming = server.next().unwrap();
        assert_eq!(incoming.request, open("https://a.test/"));
        let expected = Response::Opened {
            opened_in: OpenedIn::Tab,
            workspace_id: Some("w_1".into()),
            placement: crate::cli::control::Placement::Beside,
        };
        incoming.respond(expected.clone());
        assert_eq!(caller.join().unwrap().unwrap(), expected);
    }

    #[test]
    fn malformed_and_oversized_requests_are_answered_without_the_ui() {
        let dir = socket_dir();
        let path = dir.path().join("control.sock");
        let server = Server::bind(&path).unwrap();
        // Exactly one byte over, so the server reads all of it and closing
        // never discards unread input, which some kernels answer with a reset.
        for request in [b"not json\n".to_vec(), vec![b'x'; MAX_MESSAGE + 1]] {
            let mut stream = UnixStream::connect(&path).unwrap();
            stream.write_all(&request).unwrap();
            let response: Response = serde_json::from_slice(&read_line(&stream).unwrap()).unwrap();
            assert!(
                matches!(
                    response,
                    Response::Error {
                        code: ErrorCode::InvalidRequest,
                        ..
                    }
                ),
                "{response:?}"
            );
        }
        assert!(server.drain().next().is_none());
    }

    #[test]
    fn a_live_server_keeps_its_socket_and_a_stale_one_is_replaced() {
        let dir = socket_dir();
        let path = dir.path().join("control.sock");
        let server = Server::bind(&path).unwrap();
        assert!(matches!(
            Server::bind(&path),
            Err(crate::Error::ControlSocketInUse { .. })
        ));
        drop(server);
        // A socket file nobody listens on, as a crashed app leaves behind.
        let stale = dir.path().join("stale.sock");
        drop(UnixListener::bind(&stale).unwrap());
        // A process a parallel test forks meanwhile holds a copy of the
        // listener until it execs; wait until nothing answers on it.
        let deadline = Instant::now() + Duration::from_secs(5);
        while UnixStream::connect(&stale).is_ok() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        Server::bind(&stale).unwrap();
    }

    #[test]
    fn a_waiting_caller_does_not_hold_up_the_next_one() {
        let dir = socket_dir();
        let path = dir.path().join("control.sock");
        let server = Server::bind(&path).unwrap();
        let waiting = thread::spawn({
            let path = path.clone();
            move || {
                call(
                    &path,
                    &Request::Feedback(FeedbackRequest {
                        pane_id: "w_1:p1".into(),
                        daemon_socket: Some("/tmp/daemon.sock".into()),
                        wait_seconds: 30,
                        via: None,
                    }),
                )
            }
        });
        let parked = server.next().unwrap();
        assert!(matches!(parked.request, Request::Feedback(_)));
        // While the first caller waits for the user, another is answered.
        let next = thread::spawn({
            let path = path.clone();
            move || call(&path, &open("https://a.test/"))
        });
        server
            .next()
            .unwrap()
            .respond(Response::Reloaded { tabs: 0 });
        assert_eq!(
            next.join().unwrap().unwrap(),
            Response::Reloaded { tabs: 0 }
        );
        parked.respond(Response::Feedback { text: None });
        assert_eq!(
            waiting.join().unwrap().unwrap(),
            Response::Feedback { text: None }
        );
    }

    #[test]
    fn feedback_waits_are_bounded() {
        let wait = |wait_seconds| {
            answer_timeout(&Request::Feedback(FeedbackRequest {
                pane_id: "p".into(),
                daemon_socket: Some("/tmp/daemon.sock".into()),
                wait_seconds,
                via: None,
            }))
        };
        assert_eq!(wait(5), ANSWER_TIMEOUT + Duration::from_secs(5));
        assert_eq!(
            wait(u64::MAX),
            ANSWER_TIMEOUT + Duration::from_secs(MAX_WAIT_SECONDS)
        );
        assert_eq!(answer_timeout(&open("https://a.test/")), ANSWER_TIMEOUT);
    }

    #[test]
    fn an_answer_over_the_bound_is_refused_and_its_notes_kept() {
        let dir = socket_dir();
        let path = dir.path().join("control.sock");
        let server = Server::bind(&path).unwrap();
        let request = FeedbackRequest {
            pane_id: "w_1:p1".into(),
            daemon_socket: Some("/tmp/daemon.sock".into()),
            wait_seconds: 0,
            via: None,
        };
        let caller = thread::spawn({
            let path = path.clone();
            let request = request.clone();
            move || call(&path, &Request::Feedback(request))
        });
        let notes = "n".repeat(MAX_MESSAGE);
        server.next().unwrap().respond(Response::Feedback {
            text: Some(notes.clone()),
        });
        assert!(matches!(
            caller.join().unwrap().unwrap(),
            Response::Error {
                code: ErrorCode::Failed,
                ..
            }
        ));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(Event::Undelivered { text, .. }) = server.drain().next() {
                assert_eq!(text, notes, "the notes are kept again");
                break;
            }
            assert!(Instant::now() < deadline, "the notes were lost");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_missing_server_is_reported_as_unavailable() {
        let dir = socket_dir();
        let path = dir.path().join("missing.sock");
        assert!(matches!(
            call(&path, &open("https://a.test/")),
            Err(crate::Error::ControlUnavailable { .. })
        ));
    }
}
