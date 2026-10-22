#![allow(dead_code)]

//! Interactive Git graph and visual rebase canvas engine.
//!
//! Provides topological DAG layout calculations for commits and branch lanes,
//! along with visual interactive rebase planning and `git-rebase-todo` generation.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Action assigned to a commit in an interactive rebase sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebaseAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

impl RebaseAction {
    /// Git rebase command keyword.
    pub fn keyword(&self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Reword => "reword",
            Self::Edit => "edit",
            Self::Squash => "squash",
            Self::Fixup => "fixup",
            Self::Drop => "drop",
        }
    }
}

/// A single step in an interactive rebase plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStep {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub action: RebaseAction,
}

impl RebaseStep {
    pub fn new(hash: impl Into<String>, summary: impl Into<String>) -> Self {
        let full = hash.into();
        let short = if full.len() > 7 {
            full[..7].to_string()
        } else {
            full.clone()
        };
        Self {
            hash: full,
            short_hash: short,
            summary: summary.into(),
            action: RebaseAction::Pick,
        }
    }
}

/// Plan for an interactive rebase with reordering, action edits, and script generation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebasePlan {
    pub steps: Vec<RebaseStep>,
}

impl RebasePlan {
    pub fn new(steps: Vec<RebaseStep>) -> Self {
        Self { steps }
    }

    /// Moves a rebase step from `from_idx` to `to_idx`.
    pub fn move_step(&mut self, from_idx: usize, to_idx: usize) -> bool {
        if from_idx >= self.steps.len() || to_idx >= self.steps.len() {
            return false;
        }
        let step = self.steps.remove(from_idx);
        self.steps.insert(to_idx, step);
        true
    }

    /// Sets the action of a specific step.
    pub fn set_action(&mut self, idx: usize, action: RebaseAction) -> bool {
        if let Some(step) = self.steps.get_mut(idx) {
            step.action = action;
            true
        } else {
            false
        }
    }

    /// Combines a commit into its previous sibling via squash.
    pub fn squash_into_previous(&mut self, idx: usize) -> bool {
        if idx == 0 || idx >= self.steps.len() {
            return false;
        }
        self.set_action(idx, RebaseAction::Squash)
    }

    /// Generates valid `git-rebase-todo` script content.
    pub fn to_git_rebase_todo(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            out.push_str(&format!(
                "{} {} {}\n",
                step.action.keyword(),
                step.short_hash,
                step.summary
            ));
        }
        out
    }

    /// Validates the rebase plan (e.g. first commit cannot be squash or fixup).
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.steps.is_empty() {
            return Ok(());
        }
        if matches!(
            self.steps[0].action,
            RebaseAction::Squash | RebaseAction::Fixup
        ) {
            return Err("Cannot squash or fixup the very first commit in a rebase plan");
        }
        Ok(())
    }
}

/// A node in the Git commit DAG.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommitNode {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub summary: String,
    pub lane: usize,
    pub row: usize,
}

/// Visual layout engine for the Git commit graph.
#[derive(Clone, Debug, Default)]
pub struct GitGraphLayout {
    pub nodes: Vec<GitCommitNode>,
    pub max_lanes: usize,
}

impl GitGraphLayout {
    /// Builds layout lanes for a list of commits in topological order (newest first).
    pub fn compute_layout(
        commits: Vec<(String, Vec<String>, String, String)>, // hash, parents, author, summary
    ) -> Self {
        let mut nodes = Vec::new();
        let mut active_lanes: Vec<Option<String>> = Vec::new();

        for (row, (hash, parents, author, summary)) in commits.into_iter().enumerate() {
            // Find existing lane tracking this commit hash, or allocate new lane
            let lane_idx = if let Some(pos) = active_lanes
                .iter()
                .position(|entry| entry.as_deref() == Some(&hash))
            {
                pos
            } else if let Some(empty_pos) = active_lanes.iter().position(|entry| entry.is_none()) {
                active_lanes[empty_pos] = Some(hash.clone());
                empty_pos
            } else {
                active_lanes.push(Some(hash.clone()));
                active_lanes.len() - 1
            };

            // Release current lane
            active_lanes[lane_idx] = None;

            // Route parents into lanes
            for (p_idx, parent_hash) in parents.iter().enumerate() {
                if p_idx == 0 {
                    // First parent inherits current lane
                    active_lanes[lane_idx] = Some(parent_hash.clone());
                } else if !active_lanes
                    .iter()
                    .any(|entry| entry.as_deref() == Some(parent_hash))
                {
                    // Secondary parent gets a new or empty lane
                    if let Some(empty_pos) = active_lanes.iter().position(|entry| entry.is_none()) {
                        active_lanes[empty_pos] = Some(parent_hash.clone());
                    } else {
                        active_lanes.push(Some(parent_hash.clone()));
                    }
                }
            }

            nodes.push(GitCommitNode {
                hash,
                parents,
                author,
                summary,
                lane: lane_idx,
                row,
            });
        }

        let max_lanes = nodes.iter().map(|n| n.lane + 1).max().unwrap_or(0);
        Self { nodes, max_lanes }
    }
}
