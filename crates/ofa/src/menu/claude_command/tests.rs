//! A catalog command typed into the focused Claude pane from the palette:
//! the words, then Enter after the delay, only into Claude, and only after
//! the question when the command changes or removes something.
#![allow(clippy::unwrap_used)]

use super::{Error, Page};
use crate::{
    HerdrWindow,
    agent_notes::SUBMIT_DELAY,
    claude_commands::{self, Danger, Refusal, Row, TypingLock},
    remote::ClaudeFailure,
    sidebar::layout_tests::fixture_window,
    window::MockPeer,
};
use gpui::{KeyDownEvent, PlatformInput, TestAppContext, VisualTestContext};
use herdr_client::protocol::{AgentStatus, ClientMessage, ClientPaneInputEvent};
use std::sync::Arc;

const PANE: &str = "w1:p1";

fn row(id: &str) -> &'static Row {
    claude_commands::find(id).unwrap()
}

/// A row that needs nothing filled in and removes or replaces something.
fn destructive() -> &'static Row {
    claude_commands::all()
        .find(|row| row.slots.is_empty() && !row.is_custom() && row.danger() == Danger::Destructive)
        .unwrap()
}

/// A window on the mock daemon whose focused pane holds Claude in `status`.
fn window(
    cx: &mut TestAppContext,
    status: AgentStatus,
) -> (gpui::Entity<HerdrWindow>, &mut VisualTestContext, MockPeer) {
    let peer = MockPeer::new();
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            peer.prepare(view, cx);
            set_status(view, status);
        })
    });
    (view, cx, peer)
}

fn set_status(view: &mut HerdrWindow, status: AgentStatus) {
    let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
    snapshot.agents[0].agent_status = status;
}

/// The next input typed into a pane, skipping the traffic a window sends on
/// its own.
fn next_input(peer: &mut MockPeer) -> Vec<ClientPaneInputEvent> {
    loop {
        if let ClientMessage::ClientShellPaneInput { pane_id, events } = peer.receive() {
            assert_eq!(pane_id, PANE);
            return events;
        }
    }
}

/// Asserts nothing was typed before this point: the next input is a
/// sentinel sent now.
fn nothing_typed(peer: &mut MockPeer) {
    let sentinel = ClientPaneInputEvent::TextCommit("sentinel".into());
    peer.client
        .handle
        .send_input("boot-v1", PANE, [sentinel.clone()])
        .unwrap();
    assert_eq!(next_input(peer), vec![sentinel]);
}

fn words(text: &str) -> Vec<ClientPaneInputEvent> {
    vec![ClientPaneInputEvent::TextCommit(text.into())]
}

fn run(view: &gpui::Entity<HerdrWindow>, row: &'static Row, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let prepared = view
                .prepare_claude_command(row, &[], view.selected_host_id(), Some(PANE))
                .unwrap();
            view.run_claude_command(prepared, window, cx).unwrap();
        })
    });
}

/// Sizes the mock surface as the drawn window asked, as the daemon would
/// answer, so the window takes input again.
fn settle(view: &gpui::Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    view.update(cx, |view, _| {
        let size = view.options.surface_size;
        let surface = Arc::make_mut(view.live.surface.as_mut().unwrap());
        surface.frame.width = size.cols;
        surface.frame.height = size.rows;
    });
}

fn typing_lock(cx: &mut VisualTestContext) -> TypingLock {
    cx.update(|_, cx| cx.default_global::<TypingLock>().clone())
}

fn after_the_delay(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(SUBMIT_DELAY);
    cx.run_until_parked();
}

#[gpui::test]
fn the_words_then_enter_reach_the_claude_pane(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    run(&view, row("profile.list"), cx);
    assert_eq!(next_input(&mut peer), words("/profile list"));
    after_the_delay(cx);
    assert_eq!(next_input(&mut peer), vec![crate::menu::enter_key()]);
}

#[gpui::test]
fn a_pane_without_claude_or_waiting_on_a_question_is_refused(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Blocked);
    let refused = |view: &gpui::Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        view.update(cx, |view, _| {
            view.prepare_claude_command(
                row("profile.list"),
                &[],
                view.selected_host_id(),
                Some(PANE),
            )
            .unwrap_err()
        })
    };
    let blocked = refused(&view, cx);
    assert!(
        matches!(
            blocked,
            Error::Pane(ClaudeFailure::Refused(Refusal::AgentBlocked))
        ),
        "{blocked:?}"
    );
    view.update(cx, |view, _| {
        set_status(view, AgentStatus::Idle);
        let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot.agents[0].agent = Some("codex".into());
    });
    let codex = refused(&view, cx);
    assert!(
        matches!(
            codex,
            Error::Pane(ClaudeFailure::Refused(Refusal::NotClaude))
        ),
        "{codex:?}"
    );
    let none = view.update(cx, |view, _| {
        view.prepare_claude_command(row("profile.list"), &[], view.selected_host_id(), None)
            .unwrap_err()
    });
    assert!(matches!(none, Error::NoPane), "{none:?}");
    nothing_typed(&mut peer);
}

#[gpui::test]
fn a_restart_between_the_words_and_enter_sends_no_enter(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    run(&view, row("profile.list"), cx);
    assert_eq!(next_input(&mut peer), words("/profile list"));
    let lock = typing_lock(cx);
    assert!(lock.try_hold().is_none(), "held until Enter");
    // Herdr restarted and reused the pane id: the words are in the old
    // pane, so the new one gets no Enter.
    view.update(cx, |view, _| {
        let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot.boot_id = "boot-v2".into();
    });
    after_the_delay(cx);
    view.update(cx, |view, _| assert!(view.flash.is_some()));
    nothing_typed(&mut peer);
    // The failed Enter let the lock go.
    assert!(lock.try_hold().is_some());
}

#[gpui::test]
fn a_command_that_removes_something_types_nothing_until_confirmed(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    let row = destructive();
    run(&view, row, cx);
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeCommand));
        let question = view.menu.claude_command.as_ref().unwrap();
        assert_eq!(question.prepared.rendered.text, row.template);
        assert_eq!(question.prepared.place.tab, "main");
    });
    nothing_typed(&mut peer);

    settle(&view, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.confirm_claude_command(window, cx)));
    view.update(cx, |view, _| {
        let error = view
            .menu
            .claude_command
            .as_ref()
            .map(|question| question.error.clone());
        assert_eq!(view.menu.page, None, "{error:?}");
    });
    assert_eq!(next_input(&mut peer), words(row.template));
    after_the_delay(cx);
    assert_eq!(next_input(&mut peer), vec![crate::menu::enter_key()]);
}

#[gpui::test]
fn a_restart_while_the_question_is_open_types_nothing(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    run(&view, destructive(), cx);
    view.update(cx, |view, _| {
        let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot.boot_id = "boot-v2".into();
    });
    cx.update(|window, cx| view.update(cx, |view, cx| view.confirm_claude_command(window, cx)));
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeCommand));
        let question = view.menu.claude_command.as_ref().unwrap();
        assert!(question.error.is_some());
    });
    nothing_typed(&mut peer);
}

#[gpui::test]
fn a_command_that_opens_on_the_computer_is_refused_for_an_ssh_host(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    let opens = claude_commands::all()
        .find(|row| row.slots.is_empty() && row.host_desktop())
        .unwrap();
    // The mock daemon is an SSH host.
    let refused = view.update(cx, |view, _| {
        view.prepare_claude_command(opens, &[], view.selected_host_id(), Some(PANE))
            .unwrap_err()
    });
    assert!(matches!(refused, Error::HostDesktop), "{refused:?}");
    nothing_typed(&mut peer);
}

#[gpui::test]
fn a_held_enter_does_not_confirm_the_question(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    run(&view, destructive(), cx);
    // The Enter that chose the row, still held, does not confirm it.
    cx.update(|window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: crate::host_keys::parse("enter").unwrap(),
                is_held: true,
                prefer_character_input: false,
            }),
            cx,
        );
    });
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeCommand));
    });
    nothing_typed(&mut peer);

    // A fresh press reaches the question and confirms it.
    settle(&view, cx);
    cx.update(|window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: crate::host_keys::parse("enter").unwrap(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
    });
    view.update(cx, |view, _| {
        let error = view
            .menu
            .claude_command
            .as_ref()
            .map(|question| question.error.clone());
        assert_eq!(view.menu.page, None, "{error:?}");
    });
    assert_eq!(next_input(&mut peer), words(destructive().template));
}

#[gpui::test]
fn a_command_while_another_is_typed_types_nothing(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    // The phone, say, is between its words and its Enter.
    let held = typing_lock(cx).try_hold().unwrap();
    let busy = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let prepared = view
                .prepare_claude_command(
                    row("profile.list"),
                    &[],
                    view.selected_host_id(),
                    Some(PANE),
                )
                .unwrap();
            view.run_claude_command(prepared, window, cx).unwrap_err()
        })
    });
    assert!(matches!(busy, Error::Busy), "{busy:?}");
    nothing_typed(&mut peer);
    drop(held);
    run(&view, row("profile.list"), cx);
    assert_eq!(next_input(&mut peer), words("/profile list"));
}

mod form;
mod in_pane;
mod wrap;
