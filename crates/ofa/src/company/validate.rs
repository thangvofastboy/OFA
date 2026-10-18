//! The checks a company passes before the app uses it: safe identifiers,
//! unique ids, roles and managers that exist, and an organization chart
//! without reporting cycles.
use super::{Problem, model::*};
use std::collections::HashSet;

/// The longest slug or id.
pub(crate) const MAX_ID: usize = 64;

/// Whether `id` is safe as a file stem and on a command line: lowercase
/// ASCII letters and digits, with inner dashes or underscores.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !id.ends_with(['-', '_'])
}

fn id(value: &str) -> Result<(), Problem> {
    if valid_id(value) {
        Ok(())
    } else {
        Err(Problem::InvalidId {
            id: value.to_owned(),
        })
    }
}

/// A company file's stem: a valid id other than the implicit company's.
pub(crate) fn slug(value: &str) -> Result<(), Problem> {
    id(value)?;
    if value == DEFAULT_SLUG {
        return Err(Problem::InvalidId {
            id: value.to_owned(),
        });
    }
    Ok(())
}

/// A slug for a new company named `name`: its letters and digits,
/// lowercased, with dashes between words.
pub(crate) fn slug_for(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= MAX_ID {
            break;
        }
    }
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() || slug == DEFAULT_SLUG {
        format!("company-{slug}").trim_end_matches('-').to_owned()
    } else {
        slug
    }
}

pub(crate) fn company(company: &Company) -> Result<(), Problem> {
    let mut repos = HashSet::new();
    for rule in &company.repos {
        if !repos.insert(rule.path_or_remote.as_str()) {
            return Err(Problem::DuplicateRepo {
                repo: rule.path_or_remote.clone(),
            });
        }
    }
    let mut roles = HashSet::new();
    for role in &company.roles {
        id(&role.id)?;
        if !roles.insert(role.id.as_str()) {
            return Err(Problem::DuplicateRole {
                role: role.id.clone(),
            });
        }
    }
    let mut members = HashSet::new();
    for member in &company.agents {
        id(&member.id)?;
        if !members.insert(member.id.as_str()) {
            return Err(Problem::DuplicateMember {
                member: member.id.clone(),
            });
        }
    }
    for member in &company.agents {
        if !roles.contains(member.role.as_str()) {
            return Err(Problem::UnknownRole {
                member: member.id.clone(),
                role: member.role.clone(),
            });
        }
        if let Some(manager) = &member.reports_to
            && !members.contains(manager.as_str())
        {
            return Err(Problem::UnknownManager {
                member: member.id.clone(),
                manager: manager.clone(),
            });
        }
        if let Some(model) = &member.model
            && !crate::orchestrator::valid_model(model)
        {
            return Err(Problem::InvalidModel {
                member: member.id.clone(),
                model: model.clone(),
            });
        }
    }
    let mut edges = HashSet::new();
    for handoff in &company.handoffs {
        let bad = |reason: &'static str| Problem::BadHandoff {
            from: handoff.from.clone(),
            to: handoff.to.clone(),
            reason,
        };
        if !members.contains(handoff.from.as_str()) || !members.contains(handoff.to.as_str()) {
            return Err(bad("both must be members"));
        }
        if handoff.from == handoff.to {
            return Err(bad("a member cannot hand off to itself"));
        }
        if !edges.insert((handoff.from.as_str(), handoff.to.as_str())) {
            return Err(bad("it is listed twice"));
        }
    }
    let mut routines = HashSet::new();
    for routine in &company.routines {
        if !routines.insert(routine.name.as_str()) {
            return Err(Problem::DuplicateRoutine {
                routine: routine.name.clone(),
            });
        }
        let template = &routine.template;
        let unknown = |field: &'static str, value: &str| Problem::UnknownRoutineChoice {
            routine: routine.name.clone(),
            field,
            value: value.to_owned(),
        };
        if let Some(member) = &template.member
            && !members.contains(member.as_str())
        {
            return Err(unknown("member", member));
        }
        if let Some(model) = &template.model
            && !crate::orchestrator::valid_model(model)
        {
            return Err(unknown("model", model));
        }
    }
    if let Some(member) = super::org::cycle(company) {
        return Err(Problem::ReportingCycle {
            member: member.to_owned(),
        });
    }
    if let (Some(soft), Some(hard)) = (company.budgets.soft_usd, company.budgets.hard_usd)
        && soft > hard
    {
        return Err(Problem::SoftAboveHard);
    }
    Ok(())
}
