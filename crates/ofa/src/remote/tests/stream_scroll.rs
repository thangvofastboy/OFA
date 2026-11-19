use crate::remote::{
    screen::{MAX_WHEEL_EVENTS, scroll_events},
    stream::pause,
};
use herdr_client::protocol::{
    ClientMouseKind, ClientMousePosition, ClientPaneInputEvent, SurfaceRect,
};
use std::time::{Duration, Instant};

#[test]
fn the_feed_samples_faster_just_after_a_scroll_then_returns_to_its_tick() {
    let tick = Duration::from_millis(200);
    let now = Instant::now();
    assert_eq!(pause(tick, None, now), tick);
    assert!(pause(tick, Some(now), now) < tick);
    assert_eq!(pause(tick, Some(now), now + Duration::from_secs(5)), tick);
    // A tick already shorter than the scroll pace is kept.
    assert_eq!(pause(Duration::ZERO, Some(now), now), Duration::ZERO);
}

fn wheel(kind: ClientMouseKind, lines: u16) -> ClientPaneInputEvent {
    ClientPaneInputEvent::Mouse {
        kind,
        position: ClientMousePosition::Cell {
            column: 40,
            row: 12,
        },
        geometry: None,
        modifiers: 0,
        lines,
    }
}

const RECT: SurfaceRect = SurfaceRect {
    x: 3,
    y: 1,
    width: 80,
    height: 24,
};

#[test]
fn a_pane_without_mouse_reporting_gets_one_counted_wheel_event() {
    assert_eq!(
        scroll_events(RECT, false, 300),
        [wheel(ClientMouseKind::ScrollUp, 300)]
    );
    assert_eq!(
        scroll_events(RECT, false, -7),
        [wheel(ClientMouseKind::ScrollDown, 7)]
    );
}

#[test]
fn a_mouse_reporting_pane_gets_one_line_wheel_events_up_to_the_cap() {
    assert_eq!(
        scroll_events(RECT, true, 3),
        vec![wheel(ClientMouseKind::ScrollUp, 1); 3]
    );
    assert_eq!(
        scroll_events(RECT, true, -1),
        [wheel(ClientMouseKind::ScrollDown, 1)]
    );
    let cap = usize::from(MAX_WHEEL_EVENTS);
    assert_eq!(
        scroll_events(RECT, true, i16::MIN),
        vec![wheel(ClientMouseKind::ScrollDown, 1); cap]
    );
    assert_eq!(scroll_events(RECT, true, 5000).len(), cap);
}
