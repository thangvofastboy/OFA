//! Which device a clean up run belongs to. A run records its pin when its
//! scan starts and checks it before each step, so a host switch, a
//! reconnect or a restarted daemon never sends it on to another device's
//! paths. `pull_request::Origin` already says local or SSH target, so no
//! other location type is made for it.
use super::{Changed, PhoneRefusal, Reason};
use crate::pull_request::Origin;
use herdr_client::protocol::ClientShellSnapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunPin {
    /// The daemon's boot when the scan started; pane directories and
    /// workspaces of another boot are not the scan's.
    pub(crate) boot_id: String,
    /// The window's stable `Endpoint.id`, resolved to an index at each check.
    pub(crate) endpoint_id: String,
    pub(crate) origin: Origin,
}

/// How the pinned device is no longer the one the scan ran on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drift {
    /// Its daemon restarted: another boot's panes and workspaces.
    Boot,
    /// It is gone from the window or not connected.
    Disconnected,
    /// It is no longer the kind it was, such as the verified local daemon.
    Origin,
}

impl RunPin {
    /// Whether the endpoint found under `endpoint_id` is still the pinned
    /// one: `origin` is where it is now (None while neither the verified
    /// local daemon nor an SSH device), `snapshot` its connected snapshot.
    pub(crate) fn check(
        &self,
        origin: Option<&Origin>,
        snapshot: Option<&ClientShellSnapshot>,
    ) -> Result<(), Drift> {
        if origin != Some(&self.origin) {
            return Err(Drift::Origin);
        }
        match snapshot {
            Some(snapshot) if snapshot.boot_id == self.boot_id => Ok(()),
            Some(_) => Err(Drift::Boot),
            None => Err(Drift::Disconnected),
        }
    }

    /// What a step refused for `drift` tells a phone. A local run off the
    /// verified local daemon is not local; anything else changed.
    pub(crate) fn refusal(&self, drift: Drift) -> PhoneRefusal {
        match (drift, &self.origin) {
            (Drift::Origin, Origin::Local) => PhoneRefusal::NotLocal,
            _ => PhoneRefusal::Changed,
        }
    }
}

impl Drift {
    /// Why an item skipped for it was not removed.
    pub(crate) fn reason(self) -> Reason {
        match self {
            Self::Boot => Reason::Changed(Changed::Boot),
            Self::Disconnected => Reason::Disconnected,
            Self::Origin => Reason::NotLocal,
        }
    }
}
