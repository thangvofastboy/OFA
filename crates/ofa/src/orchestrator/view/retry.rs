//! Dispatching an issue again after a run on it ended: the dispatch dialog
//! opens on the same issue with the earlier attempt's note in its extra
//! instructions and a branch name no other branch has. The user still
//! reads the dialog and confirms it; nothing here dispatches.

use super::OrchestratorView;
use crate::orchestrator::RunState;
use gpui::{Context, Window};

/// The longest note a request may carry, in bytes.
pub(crate) const MAX_NOTE: usize = 2048;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
pub enum RetryRefusal {
    #[error("No run {0} is listed here")]
    NotFound(String),
    #[error("Run {0} is still working; stop it before dispatching again")]
    Live(String),
    #[error("The issue of run {0} is no longer listed")]
    Unlisted(String),
}

impl OrchestratorView {
    /// Opens the dispatch dialog for the issue of run `run`, with `note` as
    /// its extra instructions.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn retry_run(
        &mut self,
        run: &str,
        note: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), RetryRefusal> {
        let found = self
            .snapshot
            .runs
            .iter()
            .find(|found| found.id == run)
            .ok_or_else(|| RetryRefusal::NotFound(run.to_owned()))?;
        if matches!(
            found.state,
            RunState::Provisioning
                | RunState::Starting
                | RunState::Running
                | RunState::NeedsInput
                | RunState::Idle
        ) {
            return Err(RetryRefusal::Live(run.to_owned()));
        }
        let key = found.item_key.clone();
        if self.item(&key).is_none() {
            return Err(RetryRefusal::Unlisted(run.to_owned()));
        }
        self.open_dispatch(key, window, cx);
        self.prefill_dialog(note, cx);
        Ok(())
    }
}

/// `base`, or `base-2`, `base-3`, … the first no branch in `taken` has.
#[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
pub(super) fn fresh_branch(base: &str, taken: &[String]) -> String {
    if !taken.iter().any(|branch| branch == base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| base.to_owned())
}
