use super::*;
use core::prelude::v1::test;
use gpui::{Modifiers, ScrollDelta, point, px};

fn wheel(delta: ScrollDelta, modifiers: Modifiers) -> ScrollEvent {
    ScrollEvent {
        delta,
        modifiers,
        ..ScrollEvent::default()
    }
}

fn notch(lines: f32) -> ScrollEvent {
    wheel(ScrollDelta::Lines(point(0., lines)), Modifiers::control())
}

fn swipe(pixels: f32) -> ScrollEvent {
    wheel(
        ScrollDelta::Pixels(point(px(0.), px(pixels))),
        Modifiers::control(),
    )
}

#[test]
fn only_ctrl_alone_zooms_and_only_when_on() {
    assert!(WheelZoom::wants(true, &notch(1.)));
    assert!(!WheelZoom::wants(false, &notch(1.)));
    let plain = wheel(ScrollDelta::Lines(point(0., 1.)), Modifiers::none());
    assert!(!WheelZoom::wants(true, &plain));
    let shifted = wheel(
        ScrollDelta::Lines(point(0., 1.)),
        Modifiers {
            control: true,
            shift: true,
            ..Modifiers::default()
        },
    );
    assert!(!WheelZoom::wants(true, &shifted));
}

#[test]
fn a_notch_is_a_step_up_in_and_down_out() {
    let mut zoom = WheelZoom::default();
    assert_eq!(zoom.steps(&notch(1.), px(20.)), 1);
    assert_eq!(zoom.steps(&notch(-2.), px(20.)), -2);
}

#[test]
fn small_deltas_add_up_and_a_reversal_starts_afresh() {
    let mut zoom = WheelZoom::default();
    assert_eq!(zoom.steps(&swipe(8.), px(20.)), 0);
    assert_eq!(zoom.steps(&swipe(8.), px(20.)), 0);
    assert_eq!(zoom.steps(&swipe(8.), px(20.)), 1);
    assert_eq!(zoom.steps(&swipe(-8.), px(20.)), 0);
    assert_eq!(zoom.steps(&swipe(-14.), px(20.)), -1);
}
