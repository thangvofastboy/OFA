//! `ofa remote peer run NAME -- WORDS`: the controlling app finds the
//! paired computer, reaches it over SSH and its peer listener, and runs the
//! words there through `/api/control`, which classifies them. Nothing here
//! confirms anything: what needs a confirm is refused there.
use super::{
    Error, Result,
    link::{self, Answered},
    secret::Secret,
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

/// Reaches `peer` and runs `words` there, sending `secret` if one is held.
/// Blocks.
pub(crate) fn run(
    peer: &Peer,
    words: &[String],
    secret: Option<&Secret>,
    cancelled: &AtomicBool,
) -> Result<Answered> {
    check(words)?;
    let session = link::connect(peer, cancelled)?;
    session.client.control(words, &peer.token, secret)
}
