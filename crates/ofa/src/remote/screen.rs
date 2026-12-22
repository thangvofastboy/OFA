//! The focused terminal for the phone: the frontmost window's live surface,
//! rendered, and input sent to its focused pane through the window's
//! connection. It also moves focus to an agent's pane, scrolls that pane,
//! clicks where the phone tapped, and reads the plan usage the window shows.
//! All run on the UI thread.
use super::{
    api::Failure,
    pane_attach::Attachable,
    terminal::{self, Colors, Input, Screen, Spot},
};
use crate::{
    agent_prompt::{self, Choose, Prompt},
    i18n::tr,
    terminal::{InputTarget, wheel_target},
    window::HerdrWindow,
};
use gpui::{App, Modifiers};
use herdr_client::{
    ClientHandle,
    protocol::{
        ClientMouseButton, ClientMouseKind, ClientMousePosition, ClientPaneInputEvent, FrameData,
        PaneSurfaceFrame, PaneSurfacePane, SurfaceRect,
    },
    scrollback::{SelectionReadParams, TextPoint},
};
use serde_json::{Value, json};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

/// The longest pane id the phone may name.
pub(crate) const MAX_PANE_ID: usize = 128;

/// Formats the screen revision stamp sent to the phone so [`aim`] can recover
/// the shown pane id even when scroll offset or colons appear in the id.
pub(super) fn format_revision(
    projection_revision: u64,
    surface_revision: u64,
    theme_hash: u64,
    pane_id: &str,
    scroll_offset: u64,
) -> String {
    format!("{projection_revision}:{surface_revision}:{theme_hash:x}:{pane_id}:{scroll_offset}")
}

/// Extracts the pane id encoded by [`format_revision`] (or legacy 4-part revisions
/// without a trailing scroll offset), returning `""` for whole-tab frames.
pub(super) fn revision_pane(revision: &str) -> Option<&str> {
    let tail = revision.splitn(4, ':').nth(3)?;
    match tail.rsplit_once(':') {
        Some((pane, offset))
            if !offset.is_empty() && offset.bytes().all(|b| b.is_ascii_digit()) =>
        {
            Some(pane)
        }
        _ => Some(tail),
    }
}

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
        let focused = frame.panes.iter().find(|pane| pane.focused);
        let pane = pane_only.then_some(focused).flatten();
        let scroll = focused.and_then(|p| p.scroll);
        let scroll_offset = scroll.map_or(0, |s| s.offset_from_bottom);
        let scroll_max = scroll.map_or(0, |s| s.max_offset_from_bottom);
        // A theme change repaints the phone too, so the colors are in the revision.
        let mut theme = DefaultHasher::new();
        colors.hash(&mut theme);
        let revision = format_revision(
            frame.projection_revision,
            frame.surface_revision,
            theme.finish(),
            pane.map_or("", |pane| pane.pane_id.as_str()),
            scroll_offset,
        );
        if known == Some(revision.as_str()) {
            return Ok(None);
        }
        let mut rendered = match pane {
            Some(pane) => terminal::render(&crop(&frame.frame, pane.inner_rect), revision, colors),
            None => terminal::render(&frame.frame, revision, colors),
        };
        rendered.scroll_offset = scroll_offset;
        rendered.scroll_max = scroll_max;
        Ok(Some(rendered))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

pub(super) enum ScrollbackPending {
    Immediate(Value),
    Pending {
        end_row: u32,
        inbox: Arc<Mutex<crate::scrollback::Inbox>>,
        pane_id: String,
        request_id: String,
        start_row: u32,
    },
}

/// Non-blocking UI-thread dispatch to read a slice of terminal scrollback above the viewport.
pub(super) fn queue_scrollback_read(
    cx: &App,
    before_row: Option<u32>,
    lines: u32,
) -> Result<ScrollbackPending, Failure> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let pane = frame
            .panes
            .iter()
            .find(|pane| pane.focused)
            .ok_or_else(|| Failure::Refused(tr("No pane has focus.").to_owned()))?;
        let pane_id = pane.pane_id.clone();
        if !view.live.supports_selection_read {
            return Ok(ScrollbackPending::Immediate(json!({
                "supported": false,
                "pane_id": pane_id,
                "start_row": 0,
                "end_row": 0,
                "has_more": false,
                "lines": [],
            })));
        }
        let viewport_top = pane.scroll.map_or(0, |s| {
            u32::try_from(
                s.max_offset_from_bottom
                    .saturating_sub(s.offset_from_bottom),
            )
            .unwrap_or(u32::MAX)
        });
        let end_row = before_row.map_or(viewport_top, |row| row.min(viewport_top));
        if end_row == 0 {
            return Ok(ScrollbackPending::Immediate(json!({
                "supported": true,
                "pane_id": pane_id,
                "start_row": 0,
                "end_row": 0,
                "has_more": false,
                "lines": [],
            })));
        }
        let start_row = end_row.saturating_sub(lines.clamp(1, 400));
        let endpoint = view.endpoints.get(view.selected_endpoint).ok_or_else(|| {
            Failure::Refused(tr("OFA is not connected to a terminal.").to_owned())
        })?;
        let handle = endpoint.connection.handle.as_ref().ok_or_else(|| {
            Failure::Refused(tr("OFA is not connected to a terminal.").to_owned())
        })?;
        let inbox = endpoint.connection.scrollback.clone();
        let params = SelectionReadParams {
            pane_id: pane_id.clone(),
            anchor: TextPoint {
                row: start_row,
                col: 0,
            },
            cursor: TextPoint {
                row: end_row.saturating_sub(1),
                col: u16::MAX,
            },
            content_revision: None,
        };
        let request_id = inbox
            .try_lock()
            .map_err(|_| Failure::Unavailable)?
            .send(|| handle.read_selection(&frame.boot_id, &params))
            .map_err(|err| Failure::Refused(err.to_string()))?;
        Ok(ScrollbackPending::Pending {
            end_row,
            inbox,
            pane_id,
            request_id,
            start_row,
        })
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

/// Sends `inputs` to the focused pane, in order, as one message. Reports them
/// queued, not received: the daemon's answer comes later and this call does
/// not wait for it.
pub(crate) fn type_in(cx: &App, inputs: impl IntoIterator<Item = Input>) -> Result<Value, Failure> {
    send_to_focused(cx, |_| inputs.into_iter().map(terminal::event))
}

/// Scrolls the focused pane by `lines`, up into its history when positive. A
/// pane whose program reads the mouse gets the wheel; any other scrolls its
/// own history, as the computer's wheel does.
pub(crate) fn scroll(cx: &App, lines: i16) -> Result<Value, Failure> {
    send_to_focused(cx, |pane| {
        scroll_events(pane.inner_rect, pane.mouse_reporting, lines)
    })
}

/// The most wheel events one phone scroll sends a mouse-reporting program.
pub(super) const MAX_WHEEL_EVENTS: u16 = 64;

/// The wheel events for scrolling a pane by `lines`, up when positive. Herdr
/// gives a mouse-reporting program one wheel button per event whatever its
/// count, so that pane gets one-line events, at most `MAX_WHEEL_EVENTS`; any
/// other pane gets one event with the whole count for Herdr's own history.
/// `lines` is never 0: the API refuses it before here.
pub(super) fn scroll_events(
    rect: SurfaceRect,
    mouse_reporting: bool,
    lines: i16,
) -> Vec<ClientPaneInputEvent> {
    let count = if mouse_reporting {
        lines.unsigned_abs().min(MAX_WHEEL_EVENTS)
    } else {
        1
    };
    let event = ClientPaneInputEvent::Mouse {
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
        lines: if mouse_reporting {
            1
        } else {
            lines.unsigned_abs()
        },
    };
    vec![event; usize::from(count)]
}

/// Sends the events `make` builds for the focused pane, as one input message.
fn send_to_focused<E: IntoIterator<Item = ClientPaneInputEvent>>(
    cx: &App,
    make: impl FnOnce(&PaneSurfacePane) -> E,
) -> Result<Value, Failure> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let pane = frame
            .panes
            .iter()
            .find(|pane| pane.focused)
            .ok_or_else(|| Failure::Refused(tr("No pane has focus.").to_owned()))?;
        connection(view)?
            .send_input(&frame.boot_id, &pane.pane_id, make(pane))
            .map_err(|error| Failure::Refused(error.to_string()))?;
        Ok(json!({ "queued": true }))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// The menu the pane `pane_id` waits on, read from the cells the frontmost
/// window holds. Only its focused pane is read: a phone answers what the
/// computer shows, and nothing else.
pub(crate) fn prompt(cx: &App, pane_id: &str) -> Result<Option<Prompt>, Failure> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let pane = focused_pane(frame, pane_id)?;
        Ok(agent_prompt::on_surface(frame, &pane.pane_id))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// The pane screen a phone's answer last went to: boot, pane, and the
/// pane's content revision. A second answer to the same screen is refused,
/// as the first one's keys may not have reached the agent yet and would
/// otherwise be pressed twice, the second time on a question never shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Answered(Option<(String, String, u64)>);

impl gpui::Global for Answered {}

/// Answers the menu the focused pane `pane_id` waits on with `choose`. The
/// screen is read again here, in the same call that sends the keys, so a
/// question that changed since the phone saw it is refused, not answered.
pub(crate) fn choose(cx: &mut App, pane_id: &str, choose: Choose) -> Result<Value, Failure> {
    let last = cx.try_global::<Answered>().cloned().unwrap_or_default();
    let (seen, sent) = with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let pane = focused_pane(frame, pane_id)?;
        let seen = Answered(Some((
            frame.boot_id.clone(),
            pane.pane_id.clone(),
            pane.content_revision,
        )));
        let already = || Failure::Refused(tr("The question was already answered.").to_owned());
        if seen == last {
            return Err(already());
        }
        let shown = agent_prompt::on_surface(frame, &pane.pane_id).ok_or_else(already)?;
        let plan = agent_prompt::plan(&shown, choose)
            .map_err(|error| Failure::Refused(error.to_string()))?;
        let connection = connection(view)?;
        let sent = agent_prompt::messages(plan)
            .into_iter()
            .try_for_each(|events| connection.send_input(&frame.boot_id, &pane.pane_id, events));
        Ok((seen, sent))
    })
    .unwrap_or(Err(Failure::Unavailable))?;
    // Kept even when a send failed: a typed answer whose Enter did not queue
    // has its words in already, and a second answer would type them again.
    cx.set_global(seen);
    sent.map_err(|error| Failure::Refused(error.to_string()))?;
    Ok(json!({ "queued": true }))
}

/// The pane `pane_id` when it is the one the window has focused.
fn focused_pane<'a>(
    frame: &'a PaneSurfaceFrame,
    pane_id: &str,
) -> Result<&'a PaneSurfacePane, Failure> {
    frame
        .panes
        .iter()
        .find(|pane| pane.focused && pane.pane_id == pane_id)
        .ok_or_else(|| Failure::Refused(tr("Focus that agent on the computer first.").to_owned()))
}

/// The window's link to its daemon.
fn connection(view: &HerdrWindow) -> Result<&ClientHandle, Failure> {
    view.endpoints
        .get(view.selected_endpoint)
        .and_then(|endpoint| endpoint.connection.handle.as_ref())
        .ok_or_else(|| Failure::Refused(tr("OFA is not connected to a terminal.").to_owned()))
}

/// Why a phone's tap clicked nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reason {
    /// The tapped row is no longer what the phone showed.
    Changed,
    /// The program under the tap does not read the mouse.
    NoMouse,
    /// The tap is past the row's text, or on no pane.
    Outside,
    /// A popup covers the terminal, and the phone is not shown it.
    Popup,
}

/// The phone's answer to a tap: queued, or why nothing was.
pub(super) fn click_answer(clicked: Result<(), Reason>) -> Value {
    let reason = match clicked {
        Ok(()) => return json!({ "queued": true }),
        Err(Reason::Changed) => "changed",
        Err(Reason::NoMouse) => "no_mouse",
        Err(Reason::Outside) => "outside",
        Err(Reason::Popup) => "popup",
    };
    json!({ "queued": false, "reason": reason })
}

/// Clicks where the phone tapped: UTF-16 `offset` into row `row` of the frame
/// it was shown, `text` being that row as shown and `revision` that frame's.
/// Reports the click queued, not received, as [`type_in`] does.
pub(super) fn click(
    cx: &App,
    row: u16,
    offset: u32,
    text: &str,
    revision: &str,
    pane_only: bool,
) -> Result<Result<(), Reason>, Failure> {
    with_frontmost(cx, |view| {
        let surface = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        // As the computer's mouse: no click into a surface still being rebuilt.
        if !view.live.surface_ready() {
            return Ok(Err(Reason::Changed));
        }
        let (target, events) = match aim(surface, row, offset, text, revision, pane_only) {
            Ok(aimed) => aimed,
            Err(reason) => return Ok(Err(reason)),
        };
        let handle = connection(view)?;
        // Press and release go in one message, so a full queue cannot take
        // the press and leave the button held.
        match &target {
            InputTarget::Pane(id) => handle.send_input(&surface.boot_id, id, events),
            InputTarget::Popup(id) => handle.send_popup_input(&surface.boot_id, id, events),
        }
        .map_err(|error| Failure::Refused(error.to_string()))?;
        Ok(Ok(()))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// The pane a tap lands in and the left press and release that click it, as
/// the computer's mouse would, or why it clicks nothing. The tap is in the
/// frame [`screen`] gave the phone: the focused pane alone with `pane_only`
/// when one has focus, else the whole tab. `revision` is that frame's.
pub(super) fn aim(
    surface: &PaneSurfaceFrame,
    row: u16,
    offset: u32,
    text: &str,
    revision: &str,
    pane_only: bool,
) -> Result<(InputTarget, [ClientPaneInputEvent; 2]), Reason> {
    // The phone is shown the grid under a popup, never the popup itself.
    if surface.popup.is_some() {
        return Err(Reason::Popup);
    }
    let pane = pane_only
        .then(|| surface.panes.iter().find(|pane| pane.focused))
        .flatten();
    // A frame's revision encodes the pane it showed (empty for the whole
    // tab) plus scroll offset: once focus moves or pane-only is toggled, the
    // phone's rows belong to another frame.
    let shown = revision_pane(revision);
    if shown != Some(pane.map_or("", |pane| pane.pane_id.as_str())) {
        return Err(Reason::Changed);
    }
    let spot = match pane {
        Some(pane) => {
            terminal::column_at(&crop(&surface.frame, pane.inner_rect), row, offset, text)
        }
        None => terminal::column_at(&surface.frame, row, offset, text),
    };
    let column = match spot {
        Spot::Column(column) => column,
        Spot::Changed => return Err(Reason::Changed),
        Spot::Outside => return Err(Reason::Outside),
    };
    let (left, top) = pane.map_or((0, 0), |pane| (pane.inner_rect.x, pane.inner_rect.y));
    // One unit per cell, aimed at the cell's middle.
    let hit = wheel_target(
        surface,
        f32::from(left) + f32::from(column) + 0.5,
        f32::from(top) + f32::from(row) + 0.5,
        1.0,
        1.0,
    )
    .ok_or(Reason::Outside)?;
    if !hit.mouse_reporting {
        return Err(Reason::NoMouse);
    }
    let events = [
        ClientMouseKind::Down(ClientMouseButton::Left),
        ClientMouseKind::Up(ClientMouseButton::Left),
    ]
    .map(|kind| hit.mouse_event(kind, Modifiers::default()));
    Ok((hit.target, events))
}

/// Claude Code's label as the status bar shows it, or null without a session.
pub(crate) fn claude(cx: &App) -> Value {
    with_frontmost(cx, |view| view.claude.full_label())
        .flatten()
        .map_or(Value::Null, Value::from)
}

/// The last Claude reply's share of its model's window (0..=100), or null.
pub(crate) fn context_percent(cx: &App) -> Value {
    with_frontmost(cx, |view| view.claude.context_percent())
        .flatten()
        .map_or(Value::Null, |percent| {
            Value::from(f64::from(percent.round()))
        })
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
pub(super) fn with_frontmost<T>(cx: &App, read: impl FnOnce(&HerdrWindow) -> T) -> Option<T> {
    let view = crate::autopilot::windows(cx)
        .into_iter()
        .find_map(|handle| handle.read(cx).ok())?;
    Some(read(view))
}
