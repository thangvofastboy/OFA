//! The link to a peer: what its OFA says over SSH, and the HTTP client that
//! talks to its peer listener through an SSH forward.
//!
//! Over SSH, `ofa remote status --json` gives the peer's `peer_port`, whether
//! its peer listener serves, and its public key. Only a serving listener is
//! paired with: while it does not serve, any local process could hold its
//! port. The forward goes to `127.0.0.1:peer_port`, never the phone port.
//!
//! [`Client::send`] is the one way a request leaves: it first has the far
//! end sign a fresh nonce with the pinned key, and only then sends the code,
//! token or secret. Every request proves again, so a process that takes the
//! port between two requests gets nothing.
use super::{Error, Result, secret::Secret, store::Token};
use crate::remote::{
    PeerListener,
    peer_identity::{self, NONCE_LEN, PUBLIC_LEN, SIGNATURE_LEN},
};
use herdr_client::ScriptLimits;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    num::NonZeroU16,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// Runs the peer's real `ofa` with the arguments that follow. The managed
/// browser shim, a shell script also named `ofa`, is passed over: it answers
/// only browser commands.
const FIND_OFA: &str = r##"set -u
IFS=:
for dir in $PATH /usr/local/bin /usr/bin "$HOME/.local/bin"; do
  [ -f "$dir/ofa" ] && [ -x "$dir/ofa" ] || continue
  [ "$(head -c 2 "$dir/ofa")" = "#!" ] && continue
  exec "$dir/ofa" "$@"
done
echo "OFA is not installed there" >&2
exit 127
"##;
/// The script that asks the peer's OFA for its status.
pub(crate) fn status_script() -> String {
    format!("set -- remote status --json\n{FIND_OFA}")
}
/// The script that has the peer's OFA issue a pairing code to this SSH shell.
pub(crate) fn pair_code_script() -> String {
    format!("set -- remote pair-code --json\n{FIND_OFA}")
}
/// Bounds on what the peer's OFA prints over SSH.
pub(crate) const SSH_LIMITS: ScriptLimits = ScriptLimits {
    output: 64 * 1024,
    idle: Duration::from_secs(15),
};
/// Each request through the forward, connect to last byte.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// The largest answer read from the peer.
const MAX_REPLY: u64 = 256 * 1024;

/// Why the peer cannot be paired with or reached now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unready {
    // keep-sorted start
    #[error("its peer link is off; turn it on in OFA's Settings on that computer")]
    LinkOff,
    #[error("its peer link has no identity yet")]
    NoKey,
    #[error("OFA is not running there")]
    NotRunning,
    #[error("its peer listener could not open its port")]
    PortFailed,
    #[error("its peer listener serves another port than its settings say")]
    PortMismatch,
    #[error("its peer link waits for its confirmation in Settings on that computer")]
    Unconfirmed,
    // keep-sorted end
}

/// What a peer's status must say for a pairing or a connect to go ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    pub(crate) peer_port: NonZeroU16,
    pub(crate) server_key: [u8; PUBLIC_LEN],
}

/// The fields of `ofa remote status --json` the link reads. The output came
/// over SSH from the other computer: parsed strictly, and only these.
#[derive(Deserialize)]
struct StatusView {
    #[serde(default)]
    peer_key: Option<String>,
    #[serde(default)]
    peer_link: bool,
    #[serde(default)]
    peer_listener: Option<PeerListener>,
    #[serde(default)]
    peer_port: Option<u16>,
}

/// Reads the peer's status output; ready only when its peer listener serves
/// on its `peer_port` and it has a key.
pub(crate) fn ready(output: &[u8]) -> Result<Ready> {
    let status: StatusView = serde_json::from_slice(output).map_err(Error::BadStatus)?;
    if !status.peer_link {
        return Err(Unready::LinkOff.into());
    }
    let port = status
        .peer_port
        .and_then(NonZeroU16::new)
        .ok_or(Unready::LinkOff)?;
    match status.peer_listener.ok_or(Unready::NotRunning)? {
        PeerListener::Off => return Err(Unready::LinkOff.into()),
        PeerListener::Unconfirmed => return Err(Unready::Unconfirmed.into()),
        PeerListener::Failed { .. } => return Err(Unready::PortFailed.into()),
        PeerListener::Serving { address } => {
            if address.port() != port.get() || !address.ip().is_loopback() {
                return Err(Unready::PortMismatch.into());
            }
        }
    }
    let server_key = status
        .peer_key
        .as_deref()
        .and_then(peer_identity::from_hex::<PUBLIC_LEN>)
        .ok_or(Unready::NoKey)?;
    Ok(Ready {
        peer_port: port,
        server_key,
    })
}

/// The code `ofa remote pair-code --json` printed: six digits, nothing else.
pub(crate) fn issued_code(output: &[u8]) -> Result<String> {
    #[derive(Deserialize)]
    struct Issued {
        code: String,
    }
    let issued: Issued = serde_json::from_slice(output).map_err(Error::BadStatus)?;
    if issued.code.len() == 6 && issued.code.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(issued.code)
    } else {
        Err(Error::BadPairing)
    }
}

/// Runs `body` on the SSH device `target` within [`SSH_LIMITS`]. Blocks.
pub(crate) fn over_ssh(target: &str, body: &str, cancelled: &AtomicBool) -> Result<Vec<u8>> {
    let target = herdr_client::ConnectTarget::Ssh {
        target: target.to_owned(),
        session: "default".to_owned(),
    };
    let host = crate::teleport::Host::new(&target).map_err(|_| Error::Unsupported)?;
    host.capture_bounded(body, SSH_LIMITS, cancelled)
        .map_err(Error::Ssh)
}

/// A pairing's answer: the token the peer issued and the id it gave this
/// computer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Paired {
    pub(crate) device_id: String,
    pub(crate) token: Token,
}

/// What a request carries besides its path.
pub(crate) enum Credential<'a> {
    /// A pairing code, sent once.
    Code { code: &'a str, name: &'a str },
    /// The token, and the terminal secret for writes when the user gave it.
    Token {
        token: &'a Token,
        secret: Option<&'a Secret>,
    },
}

/// HTTP to the peer listener through the forward's local end.
pub(crate) struct Client {
    agent: ureq::Agent,
    base: String,
    server_key: [u8; PUBLIC_LEN],
}

impl Client {
    /// A client for the forward listening on `127.0.0.1:local_port`. It never
    /// uses a proxy from the environment, which would carry the token
    /// elsewhere, and never follows a redirect.
    pub(crate) fn new(
        local_port: NonZeroU16,
        server_key: [u8; PUBLIC_LEN],
        timeout: Duration,
    ) -> Self {
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
            .build()
            .into();
        Self {
            agent,
            base: format!("http://127.0.0.1:{local_port}"),
            server_key,
        }
    }

    /// Pairs with `code`, after the far end proved it holds the pinned key.
    pub(crate) fn pair(&self, code: &str, name: &str) -> Result<Paired> {
        let answer = self.send(
            "/api/pair",
            Some(json!({})),
            Credential::Code { code, name },
        )?;
        let token = answer.get("token").and_then(Value::as_str);
        let device_id = answer
            .get("device")
            .and_then(|device| device.get("id"))
            .and_then(Value::as_str);
        match (token, device_id) {
            (Some(token), Some(device_id)) if !token.is_empty() && !device_id.is_empty() => {
                Ok(Paired {
                    device_id: device_id.to_owned(),
                    token: Token::new(token.to_owned()),
                })
            }
            _ => Err(Error::BadPairing),
        }
    }

    /// The one way a request is sent: prove, then send `credential` to
    /// `path`, a POST with `body` or a GET without one.
    pub(crate) fn send(
        &self,
        path: &str,
        body: Option<Value>,
        credential: Credential<'_>,
    ) -> Result<Value> {
        let (status, text) = self.exchange(path, body, credential)?;
        match status {
            200..=299 => serde_json::from_str(&text).map_err(|_| Error::BadPairing),
            status => Err(refusal(status, &text)),
        }
    }

    /// Runs `ofa WORDS` on the peer through `/api/control`. A refusal that
    /// says why (403, 400, 422) is an answer, as a success is; what stops
    /// the link (no token, no approval, the secret, a lockout) is an error.
    pub(crate) fn control(
        &self,
        words: &[String],
        ticket: Option<&str>,
        token: &Token,
        secret: Option<&Secret>,
    ) -> Result<Answered> {
        let mut body = json!({ "args": words });
        if let Some(ticket) = ticket {
            body["ticket"] = json!(ticket);
        }
        let (status, text) = self.exchange(
            "/api/control",
            Some(body),
            Credential::Token { token, secret },
        )?;
        let failed = refusal(status, &text);
        if ((200..=299).contains(&status) || matches!(failed, Error::Refused { .. }))
            && let Ok(body) = serde_json::from_str::<Value>(&text)
        {
            return Ok(Answered { body, status });
        }
        Err(failed)
    }

    /// Proves the far end, then sends; the status and the bounded body.
    fn exchange(
        &self,
        path: &str,
        body: Option<Value>,
        credential: Credential<'_>,
    ) -> Result<(u16, String)> {
        self.prove()?;
        let url = format!("{}{path}", self.base);
        let mut response = match body {
            Some(mut body) => {
                let mut request = self
                    .agent
                    .post(&url)
                    .header("content-type", "application/json")
                    .header("x-ofa-remote", "1");
                match credential {
                    Credential::Code { code, name } => {
                        body["code"] = json!(code);
                        body["name"] = json!(name);
                    }
                    Credential::Token { token, secret } => {
                        request =
                            request.header("authorization", format!("Bearer {}", token.expose()));
                        if let Some(secret) = secret {
                            request = request.header("x-ofa-terminal-secret", secret.expose());
                        }
                    }
                }
                request.send(body.to_string().as_bytes())
            }
            None => {
                let mut request = self.agent.get(&url);
                if let Credential::Token { token, secret } = credential {
                    request = request.header("authorization", format!("Bearer {}", token.expose()));
                    if let Some(secret) = secret {
                        request = request.header("x-ofa-terminal-secret", secret.expose());
                    }
                }
                request.call()
            }
        }
        .map_err(|error| Error::Unreachable(Box::new(error)))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_REPLY)
            .read_to_string()
            .map_err(|error| Error::Unreachable(Box::new(error)))?;
        Ok((status, text))
    }

    /// Has the far end sign a fresh nonce; anything but a valid signature
    /// by the pinned key stops here, before anything secret is sent.
    fn prove(&self) -> Result<()> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| Error::BadProof)?;
        let url = format!("{}/api/peer/hello", self.base);
        let mut response = self
            .agent
            .post(&url)
            .header("content-type", "application/json")
            .header("x-ofa-remote", "1")
            .send(
                json!({ "nonce": peer_identity::hex(&nonce) })
                    .to_string()
                    .as_bytes(),
            )
            .map_err(|error| Error::Unreachable(Box::new(error)))?;
        if response.status().as_u16() != 200 {
            return Err(Error::BadProof);
        }
        let text = response
            .body_mut()
            .with_config()
            .limit(4 * 1024)
            .read_to_string()
            .map_err(|_| Error::BadProof)?;
        let signature = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|answer| answer.get("signature")?.as_str().map(str::to_owned))
            .and_then(|hex| peer_identity::from_hex::<SIGNATURE_LEN>(&hex))
            .ok_or(Error::BadProof)?;
        if peer_identity::verify(&self.server_key, &nonce, &signature) {
            Ok(())
        } else {
            Err(Error::BadProof)
        }
    }
}

/// What a non-success `status` with body `text` means for the link.
fn refusal(status: u16, text: &str) -> Error {
    match status {
        401 => Error::Unauthorized,
        403 => match serde_json::from_str::<Value>(text)
            .ok()
            .as_ref()
            .and_then(|answer| answer.get("error")?.as_str())
        {
            Some("needs_approval") => Error::NeedsApproval,
            Some("terminal_secret" | "secret_required") => Error::SecretRefused,
            _ => Error::Refused { status },
        },
        429 => Error::Locked,
        status => Error::Refused { status },
    }
}

/// What the peer answered a relayed command: its status and JSON body.
#[derive(Debug)]
pub(crate) struct Answered {
    pub(crate) body: Value,
    pub(crate) status: u16,
}

/// How long the forward may take to listen.
const FORWARD_WAIT: Duration = Duration::from_secs(20);

/// A forward to a peer's listener and the client that talks through it.
/// Dropping it stops the forward.
pub(crate) struct Session {
    pub(crate) client: Client,
    _forward: herdr_client::PortForward,
}

/// Forwards a local port to `127.0.0.1:peer_port` on `host`, the peer
/// listener's own address, and waits for it to listen. Blocks.
pub(crate) fn open(host: &str, ready: Ready, cancelled: &AtomicBool) -> Result<Session> {
    let forward = herdr_client::PortForward::start_to(
        host,
        herdr_client::ForwardTo::Ipv4Loopback,
        ready.peer_port,
    )
    .map_err(Error::Forward)?;
    let deadline = Instant::now() + FORWARD_WAIT;
    let local_port = loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        match forward.try_event() {
            Some(herdr_client::ForwardEvent::Listening { local_port }) => break local_port,
            Some(herdr_client::ForwardEvent::Ended(error)) => return Err(Error::Forward(error)),
            None if Instant::now() >= deadline => return Err(Error::ForwardTimedOut),
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    let local_port = NonZeroU16::new(local_port).ok_or(Error::ForwardTimedOut)?;
    Ok(Session {
        client: Client::new(local_port, ready.server_key, REQUEST_TIMEOUT),
        _forward: forward,
    })
}

/// Reads the peer's status over SSH, and goes on only if it is ready.
/// Blocks.
pub(crate) fn status_over_ssh(host: &str, cancelled: &AtomicBool) -> Result<Ready> {
    ready(&over_ssh(host, &status_script(), cancelled)?)
}

/// What a pairing is given.
pub(crate) struct Pairing<'a> {
    /// The saved SSH device the peer is reached through.
    pub(crate) host: &'a str,
    /// The peer's screen code, or none to get one over SSH.
    pub(crate) code: Option<&'a str>,
    /// What the peer lists this computer as.
    pub(crate) name: &'a str,
    /// Unix seconds now, kept as when it paired.
    pub(crate) unix: i64,
}

/// Pairs with the peer behind `pairing.host`: its status and key over SSH,
/// the forward, a proof by that key, and only then the code. Blocks.
pub(crate) fn pair(pairing: &Pairing<'_>, cancelled: &AtomicBool) -> Result<super::store::Peer> {
    let ready = status_over_ssh(pairing.host, cancelled)?;
    let session = open(pairing.host, ready, cancelled)?;
    let (code, paired_with) = match pairing.code {
        Some(code) => (code.to_owned(), super::store::PairedWith::ScreenCode),
        None => (
            issued_code(&over_ssh(pairing.host, &pair_code_script(), cancelled)?)?,
            super::store::PairedWith::SshCode,
        ),
    };
    let paired = session.client.pair(&code, pairing.name)?;
    Ok(super::store::Peer {
        device_id: paired.device_id,
        host: pairing.host.to_owned(),
        name: pairing.name.to_owned(),
        paired: pairing.unix,
        paired_with,
        peer_port: ready.peer_port,
        server_key: peer_identity::hex(&ready.server_key),
        token: paired.token,
    })
}

/// Connects to a paired peer: its status over SSH must still name the key
/// pinned at pairing and the same port. Blocks.
pub(crate) fn connect(peer: &super::store::Peer, cancelled: &AtomicBool) -> Result<Session> {
    let ready = pinned(peer, status_over_ssh(&peer.host, cancelled)?)?;
    open(&peer.host, ready, cancelled)
}

/// `ready` if it names the key pinned at pairing. The port may move: the
/// proof by the key is what the forward's far end is judged by.
pub(crate) fn pinned(peer: &super::store::Peer, ready: Ready) -> Result<Ready> {
    let pinned =
        peer_identity::from_hex::<PUBLIC_LEN>(&peer.server_key).ok_or(Error::KeyChanged)?;
    if ready.server_key != pinned {
        return Err(Error::KeyChanged);
    }
    Ok(ready)
}
