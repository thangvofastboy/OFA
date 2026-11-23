//! A web page of this machine, opened from the phone: a raw TCP relay from the
//! remote-control address to a port on this machine's loopback, so a dev
//! server listening only on `localhost` can be reached over Tailscale.
//!
//! A relay belongs to the paired phone that asked for it: only that phone sees
//! it, shares it again or closes it, and another phone is refused. A
//! connection from any address but that phone's is closed unread; the relay
//! is raw TCP, so phones behind one source address (a subnet router that
//! rewrites it) cannot be told apart there. A relay ends when that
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
/// How often a relay checks whether it has gone idle or its phone was
/// forgotten, which ends it within this long of a revoke on the desktop.
const CHECK: Duration = Duration::from_secs(2);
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

/// Whether the phone with this device id is still paired.
pub(crate) type Paired = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// What one relay's threads share: the connections it carries, so ending it
/// can cut them, and when it last had one.
struct Line {
    stop: AtomicBool,
    /// The paired phone, by its device id, that asked for it.
    owner: String,
    /// Asked by the relay's own threads, never the UI's: ending a relay can
    /// wait on a connection to itself.
    paired: Paired,
    /// The address of the phone that owns it, the only one let through.
    phone: Mutex<IpAddr>,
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

    /// Whether its phone is no longer paired, revoked here or on the desktop.
    fn forgotten(&self) -> bool {
        !(self.paired)(&self.owner)
    }

    /// Starts carrying `client`, from `from`, when that is the owner's address
    /// and there is room. Checked and recorded under the address's lock, so a
    /// [`Line::readdress`] cannot slip between and leave it uncut.
    fn carry(&self, from: Option<IpAddr>, client: &TcpStream) -> Option<u64> {
        let phone = self.phone.lock().unwrap_or_else(PoisonError::into_inner);
        if from != Some(*phone) || self.active.load(Ordering::Acquire) >= MAX_CONNECTIONS {
            return None;
        }
        let id = self.next.fetch_add(1, Ordering::AcqRel);
        if let Ok(handle) = client.try_clone() {
            self.carried().insert(id, handle);
        }
        self.active.fetch_add(1, Ordering::AcqRel);
        Some(id)
    }

    /// Lets only `phone` through from now on. Connections from the old address
    /// are cut, as that address may now be another host's.
    fn readdress(&self, phone: IpAddr) {
        let mut current = self.phone.lock().unwrap_or_else(PoisonError::into_inner);
        if *current == phone {
            return;
        }
        *current = phone;
        // Still under the address's lock, so only old connections are cut.
        for stream in self.carried().values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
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

/// One shared page: where the phone reaches it, and its line.
struct Relay {
    public: u16,
    line: Arc<Line>,
}

impl Relay {
    /// The port the phone `owner`, now at `phone`, opens; refused for another.
    fn reuse(&self, owner: &str, phone: IpAddr) -> Result<u16, ShareError> {
        if self.line.owner != owner {
            return Err(ShareError::NotYours);
        }
        self.line.readdress(phone);
        Ok(self.public)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.line.end();
    }
}

/// The pages shared now, by the local port they lead to.
pub(crate) struct Shares {
    paired: Paired,
    relays: Mutex<HashMap<u16, Relay>>,
}

impl Shares {
    /// No pages shared yet; `paired` says whether a device id is still paired.
    pub(crate) fn new(paired: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        Self {
            paired: Arc::new(paired),
            relays: Mutex::new(HashMap::new()),
        }
    }

    /// Shares `port` with the paired phone `owner` at `phone`, listening on
    /// `bind`, and returns the port the phone opens. Sharing it again keeps the
    /// relay and moves it to the phone's current address; a port another phone
    /// shares is refused.
    pub(crate) fn open(
        &self,
        bind: IpAddr,
        port: u16,
        owner: &str,
        phone: IpAddr,
    ) -> Result<u16, ShareError> {
        {
            let relays = self.lock();
            if let Some(relay) = relays.get(&port) {
                return relay.reuse(owner, phone);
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
            return relay.reuse(owner, phone);
        }
        if relays.len() >= MAX_SHARES {
            return Err(ShareError::Full);
        }
        let line = Arc::new(Line {
            stop: AtomicBool::new(false),
            owner: owner.to_owned(),
            paired: self.paired.clone(),
            phone: Mutex::new(phone),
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
            .spawn(move || serve(&listener, port, &serving))
            .map_err(ShareError::Listen)?;
        let watching = line.clone();
        // Ends the relay once idle; asleep otherwise, so an open share costs nothing.
        let _ = thread::Builder::new()
            .name("ofa-remote-share-idle".into())
            .spawn(move || {
                while !watching.ended() {
                    thread::sleep(CHECK);
                    if watching.idle() || watching.forgotten() {
                        watching.end();
                    }
                }
            });
        relays.insert(
            port,
            Relay {
                public: listen.port(),
                line,
            },
        );
        Ok(listen.port())
    }

    /// Ends the relay to `port` for the phone `owner` that opened it; false
    /// when there was none.
    pub(crate) fn close(&self, port: u16, owner: &str) -> Result<bool, ShareError> {
        let mut relays = self.lock();
        match relays.get(&port) {
            None => Ok(false),
            Some(relay) if relay.line.owner != owner => Err(ShareError::NotYours),
            Some(_) => Ok(relays.remove(&port).is_some()),
        }
    }

    /// Ends the relays of phones no longer paired at once, rather than at
    /// their next check, so a phone that unpaired and paired again under a new
    /// id is not refused its own page by the relay it opened before. A phone
    /// that paired again without unpairing still has its old id paired, and
    /// that id keeps its relays until it is revoked or they go idle.
    pub(crate) fn forget_unpaired(&self) {
        self.lock().retain(|_, relay| !relay.line.forgotten());
    }

    /// The local ports the phone `owner` shares now, with the ports it opens.
    pub(crate) fn list(&self, owner: &str) -> Vec<(u16, u16)> {
        let relays = self.lock();
        let mut list: Vec<_> = relays
            .iter()
            .filter(|(_, relay)| relay.line.owner == owner)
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

fn serve(listener: &TcpListener, port: u16, line: &Arc<Line>) {
    // Blocking: the accept returns for a connection, or for `end`'s wake-up.
    let _ = listener.set_nonblocking(false);
    for client in listener.incoming() {
        if line.ended() {
            break;
        }
        let Ok(client) = client else {
            continue;
        };
        if line.forgotten() {
            let _ = client.shutdown(Shutdown::Both);
            line.end();
            break;
        }
        let from = client.peer_addr().map(|address| address.ip()).ok();
        // Only the phone that asked; anyone else on the network is turned away.
        let Some(id) = line.carry(from, &client) else {
            let _ = client.shutdown(Shutdown::Both);
            continue;
        };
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
