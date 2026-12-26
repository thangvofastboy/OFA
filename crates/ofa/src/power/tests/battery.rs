//! Reading whether the machine runs on battery: sysfs supplies, `pmset`
//! text, and nothing known meaning None, which the scheduler takes for
//! mains.
use crate::power::battery::{Supply, from_supplies, parse_pmset, pmset_answer, read_sysfs};
use std::path::Path;

fn supply(kind: &str, online: Option<bool>, status: Option<&str>) -> Supply {
    Supply {
        kind: kind.into(),
        online,
        status: status.map(Into::into),
        ..Supply::default()
    }
}

/// A sysfs supply directory under `dir` named `name` with `fields`.
fn write_supply(dir: &Path, name: &str, fields: &[(&str, &str)]) {
    let path = dir.join(name);
    std::fs::create_dir_all(&path).unwrap();
    for (field, value) in fields {
        std::fs::write(path.join(field), format!("{value}\n")).unwrap();
    }
}

#[test]
fn mains_online_is_mains_whatever_the_battery_says() {
    let supplies = [
        supply("Mains", Some(true), None),
        supply("Battery", None, Some("Discharging")),
    ];
    assert_eq!(from_supplies(&supplies), Some(false));
    assert_eq!(
        from_supplies(&[supply("USB", Some(true), None)]),
        Some(false)
    );
}

#[test]
fn a_battery_discharging_with_no_mains_online_is_battery() {
    let supplies = [
        supply("Mains", Some(false), None),
        supply("Battery", None, Some("Discharging")),
    ];
    assert_eq!(from_supplies(&supplies), Some(true));
}

#[test]
fn a_battery_charging_or_full_is_mains() {
    for status in ["Charging", "Full", "Not charging"] {
        let supplies = [supply("Battery", None, Some(status))];
        assert_eq!(from_supplies(&supplies), Some(false), "{status}");
    }
}

#[test]
fn nothing_known_is_none() {
    assert_eq!(from_supplies(&[]), None);
    assert_eq!(from_supplies(&[supply("Mains", Some(false), None)]), None);
    assert_eq!(
        from_supplies(&[supply("Battery", None, Some("Unknown"))]),
        None
    );
}

#[test]
fn sysfs_supplies_are_read_from_their_directories() {
    let dir = tempfile::tempdir().unwrap();
    write_supply(dir.path(), "AC", &[("type", "Mains"), ("online", "0")]);
    write_supply(
        dir.path(),
        "BAT0",
        &[("type", "Battery"), ("status", "Discharging")],
    );
    // No `type`: not a supply this reads.
    write_supply(dir.path(), "odd", &[("online", "1")]);
    let mut supplies = read_sysfs(dir.path());
    supplies.sort_by(|a, b| a.kind.cmp(&b.kind));
    assert_eq!(
        supplies,
        [
            supply("Battery", None, Some("Discharging")),
            supply("Mains", Some(false), None),
        ]
    );
    assert_eq!(from_supplies(&supplies), Some(true));
    assert!(read_sysfs(&dir.path().join("missing")).is_empty());
}

#[test]
fn pmset_text_names_its_source() {
    let battery = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t80%; discharging;";
    let mains = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged;";
    assert_eq!(parse_pmset(battery), Some(true));
    assert_eq!(parse_pmset(mains), Some(false));
    assert_eq!(parse_pmset("Now drawing from 'UPS Power'"), None);
    assert_eq!(parse_pmset(""), None);
}

#[test]
fn a_device_battery_never_makes_the_machine_on_battery() {
    // A wireless mouse's battery on a desktop that lists no mains supply.
    let mouse = Supply {
        scope: Some("Device".into()),
        ..supply("Battery", None, Some("Discharging"))
    };
    assert_eq!(from_supplies(std::slice::from_ref(&mouse)), None);
    // Beside a laptop's own battery, only the laptop's counts.
    let own = supply("Battery", None, Some("Charging"));
    assert_eq!(from_supplies(&[mouse, own]), Some(false));
}

#[test]
fn sysfs_reads_a_device_scope() {
    let dir = tempfile::tempdir().unwrap();
    write_supply(
        dir.path(),
        "hidpp_battery_0",
        &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("status", "Discharging"),
        ],
    );
    let supplies = read_sysfs(dir.path());
    assert_eq!(supplies.len(), 1);
    assert_eq!(supplies[0].scope.as_deref(), Some("Device"));
    assert_eq!(from_supplies(&supplies), None);
}

#[test]
fn pmset_that_fails_or_times_out_reads_as_mains() {
    assert_eq!(pmset_answer(Err(crate::process::Error::TimedOut)), None);
    let battery = b"Now drawing from 'Battery Power'\n".to_vec();
    assert_eq!(pmset_answer(Ok(battery)), Some(true));
}
