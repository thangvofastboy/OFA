use super::*;
use crate::cleanup::{Group, ItemKind, ItemRef, Overview, Phase, RemovalStage, State};
use serde_json::{Value, json};

#[test]
fn the_new_item_kinds_travel_as_snake_case_names() {
    for (kind, name) in [
        (ItemKind::AppCache, "app_cache"),
        (ItemKind::AptCache, "apt_cache"),
        (ItemKind::AptPackage, "apt_package"),
        (ItemKind::DevCache, "dev_cache"),
        (ItemKind::IdeCache, "ide_cache"),
        (ItemKind::Journal, "journal"),
        (ItemKind::SnapRevision, "snap_revision"),
        (ItemKind::TempEntry, "temp_entry"),
        (ItemKind::Trash, "trash"),
    ] {
        let wire = serde_json::to_value(kind).unwrap();
        assert_eq!(wire, Value::from(name));
        assert_eq!(serde_json::from_value::<ItemKind>(wire).unwrap(), kind);
    }
}

#[test]
fn the_home_and_system_phases_travel_as_snake_case_names() {
    for (phase, name) in [(Phase::Home, "home"), (Phase::System, "system")] {
        let wire = serde_json::to_value(phase).unwrap();
        assert_eq!(wire, Value::from(name));
        assert_eq!(serde_json::from_value::<Phase>(wire).unwrap(), phase);
    }
}

/// Why the protocol version moved: a decoder that predates a kind refuses it.
#[test]
fn an_unknown_kind_is_refused_rather_than_guessed() {
    assert!(serde_json::from_value::<ItemKind>(json!("floppy")).is_err());
}

#[test]
fn a_removal_carries_the_command_it_runs() {
    let removing = State::Removing {
        command: Some("docker --host unix:///var/run/docker.sock image rm sha256:aa".into()),
        current: Some(ItemRef {
            kind: ItemKind::Image,
            name: "sha256:aa".into(),
        }),
        done: 1,
        stage: RemovalStage::Items,
        total: 3,
    };
    let wire = serde_json::to_value(&removing).unwrap();
    assert_eq!(
        wire["command"],
        "docker --host unix:///var/run/docker.sock image rm sha256:aa"
    );
    assert_eq!(serde_json::from_value::<State>(wire).unwrap(), removing);
}

#[test]
fn a_removal_without_a_command_key_reads_as_none() {
    let state: State = serde_json::from_value(json!({
        "state": "removing",
        "current": null,
        "done": 0,
        "stage": "items",
        "total": 2,
    }))
    .unwrap();
    assert!(matches!(
        state,
        State::Removing {
            command: None,
            done: 0,
            total: 2,
            ..
        }
    ));
}

fn nothing() -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

#[test]
fn empty_home_and_system_groups_offer_and_list_nothing() {
    let report = nothing();
    assert!(report.items().is_empty());
    let overview = Overview::new(&report, &[]);
    assert!(overview.nothing_to_clean);
    for group in [&overview.home, &overview.system] {
        assert_eq!(group.count, 0);
        assert!(group.lines.is_empty());
        assert!(!group.incomplete && !group.truncated);
        assert_eq!(group.total, None);
    }
    let wire = serde_json::to_value(&overview).unwrap();
    assert_eq!(serde_json::from_value::<Overview>(wire).unwrap(), overview);
}

#[test]
fn a_report_without_home_or_system_groups_reads_them_as_empty() {
    let overview = Overview::new(&nothing(), &[]);
    let mut wire = serde_json::to_value(&overview).unwrap();
    let keys = wire.as_object_mut().unwrap();
    assert!(keys.remove("home").is_some() && keys.remove("system").is_some());
    let read: Overview = serde_json::from_value(wire).unwrap();
    assert_eq!(read, overview);
    assert_eq!(read.home, Group::default());
    assert_eq!(read.system, Group::default());
}
