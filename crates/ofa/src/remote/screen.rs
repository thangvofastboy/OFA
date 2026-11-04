//! The focused terminal for the phone: the frontmost window's live surface,
//! rendered, and input sent to its focused pane through the window's
//! connection. It also moves focus to an agent's pane, scrolls that pane, and
//! reads the plan usage the window shows. All run on the UI thread.
use super::{
    api::Failure,
    pane_attach::Attachable,
    terminal::{self, Colors, Input, Screen},
};
use crate::{connection::ConnectionBridge, i18n::tr, terminal::InputTarget, window::HerdrWindow};
use gpui::App;
use herdr_client::protocol::{
    ClientMouseKind, ClientMousePosition, ClientPaneInputEvent, FrameData, SurfaceRect,
};
use serde_json::{Value, json};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::{SystemTime, UNIX_EPOCH},
};

/// The longest pane id the phone may name.
pub(crate) const MAX_PANE_ID: usize = 128;

/// The focused terminal, or `None` when `known` still names its revision.
/// With `pane_only`, only the focused pane is shown, not the whole tab: its
/// width is far closer to a phone's.
pub(crate) fn screen(
    cx: &App,
    known: Option<&str>,
    pane_only: bool,
) -> Result<Option<Screen>, Failure> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let colors = colors(&view.theme);
        let pane = pane_only
            .then(|| frame.panes.iter().find(|pane| pane.focused))
            .flatten();
        // A theme change repaints the phone too, so the colors are in the revision.
        let mut theme = DefaultHasher::new();
        colors.hash(&mut theme);
        let revision = format!(
            "{}:{}:{:x}:{}",
            frame.projection_revision,
            frame.surface_revision,
            theme.finish(),
            pane.map_or("", |pane| pane.pane_id.as_str()),
        );
        if known == Some(revision.as_str()) {
            return Ok(None);
        }
        Ok(Some(match pane {
            Some(pane) => terminal::render(&crop(&frame.frame, pane.inner_rect), revision, colors),
            None => terminal::render(&frame.frame, revision, colors),
        }))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// The cells of `rect` as a frame of their own, the cursor moved into it, or
/// dropped when it lies outside. A rect past the frame's edge is clipped.
pub(crate) fn crop(frame: &FrameData, rect: SurfaceRect) -> FrameData {
    let width = usize::from(frame.width);
    let left = usize::from(rect.x).min(width);
    let right = (left + usize::from(rect.width)).min(width);
    let top = usize::from(rect.y).min(usize::from(frame.height));
    let bottom = (top + usize::from(rect.height)).min(usize::from(frame.height));
    let cells = (top..bottom)
        .flat_map(|y| {
            frame
                .cells
                .get(y * width + left..y * width + right)
                .unwrap_or_default()
        })
        .cloned()
        .collect();
    let cursor = frame.cursor.clone().and_then(|mut cursor| {
        let (x, y) = (usize::from(cursor.x), usize::from(cursor.y));
        if !(left..right).contains(&x) || !(top..bottom).contains(&y) {
            return None;
        }
        cursor.x = u16::try_from(x - left).ok()?;
        cursor.y = u16::try_from(y - top).ok()?;
        Some(cursor)
    });
    FrameData {
        cells,
        width: u16::try_from(right - left).unwrap_or(0),
        height: u16::try_from(bottom - top).unwrap_or(0),
        cursor,
        hyperlinks: frame.hyperlinks.clone(),
        graphics: Vec::new(),
    }
}

/// Sends `input` to the focused pane. Reports it queued, not received: the
/// daemon's answer comes later and this call does not wait for it.
pub(crate) fn type_in(cx: &App, input: Input) -> Result<Value, Failure> {
    send_to_focused(cx, |_| terminal::event(input))
}

/// Scrolls the focused pane by `lines`, up into its history when positive. A
/// pane whose program reads the mouse gets the wheel; any other scrolls its
/// own history, as the computer's wheel does.
pub(crate) fn scroll(cx: &App, lines: i16) -> Result<Value, Failure> {
    send_to_focused(cx, |rect| ClientPaneInputEvent::Mouse {
        kind: if lines > 0 {
            ClientMouseKind::ScrollUp
        } else {
            ClientMouseKind::ScrollDown
        },
        position: ClientMousePosition::Cell {
            column: rect.width / 2,
            row: rect.height / 2,
        },
        geometry: None,
        modifiers: 0,
        lines: lines.unsigned_abs(),
    })
}

/// Sends the event `make` builds for the focused pane's inner rect.
fn send_to_focused(
    cx: &App,
    make: impl FnOnce(SurfaceRect) -> ClientPaneInputEvent,
) -> Result<Value, Failure> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let pane = frame
            .panes
            .iter()
            .find(|pane| pane.focused)
            .ok_or_else(|| Failure::Refused(tr("No pane has focus.").to_owned()))?;
        let handle = view
            .endpoints
            .get(view.selected_endpoint)
            .and_then(|endpoint| endpoint.connection.handle.as_ref())
            .ok_or_else(|| {
                Failure::Refused(tr("OFA is not connected to a terminal.").to_owned())
            })?;
        ConnectionBridge::send_input(
            handle,
            &frame.boot_id,
            &InputTarget::Pane(pane.pane_id.clone()),
            make(pane.inner_rect),
        )
        .map_err(|error| Failure::Refused(error.to_string()))?;
        Ok(json!({ "queued": true }))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// Claude Code's label as the status bar shows it, or null without a session.
pub(crate) fn claude(cx: &App) -> Value {
    with_frontmost(cx, |view| view.claude.full_label())
        .flatten()
        .map_or(Value::Null, Value::from)
}

/// The focused workspace's checkout, when it is one this client may run Git in.
pub(crate) fn checkout(cx: &App) -> Option<crate::pull_request::Input> {
    with_frontmost(cx, HerdrWindow::git_input).flatten()
}

/// This machine's listening ports, for the phone to open as web pages: the
/// number, the process, and the workspace whose pane opened it.
pub(crate) fn ports(cx: &App) -> Value {
    with_frontmost(cx, |view| {
        let snapshot = view.live.snapshot.as_deref();
        let label = |id: &str| {
            snapshot
                .and_then(|snapshot| snapshot.workspaces.iter().find(|w| w.workspace_id == id))
                .map(|w| w.label.clone())
        };
        let ports: Vec<Value> = view
            .listening_ports
            .local()
            .into_iter()
            .take(MAX_PORTS)
            .map(|(workspace, port)| {
                json!({
                    "port": port.number,
                    "process": port.process,
                    "workspace": label(workspace),
                })
            })
            .collect();
        json!({ "ports": ports })
    })
    .unwrap_or_else(|| json!({ "ports": [] }))
}

/// The most ports listed to the phone.
const MAX_PORTS: usize = 64;

/// The plan usage the window's status bar shows, for the phone's overview.
/// Reset times are Unix seconds, so the value only changes when usage does.
pub(crate) fn usage(cx: &App) -> Value {
    with_frontmost(cx, |view| {
        let Some(entry) = view.usage.current() else {
            return Value::Null;
        };
        let unix = |at: SystemTime| at.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs());
        let providers: Vec<Value> = entry
            .readings
            .iter()
            .map(|reading| {
                let report = reading.report.as_ref();
                json!({
                    "name": reading.provider.name(),
                    "plan": report.and_then(|report| report.account.plan.clone()),
                    "error": reading.error,
                    "windows": report.map_or_else(Vec::new, |report| {
                        report
                            .windows
                            .iter()
                            .map(|window| json!({
                                "title": window.kind.title(),
                                "used": window.used,
                                "resets_at": window.resets_at.and_then(unix),
                            }))
                            .collect()
                    }),
                })
            })
            .collect();
        json!({
            "providers": providers,
            "error": entry.error,
            "updated": entry.updated.and_then(unix),
        })
    })
    .unwrap_or(Value::Null)
}

/// Reads plan usage again, for the phone's refresh.
pub(crate) fn refresh_usage(cx: &mut App) -> Result<Value, Failure> {
    let handle = crate::autopilot::windows(cx)
        .into_iter()
        .next()
        .ok_or(Failure::Unavailable)?;
    handle
        .update(cx, |view, _, cx| view.refresh_usage_now(cx))
        .map_err(|_| Failure::Unavailable)?;
    Ok(json!({ "queued": true }))
}

/// The focused pane and the local daemon socket it is reached through, for a
/// phone that attaches to it. `None` for a window on another machine (SSH,
/// WSL), which the phone sees through [`screen`] instead.
pub(crate) fn attachable(cx: &App) -> Option<Attachable> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref()?;
        let pane = frame.panes.iter().find(|pane| pane.focused)?;
        let socket = view
            .endpoints
            .get(view.selected_endpoint)?
            .connection
            .target
            .socket_path()
            .ok()?;
        Some(Attachable {
            colors: colors(&view.theme),
            pane_id: pane.pane_id.clone(),
            socket,
        })
    })
    .flatten()
}

/// The window's theme as the phone paints it.
fn colors(theme: &crate::config::Theme) -> Colors {
    let mut palette = [0; 16];
    palette.copy_from_slice(&theme.palette[..16]);
    Colors {
        background: theme.background,
        cursor: theme.cursor,
        foreground: theme.foreground,
        palette,
    }
}

fn no_terminal() -> Failure {
    Failure::Refused(tr("OFA has no terminal to show yet.").to_owned())
}

/// Runs `read` on the frontmost main window, if one is open.
fn with_frontmost<T>(cx: &App, read: impl FnOnce(&HerdrWindow) -> T) -> Option<T> {
    let view = crate::autopilot::windows(cx)
        .into_iter()
        .find_map(|handle| handle.read(cx).ok())?;
    Some(read(view))
}
