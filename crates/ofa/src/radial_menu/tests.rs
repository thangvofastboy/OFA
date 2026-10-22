use super::*;

#[test]
fn default_wheel_has_eight_sectors() {
    let wheel = RadialWheel::new(500.0, 500.0);
    assert_eq!(wheel.actions.len(), 8);
    assert_eq!(wheel.inner_deadzone_radius, 30.0);
    assert_eq!(wheel.outer_radius, 140.0);
}

#[test]
fn deadzone_and_outer_bounds_return_none() {
    let wheel = RadialWheel::new(500.0, 500.0);

    // Exact center is deadzone
    assert_eq!(wheel.hit_test_sector(500.0, 500.0), None);
    // 10px offset is within 30px deadzone
    assert_eq!(wheel.hit_test_sector(510.0, 500.0), None);
    // 300px offset is outside 140px outer radius
    assert_eq!(wheel.hit_test_sector(800.0, 500.0), None);
}

#[test]
fn directional_sector_hit_testing() {
    let wheel = RadialWheel::new(500.0, 500.0);

    // North (dy = -80): sector 0 (split_right)
    assert_eq!(wheel.hit_test_sector(500.0, 420.0), Some(0));
    assert_eq!(
        wheel.action_at_mouse(500.0, 420.0).map(|a| a.id.as_str()),
        Some("split_right")
    );

    // East (dx = +80): sector 2 (ask_ai)
    assert_eq!(wheel.hit_test_sector(580.0, 500.0), Some(2));
    assert_eq!(
        wheel.action_at_mouse(580.0, 500.0).map(|a| a.id.as_str()),
        Some("ask_ai")
    );

    // South (dy = +80): sector 4 (git_canvas)
    assert_eq!(wheel.hit_test_sector(500.0, 580.0), Some(4));
    assert_eq!(
        wheel.action_at_mouse(500.0, 580.0).map(|a| a.id.as_str()),
        Some("git_canvas")
    );

    // West (dx = -80): sector 6 (toggle_zen)
    assert_eq!(wheel.hit_test_sector(420.0, 500.0), Some(6));
    assert_eq!(
        wheel.action_at_mouse(420.0, 500.0).map(|a| a.id.as_str()),
        Some("toggle_zen")
    );
}
