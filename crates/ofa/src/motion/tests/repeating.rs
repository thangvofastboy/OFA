use super::*;
use std::{cell::RefCell, rc::Rc};

/// Calls `repeating` and returns the frames it drew while building.
fn drawn(effects: bool) -> Vec<f32> {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let seen = frames.clone();
    let _element = repeating(
        gpui::div(),
        effects,
        "loader",
        Duration::from_secs(1),
        0.5,
        move |element, delta| {
            seen.borrow_mut().push(delta);
            element
        },
    );
    frames.take()
}

#[test]
fn under_power_saver_a_loader_is_its_rest_frame_drawn_once() {
    assert_eq!(drawn(false), [0.5]);
}

#[test]
fn with_effects_on_a_loader_animates_when_painted_not_when_built() {
    assert!(drawn(true).is_empty());
}
