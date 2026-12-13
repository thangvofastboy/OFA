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
