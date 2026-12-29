//! Clean up sub-panel of the Remote PC drawer: shows the peer's cleanup
//! setting/state, total size, selectable phone-eligible items, a Scan button
//! (`POST /api/cleanup/open`), and a Remove selected button routed through the
//! drawer's confirmation modal (`POST /api/cleanup/remove`).
use super::{ConfirmKind, PeerDrawer, PendingConfirm, error_text};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::{
        self,
        source::{self, PeerCleanup, PeerCleanupScan},
    },
    window::bytes_text,
};
use gpui::{prelude::*, *};
use std::collections::HashSet;

/// Builds the confirmation prompt naming the peer host, count, and bounded
/// item labels for the selected cleanup items.
pub(super) fn confirm_for_cleanup(
    host: &str,
    cleanup: &PeerCleanup,
    scan: PeerCleanupScan,
    selected: &HashSet<usize>,
) -> Option<PendingConfirm> {
    if cleanup.host.is_some() {
        return None;
    }
    let mut ids: Vec<usize> = cleanup
        .items
        .iter()
        .filter(|item| item.phone && selected.contains(&item.id))
        .map(|item| item.id)
        .collect();
    if ids.is_empty() {
        return None;
    }
    ids.sort_unstable();
    let labels: Vec<String> = cleanup
        .items
        .iter()
        .filter(|item| item.phone && selected.contains(&item.id))
        .take(5)
        .map(|item| source::sanitize_text(&item.name, 48))
        .collect();
    let extra = ids.len().saturating_sub(labels.len());
    let list = if extra > 0 {
        format!("{}, +{}", labels.join(", "), extra)
    } else {
        labels.join(", ")
    };
    let detail = format!("remove {} items: {list}", ids.len());
    Some(PendingConfirm::new(
        host,
        tr("Remove selected"),
        &detail,
        ConfirmKind::CleanupRemove { ids, scan },
    ))
}

impl HerdrWindow {
    /// Asks the peer to open/scan its Clean up drawer off the UI thread.
    pub(super) fn open_peer_cleanup_scan(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let Some(peer) = drawer.selected_peer().cloned() else {
            return;
        };
        let (serial, cancel) = drawer.begin_fetch();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move {
                    source::with_peer(&peer, &cancel, |client, token| {
                        source::cleanup_open(client, token, &cancel)
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(drawer) = &mut this.peer_drawer else {
                    return;
                };
                if drawer.generation != serial {
                    return;
                }
                drawer.loading = false;
                match outcome {
                    Ok(_) => {
                        drawer.error = None;
                        this.refresh_peer_drawer(cx);
                    }
                    Err(peer::Error::Cancelled) => {}
                    Err(error) => drawer.error = Some(error_text(&error)),
                }
                cx.notify();
            });
        });
        if let Some(drawer) = &mut self.peer_drawer {
            drawer._task = Some(task);
        }
        cx.notify();
    }

    pub(super) fn render_peer_cleanup(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut col = div()
            .debug_selector(|| "peer-cleanup-panel".into())
            .flex()
            .flex_col()
            .gap(px(8.));

        let scan_btn = div()
            .id("peer-cleanup-scan")
            .debug_selector(|| "peer-cleanup-scan".into())
            .px(px(8.))
            .py(px(3.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .text_xs()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.hover())))
            .child(tr("Scan"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_peer_cleanup_scan(cx);
            }));

        let Some(cleanup) = &drawer.snapshot.cleanup else {
            return col
                .child(div().flex().items_center().gap(px(6.)).child(scan_btn))
                .child(
                    div()
                        .debug_selector(|| "peer-cleanup-empty".into())
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("No cleanup items.")),
                );
        };

        let host = drawer.selected_host.clone().unwrap_or_default();
        let confirm = cleanup.scan.clone().and_then(|scan| {
            confirm_for_cleanup(&host, cleanup, scan, &drawer.selected_cleanup_ids)
        });
        let selected_count = drawer.selected_cleanup_ids.len();

        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(scan_btn);
        if !cleanup.setting.is_empty() {
            header = header.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.subtext()))
                    .child(trf("Setting: {}", &[&cleanup.setting])),
            );
        }
        header = header.child(
            div()
                .text_xs()
                .text_color(rgb(theme.subtext()))
                .child(bytes_text(cleanup.total_bytes)),
        );
        if let Some(confirm) = confirm {
            header = header.child(
                div()
                    .id("peer-cleanup-remove")
                    .debug_selector(|| "peer-cleanup-remove".into())
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(corners::control()))
                    .bg(rgb(theme.primary()))
                    .text_color(rgb(theme.text_on(theme.primary())))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .child(format!("{} ({selected_count})", tr("Remove selected")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(drawer) = &mut this.peer_drawer {
                            drawer.request_confirm(confirm.clone());
                            cx.notify();
                        }
                    })),
            );
        }
        col = col.child(header);

        if cleanup.host.is_some() {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.warning()))
                    .child(tr("SSH device (confirm on PC)")),
            );
        }

        if cleanup.items.is_empty() {
            return col.child(
                div()
                    .debug_selector(|| "peer-cleanup-empty".into())
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr("No cleanup items.")),
            );
        }

        let removable_host = cleanup.host.is_none();
        for (idx, item) in cleanup.items.iter().enumerate() {
            let enabled = item.phone && removable_host;
            let checked = enabled && drawer.selected_cleanup_ids.contains(&item.id);
            let item_id = item.id;
            let row_id = format!("peer-cleanup-item-{item_id}");
            let mut row = div()
                .id(SharedString::from(row_id.clone()))
                .debug_selector(move || row_id.clone())
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.background))
                .when(enabled, |row| {
                    row.cursor_pointer()
                        .hover(|style| style.bg(rgb(theme.hover())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(drawer) = &mut this.peer_drawer {
                                if !drawer.selected_cleanup_ids.remove(&item_id) {
                                    drawer.selected_cleanup_ids.insert(item_id);
                                }
                                cx.notify();
                            }
                        }))
                })
                .when(!enabled, |row| row.opacity(0.65));

            let mut left = div().flex().items_center().gap(px(6.)).min_w_0().flex_1();
            left = left
                .child(
                    div()
                        .size(px(14.))
                        .flex_none()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgb(if checked {
                            theme.primary()
                        } else {
                            theme.muted
                        }))
                        .bg(rgb(if checked {
                            theme.primary()
                        } else {
                            theme.surface
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .truncate()
                        .child(source::sanitize_text(&item.name, 96)),
                );
            if !enabled {
                left = left.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Computer only")),
                );
            }

            row = row.child(left).child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(theme.subtext()))
                    .child(bytes_text(item.bytes)),
            );
            let _ = idx;
            col = col.child(row);
        }
        col
    }
}
