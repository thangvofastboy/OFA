#![allow(clippy::expect_used)]
use super::*;

#[test]
fn targeted_preferences_round_trip_and_reset_without_erasing_unknown_toml() -> anyhow::Result<()> {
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
    for view in [Interface::App, Interface::Ide, Interface::Terminal] {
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
    assert!(Config::save_preference_path(Preference::TerminalWeight(Some(950)), &path).is_err());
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
