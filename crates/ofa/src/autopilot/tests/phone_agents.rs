//! The phone tells one question of an agent from the next by `state_seq`.

use crate::autopilot::phone::agent_json;

#[test]
fn an_agent_carries_its_state_sequence_for_the_phone() {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(1);
    let agent = &mut snapshot.agents[0];
    agent.state_change_seq = 41;
    let first = agent_json(agent, false, agent.focused, "local", "Local");
    assert_eq!(first["state_seq"], 41);
    agent.state_change_seq = 42;
    assert_eq!(
        agent_json(agent, false, agent.focused, "local", "Local")["state_seq"],
        42
    );
    assert_eq!(first["pane_id"], agent.pane_id.as_str());
    assert_eq!(first["host_id"], "local");
    assert_eq!(first["host_label"], "Local");
}

/// The phone asks only Claude Code's agents for sub-agents.
#[test]
fn an_agent_says_which_agent_runs_in_it() {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(1);
    let agent = &mut snapshot.agents[0];
    agent.agent = Some("claude".into());
    assert_eq!(
        agent_json(agent, false, agent.focused, "local", "Local")["kind"],
        "claude"
    );
    agent.agent = None;
    assert!(agent_json(agent, false, agent.focused, "local", "Local")["kind"].is_null());
}

/// Every row says whether it is starred, so the phone needs no default.
#[test]
fn an_agent_says_whether_it_is_a_favorite() {
    let snapshot = crate::sidebar::layout_tests::snapshot(1);
    let agent = &snapshot.agents[0];
    assert_eq!(
        agent_json(agent, true, agent.focused, "local", "Local")["favorite"],
        true
    );
    assert_eq!(
        agent_json(agent, false, agent.focused, "local", "Local")["favorite"],
        false
    );
}

#[test]
fn a_tab_carries_pane_count_cwd_label_and_zoom_state() {
    let snapshot = crate::sidebar::layout_tests::snapshot(1);
    let mut tab = snapshot.tabs[0].clone();
    tab.zoomed = true;
    let first_pane = herdr_client::protocol::ClientShellPane {
        pane_id: "p_1".into(),
        workspace_id: tab.workspace_id.clone(),
        tab_id: tab.tab_id.clone(),
        label: Some("first".into()),
        cwd: Some("/tmp/first".into()),
        foreground_cwd: None,
        focused: false,
        right_click_passthrough: false,
    };
    let focused_pane = herdr_client::protocol::ClientShellPane {
        pane_id: "p_2".into(),
        workspace_id: tab.workspace_id.clone(),
        tab_id: tab.tab_id.clone(),
        label: Some("server".into()),
        cwd: Some("/tmp/base".into()),
        foreground_cwd: Some("/home/user/OFA".into()),
        focused: true,
        right_click_passthrough: false,
    };
    let other_pane = herdr_client::protocol::ClientShellPane {
        pane_id: "p_3".into(),
        workspace_id: tab.workspace_id.clone(),
        tab_id: "other_tab".into(),
        label: Some("ignored".into()),
        cwd: Some("/tmp/other".into()),
        foreground_cwd: None,
        focused: true,
        right_click_passthrough: false,
    };

    let rich = crate::autopilot::phone::tab_json(
        &tab,
        &[first_pane, focused_pane, other_pane],
        true,
        "local",
        "Local",
    );
    assert_eq!(rich["pane_count"], 2);
    assert_eq!(rich["cwd"], "/home/user/OFA");
    assert_eq!(rich["pane_label"], "server");
    assert_eq!(rich["zoomed"], true);
    assert_eq!(rich["focused"], true);

    let empty = crate::autopilot::phone::tab_json(&tab, &[], false, "local", "Local");
    assert_eq!(empty["pane_count"], 0);
    assert!(empty["cwd"].is_null());
    assert!(empty["pane_label"].is_null());
}
