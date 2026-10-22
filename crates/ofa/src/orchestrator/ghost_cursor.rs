#![allow(dead_code)]

//! Live Agent Ghost Cursor and pair programming overlay engine.
//!
//! Tracks real-time active editing locations of multiple autonomous agents,
//! renders virtual cursors and thought bubbles, and detects concurrent line
//! collision conflicts between agents working in the same codebase.

use serde::{Deserialize, Serialize};

/// An active virtual cursor representing an AI agent editing a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCursor {
    pub agent_id: String,
    pub worktree: String,
    pub file_path: String,
    pub line: u32,
    pub column: u32,
    pub color_hex: String,
    pub thought_bubble: Option<String>,
    pub updated_at: u64,
}

impl AgentCursor {
    pub fn new(
        agent_id: impl Into<String>,
        worktree: impl Into<String>,
        file_path: impl Into<String>,
        line: u32,
        column: u32,
        color_hex: impl Into<String>,
    ) -> Self {
        Self {
            agent_id: agent_id.into(),
            worktree: worktree.into(),
            file_path: file_path.into(),
            line,
            column,
            color_hex: color_hex.into(),
            thought_bubble: None,
            updated_at: 0,
        }
    }

    pub fn with_thought(mut self, thought: impl Into<String>) -> Self {
        self.thought_bubble = Some(thought.into());
        self
    }
}

/// A conflict warning where two or more agents are editing adjacent lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorConflict {
    pub file_path: String,
    pub agent_a: String,
    pub agent_b: String,
    pub line_a: u32,
    pub line_b: u32,
    pub distance: u32,
}

/// Registry managing active agent ghost cursors and conflict detection.
#[derive(Clone, Debug, Default)]
pub struct GhostCursorRegistry {
    cursors: Vec<AgentCursor>,
}

impl GhostCursorRegistry {
    pub fn new() -> Self {
        Self {
            cursors: Vec::new(),
        }
    }

    /// Updates or inserts a cursor position for a specific agent.
    pub fn update_cursor(&mut self, cursor: AgentCursor) {
        if let Some(existing) = self
            .cursors
            .iter_mut()
            .find(|c| c.agent_id == cursor.agent_id)
        {
            *existing = cursor;
        } else {
            self.cursors.push(cursor);
        }
    }

    /// Removes an agent's cursor when their task finishes.
    pub fn remove_cursor(&mut self, agent_id: &str) -> bool {
        let prev_len = self.cursors.len();
        self.cursors.retain(|c| c.agent_id != agent_id);
        self.cursors.len() < prev_len
    }

    /// Gets all active cursors currently focused on a specific file.
    pub fn cursors_for_file(&self, file_path: &str) -> Vec<&AgentCursor> {
        self.cursors
            .iter()
            .filter(|c| c.file_path == file_path)
            .collect()
    }

    /// Detects potential collision conflicts (agents editing within `threshold_lines` of each other).
    pub fn detect_conflicts(&self, threshold_lines: u32) -> Vec<CursorConflict> {
        let mut conflicts = Vec::new();
        let count = self.cursors.len();

        for i in 0..count {
            for j in (i + 1)..count {
                let a = &self.cursors[i];
                let b = &self.cursors[j];

                if a.file_path == b.file_path {
                    let diff = if a.line > b.line {
                        a.line - b.line
                    } else {
                        b.line - a.line
                    };

                    if diff <= threshold_lines {
                        conflicts.push(CursorConflict {
                            file_path: a.file_path.clone(),
                            agent_a: a.agent_id.clone(),
                            agent_b: b.agent_id.clone(),
                            line_a: a.line,
                            line_b: b.line,
                            distance: diff,
                        });
                    }
                }
            }
        }

        conflicts
    }

    /// Count of currently tracked cursors.
    pub fn len(&self) -> usize {
        self.cursors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cursors.is_empty()
    }
}
