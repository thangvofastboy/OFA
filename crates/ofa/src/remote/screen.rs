//! The focused terminal for the phone: the frontmost window's live surface,
//! rendered, and input sent to its focused pane through the window's
//! connection. Both run on the UI thread and only read what the window holds.
use super::{
    api::Failure,
    terminal::{self, Colors, Input, Screen},
};
use crate::{connection::ConnectionBridge, i18n::tr, terminal::InputTarget, window::HerdrWindow};
use gpui::App;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The focused terminal, or `None` when `known` still names its revision.
pub(crate) fn screen(cx: &App, known: Option<&str>) -> Result<Option<Screen>, Failure> {
    with_frontmost(cx, |view| {
        let frame = view.live.surface.as_deref().ok_or_else(no_terminal)?;
        let colors = colors(&view.theme);
        // A theme change repaints the phone too, so the colors are in the revision.
        let mut theme = DefaultHasher::new();
        colors.hash(&mut theme);
        let revision = format!(
            "{}:{}:{:x}",
            frame.projection_revision,
            frame.surface_revision,
            theme.finish()
        );
        if known == Some(revision.as_str()) {
            return Ok(None);
        }
        Ok(Some(terminal::render(&frame.frame, revision, colors)))
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// Sends `input` to the focused pane. Reports it queued, not received: the
/// daemon's answer comes later and this call does not wait for it.
pub(crate) fn type_in(cx: &App, input: Input) -> Result<Value, Failure> {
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
            terminal::event(input),
        )
        .map_err(|error| Failure::Refused(error.to_string()))?;
        Ok(json!({ "queued": true }))
    })
    .unwrap_or(Err(Failure::Unavailable))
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
