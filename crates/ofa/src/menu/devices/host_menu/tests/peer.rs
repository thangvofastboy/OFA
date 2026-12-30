//! The "Remote PC" page of a saved SSH device. Pairing itself runs over
//! SSH and is covered by `remote::peer::tests`; here, what the page asks
//! for and keeps, without reaching any device.
use super::*;
use crate::remote::peer::{
    secret::Secrets,
    store::{Listed, PairedWith},
};
use std::num::NonZeroU16;

type PeerSaved = super::super::peer::Saved;
type PeerStatus = super::super::peer::Status;

const SECRET: &str = "a-long-enough-secret-key";

fn open_page(
    cx: &mut TestAppContext,
) -> (gpui::Entity<crate::HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        let mut view = fixture_window(window, cx);
        add_host(&mut view);
        view
    });
    cx.simulate_resize(size(px(800.), px(600.)));
    view.update_in(cx, |view, window, cx| {
        view.open_host_menu(HOST, point(px(10.), px(10.)), window, cx);
        if view.menu.host.is_some() {
            view.activate_host_menu(Action::RemotePc, window, cx);
        }
    });
    cx.run_until_parked();
    (view, cx)
}

fn set_saved(
    view: &gpui::Entity<crate::HerdrWindow>,
    cx: &mut VisualTestContext,
    saved: PeerSaved,
) {
    view.update(cx, |view, _| {
        let page = view.menu.host.as_mut().unwrap().remote_pc.as_mut().unwrap();
        page.saved = saved;
        page.status = PeerStatus::Idle;
    });
}

fn status(view: &gpui::Entity<crate::HerdrWindow>, cx: &mut VisualTestContext) -> PeerStatus {
    view.read_with(cx, |view, _| {
        host(view).remote_pc.as_ref().unwrap().status.clone()
    })
}

fn type_and_submit(
    view: &gpui::Entity<crate::HerdrWindow>,
    cx: &mut VisualTestContext,
    text: &str,
) {
    let input = view.read_with(cx, |view, _| {
        host(view).remote_pc.as_ref().unwrap().input.clone()
    });
    cx.update(|_, cx| input.update(cx, |input, cx| input.set_text_selected(text, cx)));
    cx.simulate_keystrokes("enter");
}

#[gpui::test]
fn the_menu_offers_remote_pc_and_its_field_takes_typing(cx: &mut TestAppContext) {
    assert!(
        SSH_ACTIONS
            .iter()
            .any(|(action, _)| *action == Action::RemotePc)
    );
    let (view, cx) = open_page(cx);
    if cfg!(windows) {
        return;
    }
    assert_eq!(
        view.read_with(cx, |view, _| view.menu.page),
        Some(Page::RemotePc)
    );
    let input = view.read_with(cx, |view, _| {
        host(view).remote_pc.as_ref().unwrap().input.clone()
    });
    cx.simulate_input("down");
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), "down"));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("remote-pc").is_some());
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |view, _| view.menu.page.is_none()));
}

#[gpui::test]
fn unpaired_it_asks_for_six_digits_before_reaching_anything(cx: &mut TestAppContext) {
    let (view, cx) = open_page(cx);
    if cfg!(windows) {
        return;
    }
    set_saved(&view, cx, PeerSaved::None);
    type_and_submit(&view, cx, "12");
    assert_eq!(
        status(&view, cx),
        PeerStatus::Failed("Type the six digits that computer shows.".into())
    );
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("remote-pc-pair").is_some());
    assert!(cx.debug_bounds("remote-pc-ssh-code").is_some());
    assert!(cx.debug_bounds("remote-pc-forget").is_none());
}

#[gpui::test]
fn paired_it_keeps_a_terminal_secret_in_memory_only(cx: &mut TestAppContext) {
    let (view, cx) = open_page(cx);
    if cfg!(windows) {
        return;
    }
    set_saved(
        &view,
        cx,
        PeerSaved::Paired(Listed {
            host: "penso@box".into(),
            name: "m5max-ms".into(),
            paired: 1_700_000_000,
            paired_with: PairedWith::ScreenCode,
            peer_port: NonZeroU16::new(7879).unwrap(),
        }),
    );
    type_and_submit(&view, cx, "short");
    assert_eq!(
        status(&view, cx),
        PeerStatus::Failed("That is not a terminal secret.".into())
    );
    cx.update(|_, cx| {
        assert!(
            cx.try_global::<Secrets>()
                .is_none_or(|s| s.get("penso@box").is_none())
        )
    });
    type_and_submit(&view, cx, SECRET);
    assert_eq!(
        status(&view, cx),
        PeerStatus::Done("Terminal secret kept until OFA quits.".into())
    );
    cx.update(|_, cx| {
        let kept = cx
            .global::<Secrets>()
            .get("penso@box")
            .map(|secret| secret.expose().to_owned());
        assert_eq!(kept.as_deref(), Some(SECRET));
    });
    let input = view.read_with(cx, |view, _| {
        host(view).remote_pc.as_ref().unwrap().input.clone()
    });
    cx.update(|_, cx| assert_eq!(input.read(cx).text(), ""));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("remote-pc-check").is_some());
    assert!(cx.debug_bounds("remote-pc-forget").is_some());
    assert!(cx.debug_bounds("remote-pc-pair").is_none());
}

#[gpui::test]
fn forget_asks_for_a_second_click(cx: &mut TestAppContext) {
    let (view, cx) = open_page(cx);
    set_saved(
        &view,
        cx,
        PeerSaved::Paired(Listed {
            host: "penso@box".into(),
            name: "m5max-ms".into(),
            paired: 1_700_000_000,
            paired_with: PairedWith::ScreenCode,
            peer_port: NonZeroU16::new(7879).unwrap(),
        }),
    );
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    let forget = cx.debug_bounds("remote-pc-forget").unwrap();
    cx.simulate_click(forget.center(), Modifiers::none());
    // One click only arms it: nothing runs and the pairing stays.
    assert_eq!(status(&view, cx), PeerStatus::Idle);
    view.read_with(cx, |view, _| {
        let page = host(view).remote_pc.as_ref().unwrap();
        assert!(page.forget_armed);
        assert!(matches!(page.saved, PeerSaved::Paired(_)));
    });
}
