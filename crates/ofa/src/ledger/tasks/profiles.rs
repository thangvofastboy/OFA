//! The claude-swap profiles of a tree: the names the ledger accepts, the
//! profiles open agents run under, and the one write a running task's
//! profile gets after its launch. Profile names later go into a path and a
//! shell line, so the ledger, the lowest sink, holds the name rule.
use super::{Error, MAX_TEXT_BYTES, Result, Store, TaskState, bounded};
use chrono::{DateTime, Utc};
use rusqlite::params;

/// The most profiles a tree's list holds, as many as claude-swap's profiles
/// OFA reads (`claude_swap::usage`).
pub(crate) const MAX_PROFILES: usize = 64;

/// What a change of state does to the profile a task asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProfileChange {
    Keep,
    /// `None` lets OFA pick one.
    Set(Option<String>),
}

impl Store {
    /// The profiles agents of starting or running tasks run under, in every
    /// tree, each once. Unlike `claude_swap::busy`, it survives a restart.
    pub(crate) fn profiles_in_use(&self) -> Result<Vec<String>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT DISTINCT launch_profile FROM tasks \
             WHERE launch_profile IS NOT NULL AND state IN (?1, ?2) \
             ORDER BY launch_profile LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![
                TaskState::Starting.as_str(),
                TaskState::Running.as_str(),
                MAX_PROFILES as i64
            ],
            |row| row.get(0),
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records that running task `id`'s agent was started again under
    /// profile `launched`, as `asked` asked, in the pane's terminal
    /// `terminal` (`None` keeps the recorded one). False when the task is
    /// not running, so a task that ended meanwhile is never rewritten.
    #[cfg_attr(not(test), allow(dead_code, reason = "the profile switch calls it"))]
    pub(crate) fn set_profile(
        &mut self,
        id: i64,
        asked: Option<&str>,
        launched: &str,
        terminal: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        asked.map_or(Ok(()), check_profile)?;
        check_profile(launched)?;
        if let Some(terminal) = terminal {
            bounded("terminal", terminal, super::MAX_NAME_BYTES)?;
        }
        let changed = self.connection.execute(
            "UPDATE tasks SET profile = ?2, launch_profile = ?3, \
             terminal = COALESCE(?4, terminal), updated_at = ?5 WHERE id = ?1 AND state = ?6",
            params![
                id,
                asked,
                launched,
                terminal,
                now.timestamp_millis(),
                TaskState::Running.as_str()
            ],
        )?;
        Ok(changed > 0)
    }
}

/// Refuses a name claude-swap would not list as a profile.
pub(super) fn check_profile(name: &str) -> Result<()> {
    if !crate::company::valid_name(name) {
        return Err(Error::BadProfile {
            name: name.chars().take(super::MAX_NAME_BYTES).collect(),
        }
        .into());
    }
    Ok(())
}

/// A tree's allowed profiles, checked, as their column stores them.
pub(super) fn check_profiles(names: &[String]) -> Result<String> {
    if names.len() > MAX_PROFILES {
        return Err(Error::TooManyProfiles {
            count: names.len(),
            limit: MAX_PROFILES,
        }
        .into());
    }
    names.iter().try_for_each(|name| check_profile(name))?;
    let json = names_json("allowed_profiles", names)?;
    bounded("allowed_profiles", &json, MAX_TEXT_BYTES)?;
    Ok(json)
}

/// A list of names as its column stores it.
pub(super) fn names_json(column: &'static str, names: &[String]) -> Result<String> {
    serde_json::to_string(names).map_err(|source| crate::ledger::Error::Json { column, source })
}
