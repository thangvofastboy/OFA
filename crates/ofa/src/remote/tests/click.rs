//! A phone's tap: the UTF-16 offset into a row's shown text mapped back to the
//! daemon's column, refused when the row has changed since the phone drew it,
//! then clicked in the pane under it through `/api/terminal/click`.
use super::terminal::{KEY, LAN, fixture, keyed, open, request, with_key};
use crate::remote::{
    config::Settings,
    http::Method,
    screen::{Reason, aim, click_answer, format_revision, revision_pane},
    terminal::{Spot, column_at},
};
use crate::terminal::InputTarget;
use herdr_client::protocol::{
    CellData, ClientMouseButton, ClientMouseKind, ClientMousePosition, ClientPaneInputEvent,
    ClientShellPopupSurface, FrameData, PaneSurfaceFrame, PaneSurfacePane, SurfaceRect,
};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr};

/// One row per string; `""` is a wide character's continuation cell.
fn frame(rows: &[&[&str]]) -> FrameData {
    let width = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    let cells = rows
        .iter()
        .flat_map(|row| {
            (0..width).map(|x| {
                let symbol = row.get(x).copied().unwrap_or(" ");
                CellData {
                    symbol: symbol.to_owned(),
                    fg: 0,
                    bg: 0,
                    modifier: 0,
                    skip: symbol.is_empty(),
                    hyperlink: None,
                }
            })
        })
        .collect();
    FrameData {
        cells,
        width: u16::try_from(width).unwrap(),
        height: u16::try_from(rows.len()).unwrap(),
        cursor: None,
        hyperlinks: Vec::new(),
        graphics: Vec::new(),
    }
}

#[test]
fn an_ascii_offset_is_its_column_on_the_tapped_row() {
    let frame = frame(&[&["$", " ", "l", "s"], &["o", "k"]]);

    assert_eq!(column_at(&frame, 0, 2, "$ ls"), Spot::Column(2));
    assert_eq!(column_at(&frame, 1, 1, "ok"), Spot::Column(1));
}

#[test]
fn wide_characters_skip_their_continuation_cells() {
    let frame = frame(&[&["日", "", "本", "", "a"]]);

    assert_eq!(column_at(&frame, 0, 0, "日本a"), Spot::Column(0));
    assert_eq!(column_at(&frame, 0, 1, "日本a"), Spot::Column(2));
    assert_eq!(column_at(&frame, 0, 2, "日本a"), Spot::Column(4));
}

#[test]
fn an_emoji_counts_as_two_utf16_units() {
    let frame = frame(&[&["📋", "", "x"]]);

    assert_eq!(column_at(&frame, 0, 0, "📋x"), Spot::Column(0));
    assert_eq!(column_at(&frame, 0, 1, "📋x"), Spot::Column(0));
    assert_eq!(column_at(&frame, 0, 2, "📋x"), Spot::Column(2));
}

#[test]
fn a_control_character_is_matched_as_the_space_the_phone_shows() {
    let frame = frame(&[&["a", "\t", "b"]]);

    assert_eq!(column_at(&frame, 0, 2, "a b"), Spot::Column(2));
    assert_eq!(column_at(&frame, 0, 2, "a\tb"), Spot::Changed);
}

#[test]
fn an_empty_drawn_cell_is_one_space() {
    let mut frame = frame(&[&["a", "", "b"]]);
    frame.cells[1].skip = false;

    assert_eq!(column_at(&frame, 0, 1, "a b"), Spot::Column(1));
    assert_eq!(column_at(&frame, 0, 2, "a b"), Spot::Column(2));
}

#[test]
fn a_row_that_changed_since_the_phone_drew_it_is_refused() {
    let frame = frame(&[&["l", "s", " ", "-", "l", "a"], &["o", "k"]]);

    assert_eq!(column_at(&frame, 0, 1, "ls -lb"), Spot::Changed);
    // Only the tapped row is compared, so other rows may change freely.
    assert_eq!(column_at(&frame, 1, 0, "ok"), Spot::Column(0));
}

#[test]
fn trailing_spaces_on_either_side_are_ignored() {
    let frame = frame(&[&["a", "b", " ", " "]]);

    // The phone pads spaces past the end to draw its cursor.
    assert_eq!(column_at(&frame, 0, 1, "ab     "), Spot::Column(1));
    assert_eq!(column_at(&frame, 0, 3, "ab"), Spot::Column(3));
    assert_eq!(column_at(&frame, 0, 5, "ab     "), Spot::Outside);
}

#[test]
fn a_row_or_offset_out_of_range_is_outside() {
    let frame = frame(&[&["a", "b"]]);

    assert_eq!(column_at(&frame, 1, 0, ""), Spot::Outside);
    assert_eq!(column_at(&frame, 0, 2, "ab"), Spot::Outside);
    assert_eq!(column_at(&frame, 0, u32::MAX, "ab"), Spot::Outside);
}

const CLICK: &str = "/api/terminal/click";

/// The revisions `screen` gives the whole tab and the `program` pane alone.
const WHOLE: &str = "1:1:0:";
const PROGRAM: &str = "1:1:0:program";

fn tap() -> Value {
    json!({ "row": 3, "offset": 2, "text": "$ ls", "revision": WHOLE })
}

#[test]
fn a_click_is_refused_while_the_terminal_is_off() {
    let f = fixture(Settings::default());
    let token = f.pair();
    let (status, body) = f.send(&request(Method::Post, CLICK, Some(&token), Some(&tap())));
    assert_eq!(status, 403);
    assert_eq!(body["error"], "terminal_disabled");
    assert!(f.echo.clicked.lock().unwrap().is_empty());
}

#[test]
fn a_click_on_a_local_network_needs_a_secret_key_set() {
    let f = fixture(open(LAN));
    let token = f.pair();
    let (status, body) = f.send(&request(Method::Post, CLICK, Some(&token), Some(&tap())));
    assert_eq!(status, 403);
    assert_eq!(body["error"], "terminal_network");
    assert!(f.echo.clicked.lock().unwrap().is_empty());
}

#[test]
fn a_click_needs_the_right_secret_key() {
    let f = fixture(keyed(LAN));
    let token = f.pair();
    let click = || request(Method::Post, CLICK, Some(&token), Some(&tap()));
    for refused in [click(), with_key(click(), "wrong-wrong-wrong-x")] {
        let (status, body) = f.send(&refused);
        assert_eq!((status, &body["error"]), (403, &json!("terminal_secret")));
    }
    assert!(f.echo.clicked.lock().unwrap().is_empty());
    assert_eq!(f.send(&with_key(click(), KEY)).0, 200);
    assert_eq!(f.echo.clicked.lock().unwrap().len(), 1);
}

#[test]
fn wrong_secret_keys_on_clicks_lock_the_api_out() {
    let f = fixture(keyed(LAN));
    let token = f.pair();
    let click = || request(Method::Post, CLICK, Some(&token), Some(&tap()));
    for _ in 0..10 {
        f.send(&with_key(click(), "guess-guess-guess-1"));
    }
    assert_eq!(f.send(&with_key(click(), KEY)).0, 429);
    assert!(f.echo.clicked.lock().unwrap().is_empty());
}

#[test]
fn a_bad_click_body_is_refused_before_the_app() {
    let f = fixture(open(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let token = f.pair();
    let long = "a".repeat(4097);
    let long_revision = "1".repeat(257);
    for body in [
        json!({ "row": 500, "offset": 0, "text": "", "revision": WHOLE }),
        json!({ "row": -1, "offset": 0, "text": "", "revision": WHOLE }),
        json!({ "row": 1.5, "offset": 0, "text": "", "revision": WHOLE }),
        json!({ "row": "3", "offset": 0, "text": "", "revision": WHOLE }),
        json!({ "offset": 0, "text": "", "revision": WHOLE }),
        json!({ "row": 0, "offset": 4097, "text": "", "revision": WHOLE }),
        json!({ "row": 0, "offset": -1, "text": "", "revision": WHOLE }),
        json!({ "row": 0, "text": "", "revision": WHOLE }),
        json!({ "row": 0, "offset": 0, "revision": WHOLE }),
        json!({ "row": 0, "offset": 0, "text": 5, "revision": WHOLE }),
        json!({ "row": 0, "offset": 0, "text": long, "revision": WHOLE }),
        json!({ "row": 0, "offset": 0, "text": "" }),
        json!({ "row": 0, "offset": 0, "text": "", "revision": 5 }),
        json!({ "row": 0, "offset": 0, "text": "", "revision": long_revision }),
        json!([3, 2, "$ ls", WHOLE]),
    ] {
        let (status, answer) = f.send(&request(Method::Post, CLICK, Some(&token), Some(&body)));
        assert_eq!(
            (status, &answer["error"]),
            (400, &json!("bad_request")),
            "{body}"
        );
    }
    assert!(f.echo.clicked.lock().unwrap().is_empty());
}

#[test]
fn a_click_is_post_only() {
    let f = fixture(open(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let token = f.pair();
    let (status, body) = f.send(&request(Method::Get, CLICK, Some(&token), None));
    assert_eq!((status, &body["error"]), (405, &json!("method")));
}

#[test]
fn a_good_click_reaches_the_app_with_its_values() {
    let f = fixture(open(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let token = f.pair();
    let (status, body) = f.send(&request(Method::Post, CLICK, Some(&token), Some(&tap())));
    assert_eq!((status, body), (200, json!({ "queued": true })));
    let longest = "a".repeat(4096);
    let revision = "1".repeat(256);
    let edge = json!({ "row": 499, "offset": 4096, "text": longest, "revision": revision });
    let mut focused = request(Method::Post, CLICK, Some(&token), Some(&edge));
    focused
        .headers
        .push(("x-ofa-pane".to_owned(), "focused".to_owned()));
    assert_eq!(f.send(&focused).0, 200);
    assert_eq!(
        *f.echo.clicked.lock().unwrap(),
        vec![
            (3, 2, "$ ls".to_owned(), WHOLE.to_owned(), false),
            (499, 4096, longest, revision, true),
        ]
    );
}

#[test]
fn a_click_answers_queued_or_why_not() {
    assert_eq!(click_answer(Ok(())), json!({ "queued": true }));
    for (reason, text) in [
        (Reason::Changed, "changed"),
        (Reason::NoMouse, "no_mouse"),
        (Reason::Outside, "outside"),
        (Reason::Popup, "popup"),
    ] {
        assert_eq!(
            click_answer(Err(reason)),
            json!({ "queued": false, "reason": text })
        );
    }
}

fn pane(id: &str, inner_rect: SurfaceRect, mouse_reporting: bool) -> PaneSurfacePane {
    PaneSurfacePane {
        pane_id: id.to_owned(),
        content_revision: 0,
        rect: inner_rect,
        inner_rect,
        scrollbar_rect: None,
        scroll: None,
        focused: false,
        mouse_reporting,
        sgr_pixel_mouse: false,
        alternate_screen_active: false,
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// A 14 by 8 tab: a plain shell on the left, and a mouse-reporting program
/// focused in the bottom right, from column 10 and row 5, showing `abcd` on
/// its third row. Above it, columns 10 to 13 belong to no pane.
fn tab() -> PaneSurfaceFrame {
    let mut rows = vec![vec![" "; 14]; 8];
    rows[7][10..14].copy_from_slice(&["a", "b", "c", "d"]);
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    let rect = |x, y, width, height| SurfaceRect {
        x,
        y,
        width,
        height,
    };
    let mut program = pane("program", rect(10, 5, 4, 3), true);
    program.focused = true;
    PaneSurfaceFrame {
        boot_id: "boot".to_owned(),
        projection_revision: 1,
        surface_revision: 1,
        frame: frame(&rows),
        panes: vec![pane("shell", rect(0, 0, 10, 8), false), program],
        splits: Vec::new(),
        popup: None,
        graphics: Default::default(),
    }
}

fn press_and_release(column: u16, row: u16) -> [ClientPaneInputEvent; 2] {
    [
        ClientMouseKind::Down(ClientMouseButton::Left),
        ClientMouseKind::Up(ClientMouseButton::Left),
    ]
    .map(|kind| ClientPaneInputEvent::Mouse {
        kind,
        position: ClientMousePosition::Cell { column, row },
        geometry: None,
        modifiers: 0,
        lines: 1,
    })
}

#[test]
fn a_tap_clicks_the_same_cell_of_the_whole_tab_or_the_focused_pane() {
    let tab = tab();
    let clicked = Ok((
        InputTarget::Pane("program".to_owned()),
        press_and_release(2, 2),
    ));

    assert_eq!(aim(&tab, 7, 12, "          abcd", WHOLE, false), clicked);
    assert_eq!(aim(&tab, 2, 2, "abcd", PROGRAM, true), clicked);
}

#[test]
fn without_a_focused_pane_the_tap_is_on_the_whole_tab() {
    let mut tab = tab();
    tab.panes[1].focused = false;

    assert_eq!(
        aim(&tab, 7, 12, "          abcd", WHOLE, true),
        Ok((
            InputTarget::Pane("program".to_owned()),
            press_and_release(2, 2),
        ))
    );
}

#[test]
fn a_tap_clicks_nothing_where_it_cannot_land_or_be_read() {
    let tab = tab();
    let whole = |row, offset, text| aim(&tab, row, offset, text, WHOLE, false);
    let pane = |row, offset, text| aim(&tab, row, offset, text, PROGRAM, true);

    assert_eq!(whole(7, 3, "          abcd"), Err(Reason::NoMouse));
    assert_eq!(whole(0, 12, ""), Err(Reason::Outside));
    assert_eq!(pane(2, 9, "abcd"), Err(Reason::Outside));
    assert_eq!(pane(2, 2, "abce"), Err(Reason::Changed));
}

#[test]
fn a_pane_only_tap_after_focus_moved_clicks_nothing() {
    let mut tab = tab();
    let shell = "1:1:0:shell";

    // The phone drew the shell; the program has focus now.
    assert_eq!(aim(&tab, 2, 2, "abcd", shell, true), Err(Reason::Changed));
    // The phone drew the program; now no pane has focus.
    tab.panes[1].focused = false;
    assert_eq!(aim(&tab, 2, 2, "abcd", PROGRAM, true), Err(Reason::Changed));
    // A pane's rows tapped after pane-only was turned off are not the tab's.
    assert_eq!(
        aim(&tab, 7, 12, "          abcd", shell, false),
        Err(Reason::Changed)
    );
    // The whole tab is the same whichever pane has focus.
    assert!(aim(&tab, 7, 12, "          abcd", WHOLE, false).is_ok());
}

#[test]
fn a_tap_under_a_popup_clicks_nothing() {
    let mut tab = tab();
    tab.popup = Some(Box::new(ClientShellPopupSurface {
        terminal_id: "popup".to_owned(),
        title: String::new(),
        width: None,
        height: None,
        frame: frame(&[&["x"]]),
        mouse_reporting: true,
        sgr_pixel_mouse: false,
        pixel_width: 0,
        pixel_height: 0,
    }));

    assert_eq!(aim(&tab, 2, 2, "abcd", PROGRAM, true), Err(Reason::Popup));
}

#[test]
fn five_part_revisions_with_scroll_offset_and_colons_route_taps_to_the_pane() {
    let whole_rev = format_revision(7, 11, 0xabcd, "", 0);
    let scrolled_whole_rev = format_revision(7, 11, 0xabcd, "", 42);
    let pane_rev = format_revision(7, 11, 0xabcd, "program", 0);
    let colon_pane_rev = format_revision(7, 11, 0xabcd, "host:9:pane-1", 15);

    assert_eq!(revision_pane(&whole_rev), Some(""));
    assert_eq!(revision_pane(&scrolled_whole_rev), Some(""));
    assert_eq!(revision_pane(&pane_rev), Some("program"));
    assert_eq!(revision_pane(&colon_pane_rev), Some("host:9:pane-1"));
    assert_eq!(revision_pane("malformed"), None);

    let tab = tab();
    let expected = Ok((
        InputTarget::Pane("program".to_owned()),
        press_and_release(2, 2),
    ));
    assert_eq!(
        aim(&tab, 7, 12, "          abcd", &whole_rev, false),
        expected
    );
    assert_eq!(
        aim(&tab, 7, 12, "          abcd", &scrolled_whole_rev, false),
        expected
    );
    assert_eq!(aim(&tab, 2, 2, "abcd", &pane_rev, true), expected);

    // Moving focus to another pane with a 5-part revision is still rejected as Changed.
    let stale_shell_rev = format_revision(7, 11, 0xabcd, "shell", 3);
    assert_eq!(
        aim(&tab, 2, 2, "abcd", &stale_shell_rev, true),
        Err(Reason::Changed)
    );
}
