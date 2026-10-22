//! Starting companies described by a short table instead of a TOML text: one
//! lead who reviews and workers who report to it. [`Team::body`] writes the
//! same tables the hand-written templates use, so every team is an ordinary
//! company file the user then edits.
use std::fmt::Write;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Role {
    pub(super) id: &'static str,
    pub(super) name: &'static str,
    /// The role's spend cap in US dollars.
    pub(super) cap: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Team {
    pub(super) goal: &'static str,
    pub(super) soft: u32,
    pub(super) hard: u32,
    pub(super) per_run: u32,
    /// Whether the team changes code: its workers may push unprotected
    /// branches, its lead may merge, and a review gate stands before both.
    pub(super) code: bool,
    /// The first role leads: it reviews, and every other role hands off to it.
    pub(super) roles: &'static [Role],
}

macro_rules! team {
    ($goal:expr, $soft:expr, $hard:expr, $per_run:expr, $code:expr; $(($id:expr, $name:expr, $cap:expr)),+ $(,)?) => {
        Team {
            goal: $goal,
            soft: $soft,
            hard: $hard,
            per_run: $per_run,
            code: $code,
            roles: &[$(Role { id: $id, name: $name, cap: $cap }),+],
        }
    };
}

impl Team {
    /// The company file's tables after its `name`.
    pub(super) fn body(&self) -> String {
        let mut text = format!("goal = \"{}\"\n", self.goal);
        if self.code {
            text.push_str("review_gate = true\n");
        }
        let _ = write!(
            text,
            "\n[budgets]\nsoft_usd = {}\nhard_usd = {}\nperiod = \"month\"\nper_run_hard_usd = {}\n",
            self.soft, self.hard, self.per_run
        );
        if self.code {
            text.push_str("\n[permissions]\npush_branch = \"confirm\"\nmerge = \"confirm\"\n");
        }
        for (index, role) in self.roles.iter().enumerate() {
            let _ = write!(
                text,
                "\n[[roles]]\nid = \"{}\"\nname = \"{}\"\ndispatch = true\n",
                role.id, role.name
            );
            if index == 0 {
                text.push_str("review = true\n");
            }
            if self.code {
                text.push_str("push = \"unprotected\"\n");
                if index == 0 {
                    text.push_str("merge = true\n");
                }
            }
            let _ = writeln!(text, "spend_cap_usd = {}", role.cap);
        }
        let lead = self.roles[0].id;
        for (index, role) in self.roles.iter().enumerate() {
            let _ = write!(
                text,
                "\n[[agents]]\nid = \"{}-1\"\nname = \"{}\"\nrole = \"{}\"\n",
                role.id, role.name, role.id
            );
            if index > 0 {
                let _ = writeln!(text, "reports_to = \"{lead}-1\"");
            }
            text.push_str("kind = \"claude\"\n");
        }
        for role in &self.roles[1..] {
            let _ = write!(
                text,
                "\n[[handoffs]]\nfrom = \"{}-1\"\nto = \"{lead}-1\"\n",
                role.id
            );
        }
        text
    }
}

pub(super) const FULLSTACK: Team = team!(
    "Ship reviewed, tested features across the whole stack",
    60,
    120,
    5,
    true;
    ("lead", "Tech lead", 30), ("frontend", "Frontend engineer", 20), ("backend", "Backend engineer", 20), ("qa", "QA engineer", 15)
);

pub(super) const BACKEND: Team = team!(
    "Keep services correct, fast, and safe to change",
    60,
    120,
    5,
    true;
    ("lead", "Tech lead", 30), ("api", "API engineer", 20), ("database", "Database engineer", 20), ("reliability", "Reliability engineer", 15)
);

pub(super) const MOBILE: Team = team!(
    "Ship stable mobile releases for both platforms",
    60,
    120,
    5,
    true;
    ("lead", "Mobile lead", 30), ("ios", "iOS engineer", 20), ("android", "Android engineer", 20), ("qa", "QA engineer", 15)
);

pub(super) const DEVOPS: Team = team!(
    "Make deploys boring: automated, observable, and reversible",
    60,
    120,
    5,
    true;
    ("lead", "Platform lead", 30), ("infra", "Infrastructure engineer", 20), ("cicd", "CI/CD engineer", 20), ("sre", "Site reliability engineer", 15)
);

pub(super) const QA: Team = team!(
    "Catch regressions before users do",
    40,
    80,
    4,
    true;
    ("lead", "QA lead", 20), ("automation", "Test automation engineer", 15), ("exploratory", "Exploratory tester", 10)
);

pub(super) const SECURITY: Team = team!(
    "Find and fix weaknesses in our own code and dependencies",
    50,
    100,
    5,
    true;
    ("lead", "Security lead", 25), ("auditor", "Code auditor", 15), ("dependencies", "Dependency reviewer", 15)
);

pub(super) const DATA: Team = team!(
    "Deliver trustworthy data pipelines, models, and reports",
    80,
    160,
    8,
    true;
    ("lead", "Data lead", 40), ("data", "Data engineer", 25), ("ml", "Machine learning engineer", 30), ("analyst", "Analytics engineer", 20)
);

pub(super) const OSS: Team = team!(
    "Keep the project healthy: triaged issues, reviewed pull requests, current docs",
    40,
    80,
    4,
    true;
    ("maintainer", "Maintainer", 20), ("triage", "Issue triager", 8), ("contributor", "Contributor", 15), ("docs", "Docs writer", 10)
);

pub(super) const LEGACY: Team = team!(
    "Make the legacy code safe to change, one tested step at a time",
    50,
    100,
    5,
    true;
    ("lead", "Tech lead", 25), ("refactor", "Refactoring engineer", 20), ("tests", "Characterization test writer", 15)
);

pub(super) const DOCS: Team = team!(
    "Keep documentation accurate, findable, and checked against the code",
    30,
    60,
    3,
    true;
    ("lead", "Docs lead", 15), ("writer", "Technical writer", 10), ("reference", "API reference writer", 10)
);

pub(super) const SUPPORT: Team = team!(
    "Resolve customer questions quickly and keep answers accurate",
    30,
    60,
    3,
    false;
    ("lead", "Support lead", 15), ("responder", "Support responder", 10), ("kb", "Knowledge base writer", 10)
);

pub(super) const SALES: Team = team!(
    "Build a qualified pipeline with relevant, honest outreach",
    30,
    60,
    3,
    false;
    ("lead", "Sales lead", 15), ("outreach", "Outreach writer", 10), ("research", "Account researcher", 10)
);

pub(super) const PRODUCT: Team = team!(
    "Decide what to build next and write it down clearly",
    30,
    60,
    3,
    false;
    ("lead", "Product manager", 15), ("researcher", "User researcher", 10), ("spec", "Spec writer", 10)
);

pub(super) const DESIGN: Team = team!(
    "Ship clear, consistent, accessible interfaces",
    30,
    60,
    3,
    false;
    ("lead", "Design lead", 15), ("ux", "UX writer", 10), ("ui", "UI reviewer", 10)
);

pub(super) const CONTENT: Team = team!(
    "Publish accurate, readable articles on a steady schedule",
    30,
    60,
    3,
    false;
    ("lead", "Editor", 15), ("writer", "Writer", 12), ("checker", "Fact checker", 8)
);

pub(super) const ECOMMERCE: Team = team!(
    "Keep the catalog complete and orders flowing",
    30,
    60,
    3,
    false;
    ("lead", "Store lead", 15), ("catalog", "Catalog writer", 10), ("operations", "Operations analyst", 10)
);

pub(super) const EDUCATION: Team = team!(
    "Teach clearly: structured lessons with exercises that check understanding",
    30,
    60,
    3,
    false;
    ("lead", "Curriculum lead", 15), ("lessons", "Lesson writer", 10), ("quizzes", "Quiz writer", 8)
);

pub(super) const FINANCE: Team = team!(
    "Keep the books clear and explain the numbers; people make the decisions",
    30,
    60,
    3,
    false;
    ("lead", "Finance lead", 15), ("bookkeeping", "Bookkeeping analyst", 10), ("reports", "Report writer", 10)
);

pub(super) const HR: Team = team!(
    "Hire fairly and onboard clearly",
    30,
    60,
    3,
    false;
    ("lead", "People lead", 15), ("recruiter", "Recruiter", 10), ("jobs", "Job description writer", 8)
);

pub(super) const RESEARCH: Team = team!(
    "Answer questions from sources, with every claim traceable",
    40,
    80,
    4,
    false;
    ("lead", "Research lead", 20), ("literature", "Literature analyst", 12), ("summarizer", "Summarizer", 10)
);

pub(super) const LOCALIZATION: Team = team!(
    "Translate for meaning and tone, not word for word",
    30,
    60,
    3,
    false;
    ("lead", "Localization lead", 15), ("translator", "Translator", 12), ("reviewer", "Language reviewer", 10)
);

pub(super) const PROJECTS: Team = team!(
    "Keep work planned, visible, and on schedule",
    30,
    60,
    3,
    false;
    ("lead", "Project manager", 15), ("planner", "Planner", 10), ("reporter", "Status reporter", 8)
);
