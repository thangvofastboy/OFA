//! Desktop application state inspection, theme switching, and attention bell
//! endpoints for phone-to-PC remote control. File discovery and config saves
//! stay on the HTTP worker thread so the UI thread never blocks.

use crate::{
    caffeine::{Cup, Mode},
    config::{Config, Interface, Theme, ThemeName},
    remote::{api::Failure, desk},
};
use gpui::App;
use serde_json::{Value, json};

const MAX_THEMES: usize = 120;
const MAX_THEME_LEN: usize = 256;

/// Non-blocking snapshot of the active PC window read on the UI thread.
pub(in crate::remote) struct AppSnapshot {
    pub(in crate::remote) config: Config,
    pub(in crate::remote) sidebar_visible: bool,
    pub(in crate::remote) status_bar_visible: bool,
    pub(in crate::remote) zen_mode: bool,
    pub(in crate::remote) ide_mode: bool,
    pub(in crate::remote) explorer_visible: bool,
    pub(in crate::remote) fullscreen: bool,
    pub(in crate::remote) interface: &'static str,
    pub(in crate::remote) font_size: f32,
    pub(in crate::remote) theme: String,
    pub(in crate::remote) caffeine: &'static str,
    pub(in crate::remote) focused_host: Option<String>,
}

/// Captures the frontmost window's layout flags and configuration in memory.
pub(in crate::remote) fn snapshot(cx: &mut App) -> Result<AppSnapshot, Failure> {
    let caffeine = match crate::caffeine::cup(cx) {
        Cup::Off => "off",
        Cup::Pending => "pending",
        Cup::On(Mode::Indefinite) => "indefinite",
        Cup::On(Mode::UntilAgentsFinish) => "until_agents_finish",
    };
    desk::with_window(cx, |view, window, _| {
        let ide_mode = view.ide_on();
        let explorer_visible = view.tree_shown() && !ide_mode;
        let interface = match view.config.interface {
            Interface::Terminal => "terminal",
            Interface::App => "app",
            Interface::Ide => "ide",
        };
        let focused_host = view
            .endpoints
            .get(view.selected_endpoint)
            .map(|endpoint| endpoint.label.clone());
        Ok(AppSnapshot {
            config: view.config.clone(),
            sidebar_visible: view.sidebar_visible,
            status_bar_visible: view.status_bar_visible,
            zen_mode: view.zen_active(),
            ide_mode,
            explorer_visible,
            fullscreen: window.is_fullscreen(),
            interface,
            font_size: view.config.terminal.size,
            theme: view.config.theme.clone(),
            caffeine,
            focused_host,
        })
    })
}

/// Formats `snap` and discovers installed themes on the HTTP worker thread.
pub(in crate::remote) fn state_json(snap: AppSnapshot) -> Value {
    let mut themes = snap.config.available_themes().unwrap_or_else(|_| {
        Theme::BUILTIN_NAMES
            .iter()
            .copied()
            .map(str::to_owned)
            .collect()
    });
    themes.truncate(MAX_THEMES);
    json!({
        "sidebar_visible": snap.sidebar_visible,
        "status_bar_visible": snap.status_bar_visible,
        "zen_mode": snap.zen_mode,
        "ide_mode": snap.ide_mode,
        "explorer_visible": snap.explorer_visible,
        "fullscreen": snap.fullscreen,
        "interface": snap.interface,
        "font_size": snap.font_size,
        "theme": snap.theme,
        "themes": themes,
        "caffeine": snap.caffeine,
        "focused_host": snap.focused_host,
    })
}

/// Validates a theme name before dispatching a save to the worker thread.
pub(in crate::remote) fn validate_theme_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() || name.len() > MAX_THEME_LEN || name.chars().any(char::is_control) {
        return Err("Theme name must be 1 to 256 printable characters");
    }
    if ThemeName::parse(name).is_err() {
        return Err("Invalid theme specification");
    }
    Ok(name.to_owned())
}

/// Resolves and persists `name` on the HTTP worker thread; the config watcher reloads the UI.
pub(in crate::remote) fn apply_theme(config: Config, name: &str) -> Result<Value, Failure> {
    let name = validate_theme_name(name).map_err(|msg| Failure::Refused(msg.to_owned()))?;
    config
        .save_theme(&name)
        .map_err(|error| Failure::Refused(error.to_string()))?;
    Ok(json!({ "ok": true, "theme": name }))
}

/// Rings the active window's OS bell and requests attention when unfocused.
pub(in crate::remote) fn ring_bell(cx: &mut App) -> Result<Value, Failure> {
    desk::with_window(cx, |_, window, _| {
        if !window.is_window_active() {
            window.request_attention();
        }
        window.play_system_bell();
        Ok(json!({ "ok": true }))
    })
}

/// Validates an HTTP(S) URL requested from the phone for opening on the PC.
pub(in crate::remote) fn validate_browser_url(
    raw: &str,
) -> Result<crate::browser::WebUrl, &'static str> {
    crate::browser::WebUrl::try_from(raw.trim()).map_err(|_| "URL must be a valid http(s) address")
}

/// Opens a browser tab in the active PC window (or the system browser on platforms without embedded tabs).
pub(in crate::remote) fn open_browser_tab(
    cx: &mut App,
    url: Option<crate::browser::WebUrl>,
) -> Result<Value, Failure> {
    desk::with_window(cx, |view, window, cx| {
        view.open_browser_tab(url, window, cx);
        Ok(json!({ "ok": true, "embedded": crate::browser::EMBEDDED }))
    })
}

/// Brings the active OFA desktop window to the foreground.
pub(in crate::remote) fn focus_window(cx: &mut App) -> Result<Value, Failure> {
    desk::with_window(cx, |_, window, _| {
        window.activate_window();
        Ok(json!({ "ok": true }))
    })
}
