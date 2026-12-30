use super::*;

fn open() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    (dir, store)
}

#[test]
fn entries_read_back_in_order_with_their_fields() {
    let (_dir, mut store) = open();
    let first = NewEntry::now(
        TimelineKind::Dispatched,
        actor::USER,
        serde_json::json!({"branch": "377-icons"}),
    );
    let seq = store.append(&run("r1"), &first, None).unwrap().unwrap();
    store
        .append(&run("r1"), &entry(TimelineKind::Prompted), None)
        .unwrap();
    store
        .append(&run("r2"), &entry(TimelineKind::Stopped), None)
        .unwrap();
    let entries = store.timeline(&query("r1")).unwrap();
    assert_eq!(
        kinds(&entries),
        [TimelineKind::Dispatched, TimelineKind::Prompted]
    );
    assert_eq!(entries[0].seq, seq);
    assert_eq!(entries[0].repo, repo());
    assert_eq!(entries[0].run, "r1");
    assert_eq!(entries[0].actor, "user");
    assert_eq!(entries[0].payload["branch"], "377-icons");
    assert_eq!(
        entries[0].at.timestamp_millis(),
        first.at.timestamp_millis()
    );
}

#[test]
fn every_kind_round_trips_through_its_stored_name() {
    let (_dir, mut store) = open();
    for &kind in TimelineKind::ALL {
        store.append(&run("r1"), &entry(kind), None).unwrap();
    }
    let entries = store.timeline(&query("r1")).unwrap();
    assert_eq!(kinds(&entries), TimelineKind::ALL);
    let names: std::collections::HashSet<_> =
        TimelineKind::ALL.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(names.len(), TimelineKind::ALL.len());
}

#[test]
fn reads_are_bounded_newest_first_without_a_cursor_and_page_on_with_one() {
    let (_dir, mut store) = open();
    let seqs: Vec<i64> = (0..5)
        .map(|_| {
            store
                .append(&run("r1"), &entry(TimelineKind::Prompted), None)
                .unwrap()
                .unwrap()
        })
        .collect();
    let newest = store
        .timeline(&Query {
            limit: 2,
            ..query("r1")
        })
        .unwrap();
    assert_eq!(
        newest.iter().map(|entry| entry.seq).collect::<Vec<_>>(),
        seqs[3..]
    );
    let after = store
        .timeline(&Query {
            after: Some(seqs[1]),
            limit: 2,
            ..query("r1")
        })
        .unwrap();
    assert_eq!(
        after.iter().map(|entry| entry.seq).collect::<Vec<_>>(),
        seqs[2..4]
    );
    let capped = store
        .timeline(&Query {
            limit: usize::MAX,
            ..query("r1")
        })
        .unwrap();
    assert_eq!(capped.len(), 5);
}

#[test]
fn a_run_is_found_in_any_repository_when_none_is_named() {
    let (_dir, mut store) = open();
    store
        .append(&run("r1"), &entry(TimelineKind::Dispatched), None)
        .unwrap();
    let other = Query {
        repo: Some(Uuid::nil()),
        ..query("r1")
    };
    assert!(store.timeline(&other).unwrap().is_empty());
    let any = Query {
        repo: None,
        ..query("r1")
    };
    assert_eq!(store.timeline(&any).unwrap().len(), 1);
}

#[test]
fn an_oversized_payload_is_refused_and_writes_nothing() {
    let (_dir, mut store) = open();
    let big = NewEntry::now(
        TimelineKind::Prompted,
        actor::USER,
        serde_json::json!({ "text": "x".repeat(timeline::MAX_PAYLOAD_BYTES) }),
    );
    assert!(matches!(
        store.append(&run("r1"), &big, None),
        Err(Error::PayloadTooLarge { limit, .. }) if limit == timeline::MAX_PAYLOAD_BYTES
    ));
    assert!(store.timeline(&query("r1")).unwrap().is_empty());
}

#[test]
fn actors_and_excerpts_are_bounded() {
    let long = "a".repeat(500);
    let entry = NewEntry::now(TimelineKind::Prompted, &long, serde_json::json!({}));
    assert_eq!(entry.actor.chars().count(), timeline::MAX_ACTOR_CHARS);
    assert_eq!(excerpt(&long).chars().count(), timeline::EXCERPT_CHARS + 1);
    assert_eq!(excerpt("short"), "short");
}

#[test]
fn each_run_keeps_only_its_newest_entries() {
    let (_dir, mut store) = open();
    store
        .append(&run("other"), &entry(TimelineKind::Dispatched), None)
        .unwrap();
    let mut last = 0;
    // One past the slack a run may hold, so it is pruned back to the cap.
    for _ in 0..timeline::KEEP_PER_RUN + timeline::PRUNE_SLACK + 1 {
        last = store
            .append(&run("r1"), &entry(TimelineKind::Prompted), None)
            .unwrap()
            .unwrap();
    }
    let mut seen = Vec::new();
    let mut after = Some(0);
    loop {
        let page = store
            .timeline(&Query {
                after,
                ..query("r1")
            })
            .unwrap();
        let Some(tail) = page.last() else { break };
        after = Some(tail.seq);
        seen.extend(page.iter().map(|entry| entry.seq));
    }
    assert_eq!(seen.len(), timeline::KEEP_PER_RUN);
    assert_eq!(seen.last(), Some(&last));
    assert_eq!(store.timeline(&query("other")).unwrap().len(), 1);
}

#[test]
fn branch_entries_join_the_newest_run_on_that_branch_or_are_dropped() {
    let (_dir, mut store) = open();
    let on_branch = |branch: &str| Subject::Branch {
        repo: repo(),
        branch: branch.into(),
    };
    assert_eq!(
        store
            .append(
                &on_branch("377-icons"),
                &entry(TimelineKind::Checkpoint),
                None
            )
            .unwrap(),
        None
    );
    let meta = RunMeta {
        branch: Some("377-icons".into()),
        ..RunMeta::default()
    };
    let mut older = entry(TimelineKind::Dispatched);
    older.at -= chrono::Duration::minutes(5);
    store.append(&run("old"), &older, Some(&meta)).unwrap();
    store
        .append(&run("new"), &entry(TimelineKind::Dispatched), Some(&meta))
        .unwrap();
    store
        .append(
            &on_branch("377-icons"),
            &entry(TimelineKind::Checkpoint),
            None,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        kinds(&store.timeline(&query("new")).unwrap()),
        [TimelineKind::Dispatched, TimelineKind::Checkpoint]
    );
    assert_eq!(store.timeline(&query("old")).unwrap().len(), 1);
}

#[test]
fn review_events_move_a_known_run_only_where_the_flow_allows() {
    let (_dir, mut store) = open();
    let meta = RunMeta {
        branch: Some("b".into()),
        ..RunMeta::default()
    };
    store
        .append(&run("r1"), &entry(TimelineKind::Dispatched), Some(&meta))
        .unwrap();
    let state = |store: &Store| store.meta(Some(repo()), "r1").unwrap().unwrap().review;
    assert_eq!(state(&store), ReviewState::Running);
    // A merge nobody approved is recorded but leaves the review state.
    store
        .append(&run("r1"), &entry(TimelineKind::Merged), None)
        .unwrap();
    assert_eq!(state(&store), ReviewState::Running);
    for (verdict, expected) in [
        ("review", ReviewState::NeedsReview),
        ("changes", ReviewState::ChangesRequested),
        ("review", ReviewState::NeedsReview),
        ("approve", ReviewState::Approved),
    ] {
        let verdict = NewEntry::now(
            TimelineKind::ReviewVerdict,
            actor::USER,
            serde_json::json!({ "verdict": verdict }),
        );
        store.append(&run("r1"), &verdict, None).unwrap();
        assert_eq!(state(&store), expected);
    }
    store
        .append(&run("r1"), &entry(TimelineKind::Merged), None)
        .unwrap();
    assert_eq!(state(&store), ReviewState::Merged);
    assert_eq!(store.timeline(&query("r1")).unwrap().len(), 7);
}

#[test]
fn metadata_is_kept_by_repository_and_run() {
    let (_dir, mut store) = open();
    assert!(store.meta(None, "r1").unwrap().is_none());
    let meta = RunMeta {
        branch: Some("b".into()),
        persona: Some("reviewer".into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "r1", &meta).unwrap();
    let stored = store.meta(None, "r1").unwrap().unwrap();
    assert_eq!(stored.repo, repo());
    assert_eq!(stored.meta, meta);
    assert_eq!(stored.review, ReviewState::Running);
    assert!(store.meta(Some(Uuid::nil()), "r1").unwrap().is_none());
}
