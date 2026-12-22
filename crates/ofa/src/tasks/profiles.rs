//! Which claude-swap profile a task's Claude agent runs under: the one it
//! asked for, else the least used one its tree allows. Only Claude agents
//! on this computer have a profile; other AIs and other hosts ignore it.
//! OFA reads profile names, the disabled list and the usage cache only.
use super::{Env, Error, Result};
use crate::claude_swap;
use crate::ledger::{ProfileChange, Store, Task};
use crate::teleport::{AgentKind, Host};
use std::path::{Path, PathBuf};

/// What a reply says when a profile was asked for where none applies.
pub(super) const IGNORED: &str =
    "--profile applies only to Claude agents on this computer; ignored";

/// What the user or an agent asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProfilePick {
    Auto,
    Named(String),
}

/// Checks a named profile at the boundary: listed by claude-swap under
/// `home` and not disabled. `allowed`, the tree's list, only names the
/// choices in the refusal. Without a home nothing is listed, so an asked
/// name is refused rather than run on another account.
pub(crate) fn check_named(home: Option<&Path>, name: &str, allowed: &[String]) -> Result<()> {
    let profiles = home.map(claude_swap::profiles).unwrap_or_default();
    match profiles.iter().find(|profile| profile.name == name) {
        None => Err(Error::UnknownProfile {
            name: name.to_owned(),
            allowed: allowed.to_vec(),
        }),
        Some(profile) if profile.disabled => Err(Error::ProfileDisabled {
            name: name.to_owned(),
        }),
        Some(_) => Ok(()),
    }
}

/// What `pick` makes of the profile a task asks for, checked when it is a
/// name: `None` keeps it. `applies` is false for another AI or another
/// host, where the pick is dropped; the caller says so.
pub(super) fn choose(
    env: &Env<'_>,
    applies: bool,
    allowed: &[String],
    pick: Option<ProfilePick>,
) -> Result<ProfileChange> {
    Ok(match pick {
        Some(_) if !applies => ProfileChange::Keep,
        None => ProfileChange::Keep,
        Some(ProfilePick::Auto) => ProfileChange::Set(None),
        Some(ProfilePick::Named(name)) => {
            check_named(env.home, &name, allowed)?;
            ProfileChange::Set(Some(name))
        }
    })
}

/// Whether a profile applies to an agent of `kind` on `host` (an SSH
/// destination, `None` for this computer).
pub(super) fn applies(kind: &str, host: Option<&str>) -> bool {
    host.is_none() && AgentKind::parse(kind) == Some(AgentKind::Claude)
}

/// The profile task `task` starts under, by name and session directory, or
/// `None` for other AIs, other hosts, or no claude-swap. Holds the profile
/// from the pick; a launch that fails releases it.
pub(super) fn pick(
    env: &Env<'_>,
    store: &Store,
    host: &Host,
    task: &Task,
) -> Result<Option<(String, PathBuf)>> {
    if !host.is_local() || task.agent_kind()? != AgentKind::Claude {
        return Ok(None);
    }
    let Some(home) = env.home else {
        // An asked profile never runs on another account.
        return match &task.profile {
            Some(name) => Err(Error::ProfileUnavailable { name: name.clone() }),
            None => Ok(None),
        };
    };
    let profiles = claude_swap::profiles(home);
    let name = match &task.profile {
        // The task asked for it, and approval may have allowed it: never
        // replaced by another.
        Some(name) => {
            if !profiles
                .iter()
                .any(|profile| profile.name == *name && !profile.disabled)
            {
                return Err(Error::ProfileUnavailable { name: name.clone() });
            }
            name.clone()
        }
        None => match auto(store, task, &profiles, None)? {
            Some(name) => name,
            None => return Ok(None),
        },
    };
    let session = match claude_swap::prepare(home, &name, swap_js(home).as_deref()) {
        Ok(session) => session,
        // Without claude-swap the agent runs on the account Claude Code
        // already uses, unless it asked for a profile.
        Err(claude_swap::Error::NotInstalled) if task.profile.is_none() => {
            tracing::info!(profile = %name, "claude-swap is not installed; using the current account");
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    // Held from the pick, so agents dispatched together spread out; a
    // launch that fails releases it.
    claude_swap::assigned(&name);
    Ok(Some((name, session.0)))
}

/// claude-swap's `swap.js`, which gets a profile's session ready.
pub(super) fn swap_js(home: &Path) -> Option<PathBuf> {
    claude_swap::find_swap_js(
        home,
        std::env::var_os("CLAUDE_SWAP_JS")
            .map(PathBuf::from)
            .as_deref(),
    )
}

/// The least used enabled profile `task`'s tree allows, other than
/// `exclude`, skipping profiles held by an open task or picked lately, then
/// any of them. `None` without claude-swap profiles, or when the tree
/// allows any and none is enabled; a tree that lists profiles never falls
/// back to the default account.
pub(super) fn auto(
    store: &Store,
    task: &Task,
    profiles: &[claude_swap::Profile],
    exclude: Option<&str>,
) -> Result<Option<String>> {
    if profiles.is_empty() {
        return Ok(None);
    }
    let root = task.root_id;
    let allowed = store
        .limits(root)?
        .ok_or(Error::NotFound { id: root })?
        .allowed_profiles;
    let candidates: Vec<claude_swap::Profile> = profiles
        .iter()
        .filter(|profile| allowed.is_empty() || allowed.contains(&profile.name))
        .filter(|profile| exclude != Some(profile.name.as_str()))
        .cloned()
        .collect();
    let mut skip = claude_swap::busy();
    skip.extend(store.profiles_in_use()?);
    match claude_swap::least_used(&candidates, &skip)
        .or_else(|| claude_swap::least_used(&candidates, &[]))
    {
        Some(profile) => Ok(Some(profile.name.clone())),
        None if allowed.is_empty() => Ok(None),
        None => Err(Error::NoAllowedProfile { root }),
    }
}
