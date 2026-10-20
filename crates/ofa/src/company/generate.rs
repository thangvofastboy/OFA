//! Drafting a company from a description: the assistant is asked for a
//! company file, and what it answers is untrusted. Only the organization
//! (name, goal, budgets, roles, agents, handoffs) is kept; permissions,
//! autopilot, routines, repositories, gates, guards, and remote hosts stay
//! at their defaults, so a draft can never widen what agents may do. The kept
//! text must pass the same check as any company file.
use super::{Error, Result, Template, check_text, slug_for};
use toml_edit::{DocumentMut, Item, value};

/// Characters of a description sent.
const DESCRIPTION_LIMIT: usize = 4_000;
/// The tables and keys a draft may set.
const KEPT: [&str; 7] = [
    "agents",
    "budgets",
    "goal",
    "handoffs",
    "name",
    "review_gate",
    "roles",
];

/// The request for the assistant. It answers with the file only.
pub(crate) fn prompt(description: &str) -> String {
    let example = Template::parse("dev")
        .map(|t| t.text("Example"))
        .unwrap_or_default();
    let description: String = description.trim().chars().take(DESCRIPTION_LIMIT).collect();
    format!(
        "Design a company of AI coding agents for the work described below, as one TOML file. \
         Reply with the TOML only, no explanation. Use only these tables: name, goal, \
         review_gate, [budgets], [[roles]], [[agents]], [[handoffs]]. Ids are lowercase \
         letters, digits and dashes. Every agent has kind = \"claude\" and a role that is \
         defined; reports_to names another agent; a handoff sends one agent's finished work to \
         a reviewer with the review permission. Give each role only what it needs. Use 2 to 8 \
         agents. Write names and the goal in the language of the description.\n\n\
         EXAMPLE\n{example}\nDESCRIPTION\n{description}\n"
    )
}

/// The company file in `answer`, cut down to what a draft may set and
/// named `name` (the draft's own name when `None`).
fn clean(answer: &str, name: Option<&str>) -> Result<(String, String)> {
    let body = answer.trim();
    let body = body
        .strip_prefix("```toml")
        .or_else(|| body.strip_prefix("```"))
        .unwrap_or(body);
    let body = body
        .rsplit_once("```")
        .map_or(body, |(head, _)| head)
        .trim();
    if body.is_empty() {
        return Err(Error::NoDraft);
    }
    let mut document: DocumentMut = body.parse().map_err(Error::DraftParse)?;
    document.as_table_mut().retain(|key, _| KEPT.contains(&key));
    if let Some(agents) = document
        .get_mut("agents")
        .and_then(Item::as_array_of_tables_mut)
    {
        for agent in agents.iter_mut() {
            agent.remove("host");
        }
    }
    let name = name
        .map(str::to_owned)
        .or_else(|| {
            document
                .get("name")
                .and_then(Item::as_str)
                .map(str::to_owned)
        })
        .filter(|name| !name.trim().is_empty())
        .ok_or(Error::NoDraft)?;
    document["name"] = value(name.trim());
    let text = format!(
        "# An OFA company drafted by an assistant from a description; review it.\n# docs/multi-agent.md describes every table.\n{document}"
    );
    check_text(&slug_for(&name), &text).map_err(|error| match error {
        Error::Invalid { problem, .. } => Error::Draft(problem),
        other => other,
    })?;
    Ok((name.trim().to_owned(), text))
}

/// Asks `ask` for a company for `description` and returns its name and
/// file text, checked. `ask` runs the request off the UI thread.
pub(crate) fn generate<E>(
    description: &str,
    name: Option<&str>,
    ask: impl FnOnce(&str) -> std::result::Result<String, E>,
) -> Result<(String, String)>
where
    E: std::error::Error + Send + Sync + 'static,
{
    if description.trim().is_empty() {
        return Err(Error::NoDescription);
    }
    let answer = ask(&prompt(description)).map_err(|error| Error::Ask(Box::new(error)))?;
    clean(&answer, name)
}
