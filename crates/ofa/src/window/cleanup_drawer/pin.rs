//! Every step of a run reads the device its scan ran on, never whichever
//! one the window shows now: the pin (`cleanup::RunPin`) is resolved to an
//! endpoint by its id at each step and refused once that device is gone,
//! disconnected, no longer the same kind, or restarted. Worktrees go only
//! while the window shows that device, since the pull request lookups that
//! decide them are the shown device's.
use super::HerdrWindow;
use crate::{
    cleanup::{Drift, Item, PhoneRefusal, Reason, RunPin, Skipped, Target},
    pull_request::Origin,
};
use herdr_client::protocol::ClientShellSnapshot;

/// Why worktrees may not be sent now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Block {
    /// The pinned device is no longer the one the scan ran on.
    Drift(Drift),
    /// The drawer that ran it is gone.
    NoDrawer,
    /// The window shows another device than the run's.
    OtherDevice,
}

impl Block {
    /// Why an item skipped for it was not removed.
    pub(super) fn reason(self) -> Reason {
        match self {
            Self::Drift(drift) => drift.reason(),
            Self::NoDrawer => Reason::Cancelled,
            Self::OtherDevice => Reason::OtherDevice,
        }
    }
}

impl HerdrWindow {
    /// The pin of the shown device, for a scan that starts now; None unless
    /// it is connected and this machine's verified local daemon, the only
    /// device a clean up removes on so far.
    pub(super) fn cleanup_pin(&self) -> Option<RunPin> {
        let index = self.selected_endpoint;
        Some(RunPin {
            boot_id: self.endpoint_snapshot(index)?.boot_id.clone(),
            endpoint_id: self.endpoints.get(index)?.id.clone(),
            origin: self
                .endpoint_origin(index)
                .filter(|origin| *origin == Origin::Local)?,
        })
    }

    /// `pin`'s snapshot while it is still that device.
    fn pinned_snapshot(&self, pin: &RunPin) -> Result<&ClientShellSnapshot, Drift> {
        let index = self
            .endpoints
            .iter()
            .position(|endpoint| endpoint.id == pin.endpoint_id)
            .ok_or(Drift::Disconnected)?;
        let snapshot = self.endpoint_snapshot(index);
        pin.check(self.endpoint_origin(index).as_ref(), snapshot)?;
        snapshot.ok_or(Drift::Disconnected)
    }

    /// The snapshot of the drawer's run's device. A drawer without a pin
    /// scanned no device of this machine's, so it removes nothing.
    pub(super) fn run_snapshot(&self) -> Result<&ClientShellSnapshot, PhoneRefusal> {
        let pin = self
            .cleanup_drawer
            .as_ref()
            .ok_or(PhoneRefusal::Changed)?
            .pin
            .as_ref()
            .ok_or(PhoneRefusal::NotLocal)?;
        self.pinned_snapshot(pin)
            .map_err(|drift| pin.refusal(drift))
    }

    /// Why worktrees may not be sent now: None while the window shows the
    /// run's device, still connected and on the scan's boot. A removal
    /// started without a pin, which only tests do, checks nothing more.
    pub(super) fn worktree_block(&self) -> Option<Block> {
        let Some(drawer) = &self.cleanup_drawer else {
            return Some(Block::NoDrawer);
        };
        let pin = drawer.pin.as_ref()?;
        let shown = self
            .endpoints
            .get(self.selected_endpoint)
            .is_some_and(|endpoint| endpoint.id == pin.endpoint_id);
        if !shown {
            return Some(Block::OtherDevice);
        }
        self.pinned_snapshot(pin).err().map(Block::Drift)
    }

    /// What a worktree's removal is confirmed against: the run's device's
    /// snapshot, never another device's.
    pub(super) fn worktree_snapshot(&self) -> Option<&ClientShellSnapshot> {
        match self.cleanup_drawer.as_ref().and_then(|d| d.pin.as_ref()) {
            Some(pin) => self.pinned_snapshot(pin).ok(),
            None => self.live.snapshot.as_deref(),
        }
    }
}

/// Splits `items` into what a removal may be given and the worktrees it
/// holds back while `block` says they may not go.
pub(super) fn hold_back(items: Vec<Item>, block: Option<Block>) -> (Vec<Item>, Vec<Skipped>) {
    let Some(block) = block else {
        return (items, Vec::new());
    };
    let (worktrees, rest): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|item| matches!(item.target(), Target::Workspace(_)));
    let held = worktrees
        .into_iter()
        .map(|item| Skipped {
            item,
            reason: block.reason(),
        })
        .collect();
    (rest, held)
}
