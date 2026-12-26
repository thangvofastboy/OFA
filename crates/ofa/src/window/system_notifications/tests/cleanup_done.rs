//! A clean up that ends while its drawer is hidden says so on the desktop,
//! when notifications are on, under a tag naming its window.
use super::super::{cleanup_tag, cleanup_window};
use gpui::TestAppContext;

fn post(on: bool, cx: &mut TestAppContext) -> Vec<gpui::SystemNotification> {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    cx.update(|_, cx| super::super::install(cx));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.config.notifications.enabled = false;
            view.config.notifications.system = on;
            view.post_cleanup_done("Clean up finished", "Freed 1 MiB".into(), window, cx);
        })
    });
    cx.run_until_parked();
    cx.shown_system_notifications()
}

#[gpui::test]
fn a_finished_clean_up_posts_under_its_window_s_tag(cx: &mut TestAppContext) {
    let shown = post(true, cx);
    let [shown] = shown.as_slice() else {
        panic!("expected one notification: {shown:?}");
    };
    assert!(shown.tag.starts_with("cleanup:"), "{}", shown.tag);
    assert!(cleanup_window(&shown.tag).is_some());
    assert_eq!(shown.title, "Clean up finished");
    assert_eq!(shown.body, "Freed 1 MiB");
}

#[gpui::test]
fn notifications_off_post_nothing(cx: &mut TestAppContext) {
    assert!(post(false, cx).is_empty());
}

#[test]
fn the_tag_names_the_window_and_nothing_else_is_read_as_one() {
    assert_eq!(cleanup_window(&cleanup_tag(42)), Some(42));
    assert_eq!(cleanup_window("cleanup:x"), None);
    assert_eq!(cleanup_window("herdr-preview:local"), None);
}

#[gpui::test]
fn a_click_on_the_notice_shows_its_window_s_hidden_drawer(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    let id = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_scanning();
            view.close_cleanup_drawer(cx);
        });
        window.window_handle().window_id().as_u64()
    });
    let shown = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |view, _| view.shown_cleanup_drawer().is_some())
    };
    assert!(!shown(cx));
    // Another window's tag leaves this one hidden.
    // Outside the window's own update, as the notification server calls it.
    cx.cx
        .update(|cx| super::super::open_cleanup_notice(id + 1, cx));
    assert!(!shown(cx));
    cx.cx.update(|cx| super::super::open_cleanup_notice(id, cx));
    assert!(shown(cx));
}
