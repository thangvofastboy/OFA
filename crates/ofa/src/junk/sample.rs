//! A listing for `ofa cleanup junk --list`: one look, classified, never
//! claimed or signalled. A run looks twice and checks each again before
//! each signal, so the list says what a run would weigh, not what it stops.
use super::classify::Why;
use serde::{Deserialize, Serialize};

/// The most a listing names; the rest count in `more`.
pub(crate) const MAX_LISTED: usize = 60;

/// One thing a run would weigh stopping.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub(crate) enum Sampled {
    /// A Compose project or container no open project uses.
    Docker { name: String },
    Process {
        age_secs: u64,
        memory: u64,
        name: String,
        pid: u32,
        #[serde(flatten)]
        why: Why,
    },
}

/// What one look found, bounded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Sample {
    pub(crate) candidates: Vec<Sampled>,
    /// How many `candidates` left out.
    pub(crate) more: usize,
}

impl Sample {
    /// `found`, processes first, cut to [`MAX_LISTED`].
    pub(crate) fn of(found: impl IntoIterator<Item = Sampled>) -> Self {
        let mut candidates: Vec<Sampled> = found.into_iter().collect();
        let more = candidates.len().saturating_sub(MAX_LISTED);
        candidates.truncate(MAX_LISTED);
        Self { candidates, more }
    }
}

/// The listing of one look, `now` seconds since the Unix epoch.
#[cfg(target_os = "linux")]
pub(super) fn of_look(
    listed: &[super::facts::ProcFacts],
    look: &super::run::Look,
    now: u64,
) -> Sample {
    let started: std::collections::BTreeMap<_, _> = listed
        .iter()
        .filter_map(|facts| Some((facts.key()?, facts.identity.started)))
        .collect();
    let processes = look.processes.iter().map(|(key, candidate)| {
        let shown = look.shown.get(key);
        Sampled::Process {
            age_secs: started
                .get(key)
                .map_or(0, |started| now.saturating_sub(*started)),
            memory: shown.map_or(0, |shown| shown.memory),
            name: shown.map_or_else(|| "process".to_owned(), |shown| shown.name.clone()),
            pid: key.pid,
            why: candidate.why,
        }
    });
    let units = look.units.found().iter().map(|unit| Sampled::Docker {
        name: super::run::unit_name(unit),
    });
    Sample::of(processes.chain(units))
}
