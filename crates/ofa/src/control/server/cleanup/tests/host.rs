//! `cleanup status` names the SSH device the drawer's scan ran on, read
//! from its pin, while the window shows this machine.
use super::*;

#[gpui::test]
fn a_status_names_the_device_a_hidden_drawer_scanned(cx: &mut TestAppContext) {
    let (view, cx) = window(true, cx);
    let look_in = |view: &Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| look(view, &caller()).unwrap().1)
    };
    assert_eq!(look_in(&view, cx).host, None, "no drawer");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.seed_cleanup_report(&nothing_found(), &[]);
            view.seed_cleanup_pin(Origin::Local);
        })
    });
    assert_eq!(look_in(&view, cx).host, None, "this machine");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.seed_cleanup_pin(Origin::Ssh("user@b".into()))
        })
    });
    let shown = look_in(&view, cx);
    assert_eq!(shown.host.as_deref(), Some("user@b"));
    let Response::Cleanup {
        reply: Reply::Status { host, .. },
    } = reply(State::Closed, shown)
    else {
        panic!("a status");
    };
    assert_eq!(host.as_deref(), Some("user@b"));
}
