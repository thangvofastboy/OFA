//! `cleanup junk` for a person: the schedule, Docker stopping, the
//! history, and with `--list` what one look found or why it did not look.
use crate::control::client::cleanup::junk::text as junk_text;
use crate::{
    config::Cleanup,
    control::protocol::cleanup::{JunkStatus, Listing, Platform},
    housekeeping::state::{self, Found, Granter, SkipReason, junk::JunkScope},
    junk::{Sample, Sampled, Why},
};
use chrono::{TimeZone, Utc};
use std::time::Duration;

fn status() -> JunkStatus {
    let now = Utc.with_ymd_and_hms(2026, 12, 28, 12, 0, 0).unwrap();
    let mut state = state::State::default();
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, now)
        .unwrap();
    state.jobs.processes.last_attempt = Some(now);
    let cleanup = Cleanup {
        junk_docker: true,
        junk_every_minutes: 15,
        ..Cleanup::default()
    };
    JunkStatus::new(
        &state::Read {
            found: Found::Ok,
            state,
        },
        &cleanup,
        None,
        now,
        Duration::from_secs(3600),
    )
}

#[test]
fn it_says_each_scope_and_that_nothing_ran_yet() {
    let mut status = status();
    status.platform = Platform::Supported;
    let text = junk_text(&status);
    assert!(
        text.contains("Schedule: every 15 minutes, next at"),
        "{text}"
    );
    assert!(
        text.contains("Docker containers: on in the config file but not confirmed"),
        "{text}"
    );
    assert!(text.contains("No junk clean up has run yet"), "{text}");
    assert!(!text.contains("would weigh"), "no listing unasked: {text}");
}

#[test]
fn a_listing_names_each_candidate_and_the_rest() {
    let mut status = status();
    status.platform = Platform::Supported;
    status.list = Some(Listing::Listed {
        sample: Sample {
            candidates: vec![
                Sampled::Process {
                    age_secs: 7200,
                    memory: 0,
                    name: "node".into(),
                    pid: 42,
                    why: Why::LeftByOfa,
                },
                Sampled::Docker {
                    name: "shop".into(),
                },
            ],
            more: 3,
        },
    });
    let text = junk_text(&status);
    assert!(
        text.contains("node (pid 42), left by an earlier OFA, up 2 h"),
        "{text}"
    );
    assert!(
        text.contains("docker shop: no open project uses it"),
        "{text}"
    );
    assert!(text.contains("and 3 more"), "{text}");
}

#[test]
fn a_look_not_taken_says_why() {
    let mut status = status();
    status.platform = Platform::Supported;
    status.list = Some(Listing::Skipped {
        reason: SkipReason::NoLocalPeer,
    });
    assert!(
        junk_text(&status).contains("Did not look: no window showed this machine's own session")
    );
    status.list = Some(Listing::Listed {
        sample: Sample::default(),
    });
    assert!(junk_text(&status).contains("Nothing a run would stop now"));
}

#[test]
fn another_platform_says_not_supported_only() {
    let mut status = status();
    status.platform = Platform::Unsupported;
    let text = junk_text(&status);
    assert!(text.contains("Not supported on this platform"), "{text}");
    assert!(!text.contains("Schedule"), "{text}");
}
