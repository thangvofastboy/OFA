//! Changing a company file in place with `toml_edit`, so the user's comments
//! and layout survive. An edit is checked as loading checks the file before
//! it is written: a change that would not load never reaches the disk.
use super::{
    Error, Result, load,
    model::{BudgetPeriod, Company, PushScope},
    permissions::{Action, PermissionLevel},
    validate,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, TableLike, value};

mod autopilot;
mod gates;
mod guard;

pub(crate) use autopilot::AutopilotField;
pub(crate) use gates::GateField;

/// One change to a company file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Edit {
    AddMember {
        id: String,
        name: String,
        role: String,
    },
    /// An edge: when `from` finishes a run, `to` is proposed to review it.
    AddHandoff {
        from: String,
        to: String,
    },
    AddRepo(String),
    AddRole {
        id: String,
        name: String,
    },
    /// Whether the `[assistant]` helper model may be asked.
    AssistantEnabled(bool),
    /// The `[assistant]` model; `None` removes it so the default applies.
    AssistantModel(Option<String>),
    /// An `[autopilot]` setting; `None` removes it so its default applies.
    Autopilot {
        field: AutopilotField,
        value: Option<String>,
    },
    /// A routine, disabled until switched on.
    AddRoutine {
        name: String,
        cron: String,
    },
    Budget {
        field: BudgetField,
        amount: Option<f64>,
    },
    BudgetPeriod(BudgetPeriod),
    /// A gate setting of the company, or of `repo`'s rule; `None` removes it.
    Gate {
        repo: Option<String>,
        field: GateField,
        value: Option<String>,
    },
    GithubAccount(Option<String>),
    Goal(Option<String>),
    /// The managed pre-push hook of the company, or of `repo`'s rule;
    /// `None` removes the setting so it falls through.
    PrePush {
        repo: Option<String>,
        on: Option<bool>,
    },
    Member {
        id: String,
        field: MemberField,
        value: Option<String>,
    },
    Name(String),
    /// A level in the company's table, or a repository's with `repo`;
    /// `None` removes it so the action falls through.
    Permission {
        repo: Option<String>,
        action: Action,
        level: Option<PermissionLevel>,
    },
    /// Removes a member; whoever reported to it reports to its manager.
    RemoveHandoff {
        from: String,
        to: String,
    },
    RemoveMember(String),
    RemoveRepo(String),
    RemoveRole(String),
    RemoveRoutine(String),
    RepoGoal {
        repo: String,
        goal: Option<String>,
    },
    /// The Linear team key a repository's issues are listed from, or none.
    RepoLinear {
        repo: String,
        team: Option<String>,
    },
    RepoProtected {
        repo: String,
        globs: Vec<String>,
    },
    /// `review_gate`: a run's work needs an approved review before a merge.
    ReviewGate(bool),
    RoleFlag {
        id: String,
        flag: RoleFlag,
        value: bool,
    },
    RoleName {
        id: String,
        name: String,
    },
    RolePush {
        id: String,
        scope: PushScope,
    },
    RoleSpendCap {
        id: String,
        cap: Option<f64>,
    },
    /// A routine's setting, by the routine's name; `None` removes it.
    Routine {
        name: String,
        field: RoutineField,
        value: Option<String>,
    },
    RoutineEnabled {
        name: String,
        enabled: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BudgetField {
    Hard,
    PerRun,
    Soft,
}

impl BudgetField {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Hard => "hard_usd",
            Self::PerRun => "per_run_hard_usd",
            Self::Soft => "soft_usd",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoleFlag {
    Dispatch,
    Merge,
    Review,
}

impl RoleFlag {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Dispatch => "dispatch",
            Self::Merge => "merge",
            Self::Review => "review",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberField {
    Effort,
    Host,
    Kind,
    Mode,
    Model,
    Name,
    Persona,
    Profile,
    ReportsTo,
    Role,
    /// `auto`, or a comma-separated list of skill names.
    Skills,
}

impl MemberField {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Effort => "effort",
            Self::Host => "host",
            Self::Kind => "kind",
            Self::Mode => "mode",
            Self::Model => "model",
            Self::Name => "name",
            Self::Persona => "persona",
            Self::Profile => "profile",
            Self::ReportsTo => "reports_to",
            Self::Role => "role",
            Self::Skills => "skills",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoutineField {
    CatchUp,
    Cron,
    Host,
    Issue,
    Kind,
    Member,
    Model,
    Name,
    Persona,
    Prompt,
    Repo,
}

impl RoutineField {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::CatchUp => "catch_up",
            Self::Cron => "cron",
            Self::Host => "host",
            Self::Issue => "issue",
            Self::Kind => "kind",
            Self::Member => "member",
            Self::Model => "model",
            Self::Name => "name",
            Self::Persona => "persona",
            Self::Prompt => "prompt",
            Self::Repo => "repo",
        }
    }
}

/// Why an edit does not fit the document: a key it must change holds
/// something other than a table, or the entry it names is missing.
#[derive(Debug)]
pub(crate) struct Misfit;

/// Applies `edit` to `document` without checking the result.
pub(crate) fn apply(document: &mut DocumentMut, edit: &Edit) -> Result<(), Misfit> {
    let root = document.as_table_mut();
    match edit {
        Edit::Name(name) => root["name"] = value(name.trim()),
        Edit::Goal(goal) => set_text(root, "goal", goal.as_deref()),
        Edit::GithubAccount(account) => set_text(root, "github_account", account.as_deref()),
        Edit::Permission {
            repo,
            action,
            level,
        } => {
            let owner = match repo {
                Some(repo) => repo_table(root, repo)?,
                None => root as &mut dyn TableLike,
            };
            let table = child_table(owner, "permissions")?;
            match level {
                Some(level) => {
                    table.insert(action.key(), value(level.key()));
                }
                None => {
                    table.remove(action.key());
                }
            }
        }
        Edit::AddRepo(repo) => {
            let repos = child_table(root, "repos")?;
            if repos.get(repo.trim()).is_none() {
                repos.insert(repo.trim(), Item::Table(Table::new()));
            }
        }
        Edit::RemoveRepo(repo) => {
            child_table(root, "repos")?.remove(repo).ok_or(Misfit)?;
        }
        Edit::RepoGoal { repo, goal } => set_text(repo_table(root, repo)?, "goal", goal.as_deref()),
        Edit::ReviewGate(on) => set_flag(root, "review_gate", *on),
        Edit::AssistantEnabled(on) => set_flag(child_table(root, "assistant")?, "enabled", *on),
        Edit::AssistantModel(model) => {
            set_text(child_table(root, "assistant")?, "model", model.as_deref())
        }
        Edit::RepoProtected { repo, globs } => {
            let table = repo_table(root, repo)?;
            let globs: toml_edit::Array = globs
                .iter()
                .map(|glob| glob.trim())
                .filter(|glob| !glob.is_empty())
                .collect();
            if globs.is_empty() {
                table.remove("protected");
            } else {
                table.insert("protected", value(globs));
            }
        }
        Edit::AddRole { id, name } => {
            let mut table = Table::new();
            table.insert("id", value(id.as_str()));
            table.insert("name", value(name.trim()));
            array(root, "roles")?.push(table);
        }
        Edit::RemoveRole(id) => remove_entry(array(root, "roles")?, id)?,
        Edit::RoleName { id, name } => {
            entry(array(root, "roles")?, id)?["name"] = value(name.trim())
        }
        Edit::RoleFlag {
            id,
            flag,
            value: on,
        } => {
            entry(array(root, "roles")?, id)?[flag.key()] = value(*on);
        }
        Edit::RolePush { id, scope } => {
            entry(array(root, "roles")?, id)?["push"] = value(scope.key());
        }
        Edit::RoleSpendCap { id, cap } => {
            set_amount(entry(array(root, "roles")?, id)?, "spend_cap_usd", *cap)
        }
        Edit::AddMember { id, name, role } => {
            let mut table = Table::new();
            table.insert("id", value(id.as_str()));
            table.insert("name", value(name.trim()));
            table.insert("role", value(role.as_str()));
            array(root, "agents")?.push(table);
        }
        Edit::AddHandoff { from, to } => {
            let mut table = Table::new();
            table.insert("from", value(from.trim()));
            table.insert("to", value(to.trim()));
            array(root, "handoffs")?.push(table);
        }
        Edit::RemoveHandoff { from, to } => {
            let edges = array(root, "handoffs")?;
            let index = edges
                .iter()
                .position(|edge| {
                    edge.get("from").and_then(Item::as_str) == Some(from.as_str())
                        && edge.get("to").and_then(Item::as_str) == Some(to.as_str())
                })
                .ok_or(Misfit)?;
            edges.remove(index);
        }
        Edit::RepoLinear { repo, team } => {
            set_text(repo_table(root, repo)?, "linear_team", team.as_deref());
        }
        Edit::RemoveMember(id) => {
            let mut none = ArrayOfTables::new();
            let edges = root
                .get_mut("handoffs")
                .and_then(Item::as_array_of_tables_mut)
                .unwrap_or(&mut none);
            let mut at = 0;
            while at < edges.len() {
                let touches = edges.get(at).is_some_and(|edge| {
                    ["from", "to"]
                        .iter()
                        .any(|key| edge.get(key).and_then(Item::as_str) == Some(id.as_str()))
                });
                if touches {
                    edges.remove(at);
                } else {
                    at += 1;
                }
            }
            let members = array(root, "agents")?;
            let manager = entry(members, id)?
                .get("reports_to")
                .and_then(Item::as_str)
                .map(str::to_owned);
            for member in members.iter_mut() {
                if member.get("reports_to").and_then(Item::as_str) == Some(id.as_str()) {
                    set_text(member, "reports_to", manager.as_deref());
                }
            }
            remove_entry(members, id)?;
        }
        Edit::Member {
            id,
            field: MemberField::Skills,
            value,
        } => {
            let member = entry(array(root, "agents")?, id)?;
            let text = value
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty());
            match text {
                // `auto` is a word; anything else is the list of names.
                Some(text) if text != super::tuning::AUTO => {
                    let names: toml_edit::Array = text
                        .split(',')
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .collect();
                    member.insert("skills", toml_edit::value(names));
                }
                other => set_text(member, "skills", other),
            }
        }
        Edit::Member { id, field, value } => {
            set_text(
                entry(array(root, "agents")?, id)?,
                field.key(),
                value.as_deref(),
            );
        }
        Edit::AddRoutine { name, cron } => {
            let mut table = Table::new();
            table.insert("name", value(name.trim()));
            table.insert("cron", value(cron.trim()));
            table.insert("enabled", value(false));
            array(root, "routines")?.push(table);
        }
        Edit::RemoveRoutine(name) => {
            let routines = array(root, "routines")?;
            let index = position_by(routines, "name", name).ok_or(Misfit)?;
            routines.remove(index);
        }
        Edit::Routine { name, field, value } => {
            set_text(routine(root, name)?, field.key(), value.as_deref());
        }
        Edit::RoutineEnabled { name, enabled } => {
            routine(root, name)?["enabled"] = value(*enabled);
        }
        Edit::Budget { field, amount } => {
            set_amount(child_table(root, "budgets")?, field.key(), *amount)
        }
        Edit::BudgetPeriod(period) => {
            child_table(root, "budgets")?.insert("period", value(period.key()));
        }
        Edit::Gate { repo, field, value } => {
            gates::apply(root, repo.as_deref(), *field, value.as_deref())?;
        }
        Edit::Autopilot { field, value } => {
            autopilot::apply(root, *field, value.as_deref())?;
        }
        Edit::PrePush { repo, on } => guard::apply(root, repo.as_deref(), *on)?,
    }
    Ok(())
}

/// `key = true`, or no key at all for false, which is every flag's default.
fn set_flag(table: &mut dyn TableLike, key: &str, on: bool) {
    match on {
        true => {
            table.insert(key, value(true));
        }
        false => {
            table.remove(key);
        }
    }
}

fn set_text(table: &mut dyn TableLike, key: &str, text: Option<&str>) {
    match text.map(str::trim).filter(|text| !text.is_empty()) {
        Some(text) => {
            table.insert(key, value(text));
        }
        None => {
            table.remove(key);
        }
    }
}

fn set_amount(table: &mut dyn TableLike, key: &str, amount: Option<f64>) {
    match amount {
        Some(amount) => {
            table.insert(key, value(amount));
        }
        None => {
            table.remove(key);
        }
    }
}

/// `key` under `owner` as a table, created when absent.
fn child_table<'a>(
    owner: &'a mut dyn TableLike,
    key: &str,
) -> Result<&'a mut dyn TableLike, Misfit> {
    if owner.get(key).is_none() {
        let mut table = Table::new();
        table.set_implicit(key == "repos");
        owner.insert(key, Item::Table(table));
    }
    owner
        .get_mut(key)
        .and_then(Item::as_table_like_mut)
        .ok_or(Misfit)
}

fn repo_table<'a>(root: &'a mut Table, repo: &str) -> Result<&'a mut dyn TableLike, Misfit> {
    child_table(root, "repos")?
        .get_mut(repo)
        .and_then(Item::as_table_like_mut)
        .ok_or(Misfit)
}

fn array<'a>(root: &'a mut Table, key: &str) -> Result<&'a mut ArrayOfTables, Misfit> {
    root.entry(key)
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or(Misfit)
}

fn position(array: &ArrayOfTables, id: &str) -> Option<usize> {
    position_by(array, "id", id)
}

/// The first table whose `key` holds `wanted`.
fn position_by(array: &ArrayOfTables, key: &str, wanted: &str) -> Option<usize> {
    array
        .iter()
        .position(|table| table.get(key).and_then(Item::as_str) == Some(wanted))
}

/// The routine named `name`.
fn routine<'a>(root: &'a mut Table, name: &str) -> Result<&'a mut Table, Misfit> {
    let routines = array(root, "routines")?;
    let index = position_by(routines, "name", name).ok_or(Misfit)?;
    routines.get_mut(index).ok_or(Misfit)
}

fn entry<'a>(array: &'a mut ArrayOfTables, id: &str) -> Result<&'a mut Table, Misfit> {
    let index = position(array, id).ok_or(Misfit)?;
    array.get_mut(index).ok_or(Misfit)
}

fn remove_entry(array: &mut ArrayOfTables, id: &str) -> Result<(), Misfit> {
    let index = position(array, id).ok_or(Misfit)?;
    array.remove(index);
    Ok(())
}

/// The company file's text with `edit` applied, checked as loading checks
/// it, and the company it now describes.
pub(crate) fn edit_text(
    slug: &str,
    text: &str,
    edit: &Edit,
    path: &Path,
) -> Result<(String, Company)> {
    let mut document: DocumentMut = text.parse().map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })?;
    apply(&mut document, edit).map_err(|Misfit| Error::Shape {
        path: path.to_owned(),
    })?;
    let company = load::parse_document(slug, &document).map_err(|problem| Error::Invalid {
        path: path.to_owned(),
        problem,
    })?;
    Ok((document.to_string(), company))
}

/// Applies `edit` to the company file at `path`. Blocking: run it off the
/// UI thread.
pub(crate) fn edit_file(path: &Path, edit: &Edit) -> Result<Company> {
    let slug = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    let (text, company) = edit_text(&slug, &load::read_text(path)?, edit, path)?;
    write_atomically(path, &text)?;
    Ok(company)
}

fn write_atomically(path: &Path, text: &str) -> Result<()> {
    let failed = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    let parent = path.parent().ok_or(Error::NoConfigDirectory)?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(failed)?;
    file.write_all(text.as_bytes()).map_err(failed)?;
    file.persist(path).map_err(|error| failed(error.error))?;
    Ok(())
}

/// The text a new company file starts with: its name, and commented
/// examples of the tables it may grow.
pub(crate) fn template(name: &str) -> String {
    let mut document = DocumentMut::new();
    document["name"] = value(name.trim());
    format!(
        "# An OFA company. Saved edits reload automatically.\n# docs/multi-agent.md describes every table.\n{document}# goal = \"What every agent here works toward\"\n\n# [permissions]\n# push_branch = \"confirm\"\n# merge = \"confirm\"\n\n# [budgets]\n# soft_usd = 50\n# period = \"month\"\n"
    )
}

/// Creates a company named `name` in `dir`, under a slug made from the name
/// and not yet taken. Returns the slug and the file.
pub(crate) fn create(dir: &Path, name: &str) -> Result<(String, PathBuf)> {
    create_from(dir, name, &template(name))
}

/// [`create`] with the file's `text`, such as a template's.
pub(crate) fn create_from(dir: &Path, name: &str, text: &str) -> Result<(String, PathBuf)> {
    let base = validate::slug_for(name);
    fs::create_dir_all(dir).map_err(|source| Error::Write {
        path: dir.to_owned(),
        source,
    })?;
    for n in 1..=load::MAX_COMPANIES {
        let slug = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let path = load::file(dir, &slug);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(text.as_bytes())
                    .map_err(|source| Error::Write {
                        path: path.clone(),
                        source,
                    })?;
                return Ok((slug, path));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => return Err(Error::Write { path, source }),
        }
    }
    Err(Error::Exists { slug: base })
}

/// Deletes the company `slug` from `dir`.
pub(crate) fn delete(dir: &Path, slug: &str) -> Result<()> {
    let path = load::file(dir, slug);
    if validate::slug(slug).is_err() {
        return Err(Error::NotFound {
            slug: slug.to_owned(),
        });
    }
    fs::remove_file(&path).map_err(|source| match source.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound {
            slug: slug.to_owned(),
        },
        _ => Error::Write { path, source },
    })
}
