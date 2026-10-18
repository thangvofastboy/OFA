#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{Query, ReviewState, RunMeta};

const COMPANY: &str = r#"name = "Shop"

[[roles]]
id = "reviewer"
review = true

[[roles]]
id = "dev"
dispatch = true

[[agents]]
id = "rex"
role = "reviewer"

[[agents]]
id = "bob"
role = "dev"
"#;

fn repo() -> Uuid {
    Uuid::from_u128(42)
}

/// A ledger with run `r1` (no member), `r2` (rex), and `r3` (bob), each in
/// its worktree under `/wt`, and the company file beside it.
fn setup(dir: &Path) -> (PathBuf, Places) {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    for (run, member) in [("r1", None), ("r2", Some("rex")), ("r3", Some("bob"))] {
        let meta = RunMeta {
            branch: Some(format!("{run}-branch")),
            company: Some("shop".into()),
            member_id: member.map(str::to_owned),
            worktree: Some(format!("/wt/{run}")),
            ..RunMeta::default()
        };
        let entry = NewEntry::now(TimelineKind::Dispatched, "user", serde_json::json!({}));
        let subject = Subject::Run {
            repo: repo(),
            run: run.into(),
        };
        store.append(&subject, &entry, Some(&meta)).unwrap();
    }
    let companies = dir.join("companies");
    std::fs::create_dir_all(&companies).unwrap();
    std::fs::write(companies.join("shop.toml"), COMPANY).unwrap();
    let places = Places {
        dir: companies,
        state: None,
    };
    (path, places)
}

fn request(verdict: Verdict, run: &str) -> Request<'_> {
    Request {
        verdict,
        run,
        repo: None,
        note: Some("Looks good"),
    }
}

fn user() -> Caller {
    Caller {
        pane: false,
        cwd: None,
    }
}

/// An agent's pane, working in `folder`.
fn pane(folder: &str) -> Caller {
    Caller {
        pane: true,
        cwd: Some(folder.into()),
    }
}

fn give(
    path: &Path,
    places: &Places,
    verdict: Verdict,
    run: &str,
    caller: &Caller,
) -> crate::Result<Output> {
    write(path, places, &request(verdict, run), caller, |_| None)
}

fn review_of(path: &Path, run: &str) -> ReviewState {
    Store::open_read(path)
        .unwrap()
        .unwrap()
        .meta(Some(repo()), run)
        .unwrap()
        .unwrap()
        .review
}

fn last_entry(path: &Path, run: &str) -> ledger::Entry {
    let query = Query {
        repo: Some(repo()),
        run: run.into(),
        after: None,
        limit: 1,
    };
    Store::open_read(path)
        .unwrap()
        .unwrap()
        .timeline(&query)
        .unwrap()
        .remove(0)
}

#[test]
fn the_user_moves_a_run_through_review() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    let output = give(&path, &places, Verdict::Ready, "r1", &user()).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.json["review"], "needs_review");
    assert_eq!(output.json["actor"], "user");
    assert_eq!(output.json["company"], "shop");
    assert_eq!(review_of(&path, "r1"), ReviewState::NeedsReview);
    give(&path, &places, Verdict::Approve, "r1", &user()).unwrap();
    assert_eq!(review_of(&path, "r1"), ReviewState::Approved);
    let entry = last_entry(&path, "r1");
    assert_eq!(entry.kind, TimelineKind::ReviewVerdict);
    assert_eq!(entry.payload["verdict"], "approve");
    assert_eq!(entry.payload["note"], "Looks good");
}

#[test]
fn a_reviewer_agent_is_its_member_and_may_judge_another_run() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    give(&path, &places, Verdict::Ready, "r1", &user()).unwrap();
    let output = give(&path, &places, Verdict::Changes, "r1", &pane("/wt/r2/src")).unwrap();
    assert_eq!(output.json["actor"], "member:rex");
    assert_eq!(review_of(&path, "r1"), ReviewState::ChangesRequested);
}

#[test]
fn a_member_without_review_is_refused_and_the_denial_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    give(&path, &places, Verdict::Ready, "r1", &user()).unwrap();
    let error = give(&path, &places, Verdict::Approve, "r1", &pane("/wt/r3"))
        .err()
        .unwrap();
    assert!(matches!(
        error,
        crate::Error::Policy(policy::Denied::RoleLacks { .. })
    ));
    assert_eq!(
        super::super::super::status(&error),
        super::super::super::exit::REFUSED
    );
    assert_eq!(review_of(&path, "r1"), ReviewState::NeedsReview);
    let entry = last_entry(&path, "r1");
    assert_eq!(entry.kind, TimelineKind::Denied);
    assert_eq!(entry.actor, "member:bob");
}

#[test]
fn an_agent_marks_its_own_run_ready_but_cannot_approve_it() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    give(&path, &places, Verdict::Ready, "r3", &pane("/wt/r3")).unwrap();
    assert_eq!(review_of(&path, "r3"), ReviewState::NeedsReview);
    give(&path, &places, Verdict::Ready, "r1", &user()).unwrap();
    let error = give(&path, &places, Verdict::Approve, "r1", &pane("/wt/r1"))
        .err()
        .unwrap();
    assert!(matches!(
        error,
        crate::Error::Policy(policy::Denied::OwnRun)
    ));
    // Outside a pane the directory names no agent.
    let outside = Caller {
        pane: false,
        cwd: Some("/wt/r1".into()),
    };
    give(&path, &places, Verdict::Approve, "r1", &outside).unwrap();
}

#[test]
fn a_verdict_the_review_state_cannot_take_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    let error = give(&path, &places, Verdict::Approve, "r1", &user())
        .err()
        .unwrap();
    assert!(matches!(
        error,
        crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            ..
        }
    ));
    assert_eq!(review_of(&path, "r1"), ReviewState::Running);
}

#[test]
fn an_unknown_run_or_ledger_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    for path in [path, dir.path().join("missing.sqlite3")] {
        let error = give(&path, &places, Verdict::Ready, "nope", &user())
            .err()
            .unwrap();
        assert!(matches!(
            error,
            crate::Error::ControlRejected {
                code: ErrorCode::NotFound,
                ..
            }
        ));
    }
}

#[test]
fn a_company_with_repositories_needs_the_run_s_checkout() {
    let dir = tempfile::tempdir().unwrap();
    let (path, places) = setup(dir.path());
    std::fs::write(
        places.dir.join("shop.toml"),
        format!("{COMPANY}\n[repos.\"/src/shop\"]\n"),
    )
    .unwrap();
    let error = give(&path, &places, Verdict::Ready, "r1", &user())
        .err()
        .unwrap();
    assert!(matches!(
        error,
        crate::Error::Policy(policy::Denied::RepoNotAllowed { .. })
    ));
    // The run's worktree is a checkout of the company's repository.
    let found = |folder: &Path| {
        (folder == Path::new("/wt/r1")).then(|| (repo(), PathBuf::from("/src/shop")))
    };
    write(
        &path,
        &places,
        &request(Verdict::Ready, "r1"),
        &user(),
        found,
    )
    .unwrap();
}
