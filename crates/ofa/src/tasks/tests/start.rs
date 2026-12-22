use super::*;

#[test]
fn a_root_with_a_zero_limit_is_refused() {
    let fixture = Fixture::new("");
    for (limits, name) in [
        (limits(0, 12, 2), "max_running"),
        (limits(3, 0, 2), "max_total"),
        (limits(3, 12, 0), "max_depth"),
    ] {
        let refused = fixture
            .with(|env| start(env, &fixture.start_request(limits)))
            .unwrap_err();
        assert!(
            matches!(refused, Error::ZeroLimit { limit } if limit == name),
            "{refused:?}"
        );
    }
    assert!(fixture.calls().is_empty());
    assert!(fixture.store().task(1).unwrap().is_none());
}

#[test]
fn a_root_on_a_socket_or_wsl_target_is_refused() {
    let fixture = Fixture::new("");
    for target in [
        ConnectTarget::Socket("/tmp/herdr.sock".into()),
        ConnectTarget::Wsl {
            distro: "Ubuntu".into(),
            session: "default".into(),
        },
    ] {
        let mut request = fixture.start_request(limits(3, 12, 2));
        request.target = target;
        let refused = fixture.with(|env| start(env, &request)).unwrap_err();
        assert!(matches!(refused, Error::UnsupportedTarget), "{refused:?}");
    }
    assert!(fixture.calls().is_empty());
}
