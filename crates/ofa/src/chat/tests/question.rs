//! The question card of a blocked chat: shown for a readable menu, the old
//! button otherwise, and a tap's keys sent in order, once per screen.
use super::super::question::Error;
use super::*;
use crate::{
    agent_prompt::{self, Plan},
    window::MockPeer,
};
use gpui::Modifiers;
use herdr_client::protocol::{
    CellData, ClientKeyCode, ClientMessage, FrameData, PaneSurfaceFrame, PaneSurfacePane,
    SurfaceRect,
};

const BOOT: &str = "boot-v1";
const WIDTH: u16 = 60;
const APPROVAL: &[&str] = &[
    "Bash command",
    "  cargo test",
    "Do you want to proceed?",
    "❯ 1. Yes",
    "  2. Yes, and don't ask again for cargo",
    "  3. No",
];

/// The focused tab's surface with `lines` in the agent's pane `w0:p1`.
fn surface(lines: &[&str], content_revision: u64) -> Arc<PaneSurfaceFrame> {
    let height = u16::try_from(lines.len()).unwrap();
    let cells = lines
        .iter()
        .flat_map(|line| {
            let mut symbols: Vec<String> = line.chars().map(String::from).collect();
            symbols.resize(usize::from(WIDTH), " ".to_owned());
            symbols
        })
        .map(|symbol| CellData {
            symbol,
            fg: 0,
            bg: 0,
            modifier: 0,
            skip: false,
            hyperlink: None,
        })
        .collect();
    let rect = SurfaceRect {
        x: 0,
        y: 0,
        width: WIDTH,
        height,
    };
    Arc::new(PaneSurfaceFrame {
        boot_id: BOOT.into(),
        projection_revision: 1,
        surface_revision: content_revision,
        frame: FrameData {
            width: WIDTH,
            height,
            cells,
            cursor: None,
            hyperlinks: vec![],
            graphics: vec![],
        },
        panes: vec![PaneSurfacePane {
            pane_id: "w0:p1".into(),
            content_revision,
            rect,
            inner_rect: rect,
            scrollbar_rect: None,
            scroll: None,
            focused: true,
            mouse_reporting: false,
            sgr_pixel_mouse: false,
            alternate_screen_active: false,
            pixel_width: 600,
            pixel_height: 120,
        }],
        splits: vec![],
        popup: None,
        graphics: Default::default(),
    })
}

/// A blocked chat whose pane shows `lines`, on `peer`'s connection if any.
fn blocked<'a>(
    cx: &'a mut TestAppContext,
    home: &Path,
    lines: &[&str],
    peer: Option<&MockPeer>,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    session(
        home,
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home, Interface::App, "blocked");
    let shown = surface(lines, 1);
    let handle = peer.map(|peer| peer.client.handle.clone());
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            Arc::make_mut(view.live.snapshot.as_mut().unwrap()).boot_id = BOOT.into();
            view.live.surface = Some(shown);
            if let Some(handle) = handle {
                view.endpoints[view.selected_endpoint].connection.handle = Some(handle);
            }
        })
    });
    tick(&view, cx);
    (view, cx)
}

/// The next input typed into a pane, skipping the resize and focus traffic
/// a drawn window sends on its own.
fn next_pane_input(peer: &mut MockPeer) -> ClientMessage {
    loop {
        let message = peer.receive();
        if matches!(message, ClientMessage::ClientShellPaneInput { .. }) {
            return message;
        }
    }
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
}

#[gpui::test]
fn a_readable_menu_shows_as_a_card_with_its_choices(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let (_view, cx) = blocked(cx, home.path(), APPROVAL, None);
    assert!(cx.debug_bounds("chat-question").is_some());
    for choice in ["chat-choice-1", "chat-choice-2", "chat-choice-3"] {
        assert!(cx.debug_bounds(choice).is_some(), "{choice}");
    }
    assert!(cx.debug_bounds("chat-blocked").is_none());
    // The terminal stays a tap away.
    assert!(cx.debug_bounds("chat-answer").is_some());
}

#[gpui::test]
fn without_a_menu_the_terminal_button_stays(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let answer = ["Steps:", "1. Build it", "2. Test it"];
    let (_view, cx) = blocked(cx, home.path(), &answer, None);
    assert!(cx.debug_bounds("chat-question").is_none());
    assert!(cx.debug_bounds("chat-blocked").is_some());
    assert!(cx.debug_bounds("chat-answer").is_some());
}

#[gpui::test]
fn a_tap_without_a_connection_says_so(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let (view, cx) = blocked(cx, home.path(), APPROVAL, None);
    click("chat-choice-1", cx);
    view.read_with(cx, |view, _| {
        let (flash, _) = view.flash.as_ref().unwrap();
        assert_eq!(flash.text.as_ref(), Error::NotConnected.to_string());
        assert!(view.chats.answered.is_none());
    });
}

#[gpui::test]
fn a_tap_sends_the_keys_in_order_once_per_screen(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let mut peer = MockPeer::new();
    let (view, cx) = blocked(cx, home.path(), APPROVAL, Some(&peer));
    click("chat-choice-2", cx);
    let keys = agent_prompt::messages(Plan::Keys(vec![ClientKeyCode::Down, ClientKeyCode::Enter]));
    assert_eq!(
        next_pane_input(&mut peer),
        ClientMessage::ClientShellPaneInput {
            pane_id: "w0:p1".into(),
            events: keys[0].clone(),
        }
    );
    // The same screen tapped again presses nothing: the first keys may not
    // have reached the agent yet.
    click("chat-choice-3", cx);
    view.read_with(cx, |view, _| {
        let (flash, _) = view.flash.as_ref().unwrap();
        assert_eq!(flash.text.as_ref(), Error::Answered.to_string());
    });
}

#[gpui::test]
fn a_menu_that_changed_under_the_card_is_refused(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let peer = MockPeer::new();
    let (view, cx) = blocked(cx, home.path(), APPROVAL, Some(&peer));
    // The pane now asks about another command; the card was not read again.
    let other: Vec<&str> = APPROVAL
        .iter()
        .map(|line| {
            if *line == "  cargo test" {
                "  rm -rf build"
            } else {
                line
            }
        })
        .collect();
    let changed = surface(&other, 2);
    cx.update(|_, cx| view.update(cx, |view, _| view.live.surface = Some(changed)));
    click("chat-choice-1", cx);
    view.read_with(cx, |view, _| {
        let (flash, _) = view.flash.as_ref().unwrap();
        assert_eq!(
            flash.text.as_ref(),
            Error::Answer(agent_prompt::Error::Changed).to_string()
        );
        assert!(view.chats.answered.is_none());
    });
}

/// A long menu scrolls inside the card, so in a short window the way to the
/// terminal is still on screen rather than pushed below it.
#[gpui::test]
fn a_long_menu_scrolls_and_keeps_the_terminal_button_on_screen(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let choices: Vec<String> = (1..=9)
        .map(|number| {
            let mark = if number == 1 { '❯' } else { ' ' };
            format!("{mark} {number}. Choice {number}")
        })
        .collect();
    let mut lines = vec!["Context one", "Context two", "Context three", "Pick one?"];
    lines.extend(choices.iter().map(String::as_str));
    let (view, cx) = blocked(cx, home.path(), &lines, None);
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(360.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("chat-choice-1").is_some());
    let answer = cx.debug_bounds("chat-answer").unwrap();
    assert!(answer.bottom() <= gpui::px(360.), "{answer:?}");
    let line = view.read_with(cx, |view, _| view.config.ui.line_height());
    let menu = cx.debug_bounds("chat-question-menu").unwrap();
    assert!(menu.size.height <= gpui::px(line * 10. + 1.), "{menu:?}");
}

/// Enter in the composer under a card answers its choice that takes words
/// with what was typed, as a click on that choice would; it sends no message.
#[gpui::test]
fn enter_answers_the_typed_choice_with_the_composer_text(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let mut peer = MockPeer::new();
    let menu = [
        "Bash command",
        "  cargo test",
        "Do you want to proceed?",
        "❯ 1. Yes",
        "  2. No",
        "  3. Type something.",
    ];
    let (view, cx) = blocked(cx, home.path(), &menu, Some(&peer));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let composer = view.chats.composer.clone().unwrap();
            composer.update(cx, |input, cx| input.set_text("use nextest", cx));
            view.send_chat(cx);
        })
    });
    let words = agent_prompt::messages(Plan::Words {
        moves: vec![ClientKeyCode::Down, ClientKeyCode::Down],
        text: "use nextest".into(),
    });
    assert_eq!(
        next_pane_input(&mut peer),
        ClientMessage::ClientShellPaneInput {
            pane_id: "w0:p1".into(),
            events: words[0].clone(),
        }
    );
    view.read_with(cx, |view, cx| {
        let composer = view.chats.composer.as_ref().unwrap();
        assert!(composer.read(cx).text().is_empty());
        let target = view.chats.shown.as_ref().unwrap();
        assert!(view.chats.chats[&target.key].sending.is_empty());
    });
}
