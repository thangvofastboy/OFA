//! `cleanup junk` as lines for a person: the schedule, Docker stopping,
//! the run in progress, the last skip, the history, and with `--list` what
//! one look found.
use super::{
    auto::{NOT_CONFIRMED, phase, record, scope, skip, trigger, when},
    text::printable,
};
use crate::{
    control::{
        client::hosts::bytes,
        protocol::cleanup::{JunkStatus, Listing, NextRun, Platform, ScopeState},
    },
    housekeeping::state::Found,
    junk::Sampled,
};
use std::fmt::Write as _;

fn schedule(status: &JunkStatus) -> String {
    let every = status.every_minutes;
    match (status.schedule, status.next) {
        (ScopeState::Off, _) => "off".to_owned(),
        (ScopeState::NotConfirmed, _) => format!("every {every} minutes, {NOT_CONFIRMED}"),
        (ScopeState::On, NextRun::At { at, grace: true }) => format!(
            "every {every} minutes, next not before {} (just started)",
            when(at)
        ),
        (ScopeState::On, NextRun::At { at, grace: false }) => {
            format!("every {every} minutes, next at {}", when(at))
        }
        (ScopeState::On, NextRun::Now) => format!("every {every} minutes, due now"),
        (ScopeState::On, NextRun::Off) => {
            format!("every {every} minutes, not scheduled: the interval is out of range")
        }
    }
}

fn age(secs: u64) -> String {
    match secs {
        0..3600 => format!("{} min", secs / 60),
        3600..86_400 => format!("{} h", secs / 3600),
        _ => format!("{} d", secs / 86_400),
    }
}

fn candidate(sampled: &Sampled) -> String {
    match sampled {
        Sampled::Docker { name } => format!("docker {}: no open project uses it", printable(name)),
        Sampled::Process {
            age_secs,
            memory,
            name,
            pid,
            why,
        } => {
            let why = match why {
                crate::junk::Why::ClosedPane { .. } => "from a closed pane",
                crate::junk::Why::LeftByOfa => "left by an earlier OFA",
                crate::junk::Why::Stray => "left this OFA's process tree",
            };
            format!(
                "{} (pid {pid}), {why}, up {}, {}",
                printable(name),
                age(*age_secs),
                bytes(*memory)
            )
        }
    }
}

fn listing(text: &mut String, list: &Listing) {
    match list {
        Listing::Failed { error } => {
            let _ = write!(text, "\nCould not look: {}", printable(error));
        }
        Listing::Skipped { reason } => {
            let _ = write!(text, "\nDid not look: {}", skip(*reason));
        }
        Listing::Listed { sample } if sample.candidates.is_empty() => {
            text.push_str("\nNothing a run would stop now");
        }
        Listing::Listed { sample } => {
            text.push_str(
                "\nA run would weigh stopping (it looks again a minute later and checks each first):",
            );
            for sampled in &sample.candidates {
                let _ = write!(text, "\n  {}", candidate(sampled));
            }
            if sample.more > 0 {
                let _ = write!(text, "\n  and {} more", sample.more);
            }
        }
    }
}

/// The status as lines.
pub(super) fn text(status: &JunkStatus) -> String {
    let mut text = String::from("Junk process clean up\n");
    if status.platform == Platform::Unsupported {
        text.push_str("  Not supported on this platform");
        return text;
    }
    let file = match status.state_file {
        Found::Ok | Found::Missing => None,
        Found::Bad => Some("its state file is damaged, so nothing counts as confirmed"),
        Found::OtherVersion => {
            Some("its state file is another OFA version's, so nothing counts as confirmed")
        }
        Found::Unreadable => Some("its state file could not be read now"),
    };
    if let Some(file) = file {
        let _ = writeln!(text, "  Note: {file}");
    }
    let _ = writeln!(text, "  Schedule: {}", schedule(status));
    let _ = writeln!(text, "  Docker containers: {}", scope(status.docker));
    let _ = writeln!(text, "  SIGKILL after {} s", status.term_secs);
    if let Some(last) = status.last_skip {
        let _ = writeln!(
            text,
            "  Last skipped: {} ({})",
            when(last.at),
            skip(last.reason)
        );
    }
    if let Some(running) = &status.running {
        let _ = writeln!(
            text,
            "  Running: {}, {}, in \"{}\"",
            phase(running.phase),
            trigger(running.trigger.as_ref()),
            printable(&running.window_title)
        );
    }
    if status.history.is_empty() {
        text.push_str("No junk clean up has run yet");
    } else {
        text.push_str("History, newest first:");
        for entry in &status.history {
            let _ = write!(text, "\n  {}", record(entry));
        }
    }
    if let Some(list) = &status.list {
        listing(&mut text, list);
    }
    text
}
