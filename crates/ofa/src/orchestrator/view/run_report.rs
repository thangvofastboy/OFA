//! Posting what an agent did on a Linear issue. The text is built from the
//! run's own record and opens in the comment dialog for the user to change and
//! send: nothing reaches Linear until the user presses its button, so the
//! rule that only the user's own click writes to Linear still holds.

use super::OrchestratorView;
use crate::orchestrator::{Run, RunState};

/// The comment that tells Linear what `run` did. Plain facts from the run's
/// own fields; an agent's free text is not copied in.
pub(super) fn report_text(run: &Run) -> String {
    let outcome = match run.state {
        RunState::Completed => "finished",
        RunState::Failed => "failed",
        RunState::Cancelled => "was stopped",
        RunState::Disconnected => "lost its connection",
        RunState::NeedsInput => "is waiting for input",
        RunState::Idle | RunState::Running | RunState::Starting | RunState::Provisioning => {
            "is still working"
        }
    };
    let mut text = format!("Agent run {outcome}.");
    if let Some(workspace) = &run.workspace
        && !workspace.branch.is_empty()
    {
        text.push_str(&format!("\nBranch: {}", workspace.branch));
    }
    text.push_str(&format!("\nAgent: {}", run.agent));
    if let Some(model) = run.model.as_deref().filter(|model| !model.is_empty()) {
        text.push_str(&format!(" ({model})"));
    }
    if let Some(message) = run
        .message
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        text.push_str(&format!(
            "\nNote: {}",
            message.chars().take(300).collect::<String>()
        ));
    }
    text
}

impl OrchestratorView {
    /// The newest run of the issue with canonical key `key`, if it has any.
    pub(super) fn latest_run_of(&self, key: &str) -> Option<&Run> {
        self.snapshot
            .runs
            .iter()
            .filter(|run| run.item_key == key)
            .max_by_key(|run| run.updated_at)
    }
}
