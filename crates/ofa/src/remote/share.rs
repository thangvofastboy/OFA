//! A web page of this machine, opened from the phone: a raw TCP relay from the
//! remote-control address to a port on this machine's loopback, so a dev
//! server listening only on `localhost` can be reached over Tailscale.
//!
//! Only the phone that asked may use a relay, and only it may close one: a
//! connection from any other address is closed unread. A relay ends when that
//! phone asks, after [`IDLE`] without a connection, or when remote control
//! stops; ending it also cuts every connection it carries, so access stops at
//! once. Bytes pass through unread, so websockets and hot reload work.
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Pages shared at once.
pub(crate) const MAX_SHARES: usize = 4;
/// Connections one relay carries at once; a page opens a handful.
const MAX_CONNECTIONS: usize = 32;
/// A relay nobody has connected through for this long closes.
const IDLE: Duration = Duration::from_secs(600);
/// How often a relay checks whether it has gone idle.
const IDLE_CHECK: Duration = Duration::from_secs(15);
const CONNECT: Duration = Duration::from_secs(5);

/// Why a page could not be shared or closed.
#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    #[error("At most {MAX_SHARES} pages can be shared at once")]
    Full,
    #[error("Cannot listen for the shared page")]
    Listen(#[source] io::Error),
    #[error("Nothing on this machine listens on port {0}")]
    Closed(u16),
    #[error("Another phone opened that page")]
    NotYours,
}

/// What one relay's threads share: the connections it carries, so ending it
/// can cut them, and when it last had one.
struct Line {
    stop: AtomicBool,
    /// Where the relay listens, to wake its accept and to never dial itself.
    listen: SocketAddr,
    carried: Mutex<HashMap<u64, TcpStream>>,
    next: AtomicU64,
    active: AtomicUsize,
    /// Seconds since `born` at the last connection's start or end.
    last: AtomicU64,
    born: Instant,
}

impl Line {
    fn touch(&self) {
        self.last
            .store(self.born.elapsed().as_secs(), Ordering::Release);
    }

    fn idle(&self) -> bool {
        self.active.load(Ordering::Acquire) == 0
            && self.born.elapsed().as_secs() >= self.last.load(Ordering::Acquire) + IDLE.as_secs()
    }

    fn carried(&self) -> MutexGuard<'_, HashMap<u64, TcpStream>> {
        self.carried.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops accepting, cuts every connection, and wakes the blocked accept.
    fn end(&self) {
        if self.stop.swap(true, Ordering::AcqRel) {
            return;
        }
        for stream in self.carried().values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        // A connection to itself returns the accept, which then sees `stop`.
        let _ = TcpStream::connect_timeout(&self.listen, CONNECT);
    }

    fn ended(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

/// One shared page: where the phone reaches it, and who asked.
struct Relay {
    public: u16,
    phone: IpAddr,
    line: Arc<Line>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.line.end();
    }
}

/// The pages shared now, by the local port they lead to.
#[derive(Default)]
pub(crate) struct Shares {
    relays: Mutex<HashMap<u16, Relay>>,
}

impl Shares {
    /// Shares `port` with the phone at `phone`, listening on `bind`, and
    /// returns the port the phone opens. Sharing it again keeps the relay.
    pub(crate) fn open(&self, bind: IpAddr, port: u16, phone: IpAddr) -> Result<u16, ShareError> {
        {
            let relays = self.lock();
            if let Some(relay) = relays.get(&port) {
                return Ok(relay.public);
            }
            if relays.len() >= MAX_SHARES {
                return Err(ShareError::Full);
            }
        }
        // Probed without the lock: a filtered port can take seconds to answer.
        if local(port, None).is_none() {
            return Err(ShareError::Closed(port));
        }
        // The same number when it is free, so links the page builds keep it.
        let listener = TcpListener::bind((bind, port))
            .or_else(|_| TcpListener::bind((bind, 0)))
            .map_err(ShareError::Listen)?;
        let listen = listener.local_addr().map_err(ShareError::Listen)?;
        let mut relays = self.lock();
        // Another request may have shared it, or filled the table, meanwhile.
        if let Some(relay) = relays.get(&port) {
            return Ok(relay.public);
        }
        if relays.len() >= MAX_SHARES {
            return Err(ShareError::Full);
        }
        let line = Arc::new(Line {
            stop: AtomicBool::new(false),
            listen,
            carried: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            active: AtomicUsize::new(0),
            last: AtomicU64::new(0),
            born: Instant::now(),
        });
        let serving = line.clone();
        thread::Builder::new()
            .name("ofa-remote-share".into())
            .spawn(move || serve(&listener, port, phone, &serving))
            .map_err(ShareError::Listen)?;
        let watching = line.clone();
        // Ends the relay once idle; asleep otherwise, so an open share costs nothing.
        let _ = thread::Builder::new()
            .name("ofa-remote-share-idle".into())
            .spawn(move || {
                while !watching.ended() {
                    thread::sleep(IDLE_CHECK);
                    if watching.idle() {
                        watching.end();
                    }
                }
            });
        relays.insert(
            port,
            Relay {
                public: listen.port(),
                phone,
                line,
            },
        );
        Ok(listen.port())
    }

    /// Ends the relay to `port` for the phone that opened it; false when there was none.
    pub(crate) fn close(&self, port: u16, phone: IpAddr) -> Result<bool, ShareError> {
        let mut relays = self.lock();
        match relays.get(&port) {
            None => Ok(false),
            Some(relay) if relay.phone != phone => Err(ShareError::NotYours),
            Some(_) => Ok(relays.remove(&port).is_some()),
        }
    }

    /// The local ports shared now, with the ports the phone opens.
    pub(crate) fn list(&self) -> Vec<(u16, u16)> {
        let relays = self.lock();
        let mut list: Vec<_> = relays
            .iter()
            .map(|(port, relay)| (*port, relay.public))
            .collect();
        list.sort_unstable();
        list
    }

    /// The table, without relays that ended on their own.
    fn lock(&self) -> MutexGuard<'_, HashMap<u16, Relay>> {
        let mut relays = self.relays.lock().unwrap_or_else(PoisonError::into_inner);
        relays.retain(|_, relay| !relay.line.ended());
        relays
    }
}

/// A connection to `port` on this machine's loopback, IPv4 first, never to
/// `avoid`: a relay listening on the loopback at that very port would
/// otherwise dial itself.
fn local(port: u16, avoid: Option<SocketAddr>) -> Option<TcpStream> {
    [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ]
    .into_iter()
    .map(|ip| SocketAddr::new(ip, port))
    .filter(|address| Some(*address) != avoid)
    .find_map(|address| TcpStream::connect_timeout(&address, CONNECT).ok())
}

fn serve(listener: &TcpListener, port: u16, phone: IpAddr, line: &Arc<Line>) {
    // Blocking: the accept returns for a connection, or for `end`'s wake-up.
    let _ = listener.set_nonblocking(false);
    for client in listener.incoming() {
        if line.ended() {
            break;
        }
        let Ok(client) = client else {
            continue;
        };
        let from = client.peer_addr().map(|address| address.ip());
        // Only the phone that asked; anyone else on the network is turned away.
        if from.ok() != Some(phone) || line.active.load(Ordering::Acquire) >= MAX_CONNECTIONS {
            let _ = client.shutdown(Shutdown::Both);
            continue;
        }
        let id = line.next.fetch_add(1, Ordering::AcqRel);
        if let Ok(handle) = client.try_clone() {
            line.carried().insert(id, handle);
        }
        line.active.fetch_add(1, Ordering::AcqRel);
        line.touch();
        let carrying = line.clone();
        // Reaching the local server can take up to CONNECT; doing it here keeps
        // the accept loop free for the page's other connections.
        let spawned = thread::Builder::new()
            .name("ofa-remote-share-conn".into())
            .spawn(move || {
                match local(port, Some(carrying.listen)) {
                    Some(server) => relay(client, server),
                    None => {
                        let _ = client.shutdown(Shutdown::Both);
                    }
                }
                carrying.carried().remove(&id);
                carrying.active.fetch_sub(1, Ordering::AcqRel);
                carrying.touch();
            });
        if spawned.is_err() {
            line.carried().remove(&id);
            line.active.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// Copies both ways until either side closes.
fn relay(client: TcpStream, server: TcpStream) {
    let _ = client.set_nodelay(true);
    let _ = server.set_nodelay(true);
    let (Ok(client_back), Ok(server_back)) = (client.try_clone(), server.try_clone()) else {
        return;
    };
    let up = thread::Builder::new()
        .name("ofa-remote-share-up".into())
        .spawn(move || pipe(client, server));
    pipe(server_back, client_back);
    if let Ok(up) = up {
        let _ = up.join();
    }
}

fn pipe(mut from: TcpStream, mut to: TcpStream) {
    let mut buffer = [0u8; 16 * 1024];
    loop {
        match from.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                if to.write_all(&buffer[..count]).is_err() {
                    break;
                }
            }
        }
    }
    // One side is done: let the other see the end too.
    let _ = to.shutdown(Shutdown::Write);
    let _ = from.shutdown(Shutdown::Read);
}
