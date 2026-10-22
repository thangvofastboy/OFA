//! One session on Discord's gateway: connect over TLS, say hello, answer
//! heartbeats, and hand every message to the caller. A session ends with the
//! reason; staying connected is [`super::bridge`]'s job.
use super::{
    Error,
    error::is_timeout,
    wire::{self, Frame, Inbound},
};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned, pki_types::ServerName};
use secrecy::SecretString;
use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tungstenite::{HandshakeError, Message, WebSocket};

pub(super) const HOST: &str = "gateway.discord.gg";
const CONNECT: Duration = Duration::from_secs(15);
/// How long a read waits, which is how soon a stop request is noticed.
const POLL: Duration = Duration::from_millis(500);

pub(super) type Socket = WebSocket<StreamOwned<ClientConnection, TcpStream>>;

/// Opens the gateway socket to `host`, verifying its certificate against the
/// bundled web roots.
pub(super) fn connect(host: &str) -> Result<Socket, Error> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(Error::Tls)?
            .with_root_certificates(roots)
            .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(|_| Error::Protocol)?;
    let tcp = TcpStream::connect((host, 443)).map_err(Error::Connect)?;
    tcp.set_read_timeout(Some(CONNECT))
        .map_err(Error::Connect)?;
    tcp.set_write_timeout(Some(CONNECT))
        .map_err(Error::Connect)?;
    let connection = ClientConnection::new(Arc::new(config), name).map_err(Error::Tls)?;
    let url = format!("wss://{host}/?v=10&encoding=json");
    let (mut socket, _) = tungstenite::client(url, StreamOwned::new(connection, tcp)).map_err(
        |error| match error {
            HandshakeError::Failure(error) => Error::from(error),
            HandshakeError::Interrupted(_) => Error::Closed,
        },
    )?;
    socket
        .get_mut()
        .sock
        .set_read_timeout(Some(POLL))
        .map_err(Error::Connect)?;
    Ok(socket)
}

/// Runs the session until `stop` is set (`Ok`) or it fails. `ready` is called
/// once Discord accepts the bot. The socket's reads must time out
/// periodically so that `stop` and the heartbeat are looked at.
pub(super) fn session<S: Read + Write>(
    socket: &mut WebSocket<S>,
    token: &SecretString,
    stop: &AtomicBool,
    mut ready: impl FnMut(),
    mut deliver: impl FnMut(Inbound),
) -> Result<(), Error> {
    let mut seq = None;
    let mut interval = None;
    let mut next_beat = Instant::now();
    let mut awaiting_ack = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            return Ok(());
        }
        if let Some(interval) = interval
            && Instant::now() >= next_beat
        {
            if awaiting_ack {
                // No answer to the last heartbeat: the connection is dead.
                return Err(Error::Reconnect);
            }
            socket.send(Message::text(wire::heartbeat(seq)))?;
            awaiting_ack = true;
            next_beat = Instant::now() + interval;
        }
        let message = match socket.read() {
            Ok(message) => message,
            Err(error) if is_timeout(&error) => continue,
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return Err(Error::Closed);
            }
            Err(error) => return Err(error.into()),
        };
        match message {
            Message::Text(text) => match wire::parse(&text, &mut seq)? {
                Frame::Hello { interval: every } => {
                    interval = Some(every);
                    next_beat = Instant::now() + every / 2;
                    socket.send(Message::text(wire::identify(token)))?;
                }
                Frame::HeartbeatAck => awaiting_ack = false,
                Frame::HeartbeatRequest => socket.send(Message::text(wire::heartbeat(seq)))?,
                Frame::InvalidSession | Frame::Reconnect => return Err(Error::Reconnect),
                Frame::Message(inbound) => deliver(inbound),
                Frame::Ready => ready(),
                Frame::Other => {}
            },
            Message::Close(frame) => {
                // 4004 bad token, 4010-4014 bad shard or intents: retrying cannot help.
                return Err(match frame.map(|frame| u16::from(frame.code)) {
                    Some(code @ (4004 | 4010..=4014)) => Error::Rejected { code },
                    _ => Error::Closed,
                });
            }
            _ => {}
        }
    }
}
