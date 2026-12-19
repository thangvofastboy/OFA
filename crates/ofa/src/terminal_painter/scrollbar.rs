//! Pixel scrollbar painting for terminal panes.
use super::area::covers;
use crate::terminal::Scrollbar;
use gpui::{Bounds, Pixels, Point, Window, fill, point, px, rgba, size};
use herdr_client::protocol::PaneSurfacePane;

const SCROLLBAR_INSET: f32 = 1.;
const SCROLLBAR_ALPHA: u32 = 0xc0;

/// Paints pixel scrollbar thumbs for every pane whose scrollbar anchor falls
/// inside `area`.
pub(super) fn paint(
    panes: &[PaneSurfacePane],
    area: &[super::area::Span],
    origin: Point<Pixels>,
    cell_width: f32,
    cell_height: f32,
    muted: u32,
    window: &mut Window,
) {
    // A scrollbar paints with the cells at its top, so one paint owns it.
    for bar in panes
        .iter()
        .filter(|pane| {
            pane.scrollbar_rect
                .is_some_and(|rect| covers(area, rect.x, rect.y))
        })
        .filter_map(|pane| Scrollbar::new(pane, cell_width, cell_height))
    {
        let width = (f32::from(bar.track.size.width) - 2. * SCROLLBAR_INSET).clamp(2., 4.);
        window.paint_quad(
            fill(
                Bounds::new(
                    origin
                        + point(
                            bar.track.right() - px(width + SCROLLBAR_INSET),
                            bar.thumb.top(),
                        ),
                    size(px(width), bar.thumb.size.height),
                ),
                rgba((muted << 8) | SCROLLBAR_ALPHA),
            )
            .corner_radii(px(width / 2.)),
        );
    }
}
