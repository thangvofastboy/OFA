#![allow(dead_code)]

//! Live War Room dashboard aggregating concurrent agent activity across worktrees.

use serde::{Deserialize, Serialize};

/// Real-time snapshot of an active agent in the war room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WarRoomAgentCard {
    pub agent_id: String,
    pub role: String,
    pub branch: String,
    pub status: AgentActivityStatus,
    pub recent_logs: Vec<String>,
    pub cpu_percent: f32,
    pub memory_mb: u64,
}

/// Activity state of an agent in the cockpit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentActivityStatus {
    Planning,
    Coding,
    Testing,
    WaitingReview,
    Idle,
    Failed,
}

/// Dashboard aggregator managing multiple active war room cards.
#[derive(Clone, Debug, Default)]
pub struct WarRoomDashboard {
    agents: Vec<WarRoomAgentCard>,
}

impl WarRoomDashboard {
    pub fn new() -> Self {
        Self { agents: Vec::new() }
    }

    pub fn upsert_agent(&mut self, card: WarRoomAgentCard) {
        if let Some(pos) = self.agents.iter().position(|a| a.agent_id == card.agent_id) {
            self.agents[pos] = card;
        } else {
            self.agents.push(card);
        }
    }

    pub fn remove_agent(&mut self, agent_id: &str) -> bool {
        if let Some(pos) = self.agents.iter().position(|a| a.agent_id == agent_id) {
            self.agents.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn active_count(&self) -> usize {
        self.agents
            .iter()
            .filter(|a| {
                !matches!(
                    a.status,
                    AgentActivityStatus::Idle | AgentActivityStatus::Failed
                )
            })
            .count()
    }

    pub fn total_memory_mb(&self) -> u64 {
        self.agents.iter().map(|a| a.memory_mb).sum()
    }

    pub fn agents(&self) -> &[WarRoomAgentCard] {
        &self.agents
    }
}
