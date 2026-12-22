//! The profiles claude-swap knows and how much of each one's quota is used,
//! from the files it keeps beside them.
use super::profiles_dir;
use serde_json::Value;
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

/// The most profiles read.
const MAX_PROFILES: usize = 64;
/// The largest state file read.
const MAX_STATE: u64 = 1 << 20;
/// The longest note kept; it is text another program wrote.
const MAX_NOTE: usize = 200;
/// claude-swap's labels for a quota window, which it uses as lookup keys.
const LABEL_5H: &str = "5 giờ";
const LABEL_7D: &str = "7 ngày";

/// One profile and what is known of its quota.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Profile {
    pub(crate) disabled: bool,
    pub(crate) email: Option<String>,
    /// Percent of the 5-hour window used, when the cache has it.
    pub(crate) five_hour: Option<f64>,
    pub(crate) name: String,
    /// Percent of the 7-day window used, when the cache has it.
    pub(crate) seven_day: Option<f64>,
    /// Every window the cache has, as claude-swap's label and percent used.
    pub(crate) limits: Vec<(String, f64)>,
    /// When claude-swap last read this profile's usage.
    pub(crate) updated: Option<SystemTime>,
    /// claude-swap's own remark, such as an expired token.
    pub(crate) note: Option<String>,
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
    // claude-swap keeps one entry per `name|email`, so a profile once signed in
    // to another account also has that account's old entry: take the one claude-swap
    // touched last, by its read (`at`) or its failed check (`checked`), so a fresh
    // error is not hidden behind another account's old numbers. A tie keeps the first.
    let read_at = |hit: &Value| {
        ["at", "checked"]
            .iter()
            .filter_map(|key| hit.get(key)?.as_f64().filter(|at| at.is_finite()))
            .fold(f64::MIN, f64::max)
    };
    let matched = cache.and_then(Value::as_object).and_then(|cache| {
        cache
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .reduce(|best, next| {
                if read_at(next.1) > read_at(best.1) {
                    next
                } else {
                    best
                }
            })
    });
    let email = matched
        .and_then(|(key, _)| key.split_once('|').map(|(_, email)| email.trim()))
        .filter(|email| !email.is_empty())
        .map(|email| email.chars().take(MAX_NOTE).collect::<String>());
    let hit = matched.map(|(_, hit)| hit);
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
    let limits = hit
        .and_then(|hit| hit.get("limits")?.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let label = row.get(0)?.as_str()?;
                    let used = row.get(1)?.as_f64().filter(|used| used.is_finite())?;
                    Some((label.to_owned(), used.clamp(0., 100.)))
                })
                .collect()
        })
        .unwrap_or_default();
    let updated = hit
        .and_then(|hit| hit.get("at")?.as_f64())
        .filter(|at| at.is_finite() && *at >= 0.)
        .map(|at| SystemTime::UNIX_EPOCH + Duration::from_secs_f64(at));
    let note = hit
        .and_then(|hit| hit.get("note")?.as_str())
        .map(|note| note.chars().take(MAX_NOTE).collect::<String>())
        .filter(|note| !note.trim().is_empty());
    Profile {
        disabled: is_disabled,
        email,
        five_hour: limit(LABEL_5H),
        seven_day: limit(LABEL_7D),
        limits,
        updated,
        note,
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

/// Orders profiles for display: active profile first, then enabled profiles by
/// lowest 5-hour/7-day usage (unknown after known), and disabled profiles last.
pub(crate) fn sort_for_display<'a>(
    profiles: &'a [Profile],
    current: Option<&str>,
) -> Vec<&'a Profile> {
    let mut ordered: Vec<&'a Profile> = profiles.iter().collect();
    ordered.sort_by(|a, b| {
        let a_cur = current == Some(a.name.as_str());
        let b_cur = current == Some(b.name.as_str());
        b_cur
            .cmp(&a_cur)
            .then_with(|| a.disabled.cmp(&b.disabled))
            .then_with(|| a.five_hour.is_none().cmp(&b.five_hour.is_none()))
            .then_with(|| {
                a.five_hour
                    .unwrap_or(0.)
                    .total_cmp(&b.five_hour.unwrap_or(0.))
            })
            .then_with(|| {
                a.seven_day
                    .unwrap_or(0.)
                    .total_cmp(&b.seven_day.unwrap_or(0.))
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    ordered
}
