#![allow(clippy::unwrap_used)]

use super::*;
use core::prelude::v1::test;

fn needing(member: &str, branch: &str) -> Needing {
    Needing {
        member: member.into(),
        name: member.to_uppercase(),
        branch: Some(branch.into()),
    }
}

#[test]
fn only_members_who_start_waiting_are_announced() {
    let mut alerts = Alerts::default();
    // The first check of a company only counts who already waits.
    assert!(alerts.update("shop", vec![needing("ada", "a")]).is_empty());
    assert_eq!(alerts.needing.len(), 1);
    // Still waiting: no second banner. Bob starts: one.
    let new = alerts.update("shop", vec![needing("ada", "a"), needing("bob", "b")]);
    assert_eq!(new, [needing("bob", "b")]);
    // Ada waits again on another run: announced again.
    let new = alerts.update("shop", vec![needing("ada", "a2")]);
    assert_eq!(new, [needing("ada", "a2")]);
    // Another company starts over without announcing.
    assert!(alerts.update("lab", vec![needing("cy", "c")]).is_empty());
}

#[test]
fn a_tag_names_the_branch_it_shows() {
    let tagged = tag("shop", &needing("ada", "feat/x:y"));
    assert_eq!(tagged, "ofa-company:shop:ada:feat/x:y");
    assert_eq!(branch_of(&tagged), Some("feat/x:y"));
    let none = Needing {
        branch: None,
        ..needing("ada", "")
    };
    assert_eq!(branch_of(&tag("shop", &none)), None);
    assert_eq!(branch_of("herdr:local:boot:pane"), None);
}

#[gpui::test]
fn a_waiting_member_is_counted_on_the_switcher(cx: &mut gpui::TestAppContext) {
    use crate::{
        company::{Companies, Member},
        ledger::{ReviewState, RunMeta, StoredMeta},
        sidebar::layout_tests::{fixture_window, full_draw, snapshot},
    };
    use herdr_client::protocol::AgentStatus;
    let shop = Company {
        name: "Shop".into(),
        slug: "shop".into(),
        agents: vec![Member {
            host: None,
            id: "ada".into(),
            kind: None,
            model: None,
            name: "Ada".into(),
            persona: None,
            reports_to: None,
            role: "lead".into(),
            tuning: Default::default(),
        }],
        ..Company::default()
    };
    cx.update(|cx| cx.set_global(Companies::fixture(vec![shop.clone()], Some("shop"))));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        let mut snapshot = snapshot(7);
        snapshot.workspaces[3].agent_status = AgentStatus::Blocked;
        view.live.snapshot = Some(Arc::new(snapshot));
        // The local daemon's agents count; a custom socket's do not.
        view.endpoints[0].connection.target = herdr_client::ConnectTarget::Local;
        view
    });
    cx.simulate_resize(gpui::size(gpui::px(800.), gpui::px(700.)));
    let runs = [OpenRun {
        run: "r1".into(),
        stored: StoredMeta {
            repo: uuid::Uuid::nil(),
            meta: RunMeta {
                branch: Some("develop".into()),
                member_id: Some("ada".into()),
                ..RunMeta::default()
            },
            review: ReviewState::Running,
        },
        started: None,
    }];
    let badge = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| full_draw(window, cx).clear(cx));
        cx.debug_bounds("company-needs-you").is_some()
    };
    assert!(!badge(cx));
    // Outside the window's update, as the loop runs, so the window reads.
    gpui::TestAppContext::update(cx, |cx| check(&shop, &runs, cx));
    assert_eq!(cx.update(|_, cx| super::needing(cx)), 1);
    assert!(badge(cx));
    // Once the agent goes on, nobody waits.
    gpui::TestAppContext::update(cx, |cx| check(&shop, &[], cx));
    assert_eq!(cx.update(|_, cx| super::needing(cx)), 0);
    assert!(!badge(cx));
}
