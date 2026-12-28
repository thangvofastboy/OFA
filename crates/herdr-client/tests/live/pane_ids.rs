//! What OFA's junk process clean up reads about pane ids. A process keeps
//! the `HERDR_PANE_ID` it started with, so this pins two facts it depends
//! on: a snapshot lists the panes of background tabs and workspaces, and
//! (Herdr 0.9.5) a pane moved to another workspace gets a new id, while a
//! move between tabs of one workspace keeps it. A change in either breaks
//! the junk rules' assumptions and should fail here first.

use super::*;

fn place(snapshot: &ClientShellSnapshot, pane: &str) -> Option<(String, String)> {
    snapshot
        .panes
        .iter()
        .find(|candidate| candidate.pane_id == pane)
        .map(|found| (found.workspace_id.clone(), found.tab_id.clone()))
}

#[test]
#[ignore = "requires explicit HERDR_TEST_BINARY; spawns an isolated live daemon"]
fn pane_ids_across_moves_and_background_panes() {
    let daemon = Daemon::start();
    let mut session = Session::open(&daemon);
    let snapshot = session.snapshot.clone().unwrap();
    let boot = snapshot.boot_id.clone();
    let workspace = snapshot.focused_workspace_id.clone().unwrap();
    let first_tab = snapshot.focused_tab_id.clone().unwrap();
    let pane = snapshot.focused_pane_id.clone().unwrap();

    let id = session
        .client
        .handle
        .request(
            &boot,
            Method::TabCreate,
            json!({"workspace_id": workspace, "cwd": daemon.sandbox.dir, "focus": true, "label": "second"}),
        )
        .unwrap();
    let second_tab = session.response(id)["tab"]["tab_id"]
        .as_str()
        .expect("created tab ID")
        .to_owned();
    session.focused(&workspace, &second_tab);
    let snapshot = session.snapshot.clone().unwrap();
    assert_eq!(
        place(&snapshot, &pane),
        Some((workspace.clone(), first_tab.clone())),
        "a background tab's pane is listed: {:?}",
        snapshot.panes
    );
    let second_pane = snapshot
        .panes
        .iter()
        .find(|candidate| candidate.tab_id == second_tab)
        .map(|found| found.pane_id.clone())
        .expect("the new tab's pane");

    // Within one workspace: the second tab's pane joins the first tab.
    move_pane(
        &daemon,
        &second_pane,
        &["--tab", &first_tab, "--split", "right"],
    );
    session.until("the pane moved between tabs", |event| {
        matches!(event, ClientEvent::Snapshot(snapshot)
            if snapshot.panes.iter().filter(|pane| pane.tab_id == first_tab).count() == 2)
    });
    let snapshot = session.snapshot.clone().unwrap();
    eprintln!("moved within the workspace: {:?}", snapshot.panes);
    assert_eq!(
        place(&snapshot, &second_pane),
        Some((workspace.clone(), first_tab.clone())),
        "a move between tabs keeps the id"
    );

    // To a new workspace: the pane is listed under a new id.
    move_pane(&daemon, &second_pane, &["--new-workspace"]);
    session.until(
        "the pane moved to a new workspace",
        |event| matches!(event, ClientEvent::Snapshot(snapshot) if snapshot.workspaces.len() == 2),
    );
    let snapshot = session.snapshot.clone().unwrap();
    eprintln!("moved to a new workspace: {:?}", snapshot.panes);
    assert_eq!(place(&snapshot, &second_pane), None, "the old id is gone");
    let moved: Vec<_> = snapshot
        .panes
        .iter()
        .filter(|candidate| candidate.workspace_id != workspace)
        .collect();
    assert_eq!(moved.len(), 1, "the moved pane, under a new id");
    assert_ne!(moved[0].pane_id, second_pane);
    assert_eq!(
        place(&snapshot, &pane),
        Some((workspace, first_tab)),
        "the pane left behind keeps its id"
    );
}

fn move_pane(daemon: &Daemon, pane: &str, destination: &[&str]) {
    let status = daemon
        .sandbox
        .command(daemon_binary(), "move.log")
        .args(["pane", "move", pane])
        .args(destination)
        .status()
        .unwrap();
    assert!(status.success(), "herdr pane move {destination:?}");
}
