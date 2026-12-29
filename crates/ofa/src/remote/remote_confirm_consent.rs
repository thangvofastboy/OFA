//! Whether a paired device may confirm on itself the destructive or outward
//! actions it asks of this computer. The `allow_remote_confirm` key counts
//! only with the confirmation the Settings dialog keeps in
//! `<state_dir>/remote-confirm.json` and only while `terminal_secret` is set,
//! so a config edit alone turns nothing on, and any turn-off clears it.
use super::config::Settings;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "remote-confirm.json";
const MAX_FILE: u64 = 1024;

#[derive(Default, Deserialize, Serialize)]
struct Saved {
    confirmed: bool,
}

/// Whether the Settings dialog's confirmation is kept in `state_dir`. A
/// missing or damaged file is no confirmation. Blocks.
pub(crate) fn confirmed(state_dir: &Path) -> bool {
    crate::state_file::read(&state_dir.join(FILE), MAX_FILE)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        .is_some_and(|saved| saved.confirmed)
}

/// Keeps or clears the confirmation. Blocks.
pub(crate) fn set_confirmed(state_dir: &Path, confirmed: bool) -> super::Result<()> {
    let path = state_dir.join(FILE);
    crate::state_file::write(&path, &Saved { confirmed }).map_err(|error| {
        let source = match error {
            crate::Error::Io(source) => source,
            other => std::io::Error::other(other),
        };
        super::Error::StateWrite { path, source }
    })
}

/// Whether remote confirms are on as `settings` and the kept confirmation
/// leave them. A turned-off key, or an unset secret, clears a kept one, so
/// turning it on again needs the dialog again. Blocks.
pub(crate) fn reconcile(settings: &Settings, state_dir: &Path) -> bool {
    let kept = confirmed(state_dir);
    let allowed = settings.allow_remote_confirm && settings.terminal_secret.is_set();
    if kept && !allowed {
        if let Err(error) = set_confirmed(state_dir, false) {
            tracing::warn!(%error, "The remote confirm switch's confirmation was not cleared");
        }
        return false;
    }
    kept && allowed
}
