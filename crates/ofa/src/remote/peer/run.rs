//! `ofa remote peer run NAME -- WORDS`: the controlling app finds the
//! paired computer, reaches it over SSH and its peer listener, and runs the
//! words there through `/api/control`, which classifies them. Nothing here
//! confirms anything: what needs a confirm is refused there.
use super::{
    Error, Result,
    link::{self, Answered},
    secret::{Secret, Secrets},
    store::{self, Peer},
};
use std::{path::Path, sync::atomic::AtomicBool};

/// The most words one command may have, as the peer takes them.
pub(crate) const MAX_WORDS: usize = 64;
/// The most bytes the words may have in all.
pub(crate) const MAX_BYTES: usize = 3072;

/// The words, refused before anything is reached when the peer would not
/// take them.
pub(crate) fn check(words: &[String]) -> Result<()> {
    let bytes: usize = words.iter().map(String::len).sum();
    if words.is_empty() || words.len() > MAX_WORDS || bytes > MAX_BYTES {
        return Err(Error::PeerRunSize {
            bytes: MAX_BYTES,
            words: MAX_WORDS,
        });
    }
    Ok(())
}

/// The paired computer `name` names: its SSH device, else its one name.
pub(crate) fn find(peers: Vec<Peer>, name: &str) -> Result<Peer> {
    if let Some(peer) = peers.iter().find(|peer| peer.host == name) {
        return Ok(peer.clone());
    }
    let mut named = peers.into_iter().filter(|peer| peer.name == name);
    match (named.next(), named.next()) {
        (Some(peer), None) => Ok(peer),
        (Some(_), Some(_)) => Err(Error::Ambiguous {
            name: name.to_owned(),
        }),
        (None, _) => Err(Error::NotPaired),
    }
}

/// The paired computer `name` in `state_dir`. Blocks.
pub(crate) fn load(state_dir: &Path, name: &str) -> Result<Peer> {
    find(store::load(state_dir)?, name)
}

/// Reaches `peer` and runs `words` there, sending `secret` if one is held,
/// and `ticket` when the user confirmed what the peer asked. Blocks.
pub(crate) fn run(
    peer: &Peer,
    words: &[String],
    ticket: Option<&str>,
    secret: Option<&Secret>,
    cancelled: &AtomicBool,
) -> Result<Answered> {
    check(words)?;
    let session = link::connect(peer, cancelled)?;
    session.client.control(words, ticket, &peer.token, secret)
}

/// What a `confirm_required` answer asks the user to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The peer's own text, made safe to show: control characters replaced,
    /// at most [`MAX_TEXT`] characters.
    pub(crate) text: String,
    pub(crate) ticket: String,
}

/// The longest peer text a confirm shows.
pub(crate) const MAX_TEXT: usize = 512;
/// The longest ticket the peer may hand out.
const MAX_TICKET: usize = 64;

/// The confirm `answered` asks for, if it is one. The peer is another
/// computer: its text is shown as data, bounded and without controls.
pub(crate) fn asked(answered: &Answered) -> Option<Asked> {
    if answered.status != 428 || answered.body.get("error")?.as_str()? != "confirm_required" {
        return None;
    }
    let ticket = answered.body.get("ticket")?.as_str()?;
    if ticket.is_empty()
        || ticket.len() > MAX_TICKET
        || !ticket.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    let text: String = answered
        .body
        .get("text")?
        .as_str()?
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(MAX_TEXT)
        .collect();
    Some(Asked {
        text,
        ticket: ticket.to_owned(),
    })
}

/// Runs `words` on `peer` on the background executor, with the peer's
/// terminal secret copied from memory, and counts the secret's refusals.
pub(crate) async fn send(
    peer: &Peer,
    words: &[String],
    ticket: Option<String>,
    cx: &mut gpui::AsyncApp,
) -> Result<Answered> {
    let secret = cx.update(|cx| {
        cx.try_global::<Secrets>()
            .and_then(|secrets| secrets.copy(&peer.host))
    });
    let sent = secret.is_some();
    let host = peer.host.clone();
    let (peer, words) = (peer.clone(), words.to_vec());
    let ran = cx
        .background_executor()
        .spawn(async move {
            run(
                &peer,
                &words,
                ticket.as_deref(),
                secret.as_ref(),
                &AtomicBool::new(false),
            )
        })
        .await;
    cx.update(|cx| {
        if sent && cx.has_global::<Secrets>() {
            let secrets = cx.global_mut::<Secrets>();
            match &ran {
                Err(Error::SecretRefused) => {
                    secrets.refused(&host);
                }
                Ok(_) => secrets.accepted(&host),
                Err(_) => {}
            }
        }
    });
    ran
}
