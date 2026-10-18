//! What a check records, and where.
use super::*;
use crate::ledger::{NewEntry, Subject, TimelineKind};
use uuid::Uuid;

fn subject() -> Subject {
    Subject::Run {
        repo: Uuid::nil(),
        run: "run-1".into(),
    }
}

fn recorded(context: &Context, actor: &Actor, intent: Intent) -> (bool, Vec<(Subject, NewEntry)>) {
    let mut entries = Vec::new();
    let outcome = check_with(context, actor, intent, |subject, entry| {
        entries.push((subject, entry))
    });
    (outcome.is_ok(), entries)
}

#[test]
fn a_denial_is_recorded_with_its_reason() {
    let mut context = context(company());
    context.subject = Some(subject());
    let (ok, entries) = recorded(&context, &member("rex"), Intent::Dispatch);
    assert!(!ok);
    let [(at, entry)] = entries.as_slice() else {
        panic!("one entry expected: {entries:?}");
    };
    assert_eq!(at, &subject());
    assert_eq!(entry.kind, TimelineKind::Denied);
    assert_eq!(entry.actor, "member:rex");
    assert_eq!(entry.payload["intent"], "dispatch");
    assert_eq!(
        entry.payload["reason"],
        "Member \"rex\"'s role may not dispatch"
    );
}

#[test]
fn a_grant_records_nothing_unless_it_warns() {
    let mut context = context(company());
    context.subject = Some(subject());
    assert_eq!(
        recorded(&context, &Actor::User, Intent::Dispatch),
        (true, vec![])
    );
    context.spend = Some(150.);
    let (ok, entries) = recorded(&context, &Actor::User, Intent::Dispatch);
    assert!(ok);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].1.kind, TimelineKind::BudgetWarn);
    assert_eq!(entries[0].1.actor, "user");
}

#[test]
fn without_a_subject_nothing_is_recorded() {
    let context = context(company());
    assert_eq!(
        recorded(&context, &member("rex"), Intent::Dispatch),
        (false, vec![])
    );
}

#[test]
fn a_gate_reads_the_review_state_of_the_merged_branch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let repo = Uuid::from_u128(7);
    let mut store = crate::ledger::Store::open(&path).unwrap();
    let meta = crate::ledger::RunMeta {
        branch: Some("feature/x".into()),
        ..Default::default()
    };
    let dispatched = NewEntry::now(TimelineKind::Dispatched, "user", serde_json::json!({}));
    store
        .append(
            &Subject::Run {
                repo,
                run: "r".into(),
            },
            &dispatched,
            Some(&meta),
        )
        .unwrap();
    let mut company = company();
    company.review_gate = true;
    let mut context = context(company);
    context.subject = Some(Subject::Branch {
        repo,
        branch: "feature/x".into(),
    });
    let gate = |context: &Context| Gate {
        actor: Actor::User,
        context: context.clone(),
        ledger: Some(path.clone()),
    };
    assert_eq!(
        gate(&context).check(Intent::Merge),
        Err(Denied::ReviewRequired {
            state: Some(ReviewState::Running)
        })
    );
    for verdict in [Verdict::Ready, Verdict::Approve] {
        let entry = NewEntry::now(
            TimelineKind::ReviewVerdict,
            "user",
            serde_json::json!({ "verdict": verdict.stored() }),
        );
        store
            .append(
                &Subject::Run {
                    repo,
                    run: "r".into(),
                },
                &entry,
                None,
            )
            .unwrap();
    }
    assert_eq!(
        read_review(&path, repo, "feature/x"),
        Some(ReviewState::Approved)
    );
    assert!(gate(&context).check(Intent::Merge).is_ok());
}
