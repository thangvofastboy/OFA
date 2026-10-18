use super::*;
use crate::{
    company::{Action, Companies, PermissionLevel},
    ledger::{NewProposal, ProposalStatus, Store},
    policy::{self, Actor, Denied, Intent, Verdict},
};
use gpui::BorrowAppContext;
use state::{Queue, Row};
use std::path::{Path, PathBuf};

fn context(company: Company) -> policy::Context {
    policy::Context {
        company: Arc::new(company),
        repo_path: Some(REPO.into()),
        spend: Some(0.),
        ..policy::Context::default()
    }
}

#[test]
fn an_approval_is_granted_to_the_user_whose_approval_confirms() {
    // Merging is `confirm` by default: the autopilot itself would be held,
    // the user who approved goes through.
    let mut company = company();
    company.autopilot.allow_merge = true;
    let context = context(company);
    assert_eq!(
        policy::authorize(&context, &Actor::Autopilot("ada".into()), Intent::Merge),
        Err(Denied::NeedsConfirmation { action: "merge" })
    );
    for intent in [
        Intent::Merge,
        Intent::Dispatch,
        Intent::Review(Verdict::Ready),
    ] {
        let grant = execute::grant(&context, intent).unwrap();
        assert_eq!(grant.actor(), &Actor::User, "{intent:?}");
        assert!(grant.covers(intent));
        assert_eq!(grant.company(), "shop");
    }
}

#[test]
fn an_approval_never_passes_what_the_company_denies() {
    let mut company = company();
    company.permissions = [(Action::Dispatch, PermissionLevel::Deny)]
        .into_iter()
        .collect();
    assert_eq!(
        execute::grant(&context(company.clone()), Intent::Dispatch).unwrap_err(),
        Denied::Forbidden { action: "dispatch" }
    );
    // Nor a repository the company does not work in.
    let mut elsewhere = context(company);
    elsewhere.repo_path = Some("/src/other".into());
    assert!(matches!(
        execute::grant(&elsewhere, Intent::Review(Verdict::Ready)),
        Err(Denied::RepoNotAllowed { .. })
    ));
}

/// A ledger at `dir` with one waiting proposal to mark run `r1` ready.
fn ledger(dir: &Path) -> (PathBuf, i64) {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let proposal = Proposal::new(
        proposal::Step::MarkReady {
            repo: REPO.into(),
            run: "r1".into(),
        },
        "The agent of run r1 finished".into(),
        Some("#1 Issue 1".into()),
    );
    store
        .queue_proposals(
            "shop",
            &[NewProposal {
                key: proposal.key(),
                proposal: serde_json::to_value(&proposal).unwrap(),
            }],
            chrono::Utc::now(),
        )
        .unwrap();
    let id = store
        .proposals("shop", &[ProposalStatus::Pending], 1)
        .unwrap()[0]
        .id;
    (path, id)
}

fn install(path: &Path, mode: AutopilotMode, cx: &mut gpui::App) {
    Companies::fixture(vec![company()], Some("shop")).install(cx);
    cx.set_global(Autopilot::new(path.to_owned()));
    let rows = Store::open(path)
        .unwrap()
        .proposals("shop", &ProposalStatus::ALL, 10)
        .unwrap();
    cx.update_global::<Autopilot, _>(|autopilot, _| {
        autopilot.load_modes([("shop".to_owned(), mode)]);
        autopilot.queue = Queue {
            company: "shop".into(),
            rows: rows.into_iter().map(Row::from).collect(),
        };
    });
}

fn stored(path: &Path) -> crate::ledger::StoredProposal {
    Store::open(path)
        .unwrap()
        .proposals("shop", &ProposalStatus::ALL, 1)
        .unwrap()
        .remove(0)
}

#[gpui::test]
fn a_failed_approval_is_recorded_and_shown(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (path, id) = ledger(dir.path());
    cx.update(|cx| {
        install(&path, AutopilotMode::Supervised, cx);
        decide::approve(vec![id], cx);
    });
    cx.run_until_parked();
    // No worker synced the repository, so it could not be carried out.
    let stored = stored(&path);
    assert_eq!(stored.status, ProposalStatus::Failed);
    let outcome = stored.outcome.unwrap();
    assert!(outcome.contains("has not synced yet"), "{outcome}");
    cx.update(|cx| {
        let autopilot = cx.global::<Autopilot>();
        let last = autopilot.notices().last().unwrap();
        assert!(last.failed);
        assert!(autopilot.deciding.is_empty());
        // Approving it again finds it decided and does nothing.
        decide::approve(vec![id], cx);
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let last = cx.global::<Autopilot>().notices().last().unwrap().clone();
        assert!(last.text.contains("no longer waiting"), "{}", last.text);
    });
    assert_eq!(stored_status(&path), ProposalStatus::Failed);
}

fn stored_status(path: &Path) -> ProposalStatus {
    stored(path).status
}

#[gpui::test]
fn rejecting_carries_nothing_out(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = ledger(dir.path());
    cx.update(|cx| {
        install(&path, AutopilotMode::Supervised, cx);
        decide::reject_all(cx);
    });
    cx.run_until_parked();
    let stored = stored(&path);
    assert_eq!(stored.status, ProposalStatus::Rejected);
    assert_eq!(stored.outcome, None);
    cx.update(|cx| assert_eq!(cx.global::<Autopilot>().notices().count(), 0));
}

#[gpui::test]
fn an_approval_after_an_emergency_stop_is_not_carried_out(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (path, id) = ledger(dir.path());
    cx.update(|cx| {
        install(&path, AutopilotMode::Supervised, cx);
        decide::approve(vec![id], cx);
        // The stop lands before the approval reaches the ledger.
        cx.update_global::<Autopilot, _>(|autopilot, _| autopilot.stop());
    });
    cx.run_until_parked();
    let stored = stored(&path);
    assert_eq!(stored.status, ProposalStatus::Failed);
    assert!(stored.outcome.unwrap().contains("stopped"));
}
