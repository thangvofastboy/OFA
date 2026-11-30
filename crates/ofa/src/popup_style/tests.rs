use super::{Theme, drawer_panel, hairline, shadow};
use gpui::{div, px};

#[test]
fn hairline_sits_between_surface_and_text() {
    let theme = Theme::default();
    let edge = hairline(&theme);
    assert_ne!(edge, theme.surface);
    assert_ne!(edge, theme.foreground);
}

#[test]
fn shadow_is_soft_and_outside() {
    let layers = shadow();
    assert!(layers.len() > 1);
    assert!(
        layers
            .iter()
            .all(|layer| !layer.inset && layer.color.a < 0.5)
    );
}

#[test]
fn drawer_panel_rounds_only_its_open_side() {
    let theme = Theme::default();
    let mut panel = drawer_panel(div(), &theme);
    let radius = px(crate::config::corners::panel());
    let style = gpui::Styled::style(&mut panel);
    assert_eq!(style.corner_radii.top_left, Some(radius.into()));
    assert_eq!(style.corner_radii.bottom_left, Some(radius.into()));
    assert_eq!(style.corner_radii.top_right, None);
    assert_eq!(style.corner_radii.bottom_right, None);
    assert!(style.background.is_some());
}
