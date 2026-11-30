//! `[panes]`: how a split tab marks the pane in focus. `dim_unfocused` lays
//! a veil of the background over every other pane, and `focus_ring` draws a
//! ring in the accent colour around the focused one. Both are painted over
//! the cells, in the same grid geometry they use.
use gpui::{Bounds, Pixels, Point, Window, fill, outline, point, px, rgb, size};
use herdr_client::protocol::{PaneSurfacePane, SurfaceRect};

/// How much of the background the veil lays over a pane's cells.
pub(crate) const VEIL_ALPHA: f32 = 0.38;

/// The veil's alpha under `fill`. A veil of the background lies on a window
/// that is already translucent, so at full strength it would hide a backdrop
/// picture behind the unfocused panes; it takes the same square of the
/// window's opacity as any other mark, and stays as it was when opaque.
pub(crate) fn veil_alpha(fill: crate::backdrop::Fill) -> f32 {
    VEIL_ALPHA * fill.mark()
}

/// The ring's width in logical pixels.
const RING: f32 = 1.5;

/// The panes to veil: none unless the tab is split and one has focus.
pub(crate) fn veiled(panes: &[PaneSurfacePane]) -> impl Iterator<Item = SurfaceRect> + '_ {
    let split = split(panes);
    panes
        .iter()
        .filter(move |pane| split && !pane.focused)
        .map(|pane| pane.inner_rect)
}

/// The pane to ring: the focused one, when the tab is split.
pub(crate) fn ringed(panes: &[PaneSurfacePane]) -> Option<SurfaceRect> {
    split(panes)
        .then(|| panes.iter().find(|pane| pane.focused))
        .flatten()
        .map(|pane| pane.inner_rect)
}

fn split(panes: &[PaneSurfacePane]) -> bool {
    panes.len() > 1 && panes.iter().any(|pane| pane.focused)
}

/// What a window paints over its panes, from `[panes]` and its colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    veil: Option<(u32, f32)>,
    ring: Option<u32>,
}

impl Look {
    /// None when `[panes]` asks for neither.
    pub(crate) fn new(
        panes: crate::config::panes::Panes,
        background: u32,
        accent: u32,
        fill: crate::backdrop::Fill,
    ) -> Option<Self> {
        let look = Self {
            veil: panes
                .dim_unfocused
                .then_some((background, veil_alpha(fill))),
            ring: panes.focus_ring.then_some(accent),
        };
        (look.veil.is_some() || look.ring.is_some()).then_some(look)
    }

    /// Paints over the panes of the grid at `origin`.
    pub(crate) fn paint(
        self,
        panes: &[PaneSurfacePane],
        origin: Point<Pixels>,
        cell: (f32, f32),
        window: &mut Window,
    ) {
        let bounds = |rect: SurfaceRect| {
            Bounds::new(
                origin
                    + point(
                        px(f32::from(rect.x) * cell.0),
                        px(f32::from(rect.y) * cell.1),
                    ),
                size(
                    px(f32::from(rect.width) * cell.0),
                    px(f32::from(rect.height) * cell.1),
                ),
            )
        };
        if let Some((background, alpha)) = self.veil {
            let color = gpui::Hsla::from(rgb(background)).opacity(alpha);
            for rect in veiled(panes) {
                window.paint_quad(fill(bounds(rect), color));
            }
        }
        if let Some((accent, rect)) = self.ring.zip(ringed(panes)) {
            let ring = outline(bounds(rect), rgb(accent), gpui::BorderStyle::Solid)
                .border_widths(px(RING))
                .corner_radii(px(crate::config::corners::small()));
            window.paint_quad(ring);
        }
    }
}

#[cfg(test)]
mod tests;
