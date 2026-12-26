//! Whether the machine runs on battery now, so a scheduled clean up waits
//! for mains. Linux reads `/sys/class/power_supply`, macOS asks `pmset`;
//! anything else, Windows included, cannot tell and says None, which
//! counts as mains. A reading that cannot be made sense of is None too.
//! The parsers are pure, over text or a directory; [`on_battery`] blocks.
use std::{path::Path, time::Duration};

/// `pmset`, by its full path so no other program of that name runs.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // only macOS has pmset
const PMSET: &str = "/usr/bin/pmset";
/// How long `pmset` may take; longer reads as mains.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // only macOS has pmset
const PMSET_TIMEOUT: Duration = Duration::from_secs(5);
/// The most of `pmset`'s output kept: its answer is a few lines.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // only macOS has pmset
const PMSET_OUTPUT: usize = 16 * 1024;

/// One power supply as the kernel lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Supply {
    /// `type`: `Mains`, `USB`, `Battery`, ...
    pub(crate) kind: String,
    /// `online`, for a mains or USB supply.
    pub(crate) online: Option<bool>,
    /// `scope`: `Device` for a peripheral's own battery (a wireless mouse,
    /// keyboard or headset), which says nothing about the machine.
    pub(crate) scope: Option<String>,
    /// `status`, for a battery: `Charging`, `Discharging`, `Full`, ...
    pub(crate) status: Option<String>,
}

/// Whether the machine runs on battery: Some(true) on battery, Some(false)
/// on mains, None when it cannot tell. Blocking: call it off the UI thread.
pub(crate) fn on_battery() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        from_supplies(&read_sysfs(Path::new("/sys/class/power_supply")))
    }
    #[cfg(target_os = "macos")]
    {
        let ran = crate::process::run_bounded(
            PMSET,
            ["-g", "ps"],
            std::iter::empty::<(&str, &str)>(),
            "",
            PMSET_TIMEOUT,
            PMSET_OUTPUT,
        );
        pmset_answer(ran.map(|output| output.stdout))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// What `supplies` say: any mains or USB online is mains; else a battery
/// discharging is battery; else a battery charging or full is mains; else
/// nothing is known. A peripheral's own battery (`scope` `Device`) is left
/// out, so a desktop with a wireless mouse is never on battery.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has sysfs
pub(crate) fn from_supplies(supplies: &[Supply]) -> Option<bool> {
    let machine = || {
        supplies
            .iter()
            .filter(|supply| supply.scope.as_deref() != Some("Device"))
    };
    if machine()
        .filter(|supply| matches!(supply.kind.as_str(), "Mains" | "USB" | "USB_C"))
        .any(|supply| supply.online == Some(true))
    {
        return Some(false);
    }
    let statuses: Vec<&str> = machine()
        .filter(|supply| supply.kind == "Battery")
        .filter_map(|supply| supply.status.as_deref())
        .collect();
    if statuses.contains(&"Discharging") {
        return Some(true);
    }
    statuses
        .iter()
        .any(|status| matches!(*status, "Charging" | "Full" | "Not charging"))
        .then_some(false)
}

/// The supplies under `dir`, each a directory with `type`, and `online` or
/// `status`; an entry that cannot be read is left out.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has sysfs
pub(crate) fn read_sysfs(dir: &Path) -> Vec<Supply> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let field = |path: &Path, name: &str| {
        std::fs::read_to_string(path.join(name))
            .ok()
            .map(|text| text.trim().to_owned())
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            Some(Supply {
                kind: field(&path, "type")?,
                online: field(&path, "online").map(|online| online == "1"),
                scope: field(&path, "scope"),
                status: field(&path, "status"),
            })
        })
        .collect()
}

/// What `pmset -g ps` says: "Now drawing from 'AC Power'" or "'Battery
/// Power'"; anything else is not known.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // only macOS has pmset
pub(crate) fn parse_pmset(text: &str) -> Option<bool> {
    let line = text
        .lines()
        .find(|line| line.contains("Now drawing from"))?;
    if line.contains("'Battery Power'") {
        Some(true)
    } else if line.contains("'AC Power'") {
        Some(false)
    } else {
        None
    }
}

/// What a run of `pmset` that printed `stdout` says; one that failed or
/// timed out is not known, which counts as mains.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // only macOS has pmset
pub(crate) fn pmset_answer(stdout: Result<Vec<u8>, crate::process::Error>) -> Option<bool> {
    let stdout = stdout.ok()?;
    parse_pmset(&String::from_utf8_lossy(&stdout))
}
