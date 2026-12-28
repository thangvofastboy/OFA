//! `cleanup auto` as lines for a person: each scope, the next scheduled
//! run, the run in progress, the last skip, and the history.
use super::text::printable;
use crate::{
    control::{
        client::hosts::bytes,
        protocol::cleanup::{AutoStatus, NextRun, ScopeState},
    },
    housekeeping::{
        HostSkip, JobKind, JobResult, Outcome, Record, Trigger,
        run::Phase,
        state::{Found, SkipReason},
    },
};
use chrono::{DateTime, Utc};
use std::fmt::Write as _;

pub(super) const NOT_CONFIRMED: &str =
    "on in the config file but not confirmed: confirm in Settings > Clean up";

pub(super) fn when(at: DateTime<Utc>) -> String {
    at.with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

pub(super) fn scope(state: ScopeState) -> &'static str {
    match state {
        ScopeState::NotConfirmed => NOT_CONFIRMED,
        ScopeState::Off => "off",
        ScopeState::On => "on",
    }
}

pub(super) fn trigger(trigger: Option<&Trigger>) -> &'static str {
    match trigger {
        None => "started by you",
        Some(Trigger::AfterScan) => "after a scan",
        Some(Trigger::PhoneRunNow { .. }) => "run now from a phone",
        Some(Trigger::RunNow) => "run now in Settings",
        Some(Trigger::Schedule) => "scheduled",
    }
}

pub(super) fn phase(phase: Phase) -> &'static str {
    match phase {
        Phase::Countdown => "counting down",
        Phase::Removing => "removing",
        Phase::Sampling => "looking for junk processes",
        Phase::Scanning => "scanning",
        Phase::Stopping => "stopping junk processes",
        Phase::Worktrees => "removing worktrees",
    }
}

pub(super) fn skip(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::Busy => "another clean up was running",
        SkipReason::Countdown => "a clean up was counting down",
        SkipReason::DrawerOpen => "the Clean up drawer was open",
        SkipReason::NoLocalPeer => "no window showed this machine's own session",
        SkipReason::NotConfirmed => "not confirmed in Settings",
        SkipReason::OnBattery => "on battery",
        SkipReason::OtherProcess => "another OFA was running one",
        SkipReason::RunsAsRoot => "OFA ran as root, and junk clean up never does",
        SkipReason::Unsupported => "not supported on this platform",
    }
}

fn schedule(status: &AutoStatus) -> String {
    let every = status.every_hours;
    match (status.schedule, status.next) {
        (ScopeState::Off, _) => "off".to_owned(),
        (ScopeState::NotConfirmed, _) => format!("every {every} hours, {NOT_CONFIRMED}"),
        (ScopeState::On, NextRun::At { at, grace: true }) => {
            format!(
                "every {every} hours, next not before {} (just started)",
                when(at)
            )
        }
        (ScopeState::On, NextRun::At { at, grace: false }) => {
            format!("every {every} hours, next at {}", when(at))
        }
        (ScopeState::On, NextRun::Now) => format!("every {every} hours, due now"),
        // On and confirmed, yet no interval the clock can count.
        (ScopeState::On, NextRun::Off) => {
            format!("every {every} hours, not scheduled: the interval is out of range")
        }
    }
}

/// Why an automatic run passed over an SSH device.
fn host_skip(reason: HostSkip) -> &'static str {
    match reason {
        HostSkip::Busy => "another clean up was running or its window's drawer was in use",
        HostSkip::Cancelled => "the run before it was cancelled",
        HostSkip::Disconnected => "no window was connected to it",
        HostSkip::InUse => "a running program used everything it offered",
        HostSkip::TurnedOff => "SSH devices were turned off",
        HostSkip::Unidentified => "the device could not say which it is",
        HostSkip::Unreachable => "its scan failed: not reached or not supported",
    }
}

pub(super) fn record(record: &Record) -> String {
    let outcome = match record.outcome {
        Outcome::Cancelled => "cancelled",
        Outcome::Done => "done",
    };
    let mut line = format!(
        "{} {outcome}, {}",
        when(record.at),
        trigger(Some(&record.trigger))
    );
    if let Some(host) = &record.host {
        let _ = write!(line, " on {}", printable(host));
    }
    if let Some(reason) = record.skipped {
        let _ = write!(line, ": skipped, {}", host_skip(reason));
        return line;
    }
    match record.result {
        JobResult::Files {
            freed,
            left,
            removed,
        } => {
            let _ = write!(line, ": removed {removed}, freed {}", bytes(freed));
            if left > 0 {
                let _ = write!(line, ", {left} left");
            }
        }
        JobResult::Processes { left, stopped, .. } => {
            let _ = write!(line, ": stopped {stopped}");
            if left > 0 {
                let _ = write!(line, ", {left} left");
            }
        }
    }
    if !record.items.is_empty() {
        let names: Vec<String> = record.items.iter().map(|item| printable(item)).collect();
        let _ = write!(line, " ({}", names.join(", "));
        if record.more > 0 {
            let _ = write!(line, " and {} more", record.more);
        }
        line.push(')');
    }
    line
}

/// The status as lines.
pub(super) fn text(status: &AutoStatus) -> String {
    let mut text = String::from("Automatic clean up\n");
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
    let _ = writeln!(text, "  After a scan: {}", scope(status.after_scan));
    let _ = writeln!(text, "  Schedule: {}", schedule(status));
    let _ = writeln!(text, "  SSH devices: {}", scope(status.ssh));
    let _ = writeln!(
        text,
        "  Countdown {} s, at most {} GiB per run",
        status.delay_secs, status.max_gib
    );
    if let Some(last) = status.last_skip {
        let _ = writeln!(
            text,
            "  Last skipped: {} ({})",
            when(last.at),
            skip(last.reason)
        );
    }
    if let Some(running) = &status.running {
        let kind = match running.kind {
            JobKind::Files => "clean up",
            JobKind::Processes => "process clean up",
        };
        let _ = writeln!(
            text,
            "  Running: {kind} {}, {}, in \"{}\"",
            phase(running.phase),
            trigger(running.trigger.as_ref()),
            printable(&running.window_title)
        );
    }
    if status.history.is_empty() {
        text.push_str("No automatic clean up has run yet");
    } else {
        text.push_str("History, newest first:");
        for entry in &status.history {
            let _ = write!(text, "\n  {}", record(entry));
        }
    }
    text
}
