//! The cross-process run lock, `<state_dir>/housekeeping.lock`: a scheduled
//! or run-now job holds it from its start until its record is written, so
//! two OFA processes never run one at once. Manual drawer runs do not take
//! it. The state file's own lock is another file (see `state::update_at`).
//! Blocking: take it off the UI thread.
use std::{
    fs::{File, OpenOptions, TryLockError},
    path::Path,
};

/// The run lock, held until dropped, which releases it.
#[derive(Debug)]
pub(crate) struct RunLock {
    _file: File,
}

/// Takes the run lock beside the state file at `state`; None while another
/// process, or another holder here, has it.
pub(crate) fn try_run_lock(state: &Path) -> crate::Result<Option<RunLock>> {
    let parent = state.parent().ok_or(crate::Error::MissingStateRoot)?;
    std::fs::create_dir_all(parent)?;
    // Never truncated or removed: another process may hold it.
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.with_file_name("housekeeping.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(RunLock { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}
