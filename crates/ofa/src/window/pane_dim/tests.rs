use super::*;
use core::prelude::v1::test;

fn pane(x: u16, focused: bool) -> PaneSurfacePane {
    let rect = SurfaceRect {
        x,
        y: 0,
        width: 40,
        height: 24,
    };
    PaneSurfacePane {
        pane_id: format!("p{x}"),
        content_revision: 1,
        rect,
        inner_rect: rect,
        scrollbar_rect: None,
        scroll: None,
        focused,
        mouse_reporting: false,
        sgr_pixel_mouse: false,
        alternate_screen_active: false,
        pixel_width: 400,
        pixel_height: 480,
    }
}

#[test]
fn only_the_panes_beside_the_focused_one_are_veiled() {
    let split = [pane(0, true), pane(40, false), pane(80, false)];
    let xs: Vec<u16> = veiled(&split).map(|rect| rect.x).collect();
    assert_eq!(xs, [40, 80]);
    // One pane, or a split with none focused, leaves everything clear.
    assert_eq!(veiled(&[pane(0, false)]).count(), 0);
    assert_eq!(veiled(&[pane(0, false), pane(40, false)]).count(), 0);
}

#[test]
fn only_the_focused_pane_of_a_split_is_ringed() {
    let split = [pane(0, false), pane(40, true)];
    assert_eq!(ringed(&split).map(|rect| rect.x), Some(40));
    assert_eq!(ringed(&[pane(0, true)]), None);
    let none = crate::config::panes::Panes::default();
    assert_eq!(Look::new(none, 0, 0, opaque()), None);
    let ring = crate::config::panes::Panes {
        focus_ring: true,
        ..none
    };
    assert!(Look::new(ring, 0, 0x3b82f6, opaque()).is_some());
}

fn opaque() -> crate::backdrop::Fill {
    crate::backdrop::Fill::new(
        &crate::config::Theme::default(),
        &crate::config::Backdrop::default(),
    )
}

#[test]
fn the_veil_keeps_its_strength_opaque_and_lightens_over_a_backdrop() {
    assert_eq!(veil_alpha(opaque()), VEIL_ALPHA);
    let backdrop = crate::config::Backdrop {
        image: Some("wallpaper.png".into()),
        opacity: 0.75,
        ..Default::default()
    };
    let fill = crate::backdrop::Fill::new(&crate::config::Theme::default(), &backdrop);
    assert!(fill.translucent());
    let lighter = veil_alpha(fill);
    assert!(lighter > 0. && lighter < VEIL_ALPHA, "{lighter}");
}
