//! A scheduled job's runs on the SSH devices (section 9 of the auto plan),
//! once its run on this machine ended and only while `ssh` was on and
//! confirmed when it began: the housekeeping loop asks for the next device
//! here, and keeps the run lock while that device's run goes on. Each runs
//! like the scheduled run here, in a hidden drawer of a window connected
//! to it, pinned to that endpoint and its boot, then `auto` picks among the
//! fixed dev tool cache table, dangling Docker images and the Docker build
//! cache, counts down and removes through the device's own script. A
//! phone's run now never comes here: it covers this machine only.
use super::{HerdrWindow, SCAN, ScanOrigin, auto::RunsOn, remote::ScanTarget};
use crate::{
    background_run::Slot,
    cleanup::{self, RemoteError, RemoteScanned},
    housekeeping::{
        HostSkip, Trigger,
        devices::{Device, Round},
        run::{self, Phase},
    },
    pull_request::Origin,
    teleport::Host,
};
use gpui::{App, Context, Window, WindowId};
use std::sync::atomic::AtomicBool;

/// Starts the scheduled run on the next SSH device of `round`, recording
/// each one passed over; false once every device had its turn.
pub(crate) fn start_next_scheduled_device(round: &mut Round, cx: &mut App) -> bool {
    next_device_with(round, cx, |view, index, window, cx| {
        view.start_device_auto_cleanup(Trigger::Schedule, index, window, cx)
    })
}

/// [`start_next_scheduled_device`], each device's run started by `start`
/// on the window and endpoint connected to it.
pub(super) fn next_device_with(
    round: &mut Round,
    cx: &mut App,
    mut start: impl FnMut(
        &mut HerdrWindow,
        usize,
        &mut Window,
        &mut Context<HerdrWindow>,
    ) -> Result<(), HostSkip>,
) -> bool {
    let on = crate::autopilot::windows(cx)
        .first()
        .and_then(|handle| handle.read(cx).ok())
        .is_some_and(|view| ssh_on(view, &Trigger::Schedule));
    let devices = devices(cx);
    let record = |target: &str, reason| run::record_skip(target, Trigger::Schedule, reason);
    // Turned off since the job began: the round ends, no device contacted,
    // and each device left says so. With no window there are no devices.
    if !on {
        round.end(&devices, HostSkip::TurnedOff, record);
        return false;
    }
    // A person, a phone, or a setting stopped the job's last run: the job
    // ends there, and each device left says so.
    if round.cancelled(run::ended_as) {
        round.end(&devices, HostSkip::Cancelled, record);
        return false;
    }
    let started = round.advance(
        &devices,
        |target| {
            for handle in crate::autopilot::windows(cx) {
                let started = handle.update(cx, |view, window, cx| {
                    let index = view.connected_device(target)?;
                    Some(start(view, index, window, cx))
                });
                if let Ok(Some(started)) = started {
                    return started;
                }
            }
            Err(HostSkip::Disconnected)
        },
        record,
    );
    if started {
        round.ran(run::active().map(|running| running.id));
    }
    started
}

/// Whether `view`'s config holds what `trigger` runs under on an SSH
/// device; the consent record is read again at the pick.
fn ssh_on(view: &HerdrWindow, trigger: &Trigger) -> bool {
    super::auto::scope_on(
        view.config.cleanup.auto_scopes(),
        trigger,
        RunsOn::SshDevice,
    )
}

/// The SSH devices the windows' enabled endpoints reach, each once by its
/// target, connected when any window is connected to it.
fn devices(cx: &App) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for handle in crate::autopilot::windows(cx) {
        let Ok(view) = handle.read(cx) else {
            continue;
        };
        for (index, endpoint) in view.endpoints.iter().enumerate() {
            let Some(Origin::Ssh(target)) = view.endpoint_origin(index) else {
                continue;
            };
            if !endpoint.enabled {
                continue;
            }
            let connected = view.cleanup_pin_at(index).is_some();
            match devices.iter_mut().find(|device| device.target == target) {
                Some(device) => device.connected |= connected,
                None => devices.push(Device { connected, target }),
            }
        }
    }
    devices
}

/// The folders the panes of every other window on the SSH device `target`
/// are in: an automatic run keeps out of them as out of its own window's.
pub(super) fn other_device_folders(own: WindowId, target: &str, cx: &App) -> Vec<String> {
    let mut folders = Vec::new();
    for handle in crate::autopilot::windows(cx) {
        if handle.window_id() == own {
            continue;
        }
        if let Ok(view) = handle.read(cx) {
            folders.extend(view.device_folders(target));
        }
    }
    folders
}

impl HerdrWindow {
    /// The first endpoint connected to the SSH device `target`.
    fn connected_device(&self, target: &str) -> Option<usize> {
        (0..self.endpoints.len()).find(|index| {
            matches!(self.endpoint_origin(*index), Some(Origin::Ssh(ssh)) if ssh == target)
                && self.endpoints[*index].enabled
                && self.cleanup_pin_at(*index).is_some()
        })
    }

    /// Starts the automatic run `trigger` asks for on endpoint `index`'s SSH
    /// device.
    fn start_device_auto_cleanup(
        &mut self,
        trigger: Trigger,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), HostSkip> {
        self.start_device_auto_cleanup_with(trigger, index, &SCAN, cleanup::scan_remote, window, cx)
    }

    /// [`Self::start_device_auto_cleanup`] under `slot`, the device scanned
    /// through `scan_device`, so a test stands in for it. Never over a
    /// drawer that shows, runs or counts down.
    pub(super) fn start_device_auto_cleanup_with(
        &mut self,
        trigger: Trigger,
        index: usize,
        slot: &'static Slot,
        scan_device: impl FnOnce(&Host, &[String], &AtomicBool) -> Result<RemoteScanned, RemoteError>
        + Send
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), HostSkip> {
        // Turned off since the job began: nothing reaches the device.
        if !ssh_on(self, &trigger) {
            return Err(HostSkip::TurnedOff);
        }
        // Never over a drawer that shows, runs or counts down, nor over the
        // report of a scan someone started, hidden or not.
        if let Some(drawer) = &self.cleanup_drawer
            && (drawer.visible
                || drawer.starting()
                || drawer.busy()
                || (drawer.listing().is_some() && drawer.origin != ScanOrigin::Schedule))
        {
            return Err(HostSkip::Busy);
        }
        // A scan that could not start would record its claim cancelled.
        if slot.is_taken() {
            return Err(HostSkip::Busy);
        }
        let Ok(ScanTarget::Device(mut target)) = self.cleanup_scan_target(index) else {
            return Err(HostSkip::Disconnected);
        };
        let pin = self.cleanup_pin_at(index).ok_or(HostSkip::Disconnected)?;
        let own = window.window_handle().window_id();
        target.also_open(other_device_folders(own, target.label(), cx));
        let host = Some(target.label().to_owned());
        let claim = self
            .claim_cleanup_run_by(Phase::Scanning, Some(trigger), host, window)
            .ok_or(HostSkip::Busy)?;
        let job = super::remote::device_job(target, scan_device);
        let mut drawer = self.scan_drawer(slot, job, claim, Some(pin), window, cx);
        if !drawer.busy() {
            // The scan could not start; its claim, dropped, recorded that
            // once, so the round goes on without a second record.
            tracing::warn!("Scheduled clean up of an SSH device could not start its scan");
            return Ok(());
        }
        drawer.origin = ScanOrigin::Schedule;
        drawer.visible = false;
        tracing::info!("Scheduled clean up scans an SSH device");
        self.place_cleanup_drawer(drawer, cx);
        Ok(())
    }
}
