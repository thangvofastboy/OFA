//! The phone tells one question of an agent from the next by `state_seq`.

use crate::autopilot::phone::agent_json;

#[test]
fn an_agent_carries_its_state_sequence_for_the_phone() {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(1);
    let agent = &mut snapshot.agents[0];
    agent.state_change_seq = 41;
    let first = agent_json(agent, false);
    assert_eq!(first["state_seq"], 41);
    assert_eq!(first["favorite"], false);
    agent.state_change_seq = 42;
    let second = agent_json(agent, true);
    assert_eq!(second["state_seq"], 42);
    assert_eq!(second["favorite"], true);
    assert_eq!(first["pane_id"], agent.pane_id.as_str());
}
