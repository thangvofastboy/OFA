//! Junk process clean up consent: its own scopes beside the file clean
//! up's, armed by Settings or a phone, Docker stopping by Settings only,
//! every turn-off disarms; and the state file read by an OFA without them.
use super::*;
use crate::{
    config::{AutoScopes, Cleanup, JunkScopes},
    housekeeping::state::{
        Found, Granter, MAX_PHONES, PhoneTurnOn, SkipReason, State, junk::JunkScope, read_at,
        update_at,
    },
};
use std::fs;

/// The effective junk scopes of a `[cleanup]` table.
fn junk(text: &str) -> JunkScopes {
    toml::from_str::<Cleanup>(text).unwrap().junk_scopes()
}

const SCHEDULE: JunkScopes = JunkScopes {
    docker: false,
    schedule: true,
};

const BOTH: JunkScopes = JunkScopes {
    docker: true,
    schedule: true,
};

fn phone(device: &str) -> Granter {
    Granter::Phone(device.into())
}

#[test]
fn a_junk_flag_on_but_not_armed_does_nothing() {
    let state = State::default();
    let on = junk("junk_every_minutes = 15\njunk_docker = true\n");
    assert_eq!(on, BOTH);
    assert_eq!(state.junk_active(on), JunkScopes::default());
    assert_eq!(state.junk_not_confirmed(on), on);
}

#[test]
fn the_junk_schedule_is_granted_by_settings_or_a_phone() {
    let mut state = State::default();
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
        .unwrap();
    assert_eq!(state.junk_active(SCHEDULE), SCHEDULE);
    assert_eq!(state.consent.processes.schedule.settings, Some(at(0)));
    let mut state = State::default();
    state
        .grant_junk(JunkScope::Schedule, &phone("pixel-1"), at(1))
        .unwrap();
    assert_eq!(state.junk_active(SCHEDULE), SCHEDULE);
    assert_eq!(
        state.consent.processes.schedule.phones.get("pixel-1"),
        Some(&at(1))
    );
    // The file clean up's consent is its own.
    assert_eq!(
        state.active(AutoScopes {
            schedule: true,
            ..AutoScopes::default()
        }),
        AutoScopes::default()
    );
}

#[test]
fn docker_stopping_is_never_granted_by_a_phone() {
    let mut state = State::default();
    // Even a phone stamp planted by hand changes nothing.
    state
        .consent
        .processes
        .docker
        .phones
        .insert("pixel-1".into(), at(0));
    let before = state.clone();
    assert!(matches!(
        state.grant_junk(JunkScope::Docker, &phone("pixel-1"), at(1)),
        Err(Error::DockerSettingsOnly)
    ));
    assert_eq!(state, before);
    assert!(matches!(
        state.phone_turn_on_junk(JunkScope::Docker, "pixel-1"),
        Err(Error::DockerSettingsOnly)
    ));
    assert_eq!(state, before);
    state
        .grant_junk(JunkScope::Docker, &Granter::Settings, at(2))
        .unwrap();
    assert!(state.consent.processes.docker.armed);
}

#[test]
fn docker_stopping_acts_only_with_the_junk_schedule_armed() {
    let mut state = State::default();
    state
        .grant_junk(JunkScope::Docker, &Granter::Settings, at(0))
        .unwrap();
    assert_eq!(state.junk_active(BOTH), JunkScopes::default());
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
        .unwrap();
    assert_eq!(state.junk_active(BOTH), BOTH);
    // Scopes made by hand with Docker but no schedule ask for nothing.
    let docker_alone = JunkScopes {
        docker: true,
        schedule: false,
    };
    assert_eq!(state.junk_active(docker_alone), JunkScopes::default());
}

#[test]
fn a_phone_skips_its_junk_confirm_only_with_its_own_stamp() {
    let mut state = State::default();
    // A Settings stamp does not count for a phone.
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
        .unwrap();
    state.follow_junk_config(JunkScopes::default());
    assert_eq!(
        state
            .phone_turn_on_junk(JunkScope::Schedule, "pixel-1")
            .unwrap(),
        PhoneTurnOn::NeedsConfirm
    );
    assert!(!state.consent.processes.schedule.armed);
    // Nor does the same phone's stamp on the file clean up.
    state
        .grant(
            crate::housekeeping::state::Scope::Schedule,
            &phone("pixel-1"),
            at(1),
        )
        .unwrap();
    assert_eq!(
        state
            .phone_turn_on_junk(JunkScope::Schedule, "pixel-1")
            .unwrap(),
        PhoneTurnOn::NeedsConfirm
    );
    state
        .grant_junk(JunkScope::Schedule, &phone("pixel-1"), at(2))
        .unwrap();
    state.follow_junk_config(JunkScopes::default());
    assert_eq!(
        state
            .phone_turn_on_junk(JunkScope::Schedule, "pixel-1")
            .unwrap(),
        PhoneTurnOn::Armed
    );
    assert!(state.consent.processes.schedule.armed);
    state.follow_junk_config(JunkScopes::default());
    assert_eq!(
        state
            .phone_turn_on_junk(JunkScope::Schedule, "pixel-2")
            .unwrap(),
        PhoneTurnOn::NeedsConfirm
    );
    assert!(!state.consent.processes.schedule.armed);
}

#[test]
fn every_junk_turn_off_disarms_and_keeps_the_stamps() {
    let mut state = State::default();
    for scope in [JunkScope::Docker, JunkScope::Schedule] {
        state.grant_junk(scope, &Granter::Settings, at(0)).unwrap();
    }
    // Docker off alone disarms only Docker.
    assert!(state.follow_junk_config(SCHEDULE));
    assert!(!state.consent.processes.docker.armed);
    assert!(state.consent.processes.schedule.armed);
    state
        .grant_junk(JunkScope::Docker, &Granter::Settings, at(1))
        .unwrap();
    // The schedule off disarms both: Docker reads only while it is on.
    assert!(state.follow_junk_config(junk("junk_every_minutes = 0\njunk_docker = true\n")));
    assert!(!state.consent.processes.docker.armed);
    assert!(!state.consent.processes.schedule.armed);
    assert_eq!(state.consent.processes.schedule.settings, Some(at(0)));
    assert_eq!(state.consent.processes.docker.settings, Some(at(1)));
    // Nothing left to disarm.
    assert!(!state.follow_junk_config(JunkScopes::default()));
    // Back on by hand: still nothing until confirmed again.
    assert_eq!(state.junk_active(BOTH), JunkScopes::default());
    assert_eq!(state.junk_to_confirm(BOTH, BOTH), BOTH);
}

#[test]
fn junk_and_file_consent_follow_their_own_config() {
    let mut state = State::default();
    let files = AutoScopes {
        schedule: true,
        ..AutoScopes::default()
    };
    state.grant_settings(files, at(0));
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
        .unwrap();
    // Junk off leaves the file clean up armed, and the reverse.
    assert!(state.follow_junk_config(JunkScopes::default()));
    assert_eq!(state.active(files), files);
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, at(1))
        .unwrap();
    assert!(state.follow_config(AutoScopes::default()));
    assert_eq!(state.junk_active(SCHEDULE), SCHEDULE);
}

#[test]
fn an_interval_change_keeps_the_junk_schedule_armed() {
    let mut state = State::default();
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
        .unwrap();
    let before = junk("junk_every_minutes = 15\n");
    let after = junk("junk_every_minutes = 1440\njunk_term_secs = 30\n");
    assert!(!state.follow_junk_config(after));
    assert_eq!(state.junk_to_confirm(before, after), JunkScopes::default());
    assert_eq!(state.junk_active(after), SCHEDULE);
}

#[test]
fn docker_set_while_the_schedule_was_off_is_confirmed_with_it() {
    let state = State::default();
    let before = junk("junk_docker = true\n");
    assert_eq!(before, JunkScopes::default());
    let after = junk("junk_docker = true\njunk_every_minutes = 15\n");
    assert_eq!(state.junk_to_confirm(before, after), BOTH);
}

#[test]
fn junk_phone_stamps_keep_the_newest_per_scope() {
    let (_dir, path) = state_file();
    update_at(&path, |state| {
        for n in 0..(MAX_PHONES as i64 + 8) {
            state
                .consent
                .processes
                .schedule
                .phones
                .insert(format!("phone-{n:02}"), at(n));
            state
                .consent
                .processes
                .docker
                .phones
                .insert(format!("phone-{n:02}"), at(n));
        }
    })
    .unwrap();
    let consent = read_at(&path).state.consent.processes;
    for phones in [consent.schedule.phones, consent.docker.phones] {
        assert_eq!(phones.len(), MAX_PHONES);
        assert!(!phones.contains_key("phone-07"), "the oldest went");
        assert!(phones.contains_key("phone-08"));
    }
}

#[test]
fn junk_consent_and_stamps_are_written_and_read_back() {
    let (_dir, path) = state_file();
    update_at(&path, |state| {
        state
            .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
            .unwrap();
        state.jobs.processes.last_attempt = Some(at(5));
    })
    .unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert_eq!(read.state.junk_active(SCHEDULE), SCHEDULE);
    assert_eq!(read.state.jobs.processes.last_attempt, Some(at(5)));
    assert_eq!(read.state.jobs.files.last_attempt, None);
}

#[test]
fn a_version_1_file_without_junk_reads_as_not_confirmed() {
    let (_dir, path) = state_file();
    let file = serde_json::json!({
        "version": 1,
        "consent": { "files": { "schedule": { "armed": true } } },
        "jobs": { "files": { "last_attempt": "2026-12-26T10:00:00Z" } },
        "history": [],
    });
    fs::write(&path, file.to_string()).unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert!(read.state.consent.files.schedule.armed);
    assert_eq!(read.state.junk_active(BOTH), JunkScopes::default());
    assert_eq!(read.state.junk_not_confirmed(BOTH), BOTH);
    assert_eq!(read.state.jobs.processes, Default::default());
}

#[test]
fn an_older_ofa_rewriting_the_file_drops_junk_consent() {
    let (_dir, path) = state_file();
    update_at(&path, |state| {
        state.grant_settings(
            AutoScopes {
                schedule: true,
                ..AutoScopes::default()
            },
            at(0),
        );
        state
            .grant_junk(JunkScope::Schedule, &Granter::Settings, at(0))
            .unwrap();
    })
    .unwrap();
    // An OFA without junk clean up reads only the shape it knows and writes
    // that back.
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["consent"]
        .as_object_mut()
        .unwrap()
        .remove("processes");
    value["jobs"].as_object_mut().unwrap().remove("processes");
    fs::write(&path, value.to_string()).unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert!(read.state.consent.files.schedule.armed);
    assert_eq!(read.state.junk_active(SCHEDULE), JunkScopes::default());
}

#[test]
fn new_skip_reasons_read_back_and_an_older_ofa_reads_them_as_none() {
    for reason in [SkipReason::RunsAsRoot, SkipReason::Unsupported] {
        let (_dir, path) = state_file();
        update_at(&path, |state| {
            state.jobs.processes.last_skip =
                Some(crate::housekeeping::state::Skip { at: at(0), reason });
        })
        .unwrap();
        let read = read_at(&path);
        assert_eq!(
            read.state.jobs.processes.last_skip.map(|skip| skip.reason),
            Some(reason)
        );
    }
    let names: Vec<_> = [SkipReason::RunsAsRoot, SkipReason::Unsupported]
        .into_iter()
        .map(|reason| serde_json::to_value(reason).unwrap())
        .collect();
    assert_eq!(names, ["runs_as_root", "unsupported"]);
    // A reason newer than this OFA reads as none, not as a broken file.
    let (_dir, path) = state_file();
    let file = serde_json::json!({
        "version": 1,
        "jobs": { "processes": { "last_skip": { "at": "2026-12-26T10:00:00Z", "reason": "solar" } } },
    });
    fs::write(&path, file.to_string()).unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert_eq!(read.state.jobs.processes.last_skip, None);
}

#[test]
fn a_processes_result_without_forced_or_memory_reads() {
    let old: JobResult = serde_json::from_value(serde_json::json!({
        "kind": "processes",
        "left": 2,
        "stopped": 3,
    }))
    .unwrap();
    assert_eq!(
        old,
        JobResult::Processes {
            forced: 0,
            left: 2,
            memory: 0,
            stopped: 3,
        }
    );
    let new = JobResult::Processes {
        forced: 1,
        left: 0,
        memory: 310 << 20,
        stopped: 4,
    };
    let value = serde_json::to_value(new).unwrap();
    assert_eq!(value["forced"], 1);
    assert_eq!(value["memory"], 310 << 20);
    assert_eq!(serde_json::from_value::<JobResult>(value).unwrap(), new);
    assert_eq!(
        JobResult::nothing(JobKind::Processes),
        JobResult::Processes {
            forced: 0,
            left: 0,
            memory: 0,
            stopped: 0,
        }
    );
}

#[test]
fn docker_is_disarmed_whenever_the_junk_schedule_is_off() {
    let mut state = State::default();
    for scope in [JunkScope::Docker, JunkScope::Schedule] {
        state.grant_junk(scope, &Granter::Settings, at(0)).unwrap();
    }
    // Scopes made by hand that say Docker without the schedule.
    let docker_alone = JunkScopes {
        docker: true,
        schedule: false,
    };
    assert!(state.follow_junk_config(docker_alone));
    assert!(!state.consent.processes.docker.armed);
    assert!(!state.consent.processes.schedule.armed);
}
