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

/// Whether the run lock beside `state` can be taken within a few seconds.
/// A released `flock` can stay held for a moment by a child that another
/// test thread forked and has not yet exec'd, which closes the inherited
/// descriptor, so a test asking right after a release waits for that.
#[cfg(test)]
pub(crate) fn frees_soon(state: &Path) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if matches!(try_run_lock(state), Ok(Some(_))) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
