use super::*;

fn caller_at(host: Option<&str>, pane: &str, session: Option<&str>) -> Caller {
    Caller {
        host: host.map(str::to_owned),
        pane: pane.into(),
        session: session.map(str::to_owned),
    }
}

#[test]
fn a_pane_of_another_session_on_the_same_host_is_not_the_tasks() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    let other = caller_at(None, "p1", Some("work"));
    let refused = fixture
        .with(|env| spawn(env, &other, &role("code", "a")))
        .unwrap_err();
    assert!(matches!(refused, Error::NotTaskPane { .. }), "{refused:?}");
    // This machine's default session, named or not, is the root's.
    let named = caller_at(None, "p1", Some("default"));
    assert!(
        fixture
            .with(|env| spawn(env, &named, &role("code", "a")))
            .is_ok()
    );
}

#[test]
fn an_ssh_caller_in_the_default_session_finds_its_task() {
    let fixture = Fixture::new("");
    let mut request = fixture.start_request(limits(3, 12, 2));
    request.target = ConnectTarget::Ssh {
        target: "box".into(),
        session: "default".into(),
    };
    fixture.with(|env| start(env, &request)).unwrap();
    let root = fixture.task(1);
    assert_eq!(
        (root.host.as_deref(), root.session.as_deref()),
        (Some("box"), Some("default"))
    );
    for session in [None, Some("default")] {
        let caller = caller_at(Some("box"), "p1", session);
        let spawned = fixture
            .with(|env| spawn(env, &caller, &role("code", "a")))
            .unwrap();
        let child = fixture.task(spawned.id);
        assert_eq!(
            (child.host.as_deref(), child.session.as_deref()),
            (Some("box"), Some("default"))
        );
    }
    // The same pane on another host is not the task's.
    let elsewhere = caller_at(Some("other"), "p1", None);
    assert!(
        fixture
            .with(|env| spawn(env, &elsewhere, &role("code", "a")))
            .is_err()
    );
}
