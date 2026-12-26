//! A removal runs on the device its scan ran on: the local remover never
//! takes an SSH device's item, so a remote path cannot reach `std::fs`, and
//! the SSH remover takes nothing found on this machine.
use super::remove::{docker_report, merged, snapshot, workspace_report};
use crate::{
    cleanup::{
        RemoteItem,
        fixtures::FileId,
        remove::{Item, Outcome, Reason, Selection, Target},
    },
    pull_request::{Origin, PullRequest},
};
use std::sync::atomic::AtomicBool;

fn remote_items() -> Vec<Item> {
    [
        RemoteItem::DevCache {
            busy: false,
            file: FileId { dev: 2049, ino: 7 },
            kib: 4096,
            path: "/home/u/.cargo/registry/cache".into(),
            row: "cargo registry cache",
        },
        RemoteItem::Image {
            id: format!("sha256:{}", "a".repeat(64)),
            kib: 1024,
        },
        RemoteItem::BuildCache { kib: 2048 },
    ]
    .into_iter()
    .map(Item::remote)
    .collect()
}

fn ssh() -> Origin {
    Origin::Ssh("user@b".into())
}

fn run(selection: Selection) -> Outcome {
    crate::cleanup::remove(selection, &AtomicBool::new(false), |_| {})
}

fn skipped_for(outcome: &Outcome, reason: fn(&Reason) -> bool) -> Vec<Item> {
    outcome
        .skipped
        .iter()
        .filter(|skipped| reason(&skipped.reason))
        .map(|skipped| skipped.item.clone())
        .collect()
}

#[test]
fn a_selection_runs_on_this_machine_unless_told_otherwise() {
    let selection = Selection::new(remote_items(), &snapshot(), |_| None::<&PullRequest>);
    assert_eq!(selection.origin(), &Origin::Local);
    assert_eq!(selection.with_origin(ssh()).origin(), &ssh());
}

#[test]
fn the_local_remover_refuses_every_item_of_an_ssh_device() {
    let items = remote_items();
    let selection = Selection::new(items.clone(), &snapshot(), |_| None::<&PullRequest>)
        .with_origin(Origin::Local);
    let outcome = run(selection);
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.freed.bytes, 0);
    assert_eq!(
        skipped_for(&outcome, |reason| matches!(reason, Reason::WrongDevice)),
        items
    );
}

#[test]
fn the_ssh_remover_refuses_every_item_found_on_this_machine() {
    let local: Vec<Item> = docker_report().items();
    assert!(!local.is_empty());
    assert!(
        local
            .iter()
            .all(|item| !matches!(item.target(), Target::Remote(_)))
    );
    let selection =
        Selection::new(local.clone(), &snapshot(), |_| None::<&PullRequest>).with_origin(ssh());
    let outcome = run(selection);
    assert!(outcome.done.is_empty());
    assert_eq!(
        skipped_for(&outcome, |reason| matches!(reason, Reason::WrongDevice)),
        local
    );
}

#[test]
fn the_ssh_remover_hands_back_no_worktree_of_this_machine() {
    let snapshot = snapshot();
    let pr = merged();
    let selection = Selection::new(workspace_report(&snapshot, 4, 8).items(), &snapshot, |_| {
        Some(&pr)
    })
    .with_origin(ssh());
    assert_eq!(selection.workspaces().len(), 1);
    let outcome = run(selection);
    assert!(outcome.workspaces.is_empty());
    assert!(matches!(
        outcome.skipped.as_slice(),
        [skipped] if matches!(skipped.item.target(), Target::Workspace(_))
            && matches!(skipped.reason, Reason::WrongDevice)
    ));
}

#[test]
fn an_ssh_device_s_items_are_not_removed_until_its_remover_exists() {
    let items = remote_items();
    let selection =
        Selection::new(items.clone(), &snapshot(), |_| None::<&PullRequest>).with_origin(ssh());
    let outcome = run(selection);
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.freed.bytes, 0);
    assert_eq!(
        skipped_for(&outcome, |reason| matches!(reason, Reason::Unsupported)),
        items
    );
}
