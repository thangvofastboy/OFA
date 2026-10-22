#![allow(dead_code)]

//! Micro-checkpoints and safety undo buffer for high-risk terminal commands.

use serde::{Deserialize, Serialize};
use std::time::SystemTime;

/// Represents a destructive or irreversible command pattern.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DestructivePattern {
    RecursiveDelete,
    HardGitReset,
    ForcePush,
    DropDatabase,
    TruncateTable,
    CleanForce,
}

/// A captured safety checkpoint before executing a risky command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoCheckpoint {
    pub id: String,
    pub command: String,
    pub pattern: DestructivePattern,
    pub timestamp: u64,
    pub advisory: String,
}

/// Identifies if a command is destructive and generates a safety checkpoint advisory.
pub fn inspect_destructive_command(command: &str) -> Option<UndoCheckpoint> {
    let trimmed = command.trim();
    let lower = trimmed.to_lowercase();

    let pattern =
        if lower.contains("rm -rf") || lower.contains("rm -fr") || lower.contains("rm -r ") {
            Some((
                DestructivePattern::RecursiveDelete,
                "Recursively removes files/directories without prompt.",
            ))
        } else if lower.contains("git reset --hard") {
            Some((
                DestructivePattern::HardGitReset,
                "Discards all unstaged and staged changes permanently.",
            ))
        } else if lower.contains("git push") && (lower.contains("--force") || lower.contains(" -f"))
        {
            Some((
                DestructivePattern::ForcePush,
                "Overwrites remote branch history.",
            ))
        } else if lower.contains("drop database") || lower.contains("drop table") {
            Some((
                DestructivePattern::DropDatabase,
                "Irreversibly deletes database structures.",
            ))
        } else if lower.contains("git clean -fd") || lower.contains("git clean -f") {
            Some((
                DestructivePattern::CleanForce,
                "Permanently deletes untracked files.",
            ))
        } else {
            None
        };

    pattern.map(|(pat, advisory)| {
        let ts = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let id = format!("cp-{:x}", ts ^ (trimmed.len() as u64));

        UndoCheckpoint {
            id,
            command: trimmed.to_string(),
            pattern: pat,
            timestamp: ts,
            advisory: advisory.to_string(),
        }
    })
}

/// Rolling ring buffer of safety checkpoints.
#[derive(Clone, Debug, Default)]
pub struct CheckpointRing {
    checkpoints: Vec<UndoCheckpoint>,
    max_entries: usize,
}

impl CheckpointRing {
    pub fn new(max_entries: usize) -> Self {
        Self {
            checkpoints: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn record(&mut self, checkpoint: UndoCheckpoint) {
        if self.checkpoints.len() >= self.max_entries {
            self.checkpoints.remove(0);
        }
        self.checkpoints.push(checkpoint);
    }

    pub fn latest(&self) -> Option<&UndoCheckpoint> {
        self.checkpoints.last()
    }

    pub fn len(&self) -> usize {
        self.checkpoints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.checkpoints.is_empty()
    }
}
