#![allow(dead_code)]

//! Agent Voice Debrief and audio walkthrough generator.
//!
//! Synthesizes concise natural audio scripts and SSML markup summarizing completed
//! agent tasks, PRs, and test suites, enabling hands-free audio debriefs.

use serde::{Deserialize, Serialize};

/// Supported audio synthesis provider backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TtsEngine {
    KokoroLocal,
    ElevenLabs,
    SystemSpeech,
    Mock,
}

/// Structured summary of work completed by an autonomous agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebriefSummary {
    pub task_title: String,
    pub worktree: String,
    pub files_changed: usize,
    pub tests_passed: bool,
    pub highlights: Vec<String>,
}

impl DebriefSummary {
    pub fn new(task_title: impl Into<String>, worktree: impl Into<String>) -> Self {
        Self {
            task_title: task_title.into(),
            worktree: worktree.into(),
            files_changed: 0,
            tests_passed: true,
            highlights: Vec::new(),
        }
    }
}

/// Generator producing spoken text and SSML markup for voice debriefs.
pub struct VoiceDebrief;

impl VoiceDebrief {
    /// Generates a brief, punchy spoken script intended for 15-25 seconds of speech.
    pub fn generate_script(summary: &DebriefSummary) -> String {
        let test_status = if summary.tests_passed {
            "All unit and integration tests passed cleanly."
        } else {
            "Warning: some test cases require manual review."
        };

        let file_info = match summary.files_changed {
            0 => "No source files were modified.".to_string(),
            1 => "1 file was updated.".to_string(),
            n => format!("{n} files were updated."),
        };

        let highlight_info = if summary.highlights.is_empty() {
            String::new()
        } else {
            format!(" Highlights include {}.", summary.highlights.join(", "))
        };

        format!(
            "Task '{}' is complete in workspace {}. {} {}{}",
            summary.task_title, summary.worktree, file_info, test_status, highlight_info
        )
    }

    /// Generates SSML markup with pauses and natural prosody.
    pub fn generate_ssml(summary: &DebriefSummary) -> String {
        let script = Self::generate_script(summary);
        format!(
            "<speak><prosody rate=\"medium\" pitch=\"default\">{}</prosody></speak>",
            script
        )
    }

    /// Estimates duration in seconds based on typical 150 words-per-minute speech cadence.
    pub fn estimate_duration_seconds(script: &str) -> f32 {
        let words = script.split_whitespace().count();
        if words == 0 {
            0.0
        } else {
            (words as f32 / 150.0) * 60.0
        }
    }
}
