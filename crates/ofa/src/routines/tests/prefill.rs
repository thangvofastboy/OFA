use super::*;
use crate::{
    company::{Company, Member},
    orchestrator::{Item, ItemKey, Owner, Provider, Run, RunState, SourceKey},
    teleport::AgentKind,
};
use herdr_client::protocol::{AgentStatus, ClientShellWorkspace, ClientShellWorktree};
use std::path::Path;

fn item(number: u32, title: &str, labels: &[&str], created_day: u32) -> Item {
    let mut item = Item::stand_in(ItemKey {
        source: SourceKey {
            provider: Provider::Github,
            host: "github.com".into(),
            repository: "acme/shop".into(),
        },
        native_id: number.to_string(),
    });
    item.title = title.into();
    item.state = "open".into();
    item.labels = labels.iter().map(|label| (*label).to_owned()).collect();
    item.created_at = Some(utc(2026, 1, created_day, 0, 0));
    item
}

fn run_on(item: &Item) -> Run {
    Run {
        id: "r1".into(),
        item_key: item.key.canonical(),
        workspace: None,
        agent: "claude".into(),
        model: None,
        state: RunState::Running,
        message: None,
        session_id: None,
        started_at: utc(2026, 1, 1, 0, 0),
        updated_at: utc(2026, 1, 1, 0, 0),
        owner: Owner::HerdrGpui,
    }
}

#[test]
fn issue_texts_parse_into_queries() {
    assert_eq!(
        ItemQuery::parse("#12"),
        Some(ItemQuery::Identifier("#12".into()))
    );
    assert_eq!(
        ItemQuery::parse(" 12 "),
        Some(ItemQuery::Identifier("#12".into()))
    );
    assert_eq!(
        ItemQuery::parse("bd-7"),
        Some(ItemQuery::Identifier("bd-7".into()))
    );
    assert_eq!(
        ItemQuery::parse("label: ready"),
        Some(ItemQuery::Label("ready".into()))
    );
    assert_eq!(
        ItemQuery::parse("Flaky Checkout"),
        Some(ItemQuery::Words(vec!["flaky".into(), "checkout".into()]))
    );
    for empty in ["", "  ", "label:"] {
        assert_eq!(ItemQuery::parse(empty), None, "{empty:?}");
    }
    assert_eq!(
        ItemQuery::parse("label:ready").unwrap().to_string(),
        "label:ready"
    );
}

#[test]
fn a_label_picks_the_oldest_open_issue_without_a_run() {
    let mut closed = item(1, "Old", &["ready"], 1);
    closed.state = "closed".into();
    let taken = item(2, "Taken", &["Ready"], 2);
    let newer = item(4, "Newer", &["ready"], 4);
    let older = item(3, "Older", &["ready"], 3);
    let mut pull = item(5, "A pull request", &["ready"], 1);
    pull.pull_request = Some(crate::orchestrator::PullRequest {
        number: 5,
        additions: None,
        deletions: None,
        base_ref: "main".into(),
        head_ref: "x".into(),
        base_sha: String::new(),
        head_sha: String::new(),
        head_repository: None,
    });
    let items = vec![closed, taken.clone(), newer, older, pull];
    let runs = vec![run_on(&taken)];
    let query = ItemQuery::Label("ready".into());
    assert_eq!(
        query.pick(&items, &runs).map(|item| item.title.as_str()),
        Some("Older")
    );
    let words = ItemQuery::parse("NEW").unwrap();
    assert_eq!(
        words.pick(&items, &runs).map(|item| item.title.as_str()),
        Some("Newer")
    );
    assert!(
        ItemQuery::Label("blocked".into())
            .pick(&items, &runs)
            .is_none()
    );
    // An identifier names its item whatever its state or runs.
    let named = ItemQuery::parse("#2").unwrap();
    assert_eq!(
        named.pick(&items, &runs).map(|item| item.title.as_str()),
        Some("Taken")
    );
}

#[test]
fn the_template_wins_over_the_member() {
    let mut company = Company {
        slug: "shop".into(),
        ..Company::default()
    };
    company.agents.push(Member {
        host: Some("builder".into()),
        id: "ada".into(),
        kind: Some(AgentKind::Codex),
        model: Some("gpt-5".into()),
        name: "Ada".into(),
        persona: Some("code-reviewer"),
        reports_to: None,
        role: "lead".into(),
        tuning: Default::default(),
    });
    let mut nightly = routine("nightly", "0 2 * * *");
    nightly.template.member = Some("ada".into());
    nightly.template.model = Some("opus".into());
    nightly.template.issue = Some("label:ready".into());
    nightly.template.prompt = "Triage".into();
    let prefill = Prefill::new(&company, &nightly);
    assert_eq!(prefill.company, "shop");
    assert_eq!(prefill.routine.as_deref(), Some("nightly"));
    assert_eq!(prefill.model.as_deref(), Some("opus"));
    assert_eq!(prefill.kind, Some(AgentKind::Codex));
    assert_eq!(prefill.persona, Some("code-reviewer"));
    assert_eq!(prefill.host.as_deref(), Some("builder"));
    assert_eq!(prefill.issue, Some(ItemQuery::Label("ready".into())));
    assert_eq!(prefill.prompt, "Triage");
    assert_eq!(prefill.member.as_deref(), Some("ada"));
    // Work given to Ada by hand takes her choices and names no routine.
    let ada = company.member("ada").unwrap();
    let by_hand = Prefill::for_member(&company, ada);
    assert_eq!(by_hand.member.as_deref(), Some("ada"));
    assert_eq!(by_hand.routine, None);
    assert_eq!(by_hand.issue, None);
    assert_eq!(by_hand.kind, Some(AgentKind::Codex));
    assert_eq!(by_hand.persona, Some("code-reviewer"));
    assert_eq!(by_hand.host.as_deref(), Some("builder"));
}

fn workspace(id: &str, key: &str, linked: bool, focused: bool) -> ClientShellWorkspace {
    ClientShellWorkspace {
        workspace_id: id.into(),
        active_tab_id: String::new(),
        new_workspace_cwd: String::new(),
        number: 0,
        label: id.into(),
        custom_label: false,
        branch: None,
        git_ahead_behind: None,
        tokens: Vec::new(),
        worktree: Some(ClientShellWorktree {
            key: key.into(),
            label: id.into(),
            is_linked_worktree: linked,
        }),
        focused,
        agent_status: AgentStatus::Idle,
    }
}

#[test]
fn repositories_name_their_workspace_by_path_or_name() {
    let workspaces = vec![
        workspace("feature", "/home/me/src/shop/.git", true, false),
        workspace("main", "/home/me/src/shop/.git", false, false),
        workspace("api", "/home/me/src/api/.git", false, false),
    ];
    let home = Some(Path::new("/home/me"));
    let pick = |repo: &str| {
        workspace_for(repo, &workspaces, home)
            .map(|(found, root)| (found.workspace_id.clone(), root))
    };
    assert_eq!(
        pick("~/src/shop"),
        Some(("main".into(), "/home/me/src/shop".into()))
    );
    assert_eq!(
        pick("/home/me/src/api/"),
        Some(("api".into(), "/home/me/src/api".into()))
    );
    assert_eq!(
        pick("github.com/acme/API.git").map(|found| found.0),
        Some("api".into())
    );
    assert_eq!(pick("~/src/nowhere"), None);
    let mut focused = workspaces.clone();
    focused[0].focused = true;
    let found = workspace_for("~/src/shop", &focused, home);
    assert_eq!(
        found.map(|(found, _)| found.workspace_id.as_str()),
        Some("feature")
    );
}
