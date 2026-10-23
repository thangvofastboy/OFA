//! The aurora glow: the panes whose agent works, is blocked or just finished,
//! each with the pixel box it is outlined in. Prepared once per render; the
//! canvas asks each glow for its color at paint time, so a pulse keeps moving
//! between renders.
use super::HerdrWindow;
use crate::aurora_glow::PaneGlow;
use gpui::{Bounds, Pixels, point, px, size};
use herdr_client::protocol::PaneSurfaceFrame;
use std::time::Instant;

impl HerdrWindow {
    /// The glows to paint over `surface`, with the box of each pane relative
    /// to the terminal area. None while `[aurora]` is off.
    pub(super) fn aurora_glows(
        &mut self,
        surface: Option<&PaneSurfaceFrame>,
        cell_width: f32,
        cell_height: f32,
    ) -> Vec<(Bounds<Pixels>, PaneGlow)> {
        let Some(surface) = surface.filter(|_| self.config.aurora.show && crate::power::effects())
        else {
            return Vec::new();
        };
        let now = Instant::now();
        let glows = match &self.live.snapshot {
            Some(snapshot) => self.aurora.glows(
                snapshot
                    .agents
                    .iter()
                    .map(|agent| (agent.pane_id.as_str(), agent.agent_status)),
                now,
            ),
            None => self.aurora.glows([], now),
        };
        glows
            .into_iter()
            .filter_map(|glow| {
                let rect = surface
                    .panes
                    .iter()
                    .find(|pane| pane.pane_id == glow.pane_id)?
                    .rect;
                let bounds = Bounds::new(
                    point(
                        px(f32::from(rect.x) * cell_width),
                        px(f32::from(rect.y) * cell_height),
                    ),
                    size(
                        px(f32::from(rect.width) * cell_width),
                        px(f32::from(rect.height) * cell_height),
                    ),
                );
                Some((bounds, glow))
            })
            .collect()
    }
}
