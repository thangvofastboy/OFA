//! The Settings pages and the groups the section list shows them under.
use crate::i18n::{tr, trk};

/// One Settings page. `ALL` is the section list's order, group by group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Theme,
    Sidebar,
    Fonts,
    StatusBar,
    General,
    Tabs,
    Code,
    Notifications,
    Integrations,
    Plugins,
    Extensions,
    Companies,
    Linear,
    Remote,
    UsageAccounts,
    #[cfg(feature = "cloud")]
    CloudDevices,
    Configuration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Appearance,
    Behaviour,
    Connect,
    Advanced,
}

impl Group {
    pub(super) const ALL: [Self; 4] = [
        Self::Appearance,
        Self::Behaviour,
        Self::Connect,
        Self::Advanced,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Appearance => trk("Appearance"),
            Self::Behaviour => trk("Behaviour"),
            Self::Connect => trk("Connect"),
            Self::Advanced => trk("Advanced"),
        }
    }
}

impl Section {
    /// The section list's order: each group's pages together, groups in
    /// [`Group::ALL`] order. Users see this order, so it is not sorted.
    pub(super) const ALL: &[Self] = &[
        Self::Theme,
        Self::Sidebar,
        Self::Fonts,
        Self::StatusBar,
        Self::General,
        Self::Tabs,
        Self::Code,
        Self::Notifications,
        Self::Integrations,
        Self::Plugins,
        Self::Extensions,
        Self::Companies,
        Self::Linear,
        Self::Remote,
        Self::UsageAccounts,
        #[cfg(feature = "cloud")]
        Self::CloudDevices,
        Self::Configuration,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Theme => trk("Theme"),
            Self::Sidebar => trk("Sidebar"),
            Self::Fonts => trk("Fonts"),
            Self::StatusBar => trk("Status bar"),
            Self::General => trk("General"),
            Self::Tabs => trk("Tabs & panes"),
            Self::Code => trk("Code"),
            Self::Notifications => trk("Notifications"),
            Self::Integrations => trk("Integrations"),
            Self::Plugins => trk("Plugins"),
            Self::Extensions => trk("Extensions"),
            Self::Companies => trk("Companies"),
            Self::Linear => trk("Linear"),
            Self::Remote => trk("Remote control"),
            Self::UsageAccounts => trk("Usage accounts"),
            #[cfg(feature = "cloud")]
            Self::CloudDevices => trk("Cloud devices"),
            Self::Configuration => trk("Configuration"),
        }
    }

    pub(super) fn lead(self) -> Option<&'static str> {
        match self {
            Self::Theme => Some(tr("Hover a theme to try it in the app; click to keep it.")),
            Self::Sidebar => Some(tr("Changes apply to every open window immediately.")),
            Self::Fonts => Some(tr("Each face can have its own family and size.")),
            Self::StatusBar => Some(tr("Which items the bottom bar shows, and how compactly.")),
            Self::Code => Some(tr(
                "Review code and diffs beside your terminals through a Visual Studio Code server.",
            )),
            Self::Integrations => Some(tr("Agents Herdr can launch and track.")),
            Self::Plugins => Some(tr("Show what your plugins report in the sidebar.")),
            Self::Extensions => Some(tr(
                "Herdr and Claude Code plugins, MCP servers, skills, and agents: turn them on or off, install, or remove.",
            )),
            Self::Companies => Some(tr(
                "Organize agents into companies with roles, budgets, and permission levels.",
            )),
            Self::Linear => Some(tr("Read and change Linear issues from the orchestrator.")),
            Self::UsageAccounts => Some(tr(
                "Keys and cookies usage providers read, saved in the system keyring.",
            )),
            Self::Remote => Some(tr(
                "Watch OFA and answer the autopilot from your phone, through a small web app.",
            )),
            #[cfg(feature = "cloud")]
            Self::CloudDevices => Some(tr(
                "Create machines from your cloud accounts and use them as devices.",
            )),
            Self::Configuration => Some(tr(
                "Files behind these settings. Saved edits reload automatically.",
            )),
            Self::General | Self::Tabs | Self::Notifications => None,
        }
    }

    pub(super) fn group(self) -> Group {
        match self {
            Self::Theme | Self::Sidebar | Self::Fonts | Self::StatusBar => Group::Appearance,
            Self::General | Self::Tabs | Self::Code | Self::Notifications => Group::Behaviour,
            Self::Integrations
            | Self::Plugins
            | Self::Extensions
            | Self::Companies
            | Self::Linear
            | Self::Remote
            | Self::UsageAccounts => Group::Connect,
            #[cfg(feature = "cloud")]
            Self::CloudDevices => Group::Connect,
            Self::Configuration => Group::Advanced,
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::Theme => "icons/theme.svg",
            Self::Sidebar => "icons/panel-left.svg",
            Self::Fonts => "icons/pencil.svg",
            Self::StatusBar => "icons/status-bar.svg",
            Self::General => "icons/settings.svg",
            Self::Tabs => "icons/sessions.svg",
            Self::Code => "icons/vscode.svg",
            Self::Notifications => "icons/bell.svg",
            Self::Integrations => "icons/agent-generic.svg",
            Self::Plugins => "icons/plug.svg",
            Self::Extensions => "icons/plug.svg",
            Self::Companies => "icons/user.svg",
            Self::Linear => "icons/lock.svg",
            Self::Remote => "icons/globe.svg",
            Self::UsageAccounts => "icons/lock.svg",
            #[cfg(feature = "cloud")]
            Self::CloudDevices => "icons/globe.svg",
            Self::Configuration => "icons/file.svg",
        }
    }

    pub(super) fn selector(self) -> String {
        format!(
            "settings-section-{}",
            self.label()
                .to_lowercase()
                .replace(' ', "-")
                .replace('&', "and")
        )
    }

    /// The section's index among the scrolled section list's children, which
    /// are each group's label followed by its pages.
    pub(super) fn nav_item(self) -> usize {
        let mut item = 0;
        for group in Group::ALL {
            item += 1;
            for section in Self::ALL.iter().filter(|section| section.group() == group) {
                if *section == self {
                    return item;
                }
                item += 1;
            }
        }
        item
    }
}
