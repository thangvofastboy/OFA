//! The Connect and Advanced pages' rows, in page order.
use super::{Entry, Section, entry};
use crate::i18n::trk;

pub(super) const ENTRIES: &[Entry] = &[
    entry(
        Section::Integrations,
        "integrations-search",
        trk("Integrations"),
        trk("Agents Herdr can launch and track."),
    ),
    entry(
        Section::Plugins,
        "plugins-values",
        trk("Sidebar values"),
        trk("Show a value a plugin reports as its own sidebar row."),
    ),
    entry(
        Section::Extensions,
        "extensions-tabs",
        trk("Extensions"),
        trk(
            "Turn Herdr and Claude plugins, MCP servers, skills, and agents on or off, or install and remove them.",
        ),
    ),
    entry(
        Section::Linear,
        "linear-key-status",
        trk("API key"),
        trk("Copy the key from Linear, then paste it here."),
    ),
    entry(
        Section::Linear,
        "linear-key-clear",
        trk("Remove saved key"),
        trk("Removes the key from the keyring. LINEAR_API_KEY is not changed."),
    ),
    entry(
        Section::Linear,
        "linear-grafana-url",
        trk("Server"),
        trk("Set in the config file under [grafana] url; https, or http for localhost."),
    ),
    entry(
        Section::Linear,
        "linear-grafana-token-status",
        trk("Saved in the system keyring"),
        trk("Create a service-account token in Grafana, copy it, then paste it here."),
    ),
    entry(
        Section::Linear,
        "linear-grafana-token-clear",
        trk("Remove saved token"),
        trk("Removes the token from the keyring. GRAFANA_TOKEN is not changed."),
    ),
    entry(
        Section::Discord,
        "discord-enabled",
        trk("Enabled"),
        trk("Connect the bot when OFA starts."),
    ),
    entry(
        Section::Discord,
        "discord-token-status",
        trk("Bot token"),
        trk("Copy the bot token from the Discord developer portal, then paste it here."),
    ),
    entry(
        Section::Discord,
        "discord-token-clear",
        trk("Remove saved token"),
        trk("Removes the token from the keyring."),
    ),
    entry(
        Section::Discord,
        "discord-users",
        trk("Add a user"),
        trk(
            "Only these Discord users can type into an agent. With nobody listed the bot obeys no one. Copy a user ID with Developer Mode on, then add it.",
        ),
    ),
    entry(
        Section::Remote,
        "remote-bind",
        trk("Address"),
        trk("Only for an address the window's network choice does not offer."),
    ),
    entry(
        Section::Remote,
        "remote-port",
        trk("Port"),
        trk("The port the web app is served on."),
    ),
    entry(
        Section::Remote,
        "remote-pair",
        trk("Pair a phone"),
        trk(
            "Turn remote control on, pick the network, scan the code, and choose what a phone may do.",
        ),
    ),
    entry(
        Section::UsageAccounts,
        "usage-accounts",
        trk("Usage accounts"),
        trk("Keys and cookies usage providers read, saved in the system keyring."),
    ),
    entry(
        Section::Configuration,
        "config-local",
        trk("GUI overrides"),
        trk("The file holding this machine's GUI settings."),
    ),
    entry(
        Section::Configuration,
        "config-shared",
        trk("Herdr configuration"),
        trk("Herdr's shared configuration file."),
    ),
    entry(
        Section::Configuration,
        "config-trusted-scripts",
        trk("Trusted script files"),
        trk("Worktree scripts you allowed to run. Forgetting one asks again before it next runs."),
    ),
    entry(
        Section::Configuration,
        "config-github-client-id",
        trk("GitHub app client ID"),
        trk(
            "A GitHub App or OAuth App with Device Flow. Empty uses OFA's own app. Sign in from the GitHub page.",
        ),
    ),
    entry(
        Section::Configuration,
        "config-github-plaintext",
        trk("Allow unencrypted GitHub tokens"),
        trk(
            "Only for desktops without a keyring. Saves tokens unencrypted in a 0600 file that software running as you and backups can read.",
        ),
    ),
    entry(
        Section::Configuration,
        "config-ignored-tools",
        trk("Ignored tools"),
        trk("Tools the startup dialog no longer offers. Reset offers them all again."),
    ),
    entry(
        Section::Configuration,
        "config-pricing",
        trk("Model prices"),
        trk("pricing.toml, your own prices for cost estimates."),
    ),
    entry(
        Section::Configuration,
        "config-reload",
        trk("Reload configuration"),
        trk("Re-reads both files. Does not restart the daemon."),
    ),
];
