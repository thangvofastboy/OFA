use super::*;
use crate::claude_session::context::{Breakdown, Unusable};

#[test]
fn a_read_for_another_pane_is_dropped_and_asked_again() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p2");
    let applied = drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    assert_eq!(applied, Applied::Stale);
    assert!(matches!(drawer.session, Shown::Loading));
    assert!(drawer.context.is_none());
}

#[test]
fn a_tail_of_another_transcript_is_dropped() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    let applied = drawer.apply(
        tail_read(target("p1"), "/t/b.jsonl", tail(MODEL, 900_000)),
        &mut kept,
    );
    assert_eq!(applied, Applied::Stale);
    assert_eq!(drawer.context.as_ref().unwrap().used, 136_500);
}

#[test]
fn a_new_tail_moves_the_total() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    drawer.apply(
        tail_read(target("p1"), "/t/a.jsonl", tail(MODEL, 200_000)),
        &mut kept,
    );
    assert_eq!(drawer.context.as_ref().unwrap().used, 200_000);
}

#[test]
fn a_compaction_keeps_the_split_off_after_it_scrolls_out_even_across_panes() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    let mut compacted = tail(MODEL, 50_000);
    compacted.compacted = true;
    drawer.apply(tail_read(target("p1"), "/t/a.jsonl", compacted), &mut kept);
    let whole = Breakdown::Whole(Unusable::Compacted);
    assert_eq!(drawer.context.as_ref().unwrap().breakdown, whole);

    // The marker has left the tail: the split stays off.
    drawer.apply(
        tail_read(target("p1"), "/t/a.jsonl", tail(MODEL, 90_000)),
        &mut kept,
    );
    assert_eq!(drawer.context.as_ref().unwrap().breakdown, whole);

    // Another pane, then back: still off, as the window keeps it.
    drawer.retarget(Some(target("p2")));
    drawer.apply(
        resolved(target("p2"), Ok(gathered("/t/b.jsonl", false))),
        &mut kept,
    );
    assert!(matches!(
        drawer.context.as_ref().unwrap().breakdown,
        Breakdown::Split { .. }
    ));
    drawer.retarget(Some(target("p1")));
    let mut back = gathered("/t/a.jsonl", false);
    back.tail = tail(MODEL, 95_000);
    drawer.apply(resolved(target("p1"), Ok(back)), &mut kept);
    assert_eq!(drawer.context.as_ref().unwrap().breakdown, whole);
}

#[test]
fn the_largest_window_is_kept_per_session_and_model() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    let haiku = "claude-haiku-4-5";
    let mut session = gathered("/t/a.jsonl", false);
    session.head.first = Some(turn(haiku, 10_000));
    session.tail = tail(haiku, 300_000);
    drawer.apply(resolved(target("p1"), Ok(session)), &mut kept);
    assert_eq!(
        drawer.context.as_ref().unwrap().window.unwrap().tokens,
        1_000_000
    );

    // A compaction drops the total under the default: the window stays.
    drawer.apply(
        tail_read(target("p1"), "/t/a.jsonl", tail(haiku, 40_000)),
        &mut kept,
    );
    assert_eq!(
        drawer.context.as_ref().unwrap().window.unwrap().tokens,
        1_000_000
    );

    // Another pane and back keeps it too.
    drawer.retarget(Some(target("p2")));
    drawer.retarget(Some(target("p1")));
    let mut back = gathered("/t/a.jsonl", false);
    back.head.first = Some(turn(haiku, 10_000));
    back.tail = tail(haiku, 40_000);
    drawer.apply(resolved(target("p1"), Ok(back)), &mut kept);
    assert_eq!(
        drawer.context.as_ref().unwrap().window.unwrap().tokens,
        1_000_000
    );

    // Another model starts again from its own window.
    drawer.apply(
        tail_read(target("p1"), "/t/a.jsonl", tail(MODEL, 40_000)),
        &mut kept,
    );
    let window = drawer.context.as_ref().unwrap().window.unwrap();
    assert_eq!((window.tokens, window.inferred), (1_000_000, false));
}

#[test]
fn no_session_clears_what_the_last_one_showed() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    assert!(!drawer.connectors.is_empty());
    drawer.apply(resolved(target("p1"), Err(NoSession::NotClaude)), &mut kept);
    assert!(matches!(drawer.session, Shown::None(NoSession::NotClaude)));
    assert!(drawer.context.is_none());
    assert!(drawer.connectors.is_empty());
    assert_eq!(drawer.environment.repo.as_deref(), Some("app"));
}

#[test]
fn an_unknown_profile_never_checks_the_servers() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", true))),
        &mut kept,
    );
    assert!(!drawer.can_check_servers());
    let mut known = drawer_on("p1");
    known.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    assert!(known.can_check_servers());
}

#[test]
fn the_kept_sessions_are_bounded() {
    let mut kept = Kept::default();
    for at in 0..MAX_KEPT + 10 {
        kept.seen(&PathBuf::from(format!("/t/{at}.jsonl")));
    }
    assert_eq!(kept.sessions.len(), MAX_KEPT);
    assert!(
        kept.sessions
            .iter()
            .all(|(path, _)| path != &PathBuf::from("/t/0.jsonl"))
    );
}

fn listed() -> Vec<Server> {
    vec![Server {
        name: "db".into(),
        status: crate::extensions::ServerStatus::Connected,
        target: "x".into(),
    }]
}

#[test]
fn a_status_belongs_to_one_config_folder() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    let session = gathered("/t/a.jsonl", false);
    let located = session.located.clone();
    drawer.apply(resolved(target("p1"), Ok(session)), &mut kept);
    drawer.apply_mcp(&target("p1"), &located, Ok(listed()), &mut kept);
    assert!(drawer.connectors[0].status.is_some());

    // The same transcript, now known to run under a profile: the status
    // read under the other folder is dropped.
    let mut profiled = gathered("/t/a.jsonl", false);
    profiled.located.config = ConfigDir {
        dir: "/profiles/work".into(),
        origin: ConfigOrigin::Profile("work".into()),
    };
    drawer.apply(resolved(target("p1"), Ok(profiled)), &mut kept);
    assert!(matches!(drawer.mcp, Mcp::Idle));
    assert_eq!(drawer.connectors[0].status, None);

    // An answer for the old folder arriving late is dropped too.
    drawer.apply_mcp(&target("p1"), &located, Ok(listed()), &mut kept);
    assert!(matches!(drawer.mcp, Mcp::Idle));
}

#[test]
fn an_unknown_folder_never_shows_a_status() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    let session = gathered("/t/a.jsonl", true);
    let located = session.located.clone();
    drawer.apply(resolved(target("p1"), Ok(session)), &mut kept);
    drawer.apply_mcp(&target("p1"), &located, Ok(listed()), &mut kept);
    assert!(matches!(drawer.mcp, Mcp::Idle));
    // Even a status already held is not merged once the folder is unknown.
    drawer.mcp = Mcp::Listed(listed());
    drawer.prepare(&mut kept);
    assert_eq!(drawer.connectors[0].status, None);
}
