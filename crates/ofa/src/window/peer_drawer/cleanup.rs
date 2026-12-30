//! Clean up sub-panel of the Remote PC drawer: shows the peer's cleanup
//! setting/state, total size, selectable phone-eligible items, a Scan button
//! (`POST /api/cleanup/open`), and a Remove selected button routed through the
//! drawer's confirmation modal (`POST /api/cleanup/remove`).
use super::{
    ConfirmKind, PeerDrawer, PendingConfirm,
    display::{cleanup_state_label, error_text, phone_cleanup_label},
    shell::{button, filled_button, note},
};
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

/// Builds the confirmation prompt naming the peer host, count, size, and
/// bounded item labels for the selected cleanup items.
pub(super) fn confirm_for_cleanup(
    host: &str,
    cleanup: &PeerCleanup,
    scan: PeerCleanupScan,
    selected: &HashSet<usize>,
) -> Option<PendingConfirm> {
    if cleanup.host.is_some() {
        return None;
    }
    let chosen = || {
        cleanup
            .items
            .iter()
            .filter(|item| item.phone && selected.contains(&item.id))
    };
    let mut ids: Vec<usize> = chosen().map(|item| item.id).collect();
    if ids.is_empty() {
        return None;
    }
    ids.sort_unstable();
    let bytes: u64 = chosen().map(|item| item.bytes).sum();
    let labels: Vec<String> = chosen()
        .take(5)
        .map(|item| source::sanitize_text(&item.name, 48))
        .collect();
    let extra = ids.len().saturating_sub(labels.len());
    let list = if extra > 0 {
        format!("{}, +{}", labels.join(", "), extra)
    } else {
        labels.join(", ")
    };
    let detail = trf(
        "Remove {} items ({}): {}",
        &[&ids.len(), &bytes_text(bytes), &list],
    );
    Some(
        PendingConfirm::new(
            host,
            tr("Remove selected"),
            &detail,
            ConfirmKind::CleanupRemove { ids, scan },
        )
        .labels(tr("Cancel"), tr("Remove"))
        .warn(tr("This cannot be undone.")),
    )
}

/// How many selected items the peer lets this computer remove.
fn removable_count(cleanup: &PeerCleanup, selected: &HashSet<usize>) -> usize {
    if cleanup.host.is_some() || cleanup.scan.is_none() {
        return 0;
    }
    cleanup
        .items
        .iter()
        .filter(|item| item.phone && selected.contains(&item.id))
        .count()
}

impl HerdrWindow {
    /// Asks the peer to open/scan its Clean up drawer off the UI thread.
    pub(super) fn open_peer_cleanup_scan(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        if drawer.writing() {
            return;
        }
        let Some(peer) = drawer.selected_peer().cloned() else {
            return;
        };
        let (serial, cancel) = drawer.begin_fetch();
        drawer.scanning = true;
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
                drawer.scanning = false;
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

    /// Opens the removal confirmation for the items selected now.
    fn request_peer_cleanup_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        let (Some(host), Some(cleanup)) =
            (drawer.selected_host.as_deref(), &drawer.snapshot.cleanup)
        else {
            return;
        };
        let Some(scan) = cleanup.scan.clone() else {
            return;
        };
        let Some(confirm) = confirm_for_cleanup(host, cleanup, scan, &drawer.selected_cleanup_ids)
        else {
            return;
        };
        drawer.request_confirm(confirm);
        cx.notify();
    }

    pub(super) fn render_peer_cleanup(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let enabled = !drawer.writing();
        let mut col = div()
            .debug_selector(|| "peer-cleanup-panel".into())
            .flex()
            .flex_col()
            .gap(px(8.));

        let scan_btn = button(
            "peer-cleanup-scan",
            tr("Scan"),
            theme,
            enabled && !drawer.scanning,
        )
        .debug_selector(|| "peer-cleanup-scan".into())
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_peer_cleanup_scan(cx);
        }));
        // Our own Scan request first, then what the peer says it is doing.
        let phase = if drawer.scanning {
            Some(tr("Scanning…"))
        } else {
            drawer
                .snapshot
                .cleanup
                .as_ref()
                .and_then(|cleanup| cleanup_state_label(&cleanup.state))
        };
        let phase = phase.map(|text| {
            div()
                .debug_selector(|| "peer-cleanup-state".into())
                .text_xs()
                .text_color(rgb(theme.subtext()))
                .child(text)
        });

        let Some(cleanup) = &drawer.snapshot.cleanup else {
            return col
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(scan_btn)
                        .children(phase),
                )
                .child(
                    note(tr("No cleanup items."), theme)
                        .debug_selector(|| "peer-cleanup-empty".into()),
                );
        };

        let selected_count = removable_count(cleanup, &drawer.selected_cleanup_ids);
        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(scan_btn)
            .children(phase);
        if !cleanup.setting.is_empty() {
            header = header.child(div().text_xs().text_color(rgb(theme.subtext())).child(trf(
                "Setting: {}",
                &[&phone_cleanup_label(&cleanup.setting)],
            )));
        }
        header = header.child(
            div()
                .text_xs()
                .text_color(rgb(theme.subtext()))
                .child(bytes_text(cleanup.total_bytes)),
        );
        if selected_count > 0 {
            header = header.child(
                filled_button(
                    "peer-cleanup-remove",
                    format!("{} ({selected_count})", tr("Remove selected")),
                    theme,
                    theme.danger(),
                    enabled,
                )
                .debug_selector(|| "peer-cleanup-remove".into())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.request_peer_cleanup_confirm(cx);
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
                note(tr("No cleanup items."), theme).debug_selector(|| "peer-cleanup-empty".into()),
            );
        }

        let removable_host = cleanup.host.is_none();
        for item in &cleanup.items {
            let selectable = item.phone && removable_host;
            let checked = selectable && drawer.selected_cleanup_ids.contains(&item.id);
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
                .when(selectable && enabled, |row| {
                    row.cursor_pointer()
                        .hover(|style| style.bg(rgb(theme.hover())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(drawer) = &mut this.peer_drawer
                                && !drawer.writing()
                            {
                                if !drawer.selected_cleanup_ids.remove(&item_id) {
                                    drawer.selected_cleanup_ids.insert(item_id);
                                }
                                cx.notify();
                            }
                        }))
                })
                .when(!selectable, |row| row.opacity(0.65));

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
                // Sanitized and bounded when the scan was parsed.
                .child(div().text_xs().truncate().child(item.name.clone()));
            if !selectable {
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
            col = col.child(row);
        }
        col
    }
}
