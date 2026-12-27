use super::*;
use std::path::Path;

mod assistant;
mod autopilot;
mod budget_period;
mod chart;
mod editing;
mod gates;
mod generate;
mod guard;
mod handoffs;
mod levels;
mod loading;
mod routines;
mod run_spend;
mod team_templates;
mod templates;
mod tuning;
mod tuning_edit;
mod watch_pace;

/// A company file using every table, with comments an edit must keep.
pub(super) const FULL: &str = r#"# The shop's agents.
name = "Shop"
goal = "Ship a fast storefront" # company goal

[permissions]
merge = "deny"
push_branch = "auto"

[budgets]
soft_usd = 50
hard_usd = 100.5
period = "week"

[autopilot]
max_concurrent = 3
allow_merge = true
merge_method = "rebase"
ready_labels = ["ready", "agent"]

# Rules per repository.
[repos."~/src/shop"]
goal = "Checkout must stay fast"
protected = ["main", "release/*"]

[repos."~/src/shop".permissions]
merge = "auto"

[repos."github.com/acme/api"]

[[roles]]
id = "lead"
name = "Tech lead"
dispatch = true
review = true
push = "unprotected"
merge = true
spend_cap_usd = 20

[[roles]]
id = "dev"
name = "Developer"

[[agents]]
id = "ada"
name = "Ada"
role = "lead"
persona = "code-reviewer"
kind = "claude"
model = "opus"

[[agents]]
id = "bob"
name = "Bob"
role = "dev"
reports_to = "ada"
kind = "codex"

[[agents]]
id = "cy"
role = "dev"
reports_to = "bob"

[[routines]]
name = "nightly"
cron = "0 2 * * *"
enabled = true
prompt = "Triage new issues"
member = "ada"
"#;

pub(super) fn parse(text: &str) -> Result<Company> {
    load::parse_text("shop", text, Path::new("shop.toml"))
}

/// The problem `text` is refused for.
pub(super) fn problem(text: &str) -> Problem {
    match parse(text) {
        Err(Error::Invalid { problem, .. }) => problem,
        other => panic!("expected a problem, got {other:?}"),
    }
}
