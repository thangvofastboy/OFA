//! Which device a scan started now runs on, and the SSH device's side of a
//! run: its scan goes through its own script under the scan's slot, its
//! removal only after the person at the computer confirmed it in the
//! drawer, and every figure shown is that device's, never this machine's.
//! Only WSL and other sockets are not local.
mod listing;
mod view;

pub(super) use listing::{Device, Shown, split_unconfirmed};
pub(super) use view::confirm_title;

use super::{CleanupDrawer, Failure, Found, HerdrWindow, auto::RunsOn, removal::Requester};
use crate::{
    background_run::Job,
    cleanup::{
        self, PhoneRefusal, RemoteError, RemoteRun, RemoteScanned, RemoteTrigger, RunSpace,
        Snapshot, Step,
    },
    config::AutoScopes,
    i18n::{tr, trf},
    pull_request::Origin,
    teleport::Host,
};
use herdr_client::protocol::ClientShellSnapshot;
use std::sync::atomic::AtomicBool;

/// The device a scan started now runs on.
pub(super) enum ScanTarget<'a> {
    /// This machine's verified daemon, whose snapshot this is.
    Local(&'a ClientShellSnapshot),
    /// The shown SSH device, connected.
    Device(DeviceScan),
}

/// What an SSH device's scan needs, read on the UI thread.
pub(super) struct DeviceScan {
    host: Host,
    label: String,
    /// The folders its panes are in, as that device names them.
    open: Vec<String>,
}

/// The folders `snapshot`'s panes are in, as an SSH device names them:
/// absolute POSIX paths, whatever this machine's paths look like.
fn pane_folders(snapshot: &ClientShellSnapshot) -> impl Iterator<Item = &String> {
    snapshot
        .panes
        .iter()
        .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
        .flatten()
        .filter(|cwd| cwd.starts_with('/'))
}

/// The trigger a removal on an SSH device runs under for `requester`, with
/// `scopes` the config's automatic scopes, or None when it may not run
/// there: the person at the computer, and an automatic run after a scan or
/// on the schedule while its scope and SSH devices are on. Never a phone,
/// nor a phone's run now. The consent record is read off this thread, when
/// the pick starts and when the countdown ends.
pub(super) fn device_trigger(requester: &Requester, scopes: AutoScopes) -> Option<RemoteTrigger> {
    match requester {
        Requester::Desktop => Some(RemoteTrigger::User),
        Requester::Auto(trigger) => super::auto::scope_on(scopes, trigger, RunsOn::SshDevice)
            .then_some(RemoteTrigger::Automatic),
        Requester::Phone(_) => None,
    }
}

/// Why `requester`, whom [`device_trigger`] turns away, may not remove on
/// an SSH device: a phone is told to confirm it at the computer (user
/// decision 2026-12-26), an automatic run that it is not this machine.
pub(super) fn device_refusal(requester: &Requester) -> PhoneRefusal {
    match requester {
        Requester::Phone(_) => PhoneRefusal::SshDevice,
        Requester::Auto(_) | Requester::Desktop => PhoneRefusal::NotLocal,
    }
}

impl HerdrWindow {
    /// The folders the panes of every connected endpoint reached through
    /// the SSH target `target` are in: that device's, whichever Herdr
    /// session they belong to, and never this machine's.
    pub(super) fn device_folders(&self, target: &str) -> Vec<String> {
        let mut folders: Vec<String> = (0..self.endpoints.len())
            .filter(|index| {
                matches!(self.endpoint_origin(*index), Some(Origin::Ssh(ssh)) if ssh == target)
            })
            .filter_map(|index| self.endpoint_snapshot(index))
            .flat_map(pane_folders)
            .cloned()
            .collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    }

    /// The device a scan of endpoint `index` started now runs on, or why no
    /// scan starts.
    pub(super) fn cleanup_scan_target(&self, index: usize) -> Result<ScanTarget<'_>, Failure> {
        match self.endpoint_origin(index) {
            Some(Origin::Ssh(label)) => {
                // The guard every later step checks: connected, pinnable.
                if self.cleanup_pin_at(index).is_none() {
                    return Err(Failure::Scan(cleanup::Error::Remote(
                        RemoteError::Unavailable { host: label },
                    )));
                }
                let target = &self.endpoints.get(index).ok_or(Failure::NotLocal)?;
                let host = Host::new(&target.connection.target).map_err(|_| Failure::NotLocal)?;
                let open = self.device_folders(&label);
                Ok(ScanTarget::Device(DeviceScan { host, label, open }))
            }
            // A scan no step could remove for does not start.
            Some(Origin::Local) => self
                .endpoint_snapshot(index)
                .filter(|_| self.cleanup_pin_at(index).is_some())
                .map(ScanTarget::Local)
                .ok_or(Failure::NotLocal),
            None => Err(Failure::NotLocal),
        }
    }

    /// What a removal on the drawer's SSH device needs for `requester`;
    /// None for a run on this machine. Refused for anyone but the person at
    /// the computer, and once that device is no longer the pinned one.
    pub(super) fn device_run(
        &self,
        requester: &Requester,
        also_open: Vec<String>,
    ) -> Result<Option<RemoteRun>, PhoneRefusal> {
        let drawer = self.cleanup_drawer.as_ref().ok_or(PhoneRefusal::Changed)?;
        let Some(pin) = drawer
            .pin
            .as_ref()
            .filter(|pin| pin.origin != Origin::Local)
        else {
            return Ok(None);
        };
        let scopes = self.config.cleanup.auto_scopes();
        let trigger = device_trigger(requester, scopes).ok_or_else(|| device_refusal(requester))?;
        let shown = drawer.listing().and_then(|listing| listing.device());
        let shown = shown.ok_or(PhoneRefusal::Changed)?;
        // Still the scan's endpoint and boot, connected.
        self.run_snapshot()?;
        let Origin::Ssh(target) = &pin.origin else {
            return Ok(None);
        };
        // That device's panes now, never this machine's or another's.
        let mut open = self.device_folders(target);
        open.extend(also_open);
        open.sort_unstable();
        open.dedup();
        let endpoint = self
            .endpoints
            .iter()
            .find(|endpoint| endpoint.id == pin.endpoint_id)
            .ok_or(PhoneRefusal::Changed)?;
        let host = Host::new(&endpoint.connection.target).map_err(|_| PhoneRefusal::Changed)?;
        Ok(Some(RemoteRun {
            device_id: shown.device_id.clone(),
            docker: shown.docker.clone(),
            host,
            open,
            trigger,
        }))
    }
}

/// The scan of the SSH device `target` names, through `scan`, which
/// production passes `cleanup::scan_remote` and tests a fake device.
impl DeviceScan {
    /// The SSH target it runs through, as the endpoint names it.
    pub(super) fn label(&self) -> &str {
        &self.label
    }

    /// Adds `folders`, of other windows' panes on the device, to those it
    /// keeps out of.
    pub(super) fn also_open(&mut self, folders: Vec<String>) {
        self.open.extend(folders);
        self.open.sort_unstable();
        self.open.dedup();
    }
}

pub(super) fn device_job(
    target: DeviceScan,
    scan: impl FnOnce(&Host, &[String], &AtomicBool) -> Result<RemoteScanned, RemoteError>
    + Send
    + 'static,
) -> impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Found> + Send + 'static {
    move |job| {
        let DeviceScan { host, label, open } = target;
        let scanned = scan(&host, &open, job.cancel_flag())?;
        Ok(Found::Device(Box::new(Device::new(label, scanned))))
    }
}

impl CleanupDrawer {
    /// The SSH device the drawer's scan ran on, None for this machine.
    pub(super) fn device_label(&self) -> Option<&str> {
        match &self.pin.as_ref()?.origin {
            Origin::Ssh(host) => Some(host),
            Origin::Local => None,
        }
    }

    /// The drawer's title, naming the SSH device it shows.
    pub(super) fn title(&self) -> String {
        match self.device_label() {
            Some(host) => trf("Clean up on {}", &[&host]),
            None => tr("Clean up").to_owned(),
        }
    }

    /// The space a removal starts from: an SSH device's comes from its
    /// scan, and no read of this machine's disks follows it.
    pub(super) fn begin_space(&self) -> RunSpace {
        match self.listing().and_then(|listing| listing.device()) {
            Some(_) => RunSpace::begin_elsewhere(&self.scan_space),
            None => RunSpace::begin(&self.scan_space),
        }
    }

    /// An SSH device's run ended with `free_kib` free in its home folder.
    pub(super) fn end_device_space(&mut self, free_kib: Option<u64>) {
        if let Some(shown) = self.listing().and_then(|listing| listing.device()) {
            let after = Snapshot::ready(shown.mounts(free_kib));
            self.run_space.set_after(after);
        }
    }
}

impl Failure {
    /// Whether scanning again could end otherwise: not while the window
    /// shows a device the scan does not cover.
    pub(super) fn rescans(&self) -> bool {
        !matches!(self, Self::NotLocal)
    }
}

/// What a failed scan says, in the user's language where the drawer has
/// its own words for it.
pub(super) fn scan_text(error: &cleanup::Error) -> String {
    let cleanup::Error::Remote(error) = error else {
        return error.to_string();
    };
    match error {
        RemoteError::Cancelled => tr("The scan was stopped.").to_owned(),
        RemoteError::Device => tr(
            "The SSH device is not the one the scan ran on, or could not say which it is. Scan again.",
        )
        .to_owned(),
        RemoteError::NotLinux { .. } => tr("Clean up on SSH devices supports Linux hosts for now.").to_owned(),
        RemoteError::Output(_) | RemoteError::Script(_) => {
            tr("The SSH device's answer could not be read. Scan again.").to_owned()
        }
        RemoteError::RefusedRequest => {
            tr("The SSH device refused the request; nothing was changed.").to_owned()
        }
        RemoteError::Root => tr(
            "This SSH device logs in as root. Clean up never runs as root; log in as your own user.",
        )
        .to_owned(),
        RemoteError::TimedOut => tr("The SSH device took too long to answer. Scan again.").to_owned(),
        RemoteError::Tools => tr(
            "The SSH device lacks GNU rm, stat, ps, id, df, awk or grep in /usr/bin or /bin, so nothing there is offered.",
        )
        .to_owned(),
        RemoteError::Unavailable { host } => trf(
            "The SSH device {} is not connected. Connect to it, then scan again.",
            &[host],
        ),
        RemoteError::UnsafePaneFolder => {
            tr("A pane's folder name on the SSH device cannot be checked safely, so nothing was scanned.")
                .to_owned()
        }
    }
}
