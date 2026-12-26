//! GUI settings. The daemon's own config is read only where the GUI honors a
//! preference the user already expressed there, never written and never used
//! to change daemon behavior. Managed defaults are refreshed from the binary;
//! `config-gpui.local.toml` holds persistent user overrides.
use crate::{
    Error, Result,
    contrast::Contrast,
    keymap::{Binding, DaemonKeys, Keymap, PaneKeys},
};
pub(crate) mod backdrop;
mod bitmap_fonts;
pub(crate) mod changed;
mod cleanup;
mod code;
pub(crate) mod colors;
mod devices;
mod edit;
mod features;
mod files;
mod font_weight;
mod fonts;
mod github;
pub(crate) mod grafana;
mod input;
mod interface;
mod keybindings;
mod layout;
pub(crate) mod linear;
pub(crate) mod my_theme;
mod notifications;
mod padding;
pub(crate) mod panes;
pub(crate) mod power;
pub(crate) mod preferences;
pub(crate) mod revert;
pub(crate) mod right_bar;
pub(crate) mod sandbox;
pub(crate) mod sidebar;
mod sidebar_style;
pub(crate) mod status_bar;
mod status_icons;
mod tasks;
pub(crate) mod undo;
pub(crate) mod window_presets;
pub(crate) use sidebar_style::parse_hex;
mod theme;
pub(crate) mod theme_schedule;
mod updates;
pub(crate) mod watch;
mod zen;

pub use backdrop::Backdrop;
pub use cleanup::Cleanup;
pub(crate) use cleanup::{AUTO_DELAY_SECS, AUTO_EVERY_HOURS, AUTO_MAX_GIB, AutoChange, AutoScopes};
pub use code::Code;
pub(crate) use code::Switch as CodeSwitch;
pub(crate) use code::TerminalSide;
pub use colors::Colors;
use devices::MAX_DEVICES;
pub(crate) use devices::{DeviceSettings, KeybindingSource};
pub(crate) use edit::{Editor, Layer, parse_value};
pub use features::{Feature, Features};
use files::write_config;
pub use font_weight::bold as bold_font_weight;
pub(crate) use fonts::FontFace;
use fonts::FontSettings;
#[cfg(any(test, feature = "integration-test"))]
pub use fonts::symbol_fallbacks;
pub use fonts::{FONT_SIZE_RANGE, FONT_SIZE_STEP, FontConfig};
pub use github::{GitHubAccount, GitHubConfig};
pub(crate) use github::{MAX_ACCOUNTS, valid_account_id, valid_owner};
pub use grafana::Grafana;
pub use input::Input;
pub use interface::Interface;
pub use layout::{Density, Layout, LayoutMode, Style};
pub use linear::Linear;
pub(crate) use notifications::NotificationDelivery;
pub use notifications::{
    BellConfig, ClipboardToast, ClipboardToastPosition, NotificationConfig, SoundConfig,
};
use notifications::{ClipboardToastSettings, NotificationSettings};
pub use padding::Padding;
pub(crate) use padding::{Axis, MAX_PADDING, Side, Sides};
pub use power::Power;
pub use right_bar::{Item as RightBarItem, RightBar};
pub use sandbox::SandboxConfig;
use serde::Deserialize;
pub(crate) use sidebar::{
    AgentLayout, AgentToken, MAX_ROWS as MAX_SIDEBAR_ROWS, Rows, SidebarConfigError, SidebarLayout,
    SidebarScope, SpaceLayout, SpaceToken, TokenStyle,
};
pub(crate) use sidebar_style::DeviceFooter;
pub use sidebar_style::{SelectMode, SidebarOverrides, SidebarStyle};
pub use status_bar::StatusBar;
pub use status_icons::StatusIcons;
use std::{
    collections::BTreeMap,
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
pub use tasks::Tasks;
pub use theme::Theme;
pub(crate) use theme::ThemeName;
pub(crate) use theme::mix;
pub use undo::Undo;
pub use updates::{UpdateChannel, UpdatesConfig};
pub use zen::{Zen, ZenWidth};

const DEFAULT_CONFIG: &str = include_str!("../config-gpui.example.toml");
// Compare the first line so Windows checkouts and editors can use CRLF.
const MANAGED_HEADER: &str = "# DO NOT EDIT -- WILL BE OVERWRITTEN";
/// Seeds the overrides file on first launch only. Existing overrides and
/// migrated personal configs are never rewritten, so settings placed here
/// reach new installs without changing what current users see.
const LOCAL_CONFIG: &str = "# OFA overrides. Saved changes reload automatically.\n# Unset keys inherit config-gpui.toml; tables merge key by key.\n\n# New installs start with the roomy rounded sidebar. Remove this line for\n# the managed default, or pick another layout listed in config-gpui.toml.\nlayout = \"comfortable-rounded\"\n";

pub(crate) mod corners;
#[derive(Clone, Debug)]
pub struct Config {
    // keep-sorted start
    /// Snapshot a checkout's files each time one of its agents starts or
    /// finishes a turn, so they can be rolled back.
    pub agent_checkpoints: bool,
    /// What shows behind the main window's terminals and chrome.
    pub backdrop: Backdrop,
    pub bell: BellConfig,
    /// Checkpoints kept per checkout; older ones are deleted as new ones
    /// arrive.
    pub checkpoint_limit: usize,
    /// `[cleanup]`: which running Docker containers the drawer may offer to stop.
    pub cleanup: Cleanup,
    /// Only the keys this GUI's own file sets, so Settings can tell an
    /// override from the Herdr value it shadows.
    pub(crate) clipboard_overrides: ClipboardToastSettings,
    pub clipboard_toast: ClipboardToast,
    pub code: Code,
    /// Accent colors on the chrome's icons; off draws them in the text colors.
    pub colorful_icons: bool,
    /// `[colors]`: the user's own colour for each part of the chrome.
    pub colors: Colors,
    pub confirm_close_pane: bool,
    pub confirm_close_tab: bool,
    /// Whether a workspace close shows its dialog when the check finds no
    /// unpublished work. Uncommitted or unpushed work always asks.
    pub confirm_close_workspace: bool,
    /// How far the app's own marks and labels stand off its chrome.
    pub contrast: Contrast,
    /// `corner_radius`: the chrome's corners in percent of their default
    /// radius, 0 for square to 200 for twice as round.
    pub corner_radius: u16,
    /// Per saved device, by catalog profile ID.
    pub(crate) devices: BTreeMap<String, DeviceSettings>,
    /// How the editor starts; the pane's `$VISUAL` or `$EDITOR` when unset.
    pub(crate) editor_command: Option<crate::editor::EditorCommand>,
    pub features: Features,
    /// Focus the split terminal pane under the pointer without clicking.
    pub focus_follows_mouse: bool,
    pub github: GitHubConfig,
    /// `[grafana]`: the server the Grafana tab reads.
    pub grafana: Grafana,
    /// Hides the application menu bar (File, Edit, View...) on Linux. The
    /// commands stay reachable from the palette and their shortcuts.
    pub hide_menu_bar: bool,
    /// Font resolution searched for an icon font for the terminal and found
    /// none installed, so Private Use Area glyphs draw as missing-glyph boxes.
    /// Never set when the config names the terminal's `fallback` itself.
    pub(crate) icon_font_missing: bool,
    /// Tools the startup dialog no longer offers to install, by tool id.
    pub ignored_tools: Vec<String>,
    /// The text cursor of OFA's own input fields.
    pub input: Input,
    /// The window's look: a terminal multiplexer's, or an app's.
    pub interface: Interface,
    /// Whether a terminal selection stays highlighted, and readable by
    /// selection tools, after it is copied.
    pub keep_selection_after_copy: bool,
    /// The `[keybindings]` table `keybindings` was built from, kept so a
    /// device's server keys can be layered under the same GUI overrides.
    pub(crate) keybinding_overrides: BTreeMap<String, Binding>,
    pub keybindings: Keymap,
    /// The interface language.
    pub language: crate::i18n::Language,
    pub layout: Layout,
    /// How much the app may spend on effects and background probes.
    /// `[linear]`: which issues the Linear tab lists.
    pub linear: Linear,
    /// Configured families, sorted, that font resolution found no installed
    /// family for; `diagnostic` reports them.
    pub(crate) missing_fonts: Vec<String>,
    /// The terminal's configured weight, when its family has no face at it.
    pub(crate) missing_weight: Option<font_weight::MissingWeight>,
    pub(crate) notification_overrides: NotificationSettings,
    pub notifications: NotificationConfig,
    /// Where a link-modifier click on a printed file path opens it.
    pub open_files_in: FileTarget,
    pub open_links_in: LinkTarget,
    pub option_as_alt: OptionAsAlt,
    /// The Orchestrator's text: its list, tabs and panels.
    pub orchestrator: FontConfig,
    pub palette: crate::palette::PaletteConfig,
    /// The `[pane_keys]` table `keybindings` was built from, for the same
    /// reason.
    pub(crate) pane_keys: PaneKeys,
    /// `[panes]`: how panes beside the focused one are drawn.
    pub panes: panes::Panes,
    pub power: Power,
    /// Whether a linked worktree whose pull request is merged is removed, and
    /// its workspace closed, without asking. The focused workspace still asks.
    /// A checkout with uncommitted files, or with ignored files a build cannot
    /// make again (an `.env`, a local database; `target/`, `node_modules/`
    /// and similar caches do not count), is kept.
    pub remove_merged_worktrees: bool,
    /// Which status bar items show, and how compactly.
    pub right_bar: RightBar,
    /// `[sandbox]`: the container gate checks run in, when it names an image.
    pub sandbox: SandboxConfig,
    pub show_agents: bool,
    /// The mark before a device's name in the sidebar, in the layouts that
    /// draw one: where the device runs and how it is reached.
    pub show_device_icons: bool,
    /// Ports each workspace listens on, in the sidebar and the status bar.
    pub show_listening_ports: bool,
    /// The repository owner's avatar, or the GitHub mark, before a space's name.
    pub show_repository_icons: bool,
    /// The search field at the top of the sidebar's spaces list.
    pub show_sidebar_search: bool,
    /// Claude Code agents' sub-agents under their sidebar rows.
    pub show_sub_agents: bool,
    /// Sub-agents under every Claude Code agent, not only the focused one.
    pub show_sub_agents_all: bool,
    /// Sub-agent rows open; when false, a summary line opens them.
    pub show_sub_agents_expanded: bool,
    /// CPU and memory of the selected host in the status bar.
    pub show_system_load: bool,
    pub sidebar: FontConfig,
    /// Daemon sidebar rows, falling back to defaults when invalid.
    pub sidebar_layout: SidebarLayout,
    /// Spacing overrides, host colours, and selection marking for the sidebar.
    pub sidebar_style: SidebarStyle,
    /// Wheel scrollback draws panes between rows, following the OS deltas.
    pub smooth_scroll: bool,
    /// How loud agent notification sounds play.
    pub sound: SoundConfig,
    pub status_bar: StatusBar,
    /// Drawn status icons in place of Herdr's dots or symbols; `None` follows Herdr.
    pub status_icons: Option<StatusIcons>,
    pub tabs: FontConfig,
    /// `[tasks]`: the dispatch hub's role table and default limits.
    pub tasks: Tasks,
    pub terminal: FontConfig,
    /// Blank space around every terminal's cells.
    pub terminal_padding: Padding,
    pub theme: String,
    /// `[theme_schedule]`: the times a `light:…,dark:…` theme switches sides.
    pub theme_schedule: theme_schedule::ThemeSchedule,
    pub ui: FontConfig,
    /// `[undo]`: extra patterns that make a check command risky.
    pub undo: Undo,
    /// Keys the file names that this build does not know, sorted. They are
    /// ignored, as Herdr ignores its own, so a config written by a newer
    /// build or with a typo still loads; `diagnostic` reports them.
    pub unknown_keys: Vec<String>,
    /// Which releases the in-app updater offers.
    pub updates: UpdatesConfig,
    pub usage: crate::usage::UsageConfig,
    /// What Toggle Zen Mode does beyond hiding the chrome.
    pub zen: Zen,
    // keep-sorted end
}

/// Where a link-modifier click on a terminal's web link opens it. Holding
/// Alt (Option on macOS) as well opens it in the other one.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LinkTarget {
    #[default]
    System,
    /// A browser tab in the workspace, where the build can show pages.
    BrowserTab,
}

/// Where a clicked file path opens. Alt-click (Option on macOS) opens it in
/// the other one.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FileTarget {
    /// The terminal editor, in a pane beside the one that printed the path.
    /// Folders, images, and PDFs still open in the system's application.
    #[default]
    Editor,
    /// The system's default application.
    System,
}

/// Whether macOS Option sends Alt shortcuts to a pane or types the character
/// the keyboard layout puts on it. Other platforms have no Option layer, so
/// Alt always reaches the pane there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionAsAlt {
    /// The left Option sends Alt on the U.S. and ABC layouts, whose Option
    /// layer only holds symbols like `π` and dead keys like `´`; the right
    /// Option still types them. Both type elsewhere, where Option holds `@`,
    /// `[`, or letters.
    #[default]
    Auto,
    Always,
    Never,
    /// Only the left Option sends Alt; the right one types.
    Left,
    /// Only the right Option sends Alt; the left one types.
    Right,
}

/// Which Option keys a keystroke was made with, as macOS reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionKeys {
    pub left: bool,
    pub right: bool,
}

impl OptionKeys {
    /// What a keystroke whose side is unknown counts as: the left key,
    /// which is where Alt has always been.
    pub const LEFT: Self = Self {
        left: true,
        right: false,
    };

    /// The side from an `NSEvent`'s modifier flags, whose device-dependent
    /// bits tell the two keys apart. Flags naming neither count as the left.
    #[cfg(any(target_os = "macos", test))]
    pub fn from_device_flags(flags: usize) -> Self {
        const LEFT: usize = 0x20;
        const RIGHT: usize = 0x40;
        let keys = Self {
            left: flags & LEFT != 0,
            right: flags & RIGHT != 0,
        };
        if keys.left || keys.right {
            keys
        } else {
            Self::LEFT
        }
    }
}

impl OptionAsAlt {
    /// macOS layouts whose Option characters a terminal user rarely types.
    const ALT_LAYOUTS: [&'static str; 2] = ["com.apple.keylayout.US", "com.apple.keylayout.ABC"];

    /// Whether Option-modified keys made with `keys` go to the pane as Alt
    /// under `layout`, the platform keyboard layout ID.
    pub fn sends_alt(self, layout: &str, keys: OptionKeys) -> bool {
        if !cfg!(target_os = "macos") {
            return true;
        }
        match self {
            Self::Auto => Self::ALT_LAYOUTS.contains(&layout) && keys.left,
            Self::Always => true,
            Self::Never => false,
            Self::Left => keys.left,
            Self::Right => keys.right,
        }
    }
}

impl<'de> Deserialize<'de> for OptionAsAlt {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            Bool(bool),
            Name(String),
        }
        const NAMES: &[&str] = &["auto", "left", "right"];
        match Value::deserialize(deserializer)? {
            Value::Bool(true) => Ok(Self::Always),
            Value::Bool(false) => Ok(Self::Never),
            Value::Name(name) => match name.as_str() {
                "auto" => Ok(Self::Auto),
                "left" => Ok(Self::Left),
                "right" => Ok(Self::Right),
                _ => Err(serde::de::Error::unknown_variant(&name, NAMES)),
            },
        }
    }
}

/// The daemon's config is read for a handful of keys, so a file far larger
/// than any hand-written config is skipped rather than parsed on every load.
const MAX_DAEMON_CONFIG_BYTES: u64 = 1 << 20;

impl Default for Config {
    fn default() -> Self {
        let fonts::DefaultFonts {
            monospace,
            sans: ui,
            ..
        } = fonts::PLATFORM_FONTS;
        let font = |family: &str, size| FontConfig {
            family: family.into(),
            size,
            fallbacks: None,
            line_height_multiple: None,
            weight: gpui::FontWeight::NORMAL,
        };
        Self {
            // keep-sorted start
            agent_checkpoints: true,
            backdrop: Backdrop::default(),
            bell: BellConfig::default(),
            checkpoint_limit: crate::checkpoint::KEEP,
            cleanup: Cleanup::default(),
            clipboard_overrides: ClipboardToastSettings::default(),
            clipboard_toast: ClipboardToast::default(),
            code: Code::default(),
            colorful_icons: true,
            colors: Colors::default(),
            confirm_close_pane: true,
            confirm_close_tab: true,
            confirm_close_workspace: true,
            contrast: Contrast::default(),
            corner_radius: corners::DEFAULT_PERCENT,
            devices: BTreeMap::new(),
            editor_command: None,
            features: Features::default(),
            focus_follows_mouse: true,
            github: GitHubConfig::default(),
            grafana: Grafana::default(),
            hide_menu_bar: false,
            icon_font_missing: false,
            ignored_tools: Vec::new(),
            input: Input::default(),
            interface: Interface::default(),
            keep_selection_after_copy: true,
            keybinding_overrides: BTreeMap::new(),
            keybindings: Keymap::default(),
            language: crate::i18n::Language::default(),
            layout: Layout::default(),
            linear: Linear::default(),
            missing_fonts: Vec::new(),
            missing_weight: None,
            notification_overrides: NotificationSettings::default(),
            notifications: NotificationConfig::default(),
            open_files_in: FileTarget::default(),
            open_links_in: LinkTarget::default(),
            option_as_alt: OptionAsAlt::default(),
            // The Orchestrator reads in the interface face at a size its own setting
            // holds, not the terminal's.
            orchestrator: font(ui, 14.0),
            palette: crate::palette::PaletteConfig::default(),
            pane_keys: PaneKeys::new(),
            panes: panes::Panes::default(),
            power: Power::default(),
            remove_merged_worktrees: false,
            right_bar: RightBar::default(),
            sandbox: SandboxConfig::default(),
            show_agents: true,
            show_device_icons: true,
            show_listening_ports: true,
            show_repository_icons: true,
            show_sidebar_search: true,
            show_sub_agents: true,
            show_sub_agents_all: true,
            show_sub_agents_expanded: true,
            show_system_load: true,
            sidebar: font(monospace, 12.0),
            sidebar_layout: SidebarLayout::default(),
            sidebar_style: SidebarStyle::default(),
            smooth_scroll: true,
            sound: SoundConfig::default(),
            status_bar: StatusBar::default(),
            status_icons: None,
            // Tabs are terminal chrome, so they read in the monospace face the
            // sidebar and terminal use, as they do in the reference UI.
            tabs: font(monospace, 12.0),
            tasks: Tasks::default(),
            terminal: font(monospace, 14.0),
            terminal_padding: Padding::default(),
            theme: "Default".into(),
            theme_schedule: Default::default(),
            ui: font(ui, 12.0),
            undo: Undo::default(),
            unknown_keys: Vec::new(),
            updates: UpdatesConfig::default(),
            usage: crate::usage::UsageConfig::default(),
            zen: Zen::default(),
            // keep-sorted end
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Settings {
    // keep-sorted start
    agent_checkpoints: Option<bool>,
    backdrop: Backdrop,
    bell: BellConfig,
    checkpoint_limit: Option<u16>,
    cleanup: Cleanup,
    clipboard_toast: ClipboardToastSettings,
    code: Code,
    colorful_icons: Option<bool>,
    colors: Colors,
    confirm_close_pane: Option<bool>,
    confirm_close_tab: Option<bool>,
    confirm_close_workspace: Option<bool>,
    contrast: Contrast,
    corner_radius: Option<u16>,
    devices: BTreeMap<String, DeviceSettings>,
    editor_command: Option<crate::editor::EditorCommand>,
    features: Features,
    focus_follows_mouse: Option<bool>,
    github: GitHubConfig,
    grafana: Grafana,
    hide_menu_bar: Option<bool>,
    ignored_tools: Option<Vec<String>>,
    input: Input,
    interface: Interface,
    keep_selection_after_copy: Option<bool>,
    keybindings: BTreeMap<String, Binding>,
    language: crate::i18n::Language,
    layout: Layout,
    linear: Linear,
    notifications: NotificationSettings,
    open_files_in: FileTarget,
    open_links_in: LinkTarget,
    option_as_alt: OptionAsAlt,
    orchestrator: FontSettings,
    palette: crate::palette::PaletteConfig,
    pane_keys: PaneKeys,
    panes: panes::Panes,
    power: Power,
    remove_merged_worktrees: Option<bool>,
    right_bar: RightBar,
    sandbox: SandboxConfig,
    show_agents: Option<bool>,
    show_device_icons: Option<bool>,
    show_listening_ports: Option<bool>,
    show_repository_icons: Option<bool>,
    show_sidebar_search: Option<bool>,
    show_sub_agents: Option<bool>,
    show_sub_agents_all: Option<bool>,
    show_sub_agents_expanded: Option<bool>,
    show_system_load: Option<bool>,
    sidebar: sidebar_style::SidebarSettings,
    smooth_scroll: Option<bool>,
    sound: SoundConfig,
    status_bar: StatusBar,
    status_icons: Option<StatusIcons>,
    tabs: FontSettings,
    tasks: Tasks,
    terminal: FontSettings,
    theme: Option<String>,
    theme_schedule: theme_schedule::ThemeSchedule,
    ui: FontSettings,
    undo: Undo,
    updates: UpdatesConfig,
    usage: crate::usage::UsageConfig,
    zen: zen::ZenSettings,
    // keep-sorted end
}

/// Windows sets `USERPROFILE` rather than `HOME`, and upstream Herdr reads both.
pub(crate) fn home() -> Result<PathBuf> {
    let variable = |name| env::var_os(name).filter(|value: &std::ffi::OsString| !value.is_empty());
    variable("HOME")
        .or_else(|| {
            if cfg!(windows) {
                variable("USERPROFILE")
            } else {
                None
            }
        })
        .map(PathBuf::from)
        .ok_or(Error::MissingHome)
}

/// The directory holding this app's `herdr` configuration directory. Upstream
/// Herdr puts it under `%APPDATA%` on Windows, and the GUI config lives beside
/// the daemon's, so the same root has to be used on both sides, including the
/// login shell's `XDG_CONFIG_HOME` for a launch that did not inherit it.
fn config_root() -> Result<PathBuf> {
    match herdr_client::local_var("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        Some(value) => {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                return Err(Error::RelativeConfigRoot);
            }
            Ok(path)
        }
        None => {
            #[cfg(windows)]
            if let Some(roaming) = env::var_os("APPDATA").filter(|value| !value.is_empty()) {
                return Ok(PathBuf::from(roaming));
            }
            #[cfg(windows)]
            return Ok(home()?.join("AppData").join("Roaming"));
            #[cfg(not(windows))]
            Ok(home()?.join(".config"))
        }
    }
}

/// The daemon's own config file, resolved exactly as herdr resolves it. Every
/// GUI reader of those settings shares this one answer.
pub(crate) fn daemon_config_path(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> PathBuf {
    if let Some(path) = get("HERDR_CONFIG_PATH") {
        return path.into();
    }
    let root = get("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            #[cfg(windows)]
            {
                if let Some(root) = get("APPDATA") {
                    return PathBuf::from(root);
                }
                get("HOME")
                    .or_else(|| get("USERPROFILE"))
                    .map(PathBuf::from)
                    .map(|home| home.join("AppData/Roaming"))
                    .unwrap_or_else(env::temp_dir)
            }
            #[cfg(not(windows))]
            get("HOME")
                .map(PathBuf::from)
                .map(|home| home.join(".config"))
                .unwrap_or_else(env::temp_dir)
        });
    // Share production TUI settings even in a debug GUI build or SSH session.
    root.join("herdr/config.toml")
}

/// What the GUI honors from the daemon's own config.
#[derive(Clone, Debug, Default)]
struct Daemon {
    clipboard_toast: ClipboardToast,
    keys: DaemonKeys,
    sidebar_layout: SidebarLayout,
}

/// A config file the GUI does not own can hold anything, including settings
/// from a newer herdr, so only the keys read here matter and anything
/// unreadable, oversized, malformed, or unrecognized leaves the defaults alone.
fn daemon_settings(path: &Path) -> Daemon {
    if fs::metadata(path).is_ok_and(|data| data.len() > MAX_DAEMON_CONFIG_BYTES) {
        return Daemon::default();
    }
    let Some(table) = fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
    else {
        return Daemon::default();
    };
    Daemon {
        clipboard_toast: daemon_clipboard_toast(&table),
        keys: DaemonKeys::from_table(table.get("keys").and_then(toml::Value::as_table)),
        sidebar_layout: SidebarLayout::from_daemon_config(&table).unwrap_or_default(),
    }
}

fn daemon_clipboard_toast(table: &toml::Table) -> ClipboardToast {
    let mut resolved = ClipboardToast::default();
    let Some(clipboard) = table
        .get("ui")
        .and_then(|ui| ui.get("toast")?.get("clipboard")?.as_table())
    else {
        return resolved;
    };
    if let Some(enabled) = clipboard.get("enabled").and_then(toml::Value::as_bool) {
        resolved.enabled = enabled;
    }
    if let Some(position) = clipboard
        .get("position")
        .cloned()
        .and_then(|position| position.try_into().ok())
    {
        resolved.position = position;
    }
    resolved
}

impl Config {
    pub fn path() -> Result<PathBuf> {
        Ok(config_root()?.join("herdr/config-gpui.toml"))
    }

    pub fn local_path() -> Result<PathBuf> {
        Ok(Self::path()?.with_extension("local.toml"))
    }

    /// Warnings naming the keys this build ignored and the configured fonts
    /// that are not installed, one line each, if any.
    pub(crate) fn diagnostic(&self) -> Option<String> {
        const LISTED: usize = 5;
        let list = |items: &[String]| {
            let listed = items[..items.len().min(LISTED)].join(", ");
            match items.len().saturating_sub(LISTED) {
                0 => listed,
                more => format!("{listed} and {more} more"),
            }
        };
        let mut lines = Vec::new();
        if !self.unknown_keys.is_empty() {
            lines.push(format!(
                "config-gpui.local.toml: ignoring unknown keys {}",
                list(&self.unknown_keys)
            ));
        }
        if self.layout.legacy_sidebar_gap.is_some() {
            lines.push(
                "config-gpui.local.toml: layout.sidebar_gap is deprecated; use terminal.padding_x"
                    .to_owned(),
            );
        }
        if !self.missing_fonts.is_empty() {
            let fonts: Vec<String> = self
                .missing_fonts
                .iter()
                .map(|family| format!("\"{family}\""))
                .collect();
            lines.push(format!("Configured fonts not installed: {}", list(&fonts)));
        }
        if let Some(missing) = &self.missing_weight {
            lines.push(format!(
                "\"{}\" has no {} face; using its nearest weight",
                missing.family,
                font_weight::describe(missing.weight)
            ));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    pub fn load() -> Result<Self> {
        Self::load_path(&Self::path()?, &daemon_config_path(herdr_client::local_var))
    }

    /// First-frame settings only: no lock, migration, writes, or fsync. The
    /// background load performs maintenance after the window has appeared.
    pub(crate) fn load_startup() -> Result<Self> {
        Self::load_startup_path(&Self::path()?, &daemon_config_path(herdr_client::local_var))
    }

    fn load_startup_path(path: &Path, daemon: &Path) -> Result<Self> {
        let (text, source) = Self::overrides_text(path)?;
        Self::parse_layers([DEFAULT_CONFIG, &text], &daemon_settings(daemon))
            .map_err(|error| error.at_path(&source))
    }

    /// The user's overrides as the app reads them now, and the file they
    /// come from, without writing anything.
    pub(super) fn overrides_text(path: &Path) -> Result<(String, PathBuf)> {
        let local = path.with_extension("local.toml");
        Ok(match fs::read_to_string(&local) {
            Ok(text) => (text, local),
            // Without overrides or a personal config to migrate, maintenance
            // will seed the first-launch overrides; show them from frame one.
            Err(error) if error.kind() == ErrorKind::NotFound => match fs::read_to_string(path) {
                Ok(text) if text.lines().next() != Some(MANAGED_HEADER) => (text, path.to_owned()),
                Ok(_) => (LOCAL_CONFIG.into(), local),
                Err(error) if error.kind() == ErrorKind::NotFound => (LOCAL_CONFIG.into(), local),
                Err(error) => return Err(Error::from(error).at_path(path)),
            },
            Err(error) => return Err(Error::from(error).at_path(&local)),
        })
    }

    /// `daemon` is the herdr config whose settings this GUI also honors. It is
    /// read for those keys alone and never written; a missing one is normal.
    fn load_path(path: &Path, daemon: &Path) -> Result<Self> {
        let base = daemon_settings(daemon);
        let (_lock, local) = Self::prepare_files(path)?;
        let text =
            fs::read_to_string(&local).map_err(|error| Error::from(error).at_path(&local))?;
        // Validate the override independently so bad types/unknown keys cannot
        // disappear inside the merge. Empty arrays explicitly replace defaults.
        Self::parse_over(&text, &base).map_err(|error| error.at_path(&local))?;
        Self::parse_layers([DEFAULT_CONFIG, &text], &base).map_err(|error| error.at_path(&local))
    }

    /// The GUI file on its own, with nothing layered under it: the shape the
    /// tests below read, since loading also consults the daemon's config.
    #[cfg(test)]
    fn parse(text: &str) -> Result<Self> {
        Self::parse_over(text, &Daemon::default())
    }

    /// `base` is what the daemon's own config asked for, which every key this
    /// file names overrides.
    fn parse_over(text: &str, base: &Daemon) -> Result<Self> {
        Self::parse_layers([text], base)
    }

    /// The files layered as loading layers them, later ones over earlier.
    fn merged<'a>(texts: impl IntoIterator<Item = &'a str>) -> Result<toml::Value> {
        let mut builder = config_loader::Config::builder();
        for text in texts {
            builder = builder.add_source(config_loader::File::from_str(
                text,
                config_loader::FileFormat::Toml,
            ));
        }
        let loaded = builder.build()?;
        // Config's typed deserializer coerces strings/numbers. Preserve TOML
        // types so existing strict font and theme validation remains intact.
        Ok(loaded.try_deserialize()?)
    }

    fn parse_layers<'a>(texts: impl IntoIterator<Item = &'a str>, base: &Daemon) -> Result<Self> {
        let value = Self::merged(texts)?;
        let mut unknown_keys = Vec::new();
        let mut settings: Settings = serde_ignored::deserialize(value, |path| {
            unknown_keys.push(path.to_string());
        })?;
        settings.keybindings.retain(|name, _| {
            let known = crate::controls::COMMANDS
                .iter()
                .any(|info| info.name == name);
            if !known {
                unknown_keys.push(format!("keybindings.{name}"));
            }
            known
        });
        unknown_keys.extend(settings.usage.retain_known());
        // Only catalog profile IDs name a device; anything else is ignored
        // and reported like any other unknown key.
        settings.devices.retain(|id, _| {
            let known = herdr_client::valid_profile_id(id);
            if !known {
                unknown_keys.push(format!("devices.{id}"));
            }
            known
        });
        // Only the terminal grid takes a line height or weight. The other
        // faces draw fixed chrome whose emphasis sets its own weights, so
        // there both are ignored like any other unknown key.
        unknown_keys.extend(
            [
                ("sidebar", &mut settings.sidebar.font),
                ("tabs", &mut settings.tabs),
                ("orchestrator", &mut settings.orchestrator),
                ("ui", &mut settings.ui),
            ]
            .into_iter()
            .flat_map(|(name, face)| face.reject_terminal_keys(name)),
        );
        // Unknown keys are ignored, but a credential pasted into the file,
        // `[github]` or one of its accounts, is refused so it is noticed and
        // removed rather than left on disk.
        if let Some(name) = ["client_secret", "private_key", "token"]
            .into_iter()
            .find(|name| {
                unknown_keys.iter().any(|key| {
                    key.strip_prefix("github.")
                        .is_some_and(|rest| rest.rsplit('.').next() == Some(*name))
                })
            })
        {
            return Err(Error::GitHubSecretInConfig(name));
        }
        // A newer build may keep more accounts or owners than this one.
        unknown_keys.extend(settings.github.limit_accounts());
        unknown_keys.sort();
        unknown_keys.dedup();
        let mut config = Self {
            unknown_keys,
            ..Self::default()
        };
        settings.github.client_id_with_override(None)?;
        settings.github.check_accounts()?;
        config.github = settings.github;
        config.features = settings.features;
        config.notification_overrides = settings.notifications;
        config.notifications = settings
            .notifications
            .resolve(NotificationConfig::default());
        config.clipboard_overrides = settings.clipboard_toast;
        config.clipboard_toast = settings.clipboard_toast.resolve(base.clipboard_toast);
        config.bell = settings.bell;
        config.sound = settings.sound;
        config.updates = settings.updates;
        config.tasks = settings.tasks;
        config.cleanup = settings.cleanup;
        config.sidebar_layout = base.sidebar_layout.clone();
        let (padding_x, padding_y) = settings.terminal.take_padding();
        config.terminal_padding = Padding::resolve(
            padding_x.as_ref(),
            padding_y.as_ref(),
            settings.layout.legacy_sidebar_gap,
        )?;
        config.layout = settings.layout;
        config.sidebar_style = settings.sidebar.style()?;
        config.keybindings =
            Keymap::with_overrides(&settings.keybindings, &settings.pane_keys, &base.keys)?;
        config.keybinding_overrides = settings.keybindings;
        config.pane_keys = settings.pane_keys;
        config.panes = settings.panes;
        if settings.devices.len() > MAX_DEVICES {
            return Err(Error::TooManyDevices(MAX_DEVICES));
        }
        for (id, device) in &settings.devices {
            device.validate(id)?;
        }
        config.devices = settings.devices;
        settings.palette.validate()?;
        config.palette = settings.palette;
        if let Some(theme) = settings.theme {
            if theme.trim().is_empty() {
                return Err(Error::EmptyTheme);
            }
            ThemeName::parse(&theme)?;
            config.theme = theme;
        }
        // keep-sorted start
        config.agent_checkpoints = settings.agent_checkpoints.unwrap_or(true);
        config.colorful_icons = settings.colorful_icons.unwrap_or(true);
        config.confirm_close_pane = settings.confirm_close_pane.unwrap_or(true);
        config.confirm_close_tab = settings.confirm_close_tab.unwrap_or(true);
        config.confirm_close_workspace = settings.confirm_close_workspace.unwrap_or(true);
        config.focus_follows_mouse = settings.focus_follows_mouse.unwrap_or(true);
        config.ignored_tools = settings.ignored_tools.unwrap_or_default();
        config.interface = settings.interface;
        config.language = settings.language;
        config.remove_merged_worktrees = settings.remove_merged_worktrees.unwrap_or(false);
        config.show_agents = settings.show_agents.unwrap_or(true);
        config.show_device_icons = settings.show_device_icons.unwrap_or(true);
        config.show_listening_ports = settings.show_listening_ports.unwrap_or(true);
        config.show_repository_icons = settings.show_repository_icons.unwrap_or(true);
        config.show_sidebar_search = settings.show_sidebar_search.unwrap_or(true);
        config.show_sub_agents = settings.show_sub_agents.unwrap_or(true);
        config.show_sub_agents_all = settings.show_sub_agents_all.unwrap_or(true);
        config.show_sub_agents_expanded = settings.show_sub_agents_expanded.unwrap_or(true);
        config.show_system_load = settings.show_system_load.unwrap_or(true);
        config.smooth_scroll = settings.smooth_scroll.unwrap_or(true);
        // keep-sorted end
        // Checked first, so a bad value never reaches the globals set below.
        settings.input.validate()?;
        config.input = settings.input;
        crate::caret::set(config.input.caret());
        crate::caret::set_terminal_width(config.input.terminal_cursor_width);
        crate::icons::set_colorful(config.colorful_icons);
        config.status_bar = settings.status_bar;
        config.code = settings.code;
        config.colors = settings.colors;
        settings.theme_schedule.validate()?;
        config.theme_schedule = settings.theme_schedule;
        config.right_bar = settings.right_bar;
        crate::orchestrator::linear::filter::set(&settings.linear);
        config.linear = settings.linear;
        settings.grafana.validate()?;
        config.grafana = settings.grafana;
        config.power = settings.power;
        crate::gates::risk::set_patterns(&settings.undo.patterns);
        config.undo = settings.undo;
        crate::power::set(config.power.profile);
        crate::devcontainer::set(settings.sandbox.sandbox());
        config.sandbox = settings.sandbox;
        config.status_icons = settings.status_icons;
        config.zen = settings.zen.try_into()?;
        if let Some(limit) = settings.checkpoint_limit {
            if !crate::checkpoint::LIMIT_RANGE.contains(&usize::from(limit)) {
                return Err(Error::InvalidCheckpointLimit);
            }
            config.checkpoint_limit = usize::from(limit);
        }
        settings.backdrop.validate()?;
        config.backdrop = settings.backdrop;
        config.contrast = settings.contrast;
        if let Some(radius) = settings.corner_radius {
            if !corners::RANGE.contains(&radius) {
                return Err(Error::InvalidCornerRadius);
            }
            config.corner_radius = radius;
        }
        config.usage = settings.usage;
        config.option_as_alt = settings.option_as_alt;
        config.open_links_in = settings.open_links_in;
        config.open_files_in = settings.open_files_in;
        config.editor_command = settings.editor_command;
        config.keep_selection_after_copy = settings.keep_selection_after_copy.unwrap_or(true);
        config.hide_menu_bar = settings.hide_menu_bar.unwrap_or(false);
        fonts::apply_all(
            &mut config,
            settings.sidebar.font,
            settings.orchestrator,
            settings.tabs,
            settings.terminal,
            settings.ui,
        )?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests;
