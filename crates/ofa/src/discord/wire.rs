//! The gateway's JSON frames, parsed and built without a socket.
use super::Error;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

/// Guild messages and their text. Message content is a privileged intent the
/// bot's owner switches on in the Discord developer portal.
const INTENTS: u32 = (1 << 9) | (1 << 15);
/// Longest text kept of one message, in characters.
const MAX_CHARS: usize = 2_000;

/// A message someone wrote in a channel the bot can see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inbound {
    pub(crate) channel: String,
    pub(crate) author: String,
    pub(crate) text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Frame {
    Hello { interval: Duration },
    HeartbeatAck,
    HeartbeatRequest,
    InvalidSession,
    Message(Inbound),
    Other,
    Ready,
    Reconnect,
}

#[derive(Deserialize)]
struct Raw {
    op: u8,
    #[serde(default)]
    d: Value,
    s: Option<u64>,
    t: Option<String>,
}

#[derive(Deserialize)]
struct Created {
    channel_id: String,
    #[serde(default)]
    content: String,
    author: Author,
}

#[derive(Deserialize)]
struct Author {
    id: String,
    #[serde(default)]
    bot: bool,
}

/// Reads one frame and keeps the latest sequence number in `seq`. A message
/// from a bot, this one included, is `Other`: bots never give orders.
pub(super) fn parse(text: &str, seq: &mut Option<u64>) -> Result<Frame, Error> {
    let raw: Raw = serde_json::from_str(text).map_err(|_| Error::Protocol)?;
    if let Some(next) = raw.s {
        *seq = Some(next);
    }
    Ok(match raw.op {
        0 => match raw.t.as_deref() {
            Some("READY") => Frame::Ready,
            Some("MESSAGE_CREATE") => {
                let created: Created =
                    serde_json::from_value(raw.d).map_err(|_| Error::Protocol)?;
                if created.author.bot {
                    Frame::Other
                } else {
                    Frame::Message(Inbound {
                        channel: created.channel_id,
                        author: created.author.id,
                        text: created.content.chars().take(MAX_CHARS).collect(),
                    })
                }
            }
            _ => Frame::Other,
        },
        1 => Frame::HeartbeatRequest,
        7 => Frame::Reconnect,
        9 => Frame::InvalidSession,
        10 => {
            let millis = raw.d.get("heartbeat_interval").and_then(Value::as_u64);
            Frame::Hello {
                interval: Duration::from_millis(
                    millis.ok_or(Error::Protocol)?.clamp(1_000, 120_000),
                ),
            }
        }
        11 => Frame::HeartbeatAck,
        _ => Frame::Other,
    })
}

pub(super) fn identify(token: &SecretString) -> String {
    json!({
        "op": 2,
        "d": {
            "token": token.expose_secret(),
            "intents": INTENTS,
            "properties": { "os": std::env::consts::OS, "browser": "ofa", "device": "ofa" },
        },
    })
    .to_string()
}

pub(super) fn heartbeat(seq: Option<u64>) -> String {
    json!({ "op": 1, "d": seq }).to_string()
}
