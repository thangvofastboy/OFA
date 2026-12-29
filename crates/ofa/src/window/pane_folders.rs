//! The folders the panes of this machine's own daemon are in, across every
//! window: what a relayed `--repo` must be a checkout of.
use super::HerdrWindow;
use gpui::App;
use std::path::PathBuf;

/// Reads every window's prepared snapshots. UI thread, no I/O.
pub(crate) fn local_pane_folders(cx: &App) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for handle in crate::autopilot::windows(cx) {
        let Ok(view) = handle.read(cx) else {
            continue;
        };
        let view: &HerdrWindow = view;
        for (index, endpoint) in view.endpoints.iter().enumerate() {
            let live = if index == view.selected_endpoint {
                &view.live
            } else {
                &endpoint.live
            };
            if !live.local_daemon_peer {
                continue;
            }
            let Some(snapshot) = view.endpoint_snapshot(index) else {
                continue;
            };
            folders.extend(
                snapshot
                    .panes
                    .iter()
                    .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
                    .flatten()
                    .map(PathBuf::from)
                    .filter(|cwd| cwd.is_absolute()),
            );
        }
    }
    folders
}
