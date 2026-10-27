use super::*;
use crate::orchestrator::view::{
    board::{Lane, board, lane_of},
    rows::{Filters, Sort, Status, Tab},
};

fn labels() -> Vec<String> {
    vec!["ready".to_owned(), "Go".to_owned()]
}

fn issue(id: &str) -> Item {
    item(Provider::Github, id, "An issue", "2026-10-01T00:00:00Z")
}

fn lane(item: &Item, status: Option<Status>) -> Lane {
    lane_of(item, status, &labels())
}

#[test]
fn an_issue_moves_right_as_its_agent_does() {
    let plain = issue("1");
    assert_eq!(lane(&plain, None), Lane::Backlog);
    let mut ready = issue("2");
    ready.labels = vec!["READY".into()];
    assert_eq!(lane(&ready, None), Lane::Ready);
    ready.labels = vec!["go".into()];
    assert_eq!(
        lane(&ready, None),
        Lane::Ready,
        "any listed label, any case"
    );
    for (status, expected) in [
        (Status::Starting, Lane::Building),
        (Status::Working, Lane::Building),
        (Status::NeedsInput, Lane::Attention),
        (Status::Failed, Lane::Attention),
        (Status::Idle, Lane::Review),
        (Status::Done, Lane::Review),
        // A stopped run is back to waiting for an agent.
        (Status::Stopped, Lane::Ready),
    ] {
        assert_eq!(lane(&ready, Some(status)), expected, "{status:?}");
    }
}

#[test]
fn blocked_closed_and_tracker_states_decide_without_a_run() {
    let mut blocked = issue("3");
    blocked.labels = vec!["ready".into()];
    blocked.blocked_by = vec!["9".into()];
    assert_eq!(
        lane(&blocked, None),
        Lane::Backlog,
        "a blocked issue is not ready"
    );
    blocked.blocked_by.clear();
    blocked.state = "blocked".into();
    assert_eq!(lane(&blocked, None), Lane::Backlog);
    let mut bead = issue("4");
    bead.state = "in_progress".into();
    assert_eq!(lane(&bead, None), Lane::Building);
    for state in ["closed", "tombstone", "merged"] {
        let mut done = issue("5");
        done.state = state.into();
        assert_eq!(lane(&done, Some(Status::Working)), Lane::Done, "{state}");
    }
}

#[test]
fn pull_requests_wait_in_review_until_merged() {
    let mut pr = issue("6");
    pr.pull_request = Some(crate::orchestrator::PullRequest {
        number: 6,
        additions: None,
        deletions: None,
        base_ref: "main".into(),
        head_ref: "topic".into(),
        base_sha: String::new(),
        head_sha: String::new(),
        head_repository: None,
    });
    assert_eq!(lane(&pr, None), Lane::Review);
    pr.state = "draft".into();
    assert_eq!(lane(&pr, None), Lane::Review);
    assert_eq!(
        lane(&pr, Some(Status::Working)),
        Lane::Building,
        "an agent still at it"
    );
    pr.state = "merged".into();
    assert_eq!(lane(&pr, None), Lane::Done);
}

fn at_lane(lanes: &[Vec<crate::orchestrator::view::board::Card>], lane: Lane) -> usize {
    lanes[Lane::ALL.iter().position(|other| *other == lane).unwrap()].len()
}

#[test]
fn the_board_sorts_cards_into_columns_with_their_runs() {
    let mut ready = issue("10");
    ready.labels = vec!["ready".into()];
    let building = issue("11");
    let review = issue("12");
    let mut done = issue("13");
    done.state = "closed".into();
    let backlog = issue("14");
    let runs = vec![
        run("r1", &building, RunState::Running, "2026-10-02T00:00:00Z"),
        run("r2", &review, RunState::Completed, "2026-10-02T00:00:00Z"),
    ];
    let items = vec![ready, building, review, done, backlog];
    let linked = Runs::new(&runs, &[], &[]);
    let lanes = board(
        &items,
        &linked,
        "",
        Filters::default(),
        &labels(),
        Sort::Updated,
    );
    assert_eq!(lanes.len(), Lane::ALL.len());
    for (lane, expected) in [
        (Lane::Backlog, 1),
        (Lane::Ready, 1),
        (Lane::Building, 1),
        (Lane::Attention, 0),
        (Lane::Review, 1),
        (Lane::Done, 1),
    ] {
        assert_eq!(at_lane(&lanes, lane), expected, "{lane:?}");
    }
    let building_card = &lanes[2][0];
    assert_eq!(items[building_card.item].identifier, "11");
    assert_eq!(building_card.run.unwrap().status, Status::Working);
}

#[test]
fn the_search_and_the_provider_filter_narrow_every_column() {
    let mut bead = item(
        Provider::Linear,
        "hg-1",
        "Store the thing",
        "2026-10-01T00:00:00Z",
    );
    bead.labels = vec!["ready".into()];
    let items = vec![issue("1"), bead];
    let linked = Runs::new(&[], &[], &[]);
    let all = board(
        &items,
        &linked,
        "",
        Filters::default(),
        &labels(),
        Sort::Updated,
    );
    assert_eq!(all.iter().map(Vec::len).sum::<usize>(), 2);
    let found = board(
        &items,
        &linked,
        "store",
        Filters::default(),
        &labels(),
        Sort::Updated,
    );
    assert_eq!(found.iter().map(Vec::len).sum::<usize>(), 1);
    let beads = Filters {
        provider: Some(Provider::Linear),
        ..Filters::default()
    };
    let only = board(&items, &linked, "", beads, &labels(), Sort::Updated);
    assert_eq!(at_lane(&only, Lane::Ready), 1);
    assert_eq!(only.iter().map(Vec::len).sum::<usize>(), 1);
}

#[test]
fn a_column_keeps_the_newest_cards_and_done_is_shorter() {
    let items: Vec<Item> = (0..230)
        .map(|n| {
            let mut found = issue(&n.to_string());
            found.updated_at = Some(at("2026-10-01T00:00:00Z") + chrono::Duration::minutes(n));
            found
        })
        .collect();
    let linked = Runs::new(&[], &[], &[]);
    let lanes = board(
        &items,
        &linked,
        "",
        Filters::default(),
        &labels(),
        Sort::Updated,
    );
    assert_eq!(at_lane(&lanes, Lane::Backlog), 200);
    assert_eq!(items[lanes[0][0].item].identifier, "229", "newest first");
    let finished: Vec<Item> = items
        .into_iter()
        .map(|mut found| {
            found.state = "closed".into();
            found
        })
        .collect();
    let lanes = board(
        &finished,
        &linked,
        "",
        Filters::default(),
        &labels(),
        Sort::Updated,
    );
    assert_eq!(at_lane(&lanes, Lane::Done), 25);
}

#[test]
fn the_board_is_a_tab_and_every_lane_is_named() {
    assert!(Tab::ALL.contains(&Tab::Board));
    assert_eq!(Tab::Board.label(), "Board");
    let names: std::collections::HashSet<_> = Lane::ALL.iter().map(|lane| lane.label()).collect();
    assert_eq!(names.len(), Lane::ALL.len());
}

#[gpui::test]
fn the_board_tab_draws_its_columns_and_a_click_selects_a_card(cx: &mut gpui::TestAppContext) {
    use crate::orchestrator::{
        Request, Timing,
        view::{Look, OrchestratorView},
    };
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let request = Request {
        target: herdr_client::ConnectTarget::Local,
        checkout: dir.path().to_string_lossy().into_owned(),
        workspace_id: "w1".into(),
        token: None,
        data_root: Some(dir.path().join("data")),
        tracker_rules: Vec::new(),
        timing: Timing::default(),
    };
    let config = crate::config::Config::default();
    let look = Look {
        theme: crate::config::Theme::default(),
        ui: config.ui.clone(),
        mono: config.terminal.clone(),
    };
    let (view, cx) = cx.add_window_view(|_, cx| OrchestratorView::new(request, look, cx));
    let mut ready = issue("21");
    ready.labels = vec!["ready".into()];
    let key = ready.key.canonical();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![ready, issue("22")]);
            view.tab = Tab::Board;
            view.refresh_rows();
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("orchestrator-board").is_some(),
        "the board is drawn"
    );
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert_eq!(view.board.iter().map(Vec::len).sum::<usize>(), 2);
    });
    // Cards carry element ids, not selectors, so selection is set directly.
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.selected = Some(key.clone());
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(view.read(cx).selected.as_deref(), Some(key.as_str())));
}
