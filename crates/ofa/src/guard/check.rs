//! `ofa guard check-push`: what the managed pre-push hook asks. Every
//! branch Git is about to push is weighed by [`policy::authorize_push`]
//! with the company's current file, as the run's member; a refusal is
//! recorded in the run's timeline. When the company file cannot be read,
//! the protected globs and push scope written beside the hook decide, so a
//! broken file never opens protected branches.
use super::{Error, Result, hook::Settings};
use crate::{
    company::{Company, PushScope},
    ledger::{NewEntry, Subject},
    policy::{self, Denied},
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The most ref lines read from the hook; a push of more refs is refused.
pub(crate) const MAX_REFS: usize = 512;
/// The most bytes of ref lines read.
pub(crate) const MAX_INPUT: u64 = 256 * 1024;

/// A branch the push would change, and why it may not.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub(crate) branch: String,
    pub(crate) denied: Denied,
}

/// The branches `input`'s ref lines push to, each once, in order: the
/// remote ref of each line under `refs/heads/`. Tags and other refs are no
/// branch. `None` when there are more than [`MAX_REFS`] lines.
pub(crate) fn branches(input: &str) -> Option<Vec<String>> {
    let mut branches: Vec<String> = Vec::new();
    for (count, line) in input.lines().enumerate() {
        if count >= MAX_REFS {
            return None;
        }
        let mut fields = line.split_whitespace();
        let (Some(_local), Some(_object), Some(remote)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if let Some(branch) = remote.strip_prefix("refs/heads/")
            && !branches.iter().any(|known| known == branch)
        {
            branches.push(branch.to_owned());
        }
    }
    Some(branches)
}

/// Reads the hook's `guard.json`, bounded.
pub(crate) fn read_settings(path: &Path) -> Result<Settings> {
    let failed = |source| Error::ReadSettings {
        path: path.to_owned(),
        source,
    };
    let mut text = Vec::new();
    fs::File::open(path)
        .map_err(failed)?
        .take(super::hook::MAX_SETTINGS)
        .read_to_end(&mut text)
        .map_err(failed)?;
    serde_json::from_slice(&text).map_err(|source| Error::Settings {
        path: path.to_owned(),
        source,
    })
}

/// Weighs each of `branches` for `settings`' run. `company` is the
/// company's current file, `None` when it could not be read; `home` is the
/// directory `~` in its rules stands for. Each refusal goes to `record`.
pub(crate) fn check(
    settings: &Settings,
    company: Option<Arc<Company>>,
    home: Option<PathBuf>,
    branches: &[String],
    mut record: impl FnMut(Subject, NewEntry),
) -> Vec<Refusal> {
    let subject = Subject::Run {
        repo: settings.repo,
        run: settings.run.clone(),
    };
    let member = settings.member.as_deref();
    let mut refusals = Vec::new();
    for branch in branches {
        let outcome = match &company {
            Some(company) => {
                let context = policy::Context {
                    branch: Some(branch.clone()),
                    company: company.clone(),
                    home: home.clone(),
                    repo_path: Some(settings.repo_path.clone()),
                    repo_remote: settings.repo_remote.clone(),
                    subject: Some(subject.clone()),
                    ..policy::Context::default()
                };
                policy::check_push_with(&context, member, &mut record).map(drop)
            }
            None => {
                let outcome = fallback(settings, branch);
                if let Err(denied) = &outcome {
                    record(subject.clone(), denial(settings, branch, denied));
                }
                outcome
            }
        };
        if let Err(denied) = outcome {
            refusals.push(Refusal {
                branch: branch.clone(),
                denied,
            });
        }
    }
    refusals
}

/// The decision from what was written beside the hook.
fn fallback(settings: &Settings, branch: &str) -> std::result::Result<(), Denied> {
    let protected = || {
        settings
            .protected
            .iter()
            .any(|glob| policy::glob_matches(glob, branch))
    };
    match settings.push_scope() {
        PushScope::Any => Ok(()),
        PushScope::None if settings.member.is_some() => Err(Denied::RoleLacks {
            member: settings.member.clone().unwrap_or_default(),
            permission: "push",
        }),
        PushScope::None | PushScope::Unprotected if protected() => Err(Denied::Protected {
            branch: branch.to_owned(),
        }),
        PushScope::None | PushScope::Unprotected => Ok(()),
    }
}

/// The `denied` entry a fallback refusal records, as the policy's would.
fn denial(settings: &Settings, branch: &str, denied: &Denied) -> NewEntry {
    let actor = settings.member.as_ref().map_or_else(
        || policy::Actor::User,
        |member| policy::Actor::Member(member.clone()),
    );
    let payload = serde_json::json!({
        "intent": policy::Intent::PushBranch.key(),
        "reason": denied.to_string(),
        "branch": branch,
        "via": "pre-push hook",
    });
    NewEntry::now(crate::ledger::TimelineKind::Denied, &actor.name(), payload)
}

/// The push scope of `member` in `company`, for the file written beside
/// the hook: a run with no member pushes as `unprotected`.
pub(crate) fn scope_of(company: &Company, member: Option<&str>) -> PushScope {
    let Some(member) = member else {
        return PushScope::Unprotected;
    };
    company
        .member(member)
        .and_then(|found| company.role(&found.role))
        .map_or(PushScope::None, |role| role.permissions.push)
}
