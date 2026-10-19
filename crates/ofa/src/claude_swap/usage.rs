//! The profiles claude-swap knows and how much of each one's quota is used,
//! from the files it keeps beside them.
use super::profiles_dir;
use serde_json::Value;
use std::{fs, path::Path};

/// The most profiles read.
const MAX_PROFILES: usize = 64;
/// The largest state file read.
const MAX_STATE: u64 = 1 << 20;
/// claude-swap's labels for a quota window, which it uses as lookup keys.
const LABEL_5H: &str = "5 giờ";
const LABEL_7D: &str = "7 ngày";

/// One profile and what is known of its quota.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Profile {
    pub(crate) disabled: bool,
    /// Percent of the 5-hour window used, when the cache has it.
    pub(crate) five_hour: Option<f64>,
    pub(crate) name: String,
    /// Percent of the 7-day window used, when the cache has it.
    pub(crate) seven_day: Option<f64>,
}

/// The profiles under `home`, by name. Blocks. Reads only names and the
/// two state files, never a profile's credentials.
pub(crate) fn profiles(home: &Path) -> Vec<Profile> {
    let dir = profiles_dir(home);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".json")?;
            (!stem.starts_with('.') && crate::company::valid_name(stem)).then(|| stem.to_owned())
        })
        .collect();
    names.sort();
    names.truncate(MAX_PROFILES);
    let disabled = read_json(&dir.join(".disabled.json"));
    let cache = read_json(&dir.join(".usage-cache.json"));
    names
        .into_iter()
        .map(|name| from_state(name, disabled.as_ref(), cache.as_ref()))
        .collect()
}

fn read_json(path: &Path) -> Option<Value> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_STATE {
        return None;
    }
    serde_json::from_reader(file).ok()
}

/// A profile from claude-swap's parsed `.disabled.json` (a list of names)
/// and `.usage-cache.json` (entries keyed `name|email`, each with
/// `limits` rows of `[label, percent, ...]`).
pub(super) fn from_state(name: String, disabled: Option<&Value>, cache: Option<&Value>) -> Profile {
    let is_disabled = disabled
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|item| item.as_str() == Some(&name)));
    let prefix = format!("{name}|");
    let hit = cache
        .and_then(Value::as_object)
        .and_then(|cache| cache.iter().find(|(key, _)| key.starts_with(&prefix)))
        .map(|(_, hit)| hit);
    let limit = |label: &str| -> Option<f64> {
        hit?.get("limits")?
            .as_array()?
            .iter()
            .find(|row| row.get(0).and_then(Value::as_str) == Some(label))?
            .get(1)?
            .as_f64()
            .filter(|pct| pct.is_finite())
            .map(|pct| pct.clamp(0., 100.))
    };
    Profile {
        disabled: is_disabled,
        five_hour: limit(LABEL_5H),
        seven_day: limit(LABEL_7D),
        name,
    }
}

/// The enabled profile with the most quota left: the lowest 5-hour use, then
/// the lowest 7-day use, then the name. A profile whose use is unknown ranks
/// after every known one, so a cold cache never beats a measured account.
/// `skip` names profiles to leave out, such as ones already busy.
pub(crate) fn least_used<'a>(profiles: &'a [Profile], skip: &[String]) -> Option<&'a Profile> {
    let rank = |profile: &Profile| {
        (
            profile.five_hour.is_none(),
            profile.five_hour.unwrap_or(0.).to_bits(),
            profile.seven_day.unwrap_or(0.).to_bits(),
        )
    };
    profiles
        .iter()
        .filter(|profile| !profile.disabled && !skip.contains(&profile.name))
        .min_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)))
}
