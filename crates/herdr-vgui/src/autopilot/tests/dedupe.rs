use super::*;
use crate::ledger::{NewProposal, ProposalStatus, Store};
use chrono::{Duration, Utc};

#[test]
fn keys_ignore_the_reason_and_member() {
    let one = &plan_for(&company(), &[repo(vec![issue(1, &["ready"])], Vec::new())])[0];
    let mut other = one.clone();
    other.reason = "Another reason".into();
    if let proposal::Step::Dispatch { member, .. } = &mut other.step {
        *member = "bob".into();
    }
    assert_eq!(one.key(), other.key());
    let round_trip: Proposal = serde_json::from_value(serde_json::to_value(one).unwrap()).unwrap();
    assert_eq!(&round_trip, one);
}

#[test]
fn reconcile_queues_new_proposals_and_expires_stale_ones() {
    let planned = plan_for(
        &company(),
        &[repo(
            vec![issue(1, &["ready"]), issue(2, &["ready"])],
            Vec::new(),
        )],
    );
    let keys: Vec<String> = planned.iter().map(Proposal::key).collect();
    let waiting = vec![keys[0].clone(), "dispatch|/src/shop|gone".to_owned()];
    let (new, stale) = plan::reconcile(planned, &waiting);
    assert_eq!(
        new.iter().map(Proposal::key).collect::<Vec<_>>(),
        [keys[1].clone()]
    );
    assert_eq!(stale, ["dispatch|/src/shop|gone"]);
}

#[test]
fn decided_proposals_are_snoozed_but_expired_ones_come_back() {
    let decided = vec![
        ("a".to_owned(), ProposalStatus::Rejected),
        ("b".to_owned(), ProposalStatus::Approved),
        ("c".to_owned(), ProposalStatus::Failed),
        ("d".to_owned(), ProposalStatus::Expired),
    ];
    let snoozed = plan::snoozed(&decided);
    assert_eq!(
        snoozed,
        ["a", "b", "c"].into_iter().map(str::to_owned).collect()
    );
}

#[test]
fn a_snoozed_issue_frees_its_slot_for_the_next() {
    let mut company = company();
    company.autopilot.max_concurrent = 1;
    let facts = [repo(
        vec![issue(1, &["ready"]), issue(2, &["ready"])],
        Vec::new(),
    )];
    let first = plan_for(&company, &facts);
    let snoozed: HashSet<String> = [first[0].key()].into_iter().collect();
    let next = plan_with(&company, &facts, false, &[], &snoozed);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].issue.as_deref(), Some("#2 Issue 2"));
}

/// A rejected proposal stays away for the company's snooze time, read back
/// from the ledger as the runner reads it, then may be proposed again.
#[test]
fn a_rejection_snoozes_for_the_configured_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let mut company = company();
    company.autopilot.snooze_minutes = 30;
    let facts = [repo(vec![issue(1, &["ready"])], Vec::new())];
    let proposal = plan_for(&company, &facts).remove(0);
    let queued_at = Utc::now() - Duration::minutes(45);
    store
        .queue_proposals(
            "shop",
            &[NewProposal {
                key: proposal.key(),
                proposal: serde_json::to_value(&proposal).unwrap(),
            }],
            queued_at,
        )
        .unwrap();
    let id = store
        .proposals("shop", &[ProposalStatus::Pending], 1)
        .unwrap()[0]
        .id;
    let rejected_at = Utc::now() - Duration::minutes(20);
    store
        .decide_proposal("shop", id, ProposalStatus::Rejected, None, rejected_at)
        .unwrap();
    let snooze = Duration::minutes(i64::from(company.autopilot.snooze_minutes));
    let snoozed = plan::snoozed(&store.decided_since("shop", Utc::now() - snooze).unwrap());
    assert!(plan_with(&company, &facts, false, &[], &snoozed).is_empty());
    // Past the snooze time the issue is proposed again.
    company.autopilot.snooze_minutes = 10;
    let snooze = Duration::minutes(i64::from(company.autopilot.snooze_minutes));
    let snoozed = plan::snoozed(&store.decided_since("shop", Utc::now() - snooze).unwrap());
    assert_eq!(plan_with(&company, &facts, false, &[], &snoozed).len(), 1);
}
