//! Reading `<config dir>/herdr/companies/<slug>.toml`: bounded reads, strict
//! parsing into [`Company`], and the checks in `validate`.
use super::{
    Error, Problem, Result,
    fields::{Fields, MAX_LONG_TEXT},
    model::*,
    permissions::{Action, PermissionLevel, PermissionTable},
    tuning::{AUTO, Setting},
    validate,
};
use crate::teleport::AgentKind;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, TableLike};

/// The largest company file read.
pub(crate) const MAX_FILE: u64 = 256 * 1024;
/// The most company files listed.
pub(crate) const MAX_COMPANIES: usize = 64;
const MAX_MEMBERS: usize = 256;
const MAX_ROLES: usize = 64;
const MAX_REPOS: usize = 128;
const MAX_HANDOFFS: usize = 64;
const MAX_ROUTINES: usize = 64;
const MAX_GLOBS: usize = 32;
pub(crate) const MAX_LABELS: usize = 16;

/// The directory holding company files, beside `config-gpui.toml`.
pub(crate) fn directory() -> Result<PathBuf> {
    crate::config::Config::path()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.join("companies")))
        .ok_or(Error::NoConfigDirectory)
}

/// The file of the company `slug` in `dir`.
pub(crate) fn file(dir: &Path, slug: &str) -> PathBuf {
    dir.join(format!("{slug}.toml"))
}

/// The file's text, refusing more than [`MAX_FILE`] bytes.
pub(crate) fn read_text(path: &Path) -> Result<String> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let file = fs::File::open(path).map_err(read)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::TooLarge {
            path: path.to_owned(),
            limit: MAX_FILE,
        });
    }
    String::from_utf8(bytes).map_err(|error| {
        read(io::Error::new(
            io::ErrorKind::InvalidData,
            error.utf8_error(),
        ))
    })
}

/// The company in the file at `path`, named by its stem.
pub(crate) fn load_file(path: &Path) -> Result<Company> {
    let slug = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    parse_text(&slug, &read_text(path)?, path)
}

/// Parses and checks `text` as the company `slug`; `path` names it in errors.
pub(crate) fn parse_text(slug: &str, text: &str, path: &Path) -> Result<Company> {
    let document: DocumentMut = text.parse().map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })?;
    parse_document(slug, &document).map_err(|problem| Error::Invalid {
        path: path.to_owned(),
        problem,
    })
}

pub(crate) fn parse_document(slug: &str, document: &DocumentMut) -> Result<Company, Problem> {
    validate::slug(slug)?;
    let mut top = Fields::new(document.as_table(), "");
    let mut company = Company {
        name: top.text("name")?.unwrap_or_else(|| slug.to_owned()),
        github_account: top.text("github_account")?,
        goal: top.text_up_to("goal", MAX_LONG_TEXT)?,
        permissions: match top.table("permissions")? {
            Some(table) => permissions(table, "permissions")?,
            None => PermissionTable::default(),
        },
        review_gate: top.flag("review_gate")?.unwrap_or(false),
        slug: slug.to_owned(),
        ..Company::default()
    };
    if let Some(table) = top.table("budgets")? {
        company.budgets = budgets(table)?;
    }
    if let Some(table) = top.table("assistant")? {
        company.assistant = super::assistant::parse(table)?;
    }
    if let Some(table) = top.table("autopilot")? {
        company.autopilot = autopilot(table)?;
    }
    if let Some(table) = top.table("gates")? {
        company.gates = super::gates::parse(table, "gates")?;
    }
    if let Some(table) = top.table("guard")? {
        company.guard = super::guard::parse(table, "guard")?;
    }
    if let Some(repos) = top.table("repos")? {
        if repos.len() > MAX_REPOS {
            return Err(Problem::TooMany {
                field: "repos",
                limit: MAX_REPOS,
            });
        }
        for (key, item) in repos.iter() {
            let prefix = format!("repos.{key:?}");
            let table = item.as_table_like().ok_or_else(|| Problem::Type {
                field: prefix.clone(),
                expected: "a table",
            })?;
            company.repos.push(repo(key, table, prefix)?);
        }
    }
    for (index, table) in top.tables("roles", MAX_ROLES)?.into_iter().enumerate() {
        company.roles.push(role(table, format!("roles[{index}]"))?);
    }
    for (index, table) in top.tables("agents", MAX_MEMBERS)?.into_iter().enumerate() {
        company
            .agents
            .push(member(table, format!("agents[{index}]"))?);
    }
    for (index, table) in top
        .tables("handoffs", MAX_HANDOFFS)?
        .into_iter()
        .enumerate()
    {
        let mut fields = Fields::new(table, format!("handoffs[{index}]"));
        let handoff = Handoff {
            from: fields.required("from")?,
            to: fields.required("to")?,
        };
        fields.finish()?;
        company.handoffs.push(handoff);
    }
    for (index, table) in top
        .tables("routines", MAX_ROUTINES)?
        .into_iter()
        .enumerate()
    {
        company
            .routines
            .push(routine(table, format!("routines[{index}]"))?);
    }
    top.finish()?;
    validate::company(&company)?;
    Ok(company)
}

fn permissions(table: &dyn TableLike, prefix: &str) -> Result<PermissionTable, Problem> {
    table
        .iter()
        .map(|(key, item)| {
            let action = Action::parse(key).ok_or_else(|| Problem::UnknownAction {
                permission: format!("{prefix}.{key}"),
            })?;
            let text = item.as_str().unwrap_or_default();
            let level = PermissionLevel::parse(text).ok_or_else(|| Problem::UnknownValue {
                field: format!("{prefix}.{key}"),
                value: text.to_owned(),
                expected: "auto, confirm, or deny",
            })?;
            Ok((action, level))
        })
        .collect()
}

fn budgets(table: &dyn TableLike) -> Result<Budgets, Problem> {
    let mut fields = Fields::new(table, "budgets");
    let budgets = Budgets {
        soft_usd: fields.amount("soft_usd")?,
        hard_usd: fields.amount("hard_usd")?,
        per_run_hard_usd: fields.amount("per_run_hard_usd")?,
        period: fields
            .choice("period", "day, week, or month", BudgetPeriod::parse)?
            .unwrap_or_default(),
    };
    fields.finish()?;
    Ok(budgets)
}

fn autopilot(table: &dyn TableLike) -> Result<AutopilotPolicy, Problem> {
    let mut fields = Fields::new(table, "autopilot");
    let defaults = AutopilotPolicy::default();
    let policy = AutopilotPolicy {
        max_concurrent: fields
            .count("max_concurrent", MAX_CONCURRENT)?
            .unwrap_or(defaults.max_concurrent),
        allow_merge: fields.flag("allow_merge")?.unwrap_or(defaults.allow_merge),
        merge_method: fields
            .choice(
                "merge_method",
                "merge, squash, or rebase",
                MergeMethod::parse,
            )?
            .unwrap_or(defaults.merge_method),
        ready_labels: fields
            .strings("ready_labels", MAX_LABELS)?
            .unwrap_or(defaults.ready_labels),
        snooze_minutes: fields
            .count("snooze_minutes", MAX_SNOOZE_MINUTES)?
            .unwrap_or(defaults.snooze_minutes),
    };
    fields.finish()?;
    Ok(policy)
}

fn repo(key: &str, table: &dyn TableLike, prefix: String) -> Result<RepoRule, Problem> {
    if key.trim().is_empty() {
        return Err(Problem::Empty { field: prefix });
    }
    let mut fields = Fields::new(table, prefix.clone());
    let rule = RepoRule {
        path_or_remote: key.trim().to_owned(),
        goal: fields.text_up_to("goal", MAX_LONG_TEXT)?,
        jira_project: jira_project(&mut fields)?,
        linear_team: linear_team(&mut fields)?,
        protected: fields
            .strings("protected", MAX_GLOBS)?
            .unwrap_or_default()
            .into_iter()
            .map(BranchGlob)
            .collect(),
        permissions: match fields.table("permissions")? {
            Some(table) => permissions(table, &format!("{prefix}.permissions"))?,
            None => PermissionTable::default(),
        },
        gates: match fields.table("gates")? {
            Some(table) => super::gates::parse(table, &format!("{prefix}.gates"))?,
            None => super::gates::GateTable::default(),
        },
        guard: match fields.table("guard")? {
            Some(table) => super::guard::parse(table, &format!("{prefix}.guard"))?,
            None => super::guard::GuardTable::default(),
        },
    };
    fields.finish()?;
    Ok(rule)
}

/// A Jira project key: a letter, then letters, digits or underscores, as
/// Jira shows it.
fn jira_project(fields: &mut Fields<'_>) -> Result<Option<String>, Problem> {
    let Some(text) = fields.text("jira_project")? else {
        return Ok(None);
    };
    let project = text.trim().to_ascii_uppercase();
    if (2..=32).contains(&project.len())
        && project.starts_with(|c: char| c.is_ascii_uppercase())
        && project
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        Ok(Some(project))
    } else {
        Err(Problem::UnknownValue {
            field: fields.field("jira_project"),
            value: text,
            expected: "a Jira project key such as ENG",
        })
    }
}

/// A Linear team key: a few letters or digits, as Linear shows it.
fn linear_team(fields: &mut Fields<'_>) -> Result<Option<String>, Problem> {
    let Some(text) = fields.text("linear_team")? else {
        return Ok(None);
    };
    let team = text.trim().to_ascii_uppercase();
    if (1..=16).contains(&team.len()) && team.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(Some(team))
    } else {
        Err(Problem::UnknownValue {
            field: fields.field("linear_team"),
            value: text,
            expected: "a Linear team key such as ENG",
        })
    }
}

fn role(table: &dyn TableLike, prefix: String) -> Result<Role, Problem> {
    let mut fields = Fields::new(table, prefix);
    let id = fields.required("id")?;
    let role = Role {
        name: fields.text("name")?.unwrap_or_else(|| id.clone()),
        permissions: Permissions {
            dispatch: fields.flag("dispatch")?.unwrap_or(false),
            review: fields.flag("review")?.unwrap_or(false),
            push: fields
                .choice("push", "none, unprotected, or any", PushScope::parse)?
                .unwrap_or_default(),
            merge: fields.flag("merge")?.unwrap_or(false),
            spend_cap_usd: fields.amount("spend_cap_usd")?,
        },
        id,
    };
    fields.finish()?;
    Ok(role)
}

fn member(table: &dyn TableLike, prefix: String) -> Result<Member, Problem> {
    let mut fields = Fields::new(table, prefix);
    let id = fields.required("id")?;
    let persona = match fields.text("persona")? {
        None => None,
        Some(persona) => Some(
            crate::personas::find(&persona)
                .map(|found| found.id)
                .ok_or_else(|| Problem::UnknownPersona {
                    member: id.clone(),
                    persona,
                })?,
        ),
    };
    let mut ai = Setting::Unset;
    let kind = match fields.text("kind")? {
        None => None,
        Some(kind) if kind == AUTO => {
            ai = Setting::Auto;
            None
        }
        Some(kind) => Some(
            AgentKind::parse(&kind).ok_or_else(|| Problem::UnknownAgent {
                member: id.clone(),
                kind,
            })?,
        ),
    };
    let mut model_setting = Setting::Unset;
    let model = match fields.text("model")? {
        Some(model) if model == AUTO => {
            model_setting = Setting::Auto;
            None
        }
        other => other,
    };
    let tuning = super::tuning::parse(&mut fields, &id, ai, model_setting)?;
    let member = Member {
        name: fields.text("name")?.unwrap_or_else(|| id.clone()),
        role: fields.required("role")?,
        reports_to: fields.text("reports_to")?,
        model,
        host: fields.text("host")?,
        persona,
        kind,
        tuning,
        id,
    };
    fields.finish()?;
    Ok(member)
}

fn routine(table: &dyn TableLike, prefix: String) -> Result<Routine, Problem> {
    let mut fields = Fields::new(table, prefix);
    let name = fields.required("name")?;
    let cron = fields.required("cron")?;
    let cron = crate::routines::Schedule::parse(&cron).map_err(|source| Problem::InvalidCron {
        routine: name.clone(),
        source,
    })?;
    let unknown = |field: &'static str, value: String| Problem::UnknownRoutineChoice {
        routine: name.clone(),
        field,
        value,
    };
    let persona = match fields.text("persona")? {
        None => None,
        Some(persona) => Some(
            crate::personas::find(&persona)
                .map(|found| found.id)
                .ok_or_else(|| unknown("persona", persona))?,
        ),
    };
    let kind = match fields.text("kind")? {
        None => None,
        Some(kind) => Some(AgentKind::parse(&kind).ok_or_else(|| unknown("agent", kind))?),
    };
    let routine = Routine {
        action: fields
            .choice("action", "dispatch or digest", RoutineAction::parse)?
            .unwrap_or_default(),
        cron,
        enabled: fields.flag("enabled")?.unwrap_or(false),
        catch_up: fields
            .choice("catch_up", "skip or once", CatchUp::parse)?
            .unwrap_or_default(),
        template: DispatchTemplate {
            prompt: fields
                .text_up_to("prompt", MAX_LONG_TEXT)?
                .unwrap_or_default(),
            issue: fields.text("issue")?,
            member: fields.text("member")?,
            model: fields.text("model")?,
            host: fields.text("host")?,
            repo: fields.text("repo")?,
            persona,
            kind,
        },
        name,
    };
    fields.finish()?;
    Ok(routine)
}

/// Every company in `dir`, by slug, and why any file there was skipped.
/// A missing directory is no companies.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub(crate) companies: Vec<Company>,
    pub(crate) skipped: Vec<Error>,
}

pub(crate) fn load_all(dir: &Path) -> Listing {
    let mut listing = Listing::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return listing;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml") && path.is_file())
        .collect();
    paths.sort();
    paths.truncate(MAX_COMPANIES);
    for path in paths {
        match load_file(&path) {
            Ok(company) => listing.companies.push(company),
            Err(error) => listing.skipped.push(error),
        }
    }
    listing
}
