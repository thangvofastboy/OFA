//! Starting companies for a kind of work: roles, agents, a handoff, and
//! budgets to edit, so a new company is not an empty file. Each is checked
//! as a company file by its tests.
mod teams;

use super::Error;
use crate::i18n::trk;
use toml_edit::value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Template {
    pub(crate) id: &'static str,
    pub(crate) summary: &'static str,
    body: Body,
}

/// What follows the file's `name`: written out, or built from a team table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    Text(&'static str),
    Team(&'static teams::Team),
}

/// Every template, in the order `company templates` lists them.
pub(crate) const TEMPLATES: &[Template] = &[
    Template {
        id: "dev",
        summary: trk("A tech lead who reviews and an engineer who builds"),
        body: Body::Text(DEV),
    },
    Template {
        id: "marketing",
        summary: trk("A strategist who reviews, a writer, and an analyst"),
        body: Body::Text(MARKETING),
    },
    Template {
        id: "seo",
        summary: trk("An SEO lead who reviews, a content writer, and a technical SEO"),
        body: Body::Text(SEO),
    },
    Template {
        id: "dev-fullstack",
        summary: trk("A tech lead with frontend, backend, and QA engineers"),
        body: Body::Team(&teams::FULLSTACK),
    },
    Template {
        id: "dev-backend",
        summary: trk("A tech lead with API, database, and reliability engineers"),
        body: Body::Team(&teams::BACKEND),
    },
    Template {
        id: "dev-mobile",
        summary: trk("A mobile lead with iOS and Android engineers and a QA engineer"),
        body: Body::Team(&teams::MOBILE),
    },
    Template {
        id: "dev-devops",
        summary: trk("A platform lead with infrastructure, CI/CD, and reliability engineers"),
        body: Body::Team(&teams::DEVOPS),
    },
    Template {
        id: "dev-qa",
        summary: trk("A QA lead with test automation and exploratory testing engineers"),
        body: Body::Team(&teams::QA),
    },
    Template {
        id: "dev-security",
        summary: trk(
            "A security lead with code audit and dependency review engineers, for defending your own code",
        ),
        body: Body::Team(&teams::SECURITY),
    },
    Template {
        id: "dev-data",
        summary: trk(
            "A data lead with data engineering, machine learning, and analytics engineers",
        ),
        body: Body::Team(&teams::DATA),
    },
    Template {
        id: "dev-oss",
        summary: trk(
            "A maintainer with triage, contributor, and docs roles for an open source project",
        ),
        body: Body::Team(&teams::OSS),
    },
    Template {
        id: "dev-legacy",
        summary: trk("A lead with refactoring and test-writing engineers for a legacy codebase"),
        body: Body::Team(&teams::LEGACY),
    },
    Template {
        id: "dev-docs",
        summary: trk("A docs lead with a technical writer and an API reference writer"),
        body: Body::Team(&teams::DOCS),
    },
    Template {
        id: "support",
        summary: trk("A support lead with a responder and a knowledge base writer"),
        body: Body::Team(&teams::SUPPORT),
    },
    Template {
        id: "sales",
        summary: trk("A sales lead with an outreach writer and an account researcher"),
        body: Body::Team(&teams::SALES),
    },
    Template {
        id: "product",
        summary: trk("A product manager with a user researcher and a spec writer"),
        body: Body::Team(&teams::PRODUCT),
    },
    Template {
        id: "design",
        summary: trk("A design lead with a UX writer and a UI reviewer"),
        body: Body::Team(&teams::DESIGN),
    },
    Template {
        id: "content",
        summary: trk("An editor with a writer and a fact checker"),
        body: Body::Team(&teams::CONTENT),
    },
    Template {
        id: "ecommerce",
        summary: trk("A store lead with a catalog writer and an operations analyst"),
        body: Body::Team(&teams::ECOMMERCE),
    },
    Template {
        id: "education",
        summary: trk("A curriculum lead with a lesson writer and a quiz writer"),
        body: Body::Team(&teams::EDUCATION),
    },
    Template {
        id: "finance",
        summary: trk("A finance lead with a bookkeeping analyst and a report writer"),
        body: Body::Team(&teams::FINANCE),
    },
    Template {
        id: "hr",
        summary: trk("A people lead with a recruiter and a job description writer"),
        body: Body::Team(&teams::HR),
    },
    Template {
        id: "research",
        summary: trk("A research lead with a literature analyst and a summarizer"),
        body: Body::Team(&teams::RESEARCH),
    },
    Template {
        id: "localization",
        summary: trk("A localization lead with a translator and a language reviewer"),
        body: Body::Team(&teams::LOCALIZATION),
    },
    Template {
        id: "projects",
        summary: trk("A project manager with a planner and a status reporter"),
        body: Body::Team(&teams::PROJECTS),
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
        let body = match self.body {
            Body::Text(text) => text.to_owned(),
            Body::Team(team) => team.body(),
        };
        format!(
            "# An OFA company from the {} template. Saved edits reload automatically.\n# docs/multi-agent.md describes every table.\n{document}{body}",
            self.id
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
