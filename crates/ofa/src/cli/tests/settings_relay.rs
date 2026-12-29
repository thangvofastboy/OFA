//! Relay classification for `config`, `theme`, `font`, `keybinds`,
//! `caffeine`, `sound`, and `integrations`: strict positive allow-list for
//! `config set`/`unset` and secret filtering for `config get`.
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::{Class, Reason, classify},
};

fn class(words: &[&str]) -> Class {
    match LaunchOptions::parse(words.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => classify(&invocation.command),
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn config_set_and_unset_use_strict_allow_list() {
    for words in [
        &["config", "set", "theme", "nord"][..],
        &["config", "set", "terminal.size", "14"][..],
        &["config", "set", "colors.accent", "#3b82f6"][..],
        &["config", "set", "colors.dark.background", "#111111"][..],
        &["config", "unset", "colors.accent"][..],
        &["config", "set", "sidebar.size", "13"][..],
        &["config", "set", "status_bar.show", "true"][..],
        &["config", "set", "notifications.enabled", "false"][..],
        &["config", "set", "sound.volume", "40"][..],
        &["config", "set", "smooth_scroll", "true"][..],
        &["config", "set", "language", "vi"][..],
    ] {
        assert_eq!(class(words), Class::Act, "{words:?}");
    }

    for words in [
        &["config", "set", "remote.enabled", "true"][..],
        &["config", "set", "remote.allow_remote_confirm", "true"][..],
        &["config", "set", "remote.terminal_secret", "abc"][..],
        &["config", "unset", "remote.terminal_secret"][..],
        &["config", "set", "updates.herdr", "false"][..],
        &["config", "set", "features.mcp", "true"][..],
        &["config", "set", "linear.api_key", "x"][..],
        &["config", "set", "discord.token", "x"][..],
        &["config", "set", "grafana.token", "x"][..],
        &["config", "set", "github.token", "x"][..],
        &["config", "set", "databases.prod", "x"][..],
        &["config", "set", "cleanup.auto", "true"][..],
        &["config", "set", "editor_command", "sh"][..],
        &["config", "set", "unknown_key", "1"][..],
        &["config", "set", "keybindings.quit", "q"][..],
    ] {
        assert_eq!(
            class(words),
            Class::Refused(Reason::Credentials),
            "{words:?}"
        );
    }
}

#[test]
fn config_get_blocks_secret_sections_and_allows_ui_keys() {
    for words in [
        &["config", "get", "theme"][..],
        &["config", "get", "terminal.size"][..],
        &["config", "get", "colors.accent"][..],
        &["config", "path"][..],
        &["config", "check"][..],
    ] {
        assert_eq!(class(words), Class::Read, "{words:?}");
    }

    for words in [
        &["config", "get", "remote.terminal_secret"][..],
        &["config", "get", "linear.api_key"][..],
        &["config", "get", "discord.token"][..],
        &["config", "get", "grafana.url"][..],
        &["config", "get", "github.token"][..],
        &["config", "get", "databases.main"][..],
    ] {
        assert_eq!(
            class(words),
            Class::Refused(Reason::Credentials),
            "{words:?}"
        );
    }
}

#[test]
fn settings_families_classify_correctly() {
    for words in [
        &["theme", "list"][..],
        &["font", "list"][..],
        &["keybinds", "list"][..],
        &["keybinds", "check"][..],
        &["caffeine", "status"][..],
        &["sound", "list"][..],
        &["integrations", "list"][..],
    ] {
        assert_eq!(class(words), Class::Read, "{words:?}");
    }

    for words in [
        &["theme", "set", "nord"][..],
        &["font", "set", "JetBrains", "Mono"][..],
        &["font", "reset"][..],
        &["caffeine", "on", "--for", "30m"][..],
        &["sound", "play", "done"][..],
        &["config", "reload"][..],
    ] {
        assert_eq!(class(words), Class::Act, "{words:?}");
    }

    assert_eq!(
        class(&["integrations", "install-skill"]),
        Class::ComputerConfirm
    );
}
