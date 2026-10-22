use super::*;

#[test]
fn identity_screen_world_conversion() {
    let canvas = InfiniteCanvas::new();
    let (wx, wy) = canvas.screen_to_world(100.0, 200.0);
    assert_eq!((wx, wy), (100.0, 200.0));

    let (sx, sy) = canvas.world_to_screen(wx, wy);
    assert_eq!((sx, sy), (100.0, 200.0));
}

#[test]
fn zoom_at_point_preserves_pivot() {
    let mut canvas = InfiniteCanvas::new();
    let pivot = (500.0, 400.0);

    let (before_wx, before_wy) = canvas.screen_to_world(pivot.0, pivot.1);
    canvas.zoom_at_screen_point(pivot.0, pivot.1, 2.0);
    let (after_wx, after_wy) = canvas.screen_to_world(pivot.0, pivot.1);

    assert_eq!(canvas.camera.zoom, 2.0);
    assert!((before_wx - after_wx).abs() < 0.001);
    assert!((before_wy - after_wy).abs() < 0.001);
}

#[test]
fn zoom_clamps_to_min_and_max() {
    let mut canvas = InfiniteCanvas::new();

    // Zoom out aggressively
    canvas.zoom_at_screen_point(0.0, 0.0, 0.01);
    assert_eq!(canvas.camera.zoom, MIN_ZOOM);

    // Zoom in aggressively
    canvas.zoom_at_screen_point(0.0, 0.0, 1000.0);
    assert_eq!(canvas.camera.zoom, MAX_ZOOM);
}
