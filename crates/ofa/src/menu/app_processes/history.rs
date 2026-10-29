//! Each listed process's recent CPU, a sample per refresh, for the small
//! graph beside its number. Bounded per process, and a process that left the
//! listing leaves the history with it.
use crate::processes::{Identity, Listing};
use std::collections::{HashMap, VecDeque};

/// Samples kept per process: about a minute at the list's refresh rate.
pub(crate) const SAMPLES: usize = 30;

#[derive(Debug, Default)]
pub(crate) struct History {
    cpu: HashMap<Identity, VecDeque<f32>>,
}

impl History {
    /// Adds `listing`'s readings and forgets the processes it no longer has.
    pub(crate) fn record(&mut self, listing: &Listing) {
        self.cpu.retain(|identity, _| {
            listing
                .rows
                .iter()
                .any(|row| row.entry.identity == *identity)
        });
        for row in &listing.rows {
            let samples = self.cpu.entry(row.entry.identity).or_default();
            if samples.len() == SAMPLES {
                samples.pop_front();
            }
            samples.push_back(row.entry.cpu.unwrap_or(0.).max(0.));
        }
    }

    /// The samples for `identity`, oldest first.
    pub(crate) fn cpu(&self, identity: Identity) -> impl Iterator<Item = f32> + '_ {
        self.cpu.get(&identity).into_iter().flatten().copied()
    }
}

#[cfg(test)]
mod tests;
