//! Failed pairings, tokens and terminal keys, counted per peer address: ten
//! within a minute close the door to that address for a minute, so one host
//! cannot lock every phone out. Addresses are keyed as connections are
//! ([`http::peer_key`]): a Tailscale or loopback peer by its own address,
//! since a tailnet's devices share one /64. On loopback, where a peer PC
//! arrives over an SSH forward, wrong tokens and wrong pairing codes count
//! apart, so a local process guessing tokens leaves pairing to its own strict
//! count; any local process can still use up the loopback listener's
//! connection places (`http::MAX_PER_PEER`).
use super::http;
use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    time::{Duration, Instant},
};

const LOCK_AFTER: usize = 10;
const WINDOW: Duration = Duration::from_secs(60);
/// Addresses remembered at once. Beyond it an unlocked one is forgotten
/// first, the one that failed longest ago, so a flood of addresses stays
/// bounded without freeing a locked address.
const MAX_PEERS: usize = 64;

#[derive(Default)]
struct Strikes {
    failures: VecDeque<Instant>,
    until: Option<Instant>,
}

/// What a failure was a try at.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Attempt {
    /// A pairing code.
    Pair,
    /// A device token or the terminal's secret key.
    Token,
}

/// A count's key: the address, and on loopback what was tried.
type Key = (Option<IpAddr>, Option<Attempt>);

fn count_of(peer: Option<IpAddr>, attempt: Attempt) -> Key {
    let split = peer.is_some_and(|ip| ip.is_loopback());
    (peer.map(http::peer_key), split.then_some(attempt))
}

/// Requests with no known peer share one count.
#[derive(Default)]
pub(super) struct Lockout(HashMap<Key, Strikes>);

impl Lockout {
    pub(super) fn locked(&self, now: Instant, peer: Option<IpAddr>, attempt: Attempt) -> bool {
        self.0
            .get(&count_of(peer, attempt))
            .and_then(|strikes| strikes.until)
            .is_some_and(|until| now < until)
    }

    pub(super) fn fail(&mut self, now: Instant, peer: Option<IpAddr>, attempt: Attempt) {
        let peer = count_of(peer, attempt);
        let peers = &mut self.0;
        peers.retain(|_, strikes| {
            strikes
                .failures
                .retain(|at| now.duration_since(*at) < WINDOW);
            !strikes.failures.is_empty() || strikes.until.is_some_and(|until| now < until)
        });
        if !peers.contains_key(&peer)
            && peers.len() >= MAX_PEERS
            // A locked address is forgotten last, and then the one whose lock
            // ends soonest; otherwise the one that failed longest ago.
            && let Some(oldest) = peers
                .iter()
                .min_by_key(|(_, strikes)| {
                    let locked = strikes.until.filter(|until| now < *until);
                    (locked.is_some(), locked, strikes.failures.back().copied())
                })
                .map(|(key, _)| *key)
        {
            peers.remove(&oldest);
        }
        let strikes = peers.entry(peer).or_default();
        strikes.failures.push_back(now);
        if strikes.failures.len() >= LOCK_AFTER {
            strikes.failures.clear();
            strikes.until = Some(now + WINDOW);
        }
    }
}

/// An IPv6 address by its /64, which one host can fill with addresses of its
/// own; [`http::peer_key`] builds on it.
pub(super) fn key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => {
            let mut octets = v6.octets();
            octets[8..].fill(0);
            IpAddr::from(octets)
        }
    }
}
