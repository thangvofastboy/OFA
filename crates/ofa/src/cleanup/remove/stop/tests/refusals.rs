//! Refusals at stop time the scan could not foresee: a member paused or
//! restarting since, and a restart policy or open stdin that now wants the
//! unit up, for a row offered as long running.
use super::*;

/// Docker inspects the three members as the scan saw them, but member `n`
/// with `restart`, `stdin`, `paused` and `restarting`.
fn inspect_with(fixture: &Fixture, n: usize, [restart, stdin, paused, restarting]: [&str; 4]) {
    let text: String = (0..3)
        .map(|m| {
            let [restart, stdin, paused, restarting] = if m == n {
                [restart, stdin, paused, restarting]
            } else {
                ["no", "false", "false", "false"]
            };
            format!(
                "{}\ttrue\t{}\t42\tfalse\t{restart}\tbridge\t{stdin}\t{paused}\t{restarting}\n",
                id(m),
                STARTED[m]
            )
        })
        .collect();
    fixture.write("inspect", &text);
}

#[test]
fn a_member_paused_or_restarting_since_the_scan_refuses_the_unit() {
    let fixture = Fixture::new();
    inspect_with(&fixture, 1, ["no", "false", "true", "false"]);
    assert_eq!(changed(fixture.stop()), Changed::NoLongerRunning);
    inspect_with(&fixture, 2, ["no", "false", "false", "true"]);
    assert_eq!(changed(fixture.stop()), Changed::NoLongerRunning);
    assert!(fixture.stopped().is_empty());
}

#[test]
fn a_restart_policy_or_stdin_now_wanting_it_up_refuses_a_long_running_row() {
    let mut fixture = Fixture::new();
    fixture.unit.why = vec![Why::LongRunning];
    for member in [
        ["always", "false", "false", "false"],
        ["unless-stopped", "false", "false", "false"],
        ["no", "true", "false", "false"],
    ] {
        inspect_with(&fixture, 0, member);
        assert_eq!(
            changed(fixture.stop()),
            Changed::NoLongerUnused,
            "{member:?}"
        );
    }
    assert!(fixture.stopped().is_empty());
    // As the scan saw it, it still runs long enough to stop.
    inspect_with(&fixture, 0, ["no", "false", "false", "false"]);
    fixture.stop().unwrap();
    assert_eq!(fixture.stopped(), [id(2), id(1), id(0)]);
}
