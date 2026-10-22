use crate::orchestrator::war_room::*;
use core::prelude::v1::test;

#[test]
fn war_room_aggregates_agents_and_tracks_metrics() {
    let mut dashboard = WarRoomDashboard::new();
    assert_eq!(dashboard.active_count(), 0);

    let card1 = WarRoomAgentCard {
        agent_id: "agent-1".into(),
        role: "backend".into(),
        branch: "feat/api".into(),
        status: AgentActivityStatus::Coding,
        recent_logs: vec!["Compiling routes.rs".into()],
        cpu_percent: 12.5,
        memory_mb: 256,
    };

    let card2 = WarRoomAgentCard {
        agent_id: "agent-2".into(),
        role: "frontend".into(),
        branch: "feat/ui".into(),
        status: AgentActivityStatus::Idle,
        recent_logs: vec!["Build ready".into()],
        cpu_percent: 0.5,
        memory_mb: 128,
    };

    dashboard.upsert_agent(card1);
    dashboard.upsert_agent(card2);

    assert_eq!(dashboard.agents().len(), 2);
    assert_eq!(dashboard.active_count(), 1); // Only card1 is non-idle
    assert_eq!(dashboard.total_memory_mb(), 384);

    assert!(dashboard.remove_agent("agent-1"));
    assert_eq!(dashboard.agents().len(), 1);
    assert_eq!(dashboard.active_count(), 0);
}
