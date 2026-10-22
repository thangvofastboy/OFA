use super::*;

#[test]
fn disabled_zen_keeps_full_opacity_and_no_blur() {
    let mut manager = ZenManager::default();
    manager.set_focused_pane("pane-active");

    let active_style = manager.style_for_pane("pane-active");
    assert_eq!(active_style.opacity, 1.0);
    assert_eq!(active_style.blur_radius_px, 0.0);
    assert!(active_style.is_focused);

    let background_style = manager.style_for_pane("pane-bg");
    assert_eq!(background_style.opacity, 1.0);
    assert_eq!(background_style.blur_radius_px, 0.0);
    assert!(!background_style.is_focused);
}

#[test]
fn enabled_zen_dims_and_blurs_unfocused_panes() {
    let mut manager = ZenManager::default();
    manager.toggle();
    assert!(manager.config.enabled);

    manager.set_focused_pane("pane-main");

    let main_style = manager.style_for_pane("pane-main");
    assert_eq!(main_style.opacity, 1.0);
    assert_eq!(main_style.blur_radius_px, 0.0);
    assert!(main_style.is_focused);

    let bg_style = manager.style_for_pane("pane-other");
    assert_eq!(bg_style.opacity, 0.25);
    assert_eq!(bg_style.blur_radius_px, 8.0);
    assert!(!bg_style.is_focused);
}
