//! Unsent text in the chat's composer, kept per chat and across a restart.
use super::super::drafts::{Drafts, Place};
use super::*;

/// What the composer holds.
fn typed(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |view, cx| {
        view.chats
            .composer
            .as_ref()
            .unwrap()
            .read(cx)
            .text()
            .to_owned()
    })
}

/// Where the fixture's agent in `pane` keeps the draft of session `session`.
fn place(
    view: &Entity<HerdrWindow>,
    pane: &str,
    session: &str,
    cx: &mut VisualTestContext,
) -> Place {
    view.read_with(cx, |view, _| {
        Place::new(&view.endpoints[0].id, pane, session)
    })
}

/// The draft the app keeps at `place`.
fn kept(place: &Place, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        cx.try_global::<Drafts>()?
            .text(place)
            .map(|(text, _)| text.to_owned())
    })
}

/// Moves the focused tab's agent to `pane`, as if another agent showed.
fn show_pane(view: &Entity<HerdrWindow>, pane: &str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            snapshot.focused_pane_id = Some(pane.into());
            snapshot.panes[0].pane_id = pane.into();
            snapshot.agents[0].pane_id = pane.into();
            view.live.snapshot = Some(Arc::new(snapshot));
        })
    });
}

#[gpui::test]
fn a_draft_stays_with_its_chat_when_another_shows(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    cx.simulate_input("fix the flaky test");
    tick(&view, cx);
    let first = place(&view, "w0:p1", "s", cx);
    assert_eq!(kept(&first, cx).as_deref(), Some("fix the flaky test"));
    // Another agent's chat does not get the text.
    show_pane(&view, "w0:p2", cx);
    tick(&view, cx);
    assert_eq!(typed(&view, cx), "");
    view.read_with(cx, |view, _| {
        let endpoint = &view.endpoints[0].id;
        assert!(view.chat_drafted(endpoint, "w0:p1"));
        assert!(!view.chat_drafted(endpoint, "w0:p2"));
    });
    // Coming back brings it again.
    show_pane(&view, "w0:p1", cx);
    tick(&view, cx);
    assert_eq!(typed(&view, cx), "fix the flaky test");
}

#[gpui::test]
fn a_kept_draft_returns_once_its_session_is_found(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    // As a relaunch restores it from the file.
    let kept_place = place(&view, "w0:p1", "s", cx);
    cx.update(|_, cx| Drafts::record(cx, &kept_place, "from before", None));
    tick(&view, cx);
    assert_eq!(typed(&view, cx), "from before");
    // Leaving the chat view keeps it; returning shows it again.
    cx.update(|_, cx| view.update(cx, |view, _| view.config.interface = Interface::Terminal));
    tick(&view, cx);
    assert_eq!(kept(&kept_place, cx).as_deref(), Some("from before"));
    cx.update(|_, cx| view.update(cx, |view, _| view.config.interface = Interface::App));
    tick(&view, cx);
    assert_eq!(typed(&view, cx), "from before");
}

#[gpui::test]
fn sending_removes_the_draft(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    // A daemon that takes the input; the chat's own local target and
    // snapshot stay, so the chat still shows.
    let peer = crate::window::MockPeer::new();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let target = view.endpoints[0].connection.target.clone();
            let snapshot = view.live.snapshot.clone();
            peer.prepare(view, cx);
            view.endpoints[0].connection.target = target;
            view.live.snapshot = snapshot;
        })
    });
    tick(&view, cx);
    cx.simulate_input("run it");
    tick(&view, cx);
    let draft = place(&view, "w0:p1", "s", cx);
    assert_eq!(kept(&draft, cx).as_deref(), Some("run it"));
    cx.simulate_keystrokes("enter");
    assert_eq!(typed(&view, cx), "");
    assert_eq!(kept(&draft, cx), None);
    view.read_with(cx, |view, _| {
        assert!(!view.chat_drafted(&view.endpoints[0].id, "w0:p1"));
    });
}

#[gpui::test]
fn a_new_session_in_the_pane_starts_empty(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    cx.simulate_input("half a thought");
    tick(&view, cx);
    // `/clear` starts a newer session in the same directory.
    let newer = transcript::project_folder(home.path(), CWD).join("s2.jsonl");
    std::fs::write(&newer, "").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&newer)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    tick(&view, cx);
    assert_eq!(typed(&view, cx), "");
    let old = place(&view, "w0:p1", "s", cx);
    assert_eq!(kept(&old, cx).as_deref(), Some("half a thought"));
}

/// A draft of a session the pane no longer runs, as after a `/clear`, stays
/// kept for a `--resume` to bring back but marks no pencil; a draft of the
/// session the pane shows does.
#[gpui::test]
fn only_the_panes_current_session_marks_its_draft(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    let drafted = |view: &Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            view.chat_drafted(&view.endpoints[0].id, "w0:p1")
        })
    };
    let old = place(&view, "w0:p1", "old", cx);
    cx.update(|_, cx| {
        Drafts::record(cx, &old, "before the clear", None);
    });
    tick(&view, cx);
    assert!(!drafted(&view, cx));
    assert_eq!(kept(&old, cx).as_deref(), Some("before the clear"));
    let current = place(&view, "w0:p1", "s", cx);
    cx.update(|_, cx| {
        Drafts::record(cx, &current, "after the clear", None);
    });
    tick(&view, cx);
    assert!(drafted(&view, cx));
}
