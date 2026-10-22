#![allow(dead_code)]

//! Peer-to-peer agent code review engine and feedback loop.

use serde::{Deserialize, Serialize};

/// Review outcome status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewStatus {
    PendingReview,
    Approved,
    ChangesRequested,
}

/// A collaborative peer-review session between author and reviewer agents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerReviewSession {
    pub author_agent: String,
    pub reviewer_agent: String,
    pub diff_summary: String,
    pub status: ReviewStatus,
    pub iterations: u32,
    pub feedback_notes: Vec<String>,
}

impl PeerReviewSession {
    pub fn new(author: &str, reviewer: &str, diff_summary: &str) -> Self {
        Self {
            author_agent: author.to_string(),
            reviewer_agent: reviewer.to_string(),
            diff_summary: diff_summary.to_string(),
            status: ReviewStatus::PendingReview,
            iterations: 1,
            feedback_notes: Vec::new(),
        }
    }

    /// Submits review feedback. Returns true if changes are requested and iterations remain.
    pub fn review(&mut self, approved: bool, feedback: &str, max_iterations: u32) -> bool {
        self.feedback_notes.push(feedback.to_string());
        if approved {
            self.status = ReviewStatus::Approved;
            false
        } else if self.iterations < max_iterations {
            self.status = ReviewStatus::ChangesRequested;
            self.iterations += 1;
            true
        } else {
            self.status = ReviewStatus::ChangesRequested;
            false
        }
    }
}
