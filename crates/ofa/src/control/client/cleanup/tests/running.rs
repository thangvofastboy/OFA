use super::*;
use crate::cleanup::{Availability, DockerLine, RunningWhy};

#[test]
fn a_running_unit_says_it_would_only_be_stopped_and_why() {
    let mut overview = Overview::new(&empty(), &[]);
    overview.docker.availability = Availability::Local {
        host: "unix:///var/run/docker.sock".into(),
    };
    overview.docker.group.count = 1;
    overview.docker.group.lines = vec![DockerLine::Running {
        containers: 2,
        name: "shop".into(),
        project: Some("shop".into()),
        uptime_seconds: Some(3600),
        why: vec![RunningWhy::Orphaned, RunningWhy::LongRunning],
    }];
    let (text, _, json) = run(&State::Report {
        last_removal: None,
        report: Box::new(overview),
    });
    assert!(
        text.contains(
            "running shop (2 containers; would be stopped, not removed: \
             its project folder is gone, running for long)"
        ),
        "{text}"
    );
    let line = &json["report"]["docker"]["lines"][0];
    assert_eq!(line["kind"], "running");
    assert_eq!(line["why"], serde_json::json!(["orphaned", "long_running"]));
}

#[test]
fn stopping_a_running_unit_is_named_in_the_removing_line() {
    let text = run(&State::Removing {
        command: None,
        current: Some(ItemRef {
            kind: ItemKind::RunningContainer,
            name: "shop".into(),
        }),
        done: 0,
        stage: RemovalStage::Items,
        total: 1,
    })
    .0;
    assert!(text.ends_with(", now running container shop"), "{text}");
}

#[test]
fn a_hidden_drawer_is_said_and_marked() {
    let state = State::Closed;
    let shown = shown_status(&state, false, None).unwrap();
    assert!(shown.json.get("hidden").is_none());
    let hidden = shown_status(&state, true, None).unwrap();
    assert_eq!(hidden.json["hidden"], true);
    assert!(
        hidden
            .text
            .ends_with("The drawer is hidden; what it runs goes on.")
    );
    assert_eq!(hidden.status, shown.status);
}
