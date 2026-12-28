#![allow(clippy::unwrap_used)]
use super::*;
#[cfg(unix)]
use crate::control::protocol::MAX_MESSAGE;
use crate::{
    cleanup::{
        CacheSize, Docker, DockerItems, FailureKind, Kept, Overview, RemovalStage, Removed, Report,
        State, WorktreeState, fixtures,
    },
    control::protocol::{Call, Caller, MAX_WAIT_SECONDS, Request, Response},
    merged_cleanup::Skip,
};
use serde_json::json;
use std::path::PathBuf;

mod auto;
mod junk;

fn call(op: &str) -> String {
    format!(r#"{{"method":"cleanup","caller":{{}},"op":{op}}}"#)
}

#[test]
fn requests_have_a_stable_wire_form() {
    let open = Request::Cleanup(Call {
        caller: Caller::default(),
        op: CleanupOp::Open,
    });
    assert_eq!(
        serde_json::to_string(&open).unwrap(),
        r#"{"method":"cleanup","caller":{"pane_id":null,"workspace_id":null,"daemon_socket":null},"op":{"op":"open"}}"#
    );
    assert_eq!(
        serde_json::from_str::<Request>(&call(r#"{"op":"open"}"#)).unwrap(),
        open
    );
    let status: Request =
        serde_json::from_str(&call(r#"{"op":"status","wait_seconds":30}"#)).unwrap();
    assert!(matches!(
        status,
        Request::Cleanup(Call {
            op: CleanupOp::Status { wait_seconds: 30 },
            ..
        })
    ));
    let bare: Request = serde_json::from_str(&call(r#"{"op":"status"}"#)).unwrap();
    assert_eq!(bare.wait_seconds(), 0);
}

#[test]
fn unknown_operations_and_fields_are_rejected() {
    // Deleting, ticking, and confirming have no request at all.
    for invalid in [
        call(r#"{"op":"delete"}"#),
        call(r#"{"op":"confirm"}"#),
        call(r#"{"op":"tick","item":1}"#),
        call(r#"{"op":"status","force":true}"#),
        call(r#"{"op":"status","wait_seconds":-1}"#),
        r#"{"method":"cleanup","caller":{}}"#.to_owned(),
    ] {
        assert!(
            serde_json::from_str::<Request>(&invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn only_a_status_waits_and_never_longer_than_the_bound() {
    let wait = |op| {
        Request::Cleanup(Call {
            caller: Caller::default(),
            op,
        })
        .wait_seconds()
    };
    assert_eq!(wait(CleanupOp::Open), 0);
    assert_eq!(wait(CleanupOp::Status { wait_seconds: 45 }), 45);
    assert_eq!(
        wait(CleanupOp::Status {
            wait_seconds: u64::MAX
        }),
        MAX_WAIT_SECONDS
    );
}

#[test]
fn each_state_has_stable_keys() {
    let step = crate::cleanup::Step {
        done: 2,
        phase: crate::cleanup::Phase::Caches,
        total: 9,
    };
    for (state, expected) in [
        (State::Closed, json!({"state": "closed"})),
        (
            State::Scanning { step: None },
            json!({"state": "scanning", "step": null}),
        ),
        (
            State::Scanning { step: Some(step) },
            json!({"state": "scanning", "step": {"done": 2, "phase": "caches", "total": 9}}),
        ),
        (
            State::Removing {
                command: None,
                current: None,
                done: 1,
                stage: RemovalStage::Worktrees,
                total: 3,
            },
            json!({"state": "removing", "command": null, "current": null, "done": 1,
                   "stage": "worktrees", "total": 3}),
        ),
        (
            State::Failed {
                message: None,
                reason: FailureKind::NotLocal,
            },
            json!({"state": "failed", "message": null, "reason": "not_local"}),
        ),
    ] {
        let text = serde_json::to_string(&state).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            expected
        );
        assert_eq!(serde_json::from_str::<State>(&text).unwrap(), state);
        assert_eq!(state.settled(), matches!(state, State::Failed { .. }));
    }
    let report = State::Report {
        last_removal: Some(Box::new(Removed {
            at_least: false,
            freed: crate::cleanup::Size {
                bytes: 5,
                exact: false,
            },
            pending: 1,
            report: None,
            skipped: 2,
            up_to: false,
        })),
        report: Box::new(Overview::new(
            &Report {
                caches: Default::default(),
                docker: Docker::Unavailable(crate::cleanup::Unavailable::NotInstalled),
                home: Default::default(),
                system: Default::default(),
                worktrees: Default::default(),
            },
            &[],
        )),
    };
    let value = serde_json::to_value(&report).unwrap();
    assert_eq!(value["state"], "report");
    assert_eq!(
        value["last_removal"],
        json!({"freed": {"bytes": 5, "exact": false}, "pending": 1, "skipped": 2})
    );
    assert_eq!(value["report"]["nothing_to_clean"], true);
    assert!(report.settled());
    assert_eq!(serde_json::from_value::<State>(value).unwrap(), report);
}

/// Every group at its cap, with the longest text the scan could carry in
/// four-byte characters: the reply still fits the socket's bound.
#[test]
fn the_largest_report_fits_one_response() {
    let long = "\u{1F600}".repeat(1000);
    let mut found = Report {
        caches: Default::default(),
        docker: Docker::Local {
            host: long.clone(),
            items: DockerItems {
                containers: (0..200)
                    .map(|n| fixtures::Container {
                        age: Some(std::time::Duration::from_secs(n)),
                        id: long.clone(),
                        name: long.clone(),
                        project: Some(long.clone()),
                    })
                    .collect(),
                images: (0..200)
                    .map(|_| fixtures::Image {
                        id: long.clone(),
                        size: Some(u64::MAX),
                    })
                    .collect(),
                volumes: (0..200)
                    .map(|_| fixtures::Volume {
                        name: long.clone(),
                        size: Some(u64::MAX),
                    })
                    .collect(),
                build_cache: Some(u64::MAX),
                ..DockerItems::default()
            },
        },
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    found.caches.found = (0..200)
        .map(|_| fixtures::Cache {
            busy: false,
            kind: crate::cleanup::Kind::Node,
            outside_repo: false,
            path: PathBuf::from(&long),
            root: PathBuf::from(&long),
            size: CacheSize::AtLeast(u64::MAX),
            walked: false,
        })
        .collect();
    found.worktrees.workspaces = (0..200)
        .map(|_| fixtures::Worktree {
            focused: true,
            label: long.clone(),
            number: Some(u64::MAX),
            path: Some(PathBuf::from(&long)),
            size: Some(CacheSize::AtLeast(u64::MAX)),
            state: WorktreeState::Kept(Kept::Skip(Skip::Dirty)),
            workspace: long.clone(),
        })
        .collect();
    found.worktrees.unmanaged = (0..200)
        .map(|_| fixtures::Unmanaged {
            branch: Some(long.clone()),
            detached: false,
            locked: true,
            path: long.clone(),
            prunable: Some(long.clone()),
            repo: long.clone(),
            size: Some(CacheSize::AtLeast(u64::MAX)),
        })
        .collect();
    let mut overview = Overview::new(&found, &[]);
    // No scan finds home or system entries yet: fill them as one would.
    let name = crate::cleanup::clip(&long);
    let full = |kind| crate::cleanup::Group {
        count: usize::MAX,
        incomplete: true,
        lines: (0..fixtures::MAX_ENTRY_LINES)
            .map(|_| crate::cleanup::EntryLine {
                kind,
                name: name.clone(),
                size: Some(crate::cleanup::Size {
                    bytes: u64::MAX,
                    exact: false,
                }),
            })
            .collect(),
        total: Some(crate::cleanup::Total {
            at_least: true,
            bytes: u64::MAX,
            up_to: false,
        }),
        truncated: true,
    };
    overview.home = full(crate::cleanup::ItemKind::TempEntry);
    overview.system = full(crate::cleanup::ItemKind::SnapRevision);
    // The last removal's summary at its bounds: unconfirmed and stayed
    // items share one cap.
    let stayed = |count| {
        (0..count)
            .map(|_| crate::cleanup::Stayed {
                name: name.clone(),
                reason: name.clone(),
            })
            .collect()
    };
    let removed = Removed {
        at_least: true,
        freed: crate::cleanup::Size {
            bytes: u64::MAX,
            exact: false,
        },
        pending: usize::MAX,
        report: Some(crate::cleanup::RunSummary {
            // One entry per group.
            freed: crate::cleanup::FreedGroup::all()
                .map(|group| crate::cleanup::GroupFreed {
                    group,
                    size: crate::cleanup::Size {
                        bytes: u64::MAX,
                        exact: false,
                    },
                })
                .collect(),
            more_skipped: usize::MAX,
            more_unconfirmed: usize::MAX,
            skipped: stayed(crate::cleanup::MAX_STAYED - crate::cleanup::MAX_STAYED / 2),
            // One disk per path a clean up reads the space of, at most.
            space: (0..crate::disks::cleanup_paths().len().max(4))
                .map(|_| crate::cleanup::SpaceChange {
                    after: u64::MAX,
                    before: u64::MAX,
                    mount: name.clone(),
                })
                .collect(),
            unconfirmed: stayed(crate::cleanup::MAX_STAYED / 2),
        }),
        skipped: usize::MAX,
        up_to: false,
    };
    let response = Response::Cleanup {
        reply: Reply::Status {
            hidden: false,
            host: Some(name.clone()),
            state: State::Report {
                last_removal: Some(Box::new(removed)),
                report: Box::new(overview),
            },
        },
    };
    #[cfg(unix)]
    {
        let size = serde_json::to_vec(&response).unwrap().len();
        assert!(size < MAX_MESSAGE, "{size} bytes");
    }
    assert_eq!(
        serde_json::from_slice::<Response>(&serde_json::to_vec(&response).unwrap()).unwrap(),
        response
    );
}

#[test]
fn the_control_protocol_says_the_cleanup_report_changed_shape() {
    // 8: the wider scan's kinds, groups, system parts and `outside_repo`.
    // Later changes raise it further, so only the floor is pinned.
    const { assert!(crate::control::protocol::PROTOCOL_VERSION >= 8) };
}

#[test]
fn a_hidden_drawer_says_so_and_a_shown_one_sends_nothing_new() {
    let status = |hidden| Reply::Status {
        hidden,
        host: None,
        state: State::Closed,
    };
    let shown = serde_json::to_value(status(false)).unwrap();
    assert_eq!(
        shown,
        serde_json::json!({"kind": "status", "state": {"state": "closed"}})
    );
    let hidden = serde_json::to_value(status(true)).unwrap();
    assert_eq!(hidden["hidden"], serde_json::json!(true));
    // An app before the field sends none: read as shown.
    assert_eq!(
        serde_json::from_value::<Reply>(shown).unwrap(),
        status(false)
    );
}

#[test]
fn a_status_names_the_ssh_device_scanned_and_an_older_reply_reads_as_this_machine() {
    let on = |host: Option<&str>| Reply::Status {
        hidden: false,
        host: host.map(str::to_owned),
        state: State::Closed,
    };
    let device = serde_json::to_value(on(Some("user@b"))).unwrap();
    assert_eq!(device["host"], serde_json::json!("user@b"));
    assert_eq!(
        serde_json::from_value::<Reply>(device).unwrap(),
        on(Some("user@b"))
    );
    // This machine sends no field, and an app before it sends none either.
    let local = serde_json::to_value(on(None)).unwrap();
    assert!(local.get("host").is_none(), "{local}");
    assert_eq!(serde_json::from_value::<Reply>(local).unwrap(), on(None));
}

#[test]
fn a_run_summary_from_an_older_app_has_no_unconfirmed_items() {
    let old = serde_json::json!({"freed": [], "more_skipped": 0, "skipped": [], "space": []});
    let summary: crate::cleanup::RunSummary = serde_json::from_value(old.clone()).unwrap();
    assert!(summary.unconfirmed.is_empty());
    assert_eq!(summary.more_unconfirmed, 0);
    // And a summary without them sends nothing new.
    assert_eq!(serde_json::to_value(&summary).unwrap(), old);
}
