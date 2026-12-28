//! Which processes of one listing are junk, and why. Pure: the listing, the
//! open panes and the time come in, so every rule is tested without real
//! processes. The rules keep first and judge last; every fact a rule needs
//! that is unknown keeps the process.

use super::{
    Error,
    facts::{Owner, ProcFacts, ProcKey},
    kinds::{self, Kind, Reach},
    panes::{DaemonKey, PaneSets},
};
use crate::processes::Identity;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::Duration,
};

/// Younger processes are kept: a new pane's shell the snapshot does not
/// show yet, a tool just started.
pub(crate) const MIN_AGE: Duration = Duration::from_secs(10 * 60);

/// Why a process is junk; `ofa cleanup junk --list` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub(crate) enum Why {
    /// Started in a pane that is closed now.
    ClosedPane { kind: Kind },
    /// A tool of an OFA that is no longer running.
    LeftByOfa,
    /// A tool of this OFA that left its process tree.
    Stray,
}

/// A junk process: why, and for a closed pane's, the daemon run whose
/// panes said so. Two looks agree only on equal candidates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) daemon: Option<DaemonKey>,
    pub(crate) why: Why,
}

pub(crate) type Candidates = BTreeMap<ProcKey, Candidate>;

/// Start times come from the boot time plus clock ticks, and the boot time
/// a listing reads can move by a second between listings: a mark and a
/// listed process within this many seconds of each other are the same.
const START_SLACK: u64 = 2;

/// The junk of one listing. `me` is this OFA, found by its pid, whose own
/// listed users the others must share; `now` is seconds since the Unix
/// epoch.
pub(crate) fn classify(
    facts: &[ProcFacts],
    panes: &PaneSets,
    me: Identity,
    now: u64,
) -> Result<Candidates, Error> {
    let own = facts
        .iter()
        .find(|facts| facts.identity.pid == me.pid)
        .ok_or(Error::OwnProcessUnlisted)?;
    let me = own.identity;
    let (Some(uid), Some(euid)) = (own.uid, own.euid) else {
        return Err(Error::OwnProcessUnlisted);
    };
    if uid == 0 || euid == 0 {
        return Err(Error::RunsAsRoot);
    }
    let mut listing = Listing {
        by_pid: facts
            .iter()
            .map(|facts| (facts.identity.pid, facts))
            .collect(),
        euid,
        held: HashSet::new(),
        me,
        now,
        panes,
        uid,
    };
    // Herdr gives a pane moved to another workspace a new id, and its
    // processes keep the old one; the pane's own processes still run below
    // the daemon, so an id they hold is open.
    listing.held = facts
        .iter()
        .filter(|facts| listing.any_above(facts, |above| kinds::is_herdr(&above.names())))
        .filter_map(|facts| facts.pane_id.clone())
        .collect();
    let found: HashMap<ProcKey, (&ProcFacts, Candidate)> = facts
        .iter()
        .filter_map(|facts| Some((facts.key()?, (facts, listing.judge(facts)?))))
        .collect();
    Ok(found
        .iter()
        .filter(|(_, (facts, candidate))| !listing.started_by_live(facts, candidate, &found))
        .map(|(key, (_, candidate))| (*key, candidate.clone()))
        .collect())
}

/// What both looks found alike: the same process, the same reason, and
/// for a closed pane, the same daemon run.
pub(crate) fn intersect(first: Candidates, second: &Candidates) -> Candidates {
    first
        .into_iter()
        .filter(|(identity, candidate)| second.get(identity) == Some(candidate))
        .collect()
}

fn same(mark: Identity, listed: Identity) -> bool {
    mark.pid == listed.pid && mark.started.abs_diff(listed.started) <= START_SLACK
}

struct Listing<'a> {
    by_pid: HashMap<u32, &'a ProcFacts>,
    euid: u32,
    /// Pane ids held by processes running below a Herdr daemon.
    held: HashSet<String>,
    me: Identity,
    now: u64,
    panes: &'a PaneSets,
    uid: u32,
}

impl Listing<'_> {
    fn judge(&self, facts: &ProcFacts) -> Option<Candidate> {
        if !self.may_judge(facts) || self.protected(facts) {
            return None;
        }
        let names = facts.names();
        match facts.owner {
            Owner::Unknown => None,
            // The mark alone never makes junk: a debug adapter passes it on
            // to what it debugs.
            Owner::By(_) if !kinds::ofa_tool(&names, &facts.argv) => None,
            // Inside this OFA's tree it is protected above.
            Owner::By(owner) if same(owner, self.me) => Some(Candidate {
                daemon: None,
                why: Why::Stray,
            }),
            // Another live OFA's: its own runs judge its strays. An OFA at
            // the mark's pid keeps it whatever its start time reads.
            Owner::By(owner) if self.live(owner) => None,
            Owner::By(_) => Some(Candidate {
                daemon: None,
                why: Why::LeftByOfa,
            }),
            Owner::Unmarked => {
                let daemon = self.panes.daemon(facts.socket.as_deref()?)?;
                let pane = facts.pane_id.as_deref()?;
                if daemon.is_open(pane) {
                    return None;
                }
                let kind = kinds::kind(&names, &facts.argv)?;
                Some(Candidate {
                    daemon: Some(daemon.key()),
                    why: Why::ClosedPane { kind },
                })
            }
        }
    }

    /// Whether a closed pane's process runs below a live process started
    /// in some pane (this one or another) that is not junk itself: a GUI
    /// app or a supervisor that outlived its pane and still runs what it
    /// started. A shell, or any other self-only name, does not count; a
    /// parent that is junk itself (`npm run dev` above `vite`) does not
    /// either; nor does a subreaper with no pane variables, such as
    /// `systemd --user`, so orphans are still judged.
    fn started_by_live(
        &self,
        facts: &ProcFacts,
        candidate: &Candidate,
        found: &HashMap<ProcKey, (&ProcFacts, Candidate)>,
    ) -> bool {
        let Why::ClosedPane { .. } = candidate.why else {
            return false;
        };
        let mut seen = HashSet::from([facts.identity.pid]);
        let mut parent = facts.parent;
        while let Some(above) = parent.and_then(|pid| self.by_pid.get(&pid)) {
            if !seen.insert(above.identity.pid) {
                return true;
            }
            let junk = above.key().is_some_and(|key| found.contains_key(&key));
            if above.pane_id.is_some()
                && !junk
                && kinds::never(&above.names()) != Some(Reach::Itself)
            {
                return true;
            }
            parent = above.parent;
        }
        false
    }

    fn live(&self, owner: Identity) -> bool {
        self.by_pid
            .get(&owner.pid)
            .is_some_and(|listed| same(owner, listed.identity) || kinds::is_ofa(&listed.names()))
    }

    /// The rules about the process alone.
    fn may_judge(&self, facts: &ProcFacts) -> bool {
        let old_enough = self
            .now
            .checked_sub(facts.identity.started)
            .is_some_and(|age| age >= MIN_AGE.as_secs());
        facts.identity != self.me
            && facts.uid == Some(self.uid)
            && facts.euid == Some(self.euid)
            && facts.identity.pid != 1
            && old_enough
            && facts.sighup_ignored == Some(false)
            && kinds::never(&facts.names()).is_none()
    }

    /// Whether the process or any process above it holds what protects
    /// every process below: this or any OFA, a Herdr daemon, a session
    /// holder, a terminal, or an open pane.
    fn protected(&self, facts: &ProcFacts) -> bool {
        self.any_above(facts, |above| self.protects(above))
    }

    /// Whether `test` holds for the process or any process above it, up to
    /// pid 1. A process other than pid 1 without a parent, a parent missing
    /// from the listing, or a loop, is unknown and counts.
    fn any_above(&self, facts: &ProcFacts, test: impl Fn(&ProcFacts) -> bool) -> bool {
        let mut seen = HashSet::new();
        let mut current = facts;
        loop {
            if !seen.insert(current.identity.pid) || test(current) {
                return true;
            }
            if current.identity.pid == 1 {
                return false;
            }
            match current
                .parent
                .filter(|&parent| parent != 0)
                .and_then(|parent| self.by_pid.get(&parent))
            {
                Some(above) => current = above,
                None => return true,
            }
        }
    }

    fn protects(&self, facts: &ProcFacts) -> bool {
        let open = facts.pane_id.as_deref().is_some_and(|pane| {
            self.held.contains(pane)
                || match facts
                    .socket
                    .as_deref()
                    .and_then(|api| self.panes.daemon(api))
                {
                    Some(daemon) => daemon.is_open(pane),
                    None => self.panes.any_open(pane),
                }
        });
        facts.identity == self.me
            || facts.tty != Some(false)
            || open
            || kinds::never(&facts.names()) == Some(Reach::Descendants)
    }
}
