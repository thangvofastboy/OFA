//! `company` and `org`, answered by this process from the company files and
//! the saved choice. `company use` writes the choice; a running app polls
//! it and follows.
use super::Output;
use crate::{
    cli::control::{CompanyCommand, OrgCommand},
    company::{self, Action, Company, DEFAULT_SLUG},
    control::{ErrorCode, client::printable},
};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Where the company files and the saved choice are.
pub(super) struct Places {
    pub(super) dir: PathBuf,
    pub(super) state: Option<PathBuf>,
}

impl Places {
    pub(super) fn find() -> crate::Result<Self> {
        Ok(Self {
            dir: company::directory()?,
            state: company::state_path(),
        })
    }

    fn choice(&self) -> Option<String> {
        self.state.as_deref().and_then(company::read_choice)
    }

    /// The company `slug`, the implicit one for `default`, or the chosen
    /// one without a slug (implicit when the choice is gone).
    pub(super) fn company(&self, slug: Option<&str>) -> crate::Result<Company> {
        let (slug, chosen) = match slug {
            Some(slug) => (slug.to_owned(), false),
            None => match self.choice() {
                Some(slug) => (slug, true),
                None => return Ok(Company::implicit()),
            },
        };
        if slug == DEFAULT_SLUG {
            return Ok(Company::implicit());
        }
        if !company::valid_id(&slug) {
            return Err(not_found(&slug));
        }
        let path = company::file(&self.dir, &slug);
        if !path.is_file() {
            return if chosen {
                Ok(Company::implicit())
            } else {
                Err(not_found(&slug))
            };
        }
        Ok(company::load_file(&path)?)
    }
}

fn not_found(slug: &str) -> crate::Error {
    crate::Error::ControlRejected {
        code: ErrorCode::NotFound,
        message: format!(
            "No company {}; `ofa company list` names them",
            printable(slug, 64)
        ),
    }
}

pub(in crate::control::client) fn company(command: &CompanyCommand) -> crate::Result<Output> {
    company_at(command, &Places::find()?)
}

pub(in crate::control::client) fn org(command: &OrgCommand) -> crate::Result<Output> {
    org_at(command, &Places::find()?)
}

pub(super) fn company_at(command: &CompanyCommand, places: &Places) -> crate::Result<Output> {
    match command {
        CompanyCommand::List => list(places),
        CompanyCommand::Show(slug) => {
            let company = places.company(slug.as_deref())?;
            Output::data(describe(&company), &shown(&company))
        }
        CompanyCommand::Use(slug) => choose(places, slug),
        CompanyCommand::Templates => {
            let text = company::TEMPLATES
                .iter()
                .map(|template| format!("{:<12}{}", template.id, template.summary))
                .collect::<Vec<_>>()
                .join("\n");
            let data: Vec<_> = company::TEMPLATES
                .iter()
                .map(|template| json!({ "id": template.id, "summary": template.summary }))
                .collect();
            Output::data(text, &data)
        }
        CompanyCommand::Generate { description, name } => {
            generate(places, description, name.as_deref())
        }
        CompanyCommand::Init { template, name } => init(places, template, name.as_deref()),
    }
}

/// Writes a new company file from a template, never over an existing one.
fn init(places: &Places, template: &str, name: Option<&str>) -> crate::Result<Output> {
    let template = company::Template::parse(template)?;
    let name = name
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} team", template.id));
    let (slug, path) = company::create_from(&places.dir, &name, &template.text(&name))?;
    Output::data(
        format!(
            "Created company {slug} from the {} template at {}.\nEdit it, then `ofa company use {slug}`.",
            template.id,
            path.display()
        ),
        &json!({ "slug": slug, "template": template.id, "path": path }),
    )
}

/// Asks Claude Code for a company and writes it, never over an existing
/// one. Typing the command is the user's request to send the description.
fn generate(places: &Places, description: &str, name: Option<&str>) -> crate::Result<Output> {
    let (name, text) = company::generate(description, name, crate::orchestrator::linear::ask)?;
    let (slug, path) = company::create_from(&places.dir, &name, &text)?;
    Output::data(
        format!(
            "Created company {slug} at {}.\nReview it, then `ofa company use {slug}`.",
            path.display()
        ),
        &json!({ "slug": slug, "path": path }),
    )
}

fn list(places: &Places) -> crate::Result<Output> {
    let listing = company::load_all(&places.dir);
    let choice = places.choice();
    let active = choice
        .as_deref()
        .filter(|slug| {
            listing
                .companies
                .iter()
                .any(|company| company.slug == *slug)
        })
        .unwrap_or(DEFAULT_SLUG);
    let implicit = Company::implicit();
    let rows: Vec<Value> = std::iter::once(&implicit)
        .chain(&listing.companies)
        .map(|company| {
            json!({
                "slug": company.slug,
                "name": company.display_name(),
                "active": company.slug == active,
                "members": company.agents.len(),
                "repos": company.repos.len(),
            })
        })
        .collect();
    let skipped: Vec<String> = listing
        .skipped
        .iter()
        .map(|error| company::describe(error))
        .collect();
    let mut lines: Vec<String> = std::iter::once(&implicit)
        .chain(&listing.companies)
        .map(|company| {
            format!(
                "{} {:<24}{:<28}{} member(s), {} repo(s)",
                if company.slug == active { '*' } else { ' ' },
                company.slug,
                company.display_name(),
                company.agents.len(),
                company.repos.len(),
            )
        })
        .collect();
    lines.extend(skipped.iter().map(|problem| format!("! {problem}")));
    Output::data(
        lines.join("\n"),
        &json!({
            "active": active,
            "companies": rows,
            "directory": places.dir,
            "skipped": skipped,
        }),
    )
}

fn choose(places: &Places, slug: &str) -> crate::Result<Output> {
    let company = places.company(Some(slug))?;
    let state = places
        .state
        .as_deref()
        .ok_or(crate::Error::MissingStateRoot)?;
    company::write_choice(state, Some(&company.slug))?;
    Output::data(
        format!(
            "Agents now work for {} ({}).",
            company.display_name(),
            company.slug
        ),
        &json!({ "active": company.slug }),
    )
}

/// A company as `--json` prints it.
fn shown(company: &Company) -> Value {
    let levels = |repo: Option<&company::RepoRule>| -> serde_json::Map<String, Value> {
        Action::ALL
            .iter()
            .map(|action| {
                (
                    action.key().to_owned(),
                    company::level(company, repo, *action).key().into(),
                )
            })
            .collect()
    };
    json!({
        "slug": company.slug,
        "name": company.display_name(),
        "implicit": company.implicit,
        "github_account": company.github_account,
        "goal": company.goal,
        "review_gate": company.review_gate,
        "permissions": levels(None),
        "repos": company.repos.iter().map(|rule| json!({
            "path_or_remote": rule.path_or_remote,
            "goal": rule.goal,
            "protected": rule.protected.iter().map(|glob| glob.0.as_str()).collect::<Vec<_>>(),
            "permissions": levels(Some(rule)),
        })).collect::<Vec<_>>(),
        "roles": company.roles.iter().map(|role| json!({
            "id": role.id,
            "name": role.name,
            "dispatch": role.permissions.dispatch,
            "review": role.permissions.review,
            "push": role.permissions.push.key(),
            "merge": role.permissions.merge,
            "spend_cap_usd": role.permissions.spend_cap_usd,
        })).collect::<Vec<_>>(),
        "agents": company.agents.iter().map(member).collect::<Vec<_>>(),
        "budgets": {
            "soft_usd": company.budgets.soft_usd,
            "hard_usd": company.budgets.hard_usd,
            "per_run_hard_usd": company.budgets.per_run_hard_usd,
            "period": company.budgets.period.key(),
        },
        "routines": company.routines.len(),
    })
}

fn member(member: &company::Member) -> Value {
    json!({
        "id": member.id,
        "name": member.name,
        "role": member.role,
        "reports_to": member.reports_to,
        "persona": member.persona,
        "kind": member.kind.map(|kind| kind.name()),
        "model": member.model,
        "host": member.host,
        "tuning": tuning(&member.tuning),
    })
}

/// A member's tuning as JSON: each setting is `null` when unset, `"auto"`
/// when picked for the work, else its value.
fn tuning(tuning: &company::Tuning) -> Value {
    fn setting<T>(setting: &company::Setting<T>, show: impl Fn(&T) -> Value) -> Value {
        match setting {
            company::Setting::Unset => Value::Null,
            company::Setting::Auto => json!("auto"),
            company::Setting::Fixed(value) => show(value),
        }
    }
    json!({
        "mode": tuning.mode.key(),
        "ai": setting(&tuning.ai, |kind| json!(kind.name())),
        "model": setting(&tuning.model, |model| json!(model)),
        "effort": setting(&tuning.effort, |effort| json!(effort.key())),
        "skills": setting(&tuning.skills, |skills| json!(skills)),
        "profile": setting(&tuning.profile, |profile| json!(profile)),
    })
}

fn describe(company: &Company) -> String {
    let mut lines = vec![format!("{} ({})", company.display_name(), company.slug)];
    if let Some(goal) = &company.goal {
        lines.push(format!("Goal: {goal}"));
    }
    if let Some(account) = &company.github_account {
        lines.push(format!("GitHub account: {account}"));
    }
    if company.review_gate {
        lines.push("Merging needs an approved review".to_owned());
    }
    for rule in &company.repos {
        let protected: Vec<&str> = rule.protected.iter().map(|glob| glob.0.as_str()).collect();
        lines.push(format!(
            "Repository {}{}{}",
            rule.path_or_remote,
            if protected.is_empty() {
                String::new()
            } else {
                format!(", protected {}", protected.join(", "))
            },
            rule.goal
                .as_ref()
                .map_or_else(String::new, |goal| format!(", goal: {goal}")),
        ));
    }
    for role in &company.roles {
        let p = &role.permissions;
        lines.push(format!(
            "Role {} ({}): dispatch {}, review {}, push {}, merge {}",
            role.id,
            role.name,
            yes(p.dispatch),
            yes(p.review),
            p.push.key(),
            yes(p.merge),
        ));
    }
    lines.push(format!("Members: {}", company.agents.len()));
    let budgets = &company.budgets;
    let amount =
        |value: Option<f64>| value.map_or_else(|| "none".to_owned(), |v| format!("${v:.2}"));
    lines.push(format!(
        "Budget per {}: soft {}, hard {}, per run {}",
        budgets.period.key(),
        amount(budgets.soft_usd),
        amount(budgets.hard_usd),
        amount(budgets.per_run_hard_usd),
    ));
    lines.push("Permissions:".to_owned());
    for action in Action::ALL {
        lines.push(format!(
            "  {:<24}{}",
            action.key(),
            company::level(company, None, *action).key()
        ));
    }
    lines.join("\n")
}

fn yes(on: bool) -> &'static str {
    if on { "yes" } else { "no" }
}

pub(super) fn org_at(command: &OrgCommand, places: &Places) -> crate::Result<Output> {
    let OrgCommand::List(slug) = command;
    let company = places.company(slug.as_deref())?;
    let rows: Vec<Value> = company::rows(&company)
        .into_iter()
        .map(|(depth, entry)| {
            let mut row = member(entry);
            row["depth"] = depth.into();
            row["role_name"] = company
                .role(&entry.role)
                .map(|role| role.name.as_str())
                .into();
            row
        })
        .collect();
    let text = company::rows(&company)
        .into_iter()
        .map(|(depth, entry)| {
            let role = company
                .role(&entry.role)
                .map_or(entry.role.as_str(), |role| role.name.as_str());
            let extras: Vec<&str> = [
                entry.persona,
                entry.kind.map(|kind| kind.name()),
                entry.model.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect();
            format!(
                "{}{} ({}) [{role}]{}",
                "  ".repeat(depth),
                entry.name,
                entry.id,
                if extras.is_empty() {
                    String::new()
                } else {
                    format!(" {}", extras.join(", "))
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let data = json!({ "company": company.slug, "members": rows });
    let output = Output::data(text, &data)?;
    Ok(if company.agents.is_empty() {
        output.nothing()
    } else {
        output
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
