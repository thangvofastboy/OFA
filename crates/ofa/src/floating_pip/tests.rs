use super::*;

#[test]
fn creates_pip_and_clamps_opacity() {
    let mut pip = PipConfig::new("pane-build", 320.0, 240.0);
    assert_eq!(pip.width, 320.0);
    assert_eq!(pip.height, 240.0);

    pip.set_opacity(1.5);
    assert_eq!(pip.opacity, 1.0);

    pip.set_opacity(0.05);
    assert_eq!(pip.opacity, 0.2);
}

#[test]
fn snap_to_corners_computes_correct_coordinates() {
    let mut pip = PipConfig::new("pane-logs", 300.0, 200.0);
    let container_w = 1920.0;
    let container_h = 1080.0;
    let margin = 20.0;

    pip.snap_to_corner(SnapCorner::TopRight, container_w, container_h, margin);
    assert_eq!(pip.x, 1920.0 - 300.0 - 20.0);
    assert_eq!(pip.y, 20.0);

    pip.snap_to_corner(SnapCorner::BottomLeft, container_w, container_h, margin);
    assert_eq!(pip.x, 20.0);
    assert_eq!(pip.y, 1080.0 - 200.0 - 20.0);
}

#[test]
fn pip_manager_tracks_and_detaches() {
    let mut manager = PipManager::new();
    assert!(manager.is_empty());

    let pip = PipConfig::new("pane-1", 400.0, 300.0);
    manager.attach_floating(pip);
    assert_eq!(manager.len(), 1);
    assert!(manager.get("pane-1").is_some());

    assert!(manager.detach_floating("pane-1"));
    assert!(manager.is_empty());
}
