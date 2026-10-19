//! Starting companies for a kind of work: roles, agents, a handoff, and
//! budgets to edit, so a new company is not an empty file. Each is checked
//! as a company file by its tests.
use super::Error;
use toml_edit::value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Template {
    pub(crate) id: &'static str,
    pub(crate) summary: &'static str,
    body: &'static str,
}

/// Every template, in the order `company templates` lists them.
pub(crate) const TEMPLATES: &[Template] = &[
    Template {
        id: "dev",
        summary: "A tech lead who reviews and an engineer who builds",
        body: DEV,
    },
    Template {
        id: "marketing",
        summary: "A strategist who reviews, a writer, and an analyst",
        body: MARKETING,
    },
    Template {
        id: "seo",
        summary: "An SEO lead who reviews, a content writer, and a technical SEO",
        body: SEO,
    },
];

impl Template {
    pub(crate) fn parse(id: &str) -> Result<Self, Error> {
        TEMPLATES
            .iter()
            .copied()
            .find(|template| template.id == id)
            .ok_or_else(|| Error::NoTemplate { id: id.to_owned() })
    }

    /// The file's text for a company called `name`.
    pub(crate) fn text(&self, name: &str) -> String {
        let mut document = toml_edit::DocumentMut::new();
        document["name"] = value(name.trim());
        format!(
            "# An OFA company from the {} template. Saved edits reload automatically.\n# docs/multi-agent.md describes every table.\n{document}{}",
            self.id, self.body
        )
    }
}

const DEV: &str = r#"goal = "Ship reviewed, tested changes"
review_gate = true

[budgets]
soft_usd = 50
hard_usd = 100
period = "month"
per_run_hard_usd = 5

[permissions]
push_branch = "confirm"
merge = "confirm"

[[roles]]
id = "lead"
name = "Tech lead"
dispatch = true
review = true
push = "unprotected"
merge = true
spend_cap_usd = 30

[[roles]]
id = "engineer"
name = "Engineer"
dispatch = true
push = "unprotected"
spend_cap_usd = 20

[[agents]]
id = "lead-1"
name = "Lead"
role = "lead"
kind = "claude"

[[agents]]
id = "eng-1"
name = "Engineer"
role = "engineer"
reports_to = "lead-1"
kind = "claude"

[[handoffs]]
from = "eng-1"
to = "lead-1"
"#;

const MARKETING: &str = r#"goal = "Grow qualified traffic and sign-ups"

[budgets]
soft_usd = 30
hard_usd = 60
period = "month"
per_run_hard_usd = 3

[[roles]]
id = "strategist"
name = "Marketing strategist"
dispatch = true
review = true
spend_cap_usd = 20

[[roles]]
id = "writer"
name = "Copywriter"
dispatch = true
spend_cap_usd = 12

[[roles]]
id = "analyst"
name = "Analyst"
dispatch = true
spend_cap_usd = 10

[[agents]]
id = "strategist-1"
name = "Strategist"
role = "strategist"
kind = "claude"

[[agents]]
id = "writer-1"
name = "Writer"
role = "writer"
reports_to = "strategist-1"
kind = "claude"

[[agents]]
id = "analyst-1"
name = "Analyst"
role = "analyst"
reports_to = "strategist-1"
kind = "claude"

[[handoffs]]
from = "writer-1"
to = "strategist-1"
"#;

const SEO: &str = r#"goal = "Raise organic search traffic without hurting quality"

[budgets]
soft_usd = 30
hard_usd = 60
period = "month"
per_run_hard_usd = 3

[[roles]]
id = "seo-lead"
name = "SEO lead"
dispatch = true
review = true
spend_cap_usd = 20

[[roles]]
id = "content"
name = "Content writer"
dispatch = true
spend_cap_usd = 12

[[roles]]
id = "technical"
name = "Technical SEO"
dispatch = true
push = "unprotected"
spend_cap_usd = 12

[[agents]]
id = "seo-lead-1"
name = "SEO lead"
role = "seo-lead"
kind = "claude"

[[agents]]
id = "content-1"
name = "Content writer"
role = "content"
reports_to = "seo-lead-1"
kind = "claude"

[[agents]]
id = "technical-1"
name = "Technical SEO"
role = "technical"
reports_to = "seo-lead-1"
kind = "claude"

[[handoffs]]
from = "content-1"
to = "seo-lead-1"

[[handoffs]]
from = "technical-1"
to = "seo-lead-1"
"#;
