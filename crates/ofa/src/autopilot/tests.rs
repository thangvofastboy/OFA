use super::*;
use crate::{
    company::{Company, Member, Permissions, RepoRule, Role},
    ledger::ReviewState,
    orchestrator::{Item, ItemKey, Provider, PullRequest, SourceKey},
};
use plan::{AutopilotInput, DueRoutine, GateProgress, RepoFacts, RunFacts};
use std::{collections::HashSet, sync::Arc};

mod approve;
mod auto;
mod budget;
mod dedupe;
mod handoff;
mod phone_agents;
mod plan_cases;
mod spend_cap;
mod stop;

pub(super) const REPO: &str = "/src/shop";

/// A company working in [`REPO`] with two members who may dispatch, Ada
/// (a frontend developer) and Bob, and Rex, who may only review.
pub(super) fn company() -> Company {
    let role = |id: &str, dispatch: bool| Role {
        id: id.into(),
        name: id.into(),
        permissions: Permissions {
            dispatch,
            review: true,
            merge: true,
            ..Permissions::default()
        },
    };
    let member = |id: &str, role: &str, persona: Option<&'static str>| Member {
        host: None,
        id: id.into(),
        kind: Some(crate::teleport::AgentKind::Claude),
        model: None,
        name: id.to_uppercase(),
        persona,
        reports_to: None,
        role: role.into(),
        tuning: Default::default(),
    };
    Company {
        agents: vec![
            member("ada", "dev", Some("frontend-developer")),
            member("bob", "dev", None),
            member("rex", "reviewer", None),
        ],
        name: "Shop".into(),
        repos: vec![RepoRule {
            path_or_remote: REPO.into(),
            ..RepoRule::default()
        }],
        roles: vec![role("dev", true), role("reviewer", false)],
        slug: "shop".into(),
        ..Company::default()
    }
}

fn source() -> SourceKey {
    SourceKey {
        provider: Provider::Github,
        host: "github.com".into(),
        repository: "acme/shop".into(),
    }
}

/// Open issue `number`, labelled `labels`.
pub(super) fn issue(number: u32, labels: &[&str]) -> Item {
    Item {
        key: ItemKey {
            source: source(),
            native_id: number.to_string(),
        },
        identifier: format!("#{number}"),
        title: format!("Issue {number}"),
        description: None,
        state: "open".into(),
        url: None,
        author: None,
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        parent_id: None,
        blocked_by: Vec::new(),
        priority: None,
        created_at: None,
        updated_at: None,
        pull_request: None,
        linear: None,
        activity: None,
    }
}

/// Open pull request `number` whose head is `branch`.
pub(super) fn pull(number: u64, branch: &str) -> Item {
    let mut item = issue(0, &[]);
    item.key.native_id = format!("pr/{number}");
    item.identifier = format!("#{number}");
    item.title = format!("Pull {number}");
    item.pull_request = Some(PullRequest {
        number,
        additions: None,
        deletions: None,
        base_ref: "main".into(),
        head_ref: branch.into(),
        base_sha: "a".into(),
        head_sha: "b".into(),
        head_repository: None,
    });
    item
}

/// A run of OFA's on `item`, on branch `branch`.
pub(super) fn run(id: &str, item: &Item, branch: &str) -> RunFacts {
    RunFacts {
        id: id.into(),
        item_key: item.key.canonical(),
        branch: Some(branch.into()),
        member: None,
        owned: true,
        live: true,
        finished: false,
        review: Some(ReviewState::Running),
        gates: GateProgress::NotStarted,
    }
}

pub(super) fn repo(items: Vec<Item>, runs: Vec<RunFacts>) -> RepoFacts {
    RepoFacts {
        path: REPO.into(),
        items: Arc::new(items),
        runs,
        gates: false,
    }
}

/// Plans for `company` over `repos`, with nothing snoozed or due.
pub(super) fn plan_for(company: &Company, repos: &[RepoFacts]) -> Vec<Proposal> {
    plan_with(company, repos, false, &[], &HashSet::new())
}

pub(super) fn plan_with(
    company: &Company,
    repos: &[RepoFacts],
    over_budget: bool,
    routines_due: &[DueRoutine],
    snoozed: &HashSet<String>,
) -> Vec<Proposal> {
    plan::plan(&AutopilotInput {
        company,
        home: None,
        repos,
        over_budget,
        capped: &HashSet::new(),
        routines_due,
        snoozed,
    })
}
