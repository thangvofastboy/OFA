//! Drawing a grid tab: its title and the tiles, row by row, from the tiles
//! the tick prepared.
use super::{
    Page, TileKey,
    layout::{self, GAP, LABEL_GAP, MONO_SCALE, Metrics, PAD, TILE_PAD},
    refresh::{Preview, Tile},
};
use crate::i18n::tr;
use crate::{
    HerdrWindow,
    agent_peek::Reason,
    browser::{Slot, Tab, TabId},
    config::corners,
    devices_overview::Look,
    fonts::StyledFont,
};
use gpui::{prelude::*, *};
use herdr_client::protocol::AgentStatus;

impl HerdrWindow {
    /// A grid tab, drawn in `slot` where a page would be.
    pub(crate) fn render_agents_tab(
        &self,
        slot: Slot,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tab.id;
        let Some(page) = self.agents_grid.pages.get(&id) else {
            return div()
                .id(SharedString::from(slot.selector("agents-loading")))
                .size_full()
                .into_any_element();
        };
        let look = self.overview_look(cx);
        let metrics = self.grid_metrics();
        let focus = page.focus.clone();
        let keys = page.focus.clone();
        let count = page.order.keys().len();
        let body = if count == 0 {
            div()
                .pt(px(GAP))
                .text_color(rgb(look.theme.muted))
                .child(tr("No agents running"))
                .into_any_element()
        } else {
            self.render_grid_tiles(slot, id, page, &look, metrics, cx)
        };
        div()
            .id(SharedString::from(slot.selector("agents-tab")))
            .debug_selector(move || slot.selector("agents-tab"))
            .size_full()
            .min_w_0()
            .track_focus(&focus)
            .bg(rgb(look.theme.background))
            .text_color(rgb(look.theme.foreground))
            .text_font(look.ui)
            .text_size(px(look.ui.size))
            // The page holds the keyboard while used, so typing never
            // reaches a terminal in another group.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, cx| window.focus(&focus, cx)),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if keys.is_focused(window) && this.grid_key(id, event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id(SharedString::from(slot.selector("agents-scroll")))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&page.scroll)
                    .child(
                        div()
                            .p(px(PAD))
                            .flex()
                            .flex_col()
                            .gap(px(GAP))
                            .child(
                                div()
                                    .h(px(metrics.header()))
                                    .flex()
                                    .items_center()
                                    .gap_4()
                                    .child(look.title(tr("Agents"), count))
                                    .child(look.legend()),
                            )
                            .child(body),
                    ),
            )
            .into_any_element()
    }

    fn render_grid_tiles(
        &self,
        slot: Slot,
        id: TabId,
        page: &Page,
        look: &Look,
        metrics: Metrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns = page.columns.max(1);
        let keys = page.order.keys();
        // Only the rows on screen, and one either side, are drawn; the rest
        // keep their height so the scroll stays true. Before the page has
        // a size, all of them.
        let height = f32::from(page.scroll.bounds().size.height);
        let drawn = if height > 0. {
            layout::visible(
                keys.len(),
                columns,
                metrics,
                -f32::from(page.scroll.offset().y),
                height,
            )
        } else {
            0..keys.len()
        };
        let rows = keys.chunks(columns).enumerate().map(|(index, row)| {
            let start = index * columns;
            if !drawn.contains(&start) {
                return div().h(px(metrics.tile()));
            }
            let spare = columns - row.len();
            div()
                .flex()
                .gap(px(GAP))
                .children(row.iter().map(|key| {
                    let selected = page.selected.as_ref() == Some(key);
                    self.render_grid_tile((slot, id), key, selected, look, metrics, cx)
                }))
                // A short last row keeps the tiles' width.
                .children((0..spare).map(|_| div().flex_1().min_w_0()))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(rows)
            .into_any_element()
    }

    /// A tile of grid `id`, drawn in `slot`.
    fn render_grid_tile(
        &self,
        (slot, id): (Slot, TabId),
        key: &TileKey,
        selected: bool,
        look: &Look,
        metrics: Metrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = look.theme;
        let name = format!("agents-tile-{}-{}", key.endpoint, key.pane);
        let Some(tile) = self.agents_grid.tiles.get(key) else {
            return div().flex_1().min_w_0().into_any_element();
        };
        let card = &tile.card;
        let border = if card.status == AgentStatus::Blocked {
            theme.primary()
        } else if selected {
            theme.foreground
        } else {
            theme.active
        };
        let clicked = key.clone();
        let mono = self.config.terminal.size * MONO_SCALE;
        div()
            .id(SharedString::from(slot.selector(&name)))
            .debug_selector(move || slot.selector(&name))
            .flex_1()
            .min_w_0()
            .h(px(metrics.tile()))
            .p(px(TILE_PAD))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(corners::panel()))
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(if selected {
                theme.active
            } else {
                theme.surface
            }))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_grid_agent(id, &clicked, window, cx);
            }))
            .child(
                div()
                    .h(px(metrics.label))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(look.dot(card.status))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(card.name.clone()),
                    )
                    .when_some(card.host.clone(), |line, host| {
                        line.child(
                            div()
                                .flex_none()
                                .text_size(look.small())
                                .text_color(rgb(theme.muted))
                                .child(host),
                        )
                    }),
            )
            .child(
                div()
                    .h(px(metrics.label))
                    .truncate()
                    .text_size(look.small())
                    .text_color(rgb(theme.subtext()))
                    .child(card.place.clone()),
            )
            .child(
                div()
                    .mt(px(LABEL_GAP))
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .text_font(look.mono)
                    .text_size(px(mono))
                    .line_height(px(metrics.row))
                    .child(preview(tile, metrics, theme.muted)),
            )
            .into_any_element()
    }
}

/// The rows below a tile's labels, or why there are none.
fn preview(tile: &Tile, metrics: Metrics, muted: u32) -> AnyElement {
    let note = |text: &'static str| div().text_color(rgb(muted)).child(text).into_any_element();
    match &tile.preview {
        Preview::Rows { rows, .. } if !rows.is_empty() => div()
            .flex()
            .flex_col()
            .children(rows.iter().map(|row| {
                div()
                    .h(px(metrics.row))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(row.clone())
            }))
            .into_any_element(),
        Preview::Rows { .. } | Preview::Waiting => note(tr("Waiting for output")),
        Preview::Unavailable | Preview::Failed(Reason::Unsupported) => {
            note(tr("Preview not available on this host"))
        }
        Preview::Failed(Reason::Gone) => note(tr("Pane closed")),
        Preview::Failed(Reason::Unavailable) => note(tr("Preview did not answer")),
    }
}
