//! Targeted native preference edits, serialized by the managed-config lock.
use super::*;
use herdr_client::protocol::ToastHerdrPosition;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Preference {
    ConfirmCloseTab(bool),
    ConfirmClosePane(bool),
    ConfirmCloseWorkspace(bool),
    RemoveMergedWorktrees(bool),
    ShowSystemLoad(bool),
    AgentCheckpoints(bool),
    /// `checkpoint_limit`; `None` removes it, keeping the default.
    CheckpointLimit(Option<u16>),
    /// `interface`: an agent's terminal, or a chat.
    Interface(Interface),
    ShowListeningPorts(bool),
    ShowSidebarSearch(bool),
    ShowRepositoryIcons(bool),
    /// `colorful_icons`: accent colors on the chrome's icons.
    ColorfulIcons(bool),
    /// `status_icons`; `None` removes it, following Herdr's indicator style.
    StatusIcons(Option<StatusIcons>),
    ShowDeviceIcons(bool),
    SmoothScroll(bool),
    /// `corner_radius`, in percent.
    CornerRadius(u16),
    /// `[panes] dim_unfocused`.
    DimUnfocusedPanes(bool),
    /// `[panes] focus_ring`.
    FocusRing(bool),
    /// `[input] ctrl_scroll_zoom`.
    CtrlScrollZoom(bool),
    /// `[input] zoom_per_tab`.
    ZoomPerTab(bool),
    /// `[right_bar] show`: the quick-access strip on the right edge.
    RightBarShow(bool),
    /// One icon's key under `[right_bar]`.
    RightBarItem(RightBarItem, bool),
    /// `[power] profile`: how much the app may spend on effects and probes.
    PowerProfile(crate::power::Profile),
    /// `language`: the interface language.
    Language(crate::i18n::Language),
    FocusFollowsMouse(bool),
    NotificationEnabled(Option<bool>),
    NotificationDelay(Option<u64>),
    NotificationPosition(Option<ToastHerdrPosition>),
    /// `[notifications] finished`: GUI-only, so there is no shared value to follow.
    NotificationFinished(bool),
    ClipboardEnabled(Option<bool>),
    ClipboardPosition(Option<ClipboardToastPosition>),
    /// `[terminal] padding_x` or `padding_y`: both sides of one axis.
    TerminalPadding(Axis, Sides),
    /// `[sound] volume`, in percent.
    SoundVolume(u8),
    StatusBar(status_bar::Edit),
    /// `[usage] inline`: whether the sidebar draws the daemon's configured rows.
    UsageInline(bool),
    /// `[updates] channel`: whether the updater also offers beta releases.
    UpdateChannel(UpdateChannel),
    /// One `[features]` flag.
    Feature(Feature, bool),
    /// One `[code]` switch.
    Code(CodeSwitch, bool),
    /// `[colors] <key>`, or the same under `[colors.light]` or
    /// `[colors.dark]`: a part's own colour, or none to follow the theme.
    Color(colors::ColorKey, colors::Scope, Option<u32>),
    /// The whole `[colors]` table, as an imported file sets it.
    Colors(Box<Colors>),
    /// `[theme_schedule]`; none removes the table.
    ThemeSchedule(theme_schedule::ThemeSchedule),
    /// `[code] terminal`: where IDE mode puts the terminal.
    CodeTerminal(TerminalSide),
    KeepSelectionAfterCopy(bool),
    /// `hide_menu_bar`.
    HideMenuBar(bool),
    /// `[palette] double_shift`.
    PaletteDoubleShift(bool),
    /// `[bell] attention`.
    BellAttention(bool),
    /// `[bell] sound`.
    BellSound(bool),
    /// `[usage] topbar`.
    UsageTopbar(bool),
    /// `[usage] refresh_minutes`.
    UsageRefreshMinutes(u16),
    /// `[usage] show_detected`.
    UsageShowDetected(bool),
    /// `[zen] fullscreen`.
    ZenFullscreen(bool),
    OpenLinksIn(LinkTarget),
    OpenFilesIn(FileTarget),
    OptionAsAlt(OptionAsAlt),
    /// `[terminal] line_height`; `None` removes it.
    TerminalLineHeight(Option<f32>),
    /// `[terminal] weight`, 100 to 900; `None` removes it.
    TerminalWeight(Option<u16>),
    /// `[zen] font_size`; `None` removes it.
    ZenFontSize(Option<f32>),
    /// `[zen] width` in columns; `None` removes it.
    ZenColumns(Option<u16>),
    /// `[zen] width` as a share of the window, written `"80%"`.
    ZenPercent(u8),
    /// `[usage] browser_cookies`.
    UsageBrowserCookies(bool),
    /// `editor_command`; `None` removes it.
    EditorCommand(Option<crate::editor::EditorCommand>),
    /// `[palette] project_roots`; empty removes it.
    ProjectRoots(Vec<String>),
    /// `[usage] show_providers`; empty removes it.
    UsageShowProviders(Vec<String>),
    /// `[usage] hide_providers`; empty removes it.
    UsageHideProviders(Vec<String>),
    /// `[linear] assignees`; empty removes it.
    LinearAssignees(Vec<String>),
    /// `[linear] statuses`; empty removes it.
    LinearStatuses(Vec<String>),
    /// `[terminal] fallback`; empty removes it.
    TerminalFallback(Vec<String>),
    /// `[github] oauth_client_id`; `None` removes it, using the built-in app.
    GitHubClientId(Option<String>),
    /// `[github] allow_plaintext_credentials`.
    GitHubPlaintext(bool),
    /// Removes `ignored_tools`, so the startup dialog offers every tool again.
    ClearIgnoredTools,
    /// Removes the key at this dotted path, and the tables it empties, so
    /// its default applies again.
    Unset(Vec<String>),
    /// `None` removes the override so the layout preset's value applies.
    SidebarIndent(Option<f32>),
    SidebarRowPadding(Option<f32>),
    SidebarRowGap(Option<f32>),
    SidebarHostGap(Option<f32>),
    SidebarSelect(SelectMode),
    /// `[sidebar] device_footer`: when the sidebar draws its device footer.
    SidebarDeviceFooter(DeviceFooter),
    /// One `[pane_keys]` entry; `None` removes it.
    PaneKey {
        key: String,
        value: Option<String>,
    },
    /// `None` removes the host's colour.
    HostColor {
        host: String,
        color: Option<u32>,
    },
}

/// A `[sidebar]` metric key, checked against the parser's band table.
fn sidebar_metric(
    key: &'static str,
    value: Option<f32>,
) -> Result<(Option<&'static str>, &'static str, Option<toml_edit::Value>)> {
    if let Some(value) = value {
        let max = SidebarOverrides::BANDS
            .iter()
            .find_map(|(name, max)| (*name == key).then_some(*max))
            .unwrap_or(0.);
        if !value.is_finite() || !(0.0..=max).contains(&value) {
            return Err(Error::InvalidSidebarMetric { key, max });
        }
    }
    Ok((
        Some("sidebar"),
        key,
        value.map(|value| toml_edit::Value::from(f64::from(value))),
    ))
}

/// A string array, or `None` to remove the key when there is nothing in it.
fn list(items: Vec<String>) -> Option<toml_edit::Value> {
    (!items.is_empty()).then(|| toml_edit::Value::Array(items.into_iter().collect()))
}

impl Config {
    pub(crate) fn save_preference(edit: Preference) -> Result<()> {
        let (_lock, local) = Self::prepare_files(&Self::path()?)?;
        Self::save_preference_path(edit, &local)
    }

    pub(super) fn save_preference_path(edit: Preference, path: &Path) -> Result<()> {
        let result = (|| -> Result<()> {
            let text = match fs::read_to_string(path) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::NotFound => LOCAL_CONFIG.into(),
                Err(error) => return Err(error.into()),
            };
            let mut document = text.parse::<toml_edit::DocumentMut>()?;
            let (table, key, value) = match edit {
                Preference::ConfirmCloseTab(value) => {
                    (None, "confirm_close_tab", Some(value.into()))
                }
                Preference::ConfirmClosePane(value) => {
                    (None, "confirm_close_pane", Some(value.into()))
                }
                Preference::ConfirmCloseWorkspace(value) => {
                    (None, "confirm_close_workspace", Some(value.into()))
                }
                Preference::RemoveMergedWorktrees(value) => {
                    (None, "remove_merged_worktrees", Some(value.into()))
                }
                Preference::ShowSystemLoad(value) => (None, "show_system_load", Some(value.into())),
                Preference::AgentCheckpoints(value) => {
                    (None, "agent_checkpoints", Some(value.into()))
                }
                Preference::CheckpointLimit(value) => {
                    if value.is_some_and(|value| {
                        !crate::checkpoint::LIMIT_RANGE.contains(&usize::from(value))
                    }) {
                        return Err(Error::InvalidCheckpointLimit);
                    }
                    (
                        None,
                        "checkpoint_limit",
                        value.map(|value| i64::from(value).into()),
                    )
                }
                Preference::ShowListeningPorts(value) => {
                    (None, "show_listening_ports", Some(value.into()))
                }
                Preference::ShowSidebarSearch(value) => {
                    (None, "show_sidebar_search", Some(value.into()))
                }
                Preference::ShowRepositoryIcons(value) => {
                    (None, "show_repository_icons", Some(value.into()))
                }
                Preference::ColorfulIcons(value) => (None, "colorful_icons", Some(value.into())),
                Preference::ShowDeviceIcons(value) => {
                    (None, "show_device_icons", Some(value.into()))
                }
                Preference::SmoothScroll(value) => (None, "smooth_scroll", Some(value.into())),
                Preference::DimUnfocusedPanes(value) => {
                    (Some("panes"), "dim_unfocused", Some(value.into()))
                }
                Preference::FocusRing(value) => (Some("panes"), "focus_ring", Some(value.into())),
                Preference::CornerRadius(value) => {
                    if !corners::RANGE.contains(&value) {
                        return Err(Error::InvalidCornerRadius);
                    }
                    (None, "corner_radius", Some(i64::from(value).into()))
                }
                Preference::CtrlScrollZoom(value) => {
                    (Some("input"), "ctrl_scroll_zoom", Some(value.into()))
                }
                Preference::ZoomPerTab(value) => {
                    (Some("input"), "zoom_per_tab", Some(value.into()))
                }
                Preference::RightBarShow(value) => (Some("right_bar"), "show", Some(value.into())),
                Preference::RightBarItem(item, value) => {
                    (Some("right_bar"), item.key(), Some(value.into()))
                }
                Preference::PowerProfile(profile) => {
                    (Some("power"), "profile", Some(profile.key().into()))
                }
                Preference::Language(language) => (None, "language", Some(language.key().into())),
                Preference::StatusIcons(value) => (
                    None,
                    "status_icons",
                    value.map(|icons| icons.as_str().into()),
                ),
                Preference::FocusFollowsMouse(value) => {
                    (None, "focus_follows_mouse", Some(value.into()))
                }
                Preference::NotificationEnabled(value) => {
                    (Some("notifications"), "enabled", value.map(Into::into))
                }
                Preference::NotificationDelay(value) => {
                    if value.is_some_and(|value| value > 3600) {
                        return Err(crate::herdr_settings::Error::ToastDelay.into());
                    }
                    (
                        Some("notifications"),
                        "delay_seconds",
                        value.map(|value| toml_edit::Value::from(value as i64)),
                    )
                }
                Preference::NotificationPosition(value) => (
                    Some("notifications"),
                    "position",
                    value.map(|value| {
                        toml_edit::Value::from(match value {
                            ToastHerdrPosition::TopLeft => "top-left",
                            ToastHerdrPosition::TopRight => "top-right",
                            ToastHerdrPosition::BottomLeft => "bottom-left",
                            ToastHerdrPosition::BottomRight => "bottom-right",
                        })
                    }),
                ),
                Preference::NotificationFinished(value) => {
                    (Some("notifications"), "finished", Some(value.into()))
                }
                Preference::ClipboardEnabled(value) => {
                    (Some("clipboard_toast"), "enabled", value.map(Into::into))
                }
                Preference::ClipboardPosition(value) => (
                    Some("clipboard_toast"),
                    "position",
                    value.map(|value| {
                        toml_edit::Value::from(match value {
                            ClipboardToastPosition::TopLeft => "top-left",
                            ClipboardToastPosition::TopCenter => "top-center",
                            ClipboardToastPosition::TopRight => "top-right",
                            ClipboardToastPosition::BottomLeft => "bottom-left",
                            ClipboardToastPosition::BottomCenter => "bottom-center",
                            ClipboardToastPosition::BottomRight => "bottom-right",
                        })
                    }),
                ),
                Preference::SidebarIndent(value) => sidebar_metric("indent", value)?,
                Preference::SidebarRowPadding(value) => sidebar_metric("row_padding", value)?,
                Preference::SidebarRowGap(value) => sidebar_metric("gap", value)?,
                Preference::SidebarHostGap(value) => sidebar_metric("host_gap", value)?,
                Preference::SidebarSelect(mode) => (
                    Some("sidebar"),
                    "select",
                    Some(toml_edit::Value::from(match mode {
                        SelectMode::Row => "row",
                        SelectMode::Group => "group",
                        SelectMode::GroupDim => "group-dim",
                    })),
                ),
                Preference::SidebarDeviceFooter(footer) => (
                    Some("sidebar"),
                    "device_footer",
                    Some(toml_edit::Value::from(footer.as_str())),
                ),
                Preference::Colors(colors) => {
                    document.insert("colors", toml_edit::Item::Table(colors.table()));
                    return write_config(path, &document.to_string());
                }
                Preference::ThemeSchedule(schedule) => {
                    schedule.validate()?;
                    match schedule.table() {
                        Some(table) => document.insert("theme_schedule", table.into()),
                        None => document.remove("theme_schedule"),
                    };
                    return write_config(path, &document.to_string());
                }
                Preference::Unset(keys) => {
                    changed::unset(&mut document, &keys)?;
                    return write_config(path, &document.to_string());
                }
                Preference::PaneKey { key, value } => {
                    let table = document
                        .entry("pane_keys")
                        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
                        .as_table_like_mut()
                        .ok_or(crate::herdr_settings::Error::Table("pane_keys"))?;
                    match value {
                        Some(value) => {
                            table.insert(&key, toml_edit::Item::Value(value.into()));
                        }
                        None => {
                            table.remove(&key);
                        }
                    }
                    return write_config(path, &document.to_string());
                }
                Preference::HostColor { host, color } => {
                    if let Some(color) = color.filter(|color| *color > 0xFF_FFFF) {
                        return Err(Error::InvalidHostColor {
                            host,
                            value: format!("#{color:x}"),
                        });
                    }
                    let sidebar = document
                        .entry("sidebar")
                        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
                        .as_table_like_mut()
                        .ok_or(crate::herdr_settings::Error::Table("sidebar"))?;
                    let hosts = sidebar
                        .entry("hosts")
                        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
                        .as_table_like_mut()
                        .ok_or(crate::herdr_settings::Error::Table("sidebar.hosts"))?;
                    match color {
                        Some(color) => {
                            let mut value = toml_edit::Value::from(format!("#{color:06x}"));
                            // A comment on the old colour stays with the new one.
                            if let Some(previous) =
                                hosts.get(&host).and_then(toml_edit::Item::as_value)
                            {
                                *value.decor_mut() = previous.decor().clone();
                            }
                            hosts.insert(&host, toml_edit::Item::Value(value));
                        }
                        None => {
                            hosts.remove(&host);
                        }
                    }
                    return write_config(path, &document.to_string());
                }
                Preference::StatusBar(edit) => {
                    let (key, value) = edit.entry();
                    (Some("status_bar"), key, Some(value))
                }
                Preference::SoundVolume(value) => {
                    if value > SoundConfig::MAX_VOLUME {
                        return Err(Error::InvalidSoundVolume);
                    }
                    (Some("sound"), "volume", Some(i64::from(value).into()))
                }
                Preference::UsageInline(value) => (Some("usage"), "inline", Some(value.into())),
                Preference::UpdateChannel(channel) => {
                    (Some("updates"), "channel", Some(channel.as_str().into()))
                }
                Preference::Feature(feature, value) => {
                    (Some("features"), feature.key(), Some(value.into()))
                }
                Preference::Code(switch, value) => (Some("code"), switch.key(), Some(value.into())),
                Preference::CodeTerminal(side) => {
                    (Some("code"), "terminal", Some(side.key().into()))
                }
                Preference::Color(key, scope, color) => {
                    colors::write(&mut document, key, scope, color)?;
                    return write_config(path, &document.to_string());
                }
                Preference::KeepSelectionAfterCopy(value) => {
                    (None, "keep_selection_after_copy", Some(value.into()))
                }
                Preference::HideMenuBar(value) => (None, "hide_menu_bar", Some(value.into())),
                Preference::PaletteDoubleShift(value) => {
                    (Some("palette"), "double_shift", Some(value.into()))
                }
                Preference::BellAttention(value) => (Some("bell"), "attention", Some(value.into())),
                Preference::BellSound(value) => (Some("bell"), "sound", Some(value.into())),
                Preference::UsageTopbar(value) => (Some("usage"), "topbar", Some(value.into())),
                Preference::UsageRefreshMinutes(minutes) => {
                    // The page offers only values in range; a caller's is pulled into it.
                    let minutes = minutes.clamp(
                        crate::usage::MIN_REFRESH_MINUTES,
                        crate::usage::MAX_REFRESH_MINUTES,
                    );
                    (
                        Some("usage"),
                        "refresh_minutes",
                        Some(i64::from(minutes).into()),
                    )
                }
                Preference::UsageShowDetected(value) => {
                    (Some("usage"), "show_detected", Some(value.into()))
                }
                Preference::ZenFullscreen(value) => (Some("zen"), "fullscreen", Some(value.into())),
                Preference::ClearIgnoredTools => (None, "ignored_tools", None),
                Preference::GitHubClientId(id) => {
                    if let Some(id) = &id {
                        GitHubConfig {
                            oauth_client_id: Some(id.clone()),
                            ..GitHubConfig::default()
                        }
                        .client_id_with_override(None)?;
                    }
                    (Some("github"), "oauth_client_id", id.map(Into::into))
                }
                Preference::GitHubPlaintext(value) => (
                    Some("github"),
                    "allow_plaintext_credentials",
                    Some(value.into()),
                ),
                Preference::EditorCommand(command) => (
                    None,
                    "editor_command",
                    command.map(|command| command.as_str().into()),
                ),
                Preference::ProjectRoots(roots) => {
                    crate::palette::PaletteConfig {
                        double_shift: true,
                        project_roots: roots.clone(),
                    }
                    .validate()?;
                    (Some("palette"), "project_roots", list(roots))
                }
                Preference::UsageShowProviders(ids) => (Some("usage"), "show_providers", list(ids)),
                Preference::UsageHideProviders(ids) => (Some("usage"), "hide_providers", list(ids)),
                Preference::LinearAssignees(items) => (Some("linear"), "assignees", list(items)),
                Preference::LinearStatuses(items) => (Some("linear"), "statuses", list(items)),
                Preference::TerminalFallback(families) => {
                    if families.len() > fonts::MAX_FONT_FALLBACKS {
                        return Err(Error::TooManyFontFallbacks("terminal"));
                    }
                    (Some("terminal"), "fallback", list(families))
                }
                Preference::ZenPercent(share) => {
                    if !(10..=100).contains(&share) {
                        return Err(Error::InvalidZenWidth);
                    }
                    (Some("zen"), "width", Some(format!("{share}%").into()))
                }
                Preference::UsageBrowserCookies(value) => {
                    (Some("usage"), "browser_cookies", Some(value.into()))
                }
                Preference::TerminalLineHeight(value) => {
                    if value.is_some_and(|value| !fonts::LINE_HEIGHT_RANGE.contains(&value)) {
                        return Err(Error::InvalidLineHeight("terminal"));
                    }
                    let value = value.map(|value| f64::from((value * 100.).round() / 100.).into());
                    (Some("terminal"), "line_height", value)
                }
                Preference::TerminalWeight(value) => {
                    if value.is_some_and(|value| !(100..=900).contains(&value)) {
                        return Err(Error::InvalidFontWeight("terminal"));
                    }
                    (
                        Some("terminal"),
                        "weight",
                        value.map(|value| i64::from(value).into()),
                    )
                }
                Preference::ZenFontSize(value) => {
                    if value.is_some_and(|value| !FONT_SIZE_RANGE.contains(&value)) {
                        return Err(Error::InvalidZenFontSize);
                    }
                    (
                        Some("zen"),
                        "font_size",
                        value.map(|value| f64::from(value).into()),
                    )
                }
                Preference::ZenColumns(value) => {
                    if value.is_some_and(|value| !(20..=1000).contains(&value)) {
                        return Err(Error::InvalidZenWidth);
                    }
                    (
                        Some("zen"),
                        "width",
                        value.map(|value| i64::from(value).into()),
                    )
                }
                Preference::Interface(view) => {
                    let name = match view {
                        Interface::Terminal => "terminal",
                        Interface::App => "app",
                    };
                    (None, "interface", Some(name.into()))
                }
                Preference::OpenLinksIn(target) => {
                    let name = match target {
                        LinkTarget::System => "system",
                        LinkTarget::BrowserTab => "browser-tab",
                    };
                    (None, "open_links_in", Some(name.into()))
                }
                Preference::OpenFilesIn(target) => {
                    let name = match target {
                        FileTarget::Editor => "editor",
                        FileTarget::System => "system",
                    };
                    (None, "open_files_in", Some(name.into()))
                }
                // The parser takes true and false for both Options, names otherwise.
                Preference::OptionAsAlt(choice) => {
                    let value = match choice {
                        OptionAsAlt::Always => true.into(),
                        OptionAsAlt::Never => false.into(),
                        OptionAsAlt::Auto => "auto".into(),
                        OptionAsAlt::Left => "left".into(),
                        OptionAsAlt::Right => "right".into(),
                    };
                    (None, "option_as_alt", Some(value))
                }
                Preference::TerminalPadding(axis, sides) => {
                    // The deprecated gap only stands in for an unset
                    // horizontal padding, so the key replacing it removes it
                    // and the file names the value once.
                    if axis == Axis::X
                        && let Some(layout) = document
                            .get_mut("layout")
                            .and_then(toml_edit::Item::as_table_like_mut)
                    {
                        layout.remove("sidebar_gap");
                    }
                    // Whole pixels stay integers, as a person would write them.
                    let pixels = |side: f32| {
                        if side.fract() == 0. {
                            toml_edit::Value::from(side as i64)
                        } else {
                            toml_edit::Value::from(f64::from(side))
                        }
                    };
                    // Sides that agree are one number; a pair names each.
                    let value = if sides.start() == sides.end() {
                        pixels(sides.start())
                    } else {
                        toml_edit::Value::Array(
                            [sides.start(), sides.end()]
                                .map(pixels)
                                .into_iter()
                                .collect(),
                        )
                    };
                    (Some("terminal"), axis.key(), Some(value))
                }
            };
            let target: &mut dyn toml_edit::TableLike = if let Some(table) = table {
                document
                    .entry(table)
                    .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
                    .as_table_like_mut()
                    .ok_or(crate::herdr_settings::Error::Table(table))?
            } else {
                document.as_table_mut()
            };
            if let Some(mut value) = value {
                if let Some(previous) = target.get(key).and_then(toml_edit::Item::as_value) {
                    *value.decor_mut() = previous.decor().clone();
                }
                target.insert(key, toml_edit::Item::Value(value));
            } else {
                target.remove(key);
            }
            write_config(path, &document.to_string())
        })();
        result.map_err(|error| error.at_path(path))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn targeted_preferences_round_trip_and_reset_without_erasing_unknown_toml() -> anyhow::Result<()>
    {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        fs::write(
            &path,
            "# personal\nfuture = 'keep'\nlayout = 'orca' # mode\n[notifications]\nfuture = 42\nenabled = false # enabled\n",
        )?;
        for edit in [
            Preference::ConfirmCloseTab(false),
            Preference::ConfirmClosePane(false),
            Preference::ConfirmCloseWorkspace(false),
            Preference::RemoveMergedWorktrees(true),
            Preference::ShowSystemLoad(false),
            Preference::AgentCheckpoints(false),
            Preference::ShowListeningPorts(false),
            Preference::ShowSidebarSearch(false),
            Preference::ShowRepositoryIcons(false),
            Preference::ShowDeviceIcons(false),
            Preference::SmoothScroll(false),
            Preference::NotificationEnabled(Some(true)),
            Preference::NotificationDelay(Some(3600)),
            Preference::NotificationPosition(Some(ToastHerdrPosition::TopLeft)),
            Preference::ClipboardEnabled(Some(false)),
            Preference::ClipboardPosition(Some(ClipboardToastPosition::TopCenter)),
            Preference::TerminalPadding(Axis::X, Sides::new(7.5, 7.5).expect("in band")),
            Preference::TerminalPadding(Axis::Y, Sides::new(4., 6.).expect("in band")),
            Preference::UpdateChannel(UpdateChannel::Beta),
            Preference::Feature(Feature::SidebarHoverMenu, true),
            Preference::RightBarItem(RightBarItem::Zen, false),
            Preference::KeepSelectionAfterCopy(false),
            Preference::PaletteDoubleShift(false),
            Preference::BellAttention(false),
            Preference::BellSound(true),
            Preference::UsageTopbar(false),
            Preference::UsageShowDetected(false),
            Preference::ZenFullscreen(true),
            Preference::StatusBar(status_bar::Edit::Show(false)),
        ] {
            Config::save_preference_path(edit, &path)?;
        }
        let text = fs::read_to_string(&path)?;
        for comment in ["# personal", "# mode", "enabled = true # enabled"] {
            assert!(text.contains(comment));
        }
        let table: toml::Table = toml::from_str(&text)?;
        assert_eq!(table["future"].as_str(), Some("keep"));
        assert_eq!(table["notifications"]["future"].as_integer(), Some(42));
        assert_eq!(table["confirm_close_tab"].as_bool(), Some(false));
        assert_eq!(table["confirm_close_pane"].as_bool(), Some(false));
        assert_eq!(table["confirm_close_workspace"].as_bool(), Some(false));
        assert_eq!(table["remove_merged_worktrees"].as_bool(), Some(true));
        assert_eq!(table["show_system_load"].as_bool(), Some(false));
        assert_eq!(table["agent_checkpoints"].as_bool(), Some(false));
        assert_eq!(table["show_listening_ports"].as_bool(), Some(false));
        assert_eq!(table["show_sidebar_search"].as_bool(), Some(false));
        assert_eq!(table["show_repository_icons"].as_bool(), Some(false));
        assert_eq!(table["show_device_icons"].as_bool(), Some(false));
        assert_eq!(table["smooth_scroll"].as_bool(), Some(false));
        assert_eq!(table["layout"].as_str(), Some("orca"));
        assert_eq!(table["keep_selection_after_copy"].as_bool(), Some(false));
        assert_eq!(table["palette"]["double_shift"].as_bool(), Some(false));
        assert_eq!(table["bell"]["attention"].as_bool(), Some(false));
        assert_eq!(table["bell"]["sound"].as_bool(), Some(true));
        assert_eq!(table["usage"]["topbar"].as_bool(), Some(false));
        assert_eq!(table["usage"]["show_detected"].as_bool(), Some(false));
        assert_eq!(table["zen"]["fullscreen"].as_bool(), Some(true));
        assert_eq!(table["status_bar"]["show"].as_bool(), Some(false));
        let loaded = Config::parse(&text)?;
        assert!(!loaded.keep_selection_after_copy && !loaded.palette.double_shift);
        assert!(!loaded.bell.attention && loaded.bell.sound && loaded.zen.fullscreen);
        assert!(!loaded.usage.topbar && !loaded.usage.show_detected && !loaded.status_bar.show);
        assert_eq!(table["updates"]["channel"].as_str(), Some("beta"));
        assert_eq!(table["right_bar"]["zen"].as_bool(), Some(false));
        assert_eq!(
            table["features"]["sidebar_hover_menu"].as_bool(),
            Some(true)
        );
        assert_eq!(table["terminal"]["padding_x"].as_float(), Some(7.5));
        assert_eq!(
            table["terminal"]["padding_y"],
            toml::Value::Array(vec![4.into(), 6.into()])
        );
        assert_eq!(
            table["notifications"]["delay_seconds"].as_integer(),
            Some(3600)
        );
        assert_eq!(
            table["notifications"]["position"].as_str(),
            Some("top-left")
        );
        assert_eq!(table["clipboard_toast"]["enabled"].as_bool(), Some(false));
        assert_eq!(
            table["clipboard_toast"]["position"].as_str(),
            Some("top-center")
        );
        for edit in [
            Preference::NotificationEnabled(None),
            Preference::NotificationDelay(None),
            Preference::NotificationPosition(None),
            Preference::ClipboardEnabled(None),
            Preference::ClipboardPosition(None),
        ] {
            Config::save_preference_path(edit, &path)?;
        }
        let table: toml::Table = toml::from_str(&fs::read_to_string(&path)?)?;
        assert_eq!(
            table["notifications"].as_table().map(|table| table.len()),
            Some(1)
        );
        assert_eq!(
            table["clipboard_toast"].as_table().map(|table| table.len()),
            Some(0)
        );
        Ok(())
    }

    #[test]
    fn preference_validation_is_atomic_and_preserves_typed_causes() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        let original = "layout = { mode = 'compact', sidebar_gap = 3 }\n";
        fs::write(&path, original)?;
        let edit = Preference::NotificationDelay(Some(u64::MAX));
        let error = Config::save_preference_path(edit, &path).expect_err("invalid preference");
        assert!(matches!(error, Error::Path { .. }));
        assert!(std::error::Error::source(&error).is_some());
        assert_eq!(fs::read_to_string(&path)?, original);
        let sides = Sides::new(64., 0.).expect("padding in band");
        Config::save_preference_path(Preference::TerminalPadding(Axis::Y, sides), &path)?;
        assert_eq!(
            Config::parse(&fs::read_to_string(&path)?)?
                .terminal_padding
                .y,
            sides
        );
        for original in ["notifications = false\n", "[invalid"] {
            fs::write(&path, original)?;
            assert!(
                Config::save_preference_path(Preference::NotificationEnabled(Some(true)), &path)
                    .is_err()
            );
            assert_eq!(fs::read_to_string(&path)?, original);
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn preference_save_writes_through_a_symlinked_file() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let dotfiles = directory.path().join("dotfiles");
        fs::create_dir(&dotfiles)?;
        let tracked = dotfiles.join("local.toml");
        fs::write(&tracked, "# tracked\n")?;
        let link = directory.path().join("local.toml");
        std::os::unix::fs::symlink(&tracked, &link)?;

        Config::save_preference_path(Preference::ShowSystemLoad(false), &link)?;

        assert!(fs::symlink_metadata(&link)?.file_type().is_symlink());
        let text = fs::read_to_string(&tracked)?;
        assert!(text.contains("# tracked"));
        let table: toml::Table = toml::from_str(&text)?;
        assert_eq!(table["show_system_load"].as_bool(), Some(false));
        Ok(())
    }

    #[test]
    fn clearing_ignored_tools_removes_only_that_key() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        fs::write(&path, "ignored_tools = ['gh'] # mine\ntheme = 'x'\n")?;
        Config::save_preference_path(Preference::ClearIgnoredTools, &path)?;
        let table: toml::Table = toml::from_str(&fs::read_to_string(&path)?)?;
        assert!(!table.contains_key("ignored_tools"));
        assert_eq!(table["theme"].as_str(), Some("x"));
        Ok(())
    }

    #[test]
    fn the_agent_view_reads_back() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        assert_eq!(Config::parse("")?.interface, Interface::Terminal);
        for view in [Interface::App, Interface::Terminal] {
            Config::save_preference_path(Preference::Interface(view), &path)?;
            assert_eq!(Config::parse(&fs::read_to_string(&path)?)?.interface, view);
        }
        assert!(Config::parse("interface = \"bubbles\"").is_err());
        assert!(Config::parse("interface = \"chat\"").is_err());
        Ok(())
    }

    #[test]
    fn link_file_and_option_choices_read_back() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        for target in [LinkTarget::BrowserTab, LinkTarget::System] {
            Config::save_preference_path(Preference::OpenLinksIn(target), &path)?;
            assert_eq!(
                Config::parse(&fs::read_to_string(&path)?)?.open_links_in,
                target
            );
        }
        for target in [FileTarget::System, FileTarget::Editor] {
            Config::save_preference_path(Preference::OpenFilesIn(target), &path)?;
            assert_eq!(
                Config::parse(&fs::read_to_string(&path)?)?.open_files_in,
                target
            );
        }
        for choice in [
            OptionAsAlt::Always,
            OptionAsAlt::Never,
            OptionAsAlt::Left,
            OptionAsAlt::Right,
            OptionAsAlt::Auto,
        ] {
            Config::save_preference_path(Preference::OptionAsAlt(choice), &path)?;
            assert_eq!(
                Config::parse(&fs::read_to_string(&path)?)?.option_as_alt,
                choice
            );
        }
        for profile in crate::power::Profile::ALL {
            Config::save_preference_path(Preference::PowerProfile(profile), &path)?;
            assert_eq!(
                Config::parse(&fs::read_to_string(&path)?)?.power.profile,
                profile
            );
        }
        Ok(())
    }

    #[test]
    fn terminal_and_zen_numbers_read_back_and_reset() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        for edit in [
            Preference::TerminalLineHeight(Some(1.3)),
            Preference::TerminalWeight(Some(500)),
            Preference::ZenFontSize(Some(24.)),
            Preference::ZenColumns(Some(120)),
        ] {
            Config::save_preference_path(edit, &path)?;
        }
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(config.terminal.line_height_multiple, Some(1.3));
        assert_eq!(config.terminal.weight, gpui::FontWeight(500.));
        assert_eq!(config.zen.font_size, Some(24.));
        assert_eq!(config.zen.width, Some(ZenWidth::Columns(120)));
        assert!(
            Config::save_preference_path(Preference::TerminalWeight(Some(950)), &path).is_err()
        );
        Config::save_preference_path(Preference::ZenPercent(80), &path)?;
        Config::save_preference_path(Preference::UsageBrowserCookies(false), &path)?;
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(config.zen.width, Some(ZenWidth::Percent(80)));
        assert!(!config.usage.browser_cookies);
        assert!(Config::save_preference_path(Preference::ZenPercent(5), &path).is_err());
        for edit in [
            Preference::TerminalLineHeight(None),
            Preference::TerminalWeight(None),
            Preference::ZenFontSize(None),
            Preference::ZenColumns(None),
        ] {
            Config::save_preference_path(edit, &path)?;
        }
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(config.terminal.line_height_multiple, None);
        assert_eq!(config.zen, Zen::default());
        Ok(())
    }

    #[test]
    fn text_lists_and_the_editor_command_read_back_and_clear() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        let command = crate::editor::EditorCommand::try_from("hx {file}:{line}".to_owned())?;
        for edit in [
            Preference::EditorCommand(Some(command.clone())),
            Preference::ProjectRoots(vec!["~/Code".into(), "$HOME/Projects".into()]),
            Preference::UsageShowProviders(vec!["claude".into()]),
            Preference::UsageHideProviders(vec!["codex".into()]),
            Preference::TerminalFallback(vec!["Symbols Nerd Font Mono".into()]),
        ] {
            Config::save_preference_path(edit, &path)?;
        }
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(config.editor_command, Some(command));
        assert_eq!(config.palette.project_roots, ["~/Code", "$HOME/Projects"]);
        assert_eq!(config.usage.show_providers, ["claude"]);
        assert_eq!(config.usage.hide_providers, ["codex"]);
        assert_eq!(
            config.terminal.fallbacks.as_deref(),
            Some(&["Symbols Nerd Font Mono".to_owned()][..])
        );
        for edit in [
            Preference::EditorCommand(None),
            Preference::ProjectRoots(Vec::new()),
            Preference::UsageShowProviders(Vec::new()),
            Preference::UsageHideProviders(Vec::new()),
            Preference::TerminalFallback(Vec::new()),
        ] {
            Config::save_preference_path(edit, &path)?;
        }
        let text = fs::read_to_string(&path)?;
        for key in ["editor_command", "project_roots", "_providers", "fallback"] {
            assert!(!text.contains(key), "{key}: {text}");
        }
        Ok(())
    }

    #[test]
    fn github_client_id_and_plaintext_opt_in_read_back() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        Config::save_preference_path(
            Preference::GitHubClientId(Some("Iv1.abc-DEF_9".into())),
            &path,
        )?;
        Config::save_preference_path(Preference::GitHubPlaintext(true), &path)?;
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(
            config.github.oauth_client_id.as_deref(),
            Some("Iv1.abc-DEF_9")
        );
        assert!(config.github.allow_plaintext_credentials);
        assert!(
            Config::save_preference_path(Preference::GitHubClientId(Some("bad id".into())), &path)
                .is_err()
        );
        Config::save_preference_path(Preference::GitHubClientId(None), &path)?;
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(config.github.oauth_client_id, None);
        Ok(())
    }

    #[test]
    fn pane_keys_are_added_and_removed_one_at_a_time() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("local.toml");
        fs::write(&path, "[pane_keys]\n\"alt-left\" = \"alt-b\" # mine\n")?;
        Config::save_preference_path(
            Preference::PaneKey {
                key: "alt-7".into(),
                value: Some("text:|".into()),
            },
            &path,
        )?;
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(
            config.pane_keys.get("alt-7").map(String::as_str),
            Some("text:|")
        );
        assert_eq!(
            config.pane_keys.get("alt-left").map(String::as_str),
            Some("alt-b")
        );
        Config::save_preference_path(
            Preference::PaneKey {
                key: "alt-7".into(),
                value: None,
            },
            &path,
        )?;
        let text = fs::read_to_string(&path)?;
        assert!(!text.contains("alt-7") && text.contains("# mine"), "{text}");
        Ok(())
    }
}
