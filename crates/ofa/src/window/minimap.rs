//! The minimap strip: a thin column on the focused pane's right edge marking
//! the rows where its scrollback says "error". The scan runs on request, one
//! `copy_search` at a time, from the window's tick; a click scrolls to the
//! nearest marked row.
use super::Flash;
use super::HerdrWindow;
use crate::{
    i18n::trf,
    minimap::{self, Phase, Stop},
    scrollback::reveal_offset,
};
use gpui::{prelude::*, *};
use herdr_client::{
    Method,
    protocol::PaneSurfacePane,
    scrollback::{ScrollbackResponse, TextPoint, TextRange},
};

/// Width of the strip, in logical pixels.
const WIDTH: f32 = 10.;
/// Height of one marked row.
const MARK: f32 = 2.;

impl HerdrWindow {
    /// Starts a scan of the focused pane, when the minimap is on.
    pub(crate) fn start_minimap_scan(&mut self, cx: &mut Context<Self>) {
        if !self.config.minimap.show {
            return;
        }
        let Some((pane_id, revision)) = self
            .focused_surface_pane()
            .map(|pane| (pane.pane_id.clone(), pane.content_revision))
        else {
            return;
        };
        let Some(boot_id) = self
            .live
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.boot_id.clone())
        else {
            return;
        };
        self.minimap.start(&boot_id, &pane_id, revision);
        cx.notify();
    }

    /// Takes the answer that came back and sends the next search, from the tick.
    pub(crate) fn poll_minimap(&mut self, cx: &mut Context<Self>) {
        let focused = self.focused_surface_pane().map(|pane| pane.pane_id.clone());
        if !self.minimap.pane_id().is_empty() && focused.as_deref() != Some(self.minimap.pane_id())
        {
            self.minimap.clear();
            cx.notify();
        }
        if let Some(request) = self.minimap.pending().map(str::to_owned) {
            let connection = &self.endpoints[self.selected_endpoint].connection;
            let answer = connection
                .scrollback
                .try_lock()
                .ok()
                .and_then(|mut inbox| inbox.take(&request));
            if let Some(answer) = answer {
                let answer = answer.and_then(|answer| match answer {
                    ScrollbackResponse::PaneCopySearch(_) => Ok(answer),
                    _ => Err(herdr_client::Error::ResponseType),
                });
                let was_scanning = matches!(self.minimap.phase(), Phase::Scanning);
                self.minimap.answer(&request, answer);
                if was_scanning && let Phase::Done(stop) = self.minimap.phase().clone() {
                    let count = self.minimap.rows().len();
                    let flash = match stop {
                        Stop::Finished => {
                            Flash::success(trf("Found {} error rows in this pane.", &[&count]))
                        }
                        Stop::Capped => Flash::warning(trf(
                            "Found {} error rows; the scan stopped there.",
                            &[&count],
                        )),
                        Stop::Failed(text) => Flash::warning(text),
                    };
                    self.show_flash(flash, cx);
                }
                cx.notify();
            }
        }
        self.flush_minimap(cx);
    }

    fn flush_minimap(&mut self, cx: &mut Context<Self>) {
        let Some(params) = self.minimap.request() else {
            return;
        };
        let connection = &self.endpoints[self.selected_endpoint].connection;
        let Some(handle) = &connection.handle else {
            return;
        };
        let boot_id = self.minimap.boot_id().to_owned();
        let Ok(mut inbox) = connection.scrollback.try_lock() else {
            return;
        };
        match inbox.send(|| handle.copy_search(&boot_id, &params)) {
            Ok(request) => self.minimap.sent(request),
            Err(error) => self.minimap.send_failed(&error),
        }
        cx.notify();
    }

    /// The scrollback's length in rows, when the pane can scroll.
    fn minimap_total(pane: &PaneSurfacePane) -> Option<u64> {
        let scroll = pane.scroll?;
        Some(scroll.max_offset_from_bottom + scroll.viewport_rows)
    }

    /// The strip over the focused pane, or nothing while the minimap is off.
    pub(super) fn render_minimap(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.config.minimap.show {
            return None;
        }
        let pane = self.focused_surface_pane()?;
        let total = Self::minimap_total(pane)?;
        let theme = &self.theme;
        let mut strip = div()
            .id("minimap-strip")
            .debug_selector(|| "minimap-strip".into())
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(WIDTH))
            .bg(rgba((theme.surface << 8) | 0x66))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.minimap_click(event.position, cx);
                }),
            );
        if self.minimap.pane_id() == pane.pane_id {
            let hue = theme.ink(0xef4444);
            for &row in self.minimap.rows() {
                strip = strip.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(relative(minimap::fraction(row, total)))
                        .h(px(MARK))
                        .bg(rgb(hue)),
                );
            }
        }
        Some(strip.into_any_element())
    }

    /// Scrolls the focused pane to the marked row nearest the click.
    fn minimap_click(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let bounds = self.bounds;
        let height = f32::from(bounds.size.height);
        if height <= 0. {
            return;
        }
        let Some(pane) = self.focused_surface_pane().cloned() else {
            return;
        };
        let Some(total) = Self::minimap_total(&pane) else {
            return;
        };
        let along = ((f32::from(position.y) - f32::from(bounds.origin.y)) / height).clamp(0., 1.);
        let target = (along as f64 * total as f64) as i64;
        let row = if self.minimap.pane_id() == pane.pane_id {
            self.minimap
                .rows()
                .iter()
                .copied()
                .min_by_key(|&row| (i64::from(row) - target).abs())
                .unwrap_or(target.max(0) as u32)
        } else {
            target.max(0) as u32
        };
        let range = TextRange {
            start: TextPoint { row, col: 0 },
            end: TextPoint { row, col: 0 },
        };
        let Some(offset) = reveal_offset(&pane, range) else {
            return;
        };
        let Some(boot_id) = self
            .live
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.boot_id.clone())
        else {
            return;
        };
        let connection = &self.endpoints[self.selected_endpoint].connection;
        let Some(handle) = &connection.handle else {
            return;
        };
        if let Err(error) = handle.request(
            &boot_id,
            Method::PaneScroll,
            serde_json::json!({"pane_id": pane.pane_id, "offset_from_bottom": offset}),
        ) {
            tracing::warn!(%error, "Cannot scroll to a minimap row");
        }
        cx.notify();
    }
}
