//! The mark OFA leaves on the language servers and debug adapters it
//! starts: `OFA_TOOL_OWNER=<pid>:<start>`, this OFA's own [`Identity`].
//! Their children inherit it, so a helper that outlives its server, or a
//! server left behind by an OFA that crashed, can still be told apart from
//! the user's own processes. The mark alone proves nothing: a debug adapter
//! passes it on to the program it debugs, and to whatever that starts.

use super::{Identity, identity};
use std::{ffi::OsStr, process::Command, sync::OnceLock};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub(crate) const KEY: &str = "OFA_TOOL_OWNER";
/// A pid and a start time in decimal, with room to spare.
const VALUE_LIMIT: usize = 48;

/// Sets the mark on `command`, replacing any it inherited. Call it after
/// the command's environment is otherwise complete. Without this process's
/// own identity it removes the key, so an inherited mark never names
/// another OFA.
pub(crate) fn mark(command: &mut Command) {
    match own() {
        Some(me) => command.env(KEY, format!("{}:{}", me.pid, me.started)),
        None => command.env_remove(KEY),
    };
}

/// The identity a mark names, or `None` for a value that is not exactly
/// `<pid>:<start>` in decimal: unknown, which never counts as junk.
pub(crate) fn parse(value: &OsStr) -> Option<Identity> {
    let value = value.to_str().filter(|value| value.len() <= VALUE_LIMIT)?;
    let (pid, started) = value.split_once(':')?;
    let decimal = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !decimal(pid) || !decimal(started) {
        return None;
    }
    let pid = pid.parse().ok().filter(|pid| *pid != 0)?;
    Some(Identity {
        pid,
        started: started.parse().ok()?,
    })
}

/// This process as a listing shows it, read once. Its start time comes
/// from `sysinfo`, as every listing's does, so a mark compares equal to the
/// listed process.
pub(crate) fn own() -> Option<Identity> {
    static OWN: OnceLock<Option<Identity>> = OnceLock::new();
    *OWN.get_or_init(|| {
        let pid = Pid::from_u32(std::process::id());
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing(),
        );
        system.process(pid).map(identity)
    })
}
