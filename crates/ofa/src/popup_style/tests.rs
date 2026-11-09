use super::{Theme, hairline, shadow};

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
