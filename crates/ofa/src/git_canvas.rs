//! The Graph tab's commit lanes: the newest commits of the checkout, each in
//! the lane a branch line of the history occupies. Read-only; rewriting
//! history is left to Git itself.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_secs(15);
/// Commits read at most; the tab says when the history is longer.
pub(crate) const LIMIT: usize = 300;

/// Reads the newest `LIMIT` commits reachable from HEAD and lays them out.
/// Blocks on Git: call it from a worker.
pub(crate) fn read(checkout: &str, cancelled: &impl Fn() -> bool) -> crate::Result<GitGraphLayout> {
    let deadline = Instant::now() + TIMEOUT;
    let limit = LIMIT.to_string();
    let log = crate::git::git(
        checkout,
        &[
            "log",
            "--topo-order",
            "-n",
            &limit,
            "--format=%H%x1f%P%x1f%an%x1f%s",
        ],
        "read the commit graph",
        deadline,
        cancelled,
    )?;
    let commits = log
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\u{1f}');
            let hash = fields.next()?.to_owned();
            let parents = fields
                .next()?
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            let author = fields.next()?.to_owned();
            let summary = fields.next()?.to_owned();
            Some((hash, parents, author, summary))
        })
        .collect();
    Ok(GitGraphLayout::compute_layout(commits))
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
    pub(crate) fn compute_layout(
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
