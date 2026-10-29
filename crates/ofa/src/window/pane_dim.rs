//! `[panes] dim_unfocused`: a veil of the background over every pane but the
//! focused one, painted over the cells in the same grid geometry they use.
use gpui::{Pixels, Point, Window, fill, point, px, rgb, size};
use herdr_client::protocol::{PaneSurfacePane, SurfaceRect};

/// How much of the background the veil lays over a pane's cells.
pub(crate) const VEIL_ALPHA: f32 = 0.38;

/// The panes to veil: none unless the tab is split and one has focus.
pub(crate) fn veiled(panes: &[PaneSurfacePane]) -> impl Iterator<Item = SurfaceRect> + '_ {
    let split = panes.len() > 1 && panes.iter().any(|pane| pane.focused);
    panes
        .iter()
        .filter(move |pane| split && !pane.focused)
        .map(|pane| pane.inner_rect)
}

/// Veils each unfocused pane of the grid at `origin`, in `background`.
pub(crate) fn paint(
    panes: &[PaneSurfacePane],
    origin: Point<Pixels>,
    (cell_width, cell_height): (f32, f32),
    background: u32,
    window: &mut Window,
) {
    let color = gpui::Hsla::from(rgb(background)).opacity(VEIL_ALPHA);
    for rect in veiled(panes) {
        let corner = origin
            + point(
                px(f32::from(rect.x) * cell_width),
                px(f32::from(rect.y) * cell_height),
            );
        let extent = size(
            px(f32::from(rect.width) * cell_width),
            px(f32::from(rect.height) * cell_height),
        );
        window.paint_quad(fill(gpui::Bounds::new(corner, extent), color));
    }
}

#[cfg(test)]
mod tests;
