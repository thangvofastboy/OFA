//! Paints the configured cursor. Kept apart from the geometry so that stays
//! testable without a window.
use super::current;
use crate::config::Theme;
use gpui::{Bounds, Pixels, Point, Window, fill, point, px, rgba, size};

/// Draws the cursor for the character at `at`, `glyph` wide, on a line
/// `height` tall. Both input widgets call this, so they never disagree.
pub(crate) fn paint(
    window: &mut Window,
    theme: &Theme,
    at: Point<Pixels>,
    height: Pixels,
    glyph: Pixels,
) {
    let caret = current();
    let (x, y, width, high) = caret.rect(
        f32::from(at.x),
        f32::from(at.y),
        f32::from(height),
        f32::from(glyph),
    );
    let alpha = (caret.alpha() * 255.) as u32;
    let color = (caret.color.resolve(theme) << 8) | alpha;
    window.paint_quad(fill(
        Bounds::new(point(px(x), px(y)), size(px(width), px(high))),
        rgba(color),
    ));
}
