#![allow(clippy::unwrap_used)]

use super::*;
use herdr_client::protocol::{
    CellData, FrameData, PaneSurfaceFrame, PaneSurfacePane, SurfaceGraphicsScene, SurfaceRect,
};

fn cell(ch: char) -> CellData {
    CellData {
        symbol: ch.into(),
        fg: 0,
        bg: 0,
        modifier: 0,
        skip: false,
        hyperlink: None,
    }
}

fn surface_with_text(boot_id: &str, text: &str) -> PaneSurfaceFrame {
    let lines: Vec<Vec<char>> = text.lines().map(|line| line.chars().collect()).collect();
    let width = lines.iter().map(Vec::len).max().unwrap_or(1).max(1) as u16;
    let height = lines.len().max(1) as u16;
    let mut cells = Vec::with_capacity(usize::from(width) * usize::from(height));
    for row in 0..usize::from(height) {
        let chars = lines.get(row);
        for col in 0..usize::from(width) {
            let ch = chars.and_then(|line| line.get(col).copied()).unwrap_or(' ');
            cells.push(cell(ch));
        }
    }
    let rect = SurfaceRect {
        x: 0,
        y: 0,
        width,
        height,
    };
    PaneSurfaceFrame {
        boot_id: boot_id.into(),
        projection_revision: 1,
        surface_revision: 1,
        frame: FrameData {
            cells,
            width,
            height,
            cursor: None,
            hyperlinks: Vec::new(),
            graphics: Vec::new(),
        },
        panes: vec![PaneSurfacePane {
            pane_id: "w0:p1".into(),
            content_revision: 1,
            rect,
            inner_rect: rect,
            scrollbar_rect: None,
            scroll: None,
            focused: true,
            mouse_reporting: false,
            sgr_pixel_mouse: false,
            alternate_screen_active: false,
            pixel_width: 400,
            pixel_height: 200,
        }],
        splits: Vec::new(),
        popup: None,
        graphics: SurfaceGraphicsScene::default(),
    }
}

#[gpui::test]
fn blocked_chat_shows_structured_choices_from_surface_and_refuses_stale(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "blocked");
    let screen = "\
Do you want to proceed?
❯ 1. Yes
  2. No
";
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let boot = view.live.snapshot.as_ref().unwrap().boot_id.clone();
            view.live.surface = Some(Arc::new(surface_with_text(&boot, screen)));
        })
    });
    tick(&view, cx);

    assert!(cx.debug_bounds("chat-blocked").is_some());
    assert!(cx.debug_bounds("chat-question").is_some());
    assert!(cx.debug_bounds("chat-choice-1").is_some());
    assert!(cx.debug_bounds("chat-choice-2").is_some());
    assert!(cx.debug_bounds("chat-answer").is_some());
    assert!(cx.debug_bounds("chat-send").is_none());

    // Answering with an outdated question triggers the refusal warning rather than sending keys.
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let target = view.chats.shown.clone().unwrap();
            view.answer_chat_prompt(
                &target,
                crate::agent_prompt::Choose {
                    question: vec!["Different question".into()],
                    number: 1,
                    label: "Yes".into(),
                    text: None,
                },
                false,
                cx,
            );
            let (flash, _) = view.flash.as_ref().unwrap();
            assert_eq!(
                flash.text.as_ref(),
                "The question changed; check the terminal."
            );
        })
    });
}
