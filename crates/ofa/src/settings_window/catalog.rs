//! Every Settings row, in page order, so search can find it from any page.
//! Ids are the rows' own selectors; a test renders each page and checks they
//! still exist.
use super::Section;
use crate::config::Feature;
use crate::i18n::{tr, trk};

pub(super) struct Entry {
    pub section: Section,
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// When the page renders this row; search offers it only then.
    pub availability: Availability,
}

/// The state a row needs to be rendered at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Availability {
    Always,
    /// Only while the drafted theme follows the system as a light/dark pair.
    FollowingSystemTheme,
}

impl Entry {
    const fn only(self, availability: Availability) -> Self {
        Self {
            availability,
            ..self
        }
    }
}

const fn entry(
    section: Section,
    id: &'static str,
    title: &'static str,
    description: &'static str,
) -> Entry {
    Entry {
        section,
        id,
        title,
        description,
        availability: Availability::Always,
    }
}

/// A `[features]` flag's row on the General page.
const fn feature(feature: Feature) -> Entry {
    entry(
        Section::General,
        feature.setting_id(),
        feature.label(),
        feature.description(),
    )
}

pub(super) const CATALOG: &[Entry] = &[
    entry(
        Section::Theme,
        "theme-mode",
        trk("Appearance"),
        trk("Pick a theme for light and dark, or follow the system."),
    ),
    entry(
        Section::Theme,
        "theme-side",
        trk("Editing"),
        trk("Which side of the pair the themes below change."),
    )
    .only(Availability::FollowingSystemTheme),
    entry(
        Section::Theme,
        "theme-follow",
        trk("Follow Herdr's theme"),
        trk("Use the theme set in Herdr's own config instead of a GUI choice."),
    ),
    entry(
        Section::Theme,
        "theme-contrast",
        trk("High contrast"),
        trk("Raise text and marker contrast on every theme."),
    ),
    entry(
        Section::Theme,
        "theme-cursor-shape",
        trk("Cursor shape"),
        trk("How the cursor looks in OFA's own text fields: search, rename and Settings."),
    ),
    entry(
        Section::Theme,
        "theme-cursor-color",
        trk("Cursor color"),
        trk(
            "Theme follows the theme's cursor color; a #rrggbb color can be set as input.cursor_color in the config.",
        ),
    ),
    entry(
        Section::Theme,
        "theme-cursor-width",
        trk("Cursor thickness"),
        trk("The width of a bar, or the height of an underline."),
    ),
    entry(
        Section::Theme,
        "theme-colorful",
        trk("Colorful icons"),
        trk("Accent colors from the theme on the status bar's and rail's icons."),
    ),
    entry(
        Section::Theme,
        "theme-source",
        trk("Source"),
        trk("Ghostty themes apply to this app; Herdr themes are shared."),
    ),
    entry(
        Section::Theme,
        "theme-backdrop",
        trk("Backdrop"),
        trk("What shows behind the main window: solid, translucent or a picture."),
    ),
    entry(
        Section::Theme,
        "theme-padding-left",
        trk("Left"),
        trk("Terminal padding beside the sidebar."),
    ),
    entry(
        Section::Theme,
        "theme-padding-right",
        trk("Right"),
        trk("Terminal padding on the right."),
    ),
    entry(
        Section::Theme,
        "theme-padding-top",
        trk("Top"),
        trk("Terminal padding above the terminal."),
    ),
    entry(
        Section::Theme,
        "theme-padding-bottom",
        trk("Bottom"),
        trk("Terminal padding below the terminal."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-layout",
        trk("Layout preset"),
        trk("Row shape and density; spacing below starts from the preset."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-select",
        trk("Selection marks"),
        trk("What selecting a workspace highlights beyond its own row."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-device-footer",
        trk("Device footer"),
        trk("The device picker and its buttons. Auto shows it with two or more devices."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-show-agents",
        trk("Show agents"),
        trk("List running agents under their workspace."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-show-search",
        trk("Show search"),
        trk("The search field above the workspaces."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-repository-icons",
        trk("Show repository icons"),
        trk("The repository owner's avatar at the start of each workspace row."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-device-icons",
        trk("Show device icons"),
        trk("A mark before each device's name: this machine, a cloud provider or SSH."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-indent",
        trk("Indent"),
        trk("Pixels each nesting level steps in."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-row-padding",
        trk("Row padding"),
        trk("Vertical padding around a row's text. No effect on card layouts."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-row-gap",
        trk("Row gap"),
        trk("Space between a row's status dot and its label."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-host-gap",
        trk("Host gap"),
        trk("Space between a host header's parts."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-host-colours",
        trk("Host colours"),
        trk("Tint a host's header, workspaces, worktrees and agents."),
    ),
    entry(Section::Fonts, "fonts-terminal", trk("Terminal"), ""),
    entry(Section::Fonts, "fonts-sidebar", trk("Sidebar"), ""),
    entry(Section::Fonts, "fonts-tabs", trk("Tabs"), ""),
    entry(Section::Fonts, "fonts-ui", trk("Interface"), ""),
    entry(Section::Fonts, "fonts-all-row", trk("All faces"), ""),
    entry(
        Section::StatusBar,
        "status-usage",
        trk("Usage"),
        trk("Plan usage for signed-in AI services, detailed or compact."),
    ),
    entry(
        Section::StatusBar,
        "status-system-load",
        trk("CPU and memory"),
        trk("Hiding CPU and memory also removes them from sidebar host rows."),
    ),
    entry(
        Section::StatusBar,
        "status-network-quality",
        trk("Network latency and loss"),
        trk(
            "Times one TCP connect to 1.1.1.1:443 every 15 seconds from this machine, about a megabyte a day.",
        ),
    ),
    entry(
        Section::StatusBar,
        "status-keep-awake",
        trk("Keep display awake"),
        "",
    ),
    entry(
        Section::StatusBar,
        "status-usage-credits",
        trk("Show credits"),
        "",
    ),
    entry(Section::StatusBar, "status-theme", trk("Theme"), ""),
    entry(Section::StatusBar, "status-shortcuts", trk("Shortcuts"), ""),
    entry(
        Section::StatusBar,
        "status-report-issue",
        trk("Report issue"),
        "",
    ),
    entry(
        Section::General,
        "general-ports",
        trk("Show listening ports"),
        trk("Port chips on workspaces with a dev server."),
    ),
    entry(
        Section::General,
        "general-checkpoints",
        trk("Checkpoint agent turns"),
        trk("Snapshot the worktree after each agent turn."),
    ),
    entry(
        Section::General,
        "general-smooth-scroll",
        trk("Smooth scrolling"),
        trk("Scroll terminal history between rows; off steps whole rows."),
    ),
    // One per `[features]` flag; a test checks none is missing.
    // keep-sorted start
    feature(Feature::SidebarHoverMenu),
    // keep-sorted end
    entry(
        Section::General,
        "general-copy-on-select",
        trk("Copy on select"),
        trk("Off: \u{2318}C / Ctrl-C copies the highlighted selection."),
    ),
    entry(
        Section::General,
        "general-kitty-graphics",
        trk("Show images in terminal"),
        trk(
            "Pane images through the Kitty graphics protocol. Applies after Herdr restarts or reattaches.",
        ),
    ),
    entry(
        Section::General,
        "general-copied-toast",
        trk("Copied notification"),
        "",
    ),
    entry(
        Section::General,
        "general-clipboard-position",
        trk("Notification position"),
        "",
    ),
    entry(
        Section::General,
        "general-merged-worktrees",
        trk("Remove worktrees of merged PRs"),
        trk(
            "Deletes a clean linked worktree and closes its workspace once its PR is merged. The focused workspace asks first.",
        ),
    ),
    entry(
        Section::General,
        "general-browser-skill",
        trk("Teach local agents to use browser tabs"),
        trk("Installed in ~/.claude and ~/.agents, kept up to date."),
    ),
    entry(
        Section::General,
        "general-update-beta",
        trk("Install beta releases"),
        trk(
            "Betas ship before they are promoted to stable. Turning this off never downgrades; Homebrew installations always follow stable.",
        ),
    ),
    entry(Section::Tabs, "tabs-position", trk("Position"), ""),
    entry(
        Section::Tabs,
        "tabs-hide-single",
        trk("Hide with a single tab"),
        "",
    ),
    entry(
        Section::Tabs,
        "tabs-confirm-tab",
        trk("Confirm before closing a tab"),
        "",
    ),
    entry(
        Section::Tabs,
        "tabs-confirm-pane",
        trk("Confirm before closing a pane"),
        "",
    ),
    entry(
        Section::Tabs,
        "tabs-confirm-workspace",
        trk("Confirm before closing a workspace"),
        "",
    ),
    entry(
        Section::Tabs,
        "tabs-focus-follows-mouse",
        trk("Focus follows mouse"),
        trk("The pointer chooses the active pane within a split terminal tab."),
    ),
    entry(
        Section::Tabs,
        "tabs-pane-history",
        trk("Restore scrollback after Herdr restarts"),
        trk(
            "Experimental. Herdr saves pane output to session-history.json and replays it when the daemon restarts.",
        ),
    ),
    entry(
        Section::Code,
        "code-mode",
        trk("VS Code server"),
        trk("Start VS Code automatically, or use the address of a server you run."),
    ),
    entry(
        Section::Notifications,
        "notif-delivery",
        trk("Deliver agent notifications"),
        trk(
            "Herdr shows them in-app. System uses OS notifications; clicking one opens its pane. Terminal is for other clients only.",
        ),
    ),
    entry(
        Section::Notifications,
        "notif-finished",
        trk("Finished notifications"),
        trk("Off drops the notice at the end of each agent turn; needs attention still shows."),
    ),
    entry(Section::Notifications, "notif-show", trk("Show toasts"), ""),
    entry(
        Section::Notifications,
        "notif-delay",
        trk("Delay"),
        trk("Wait before a toast appears, so quick turns stay quiet."),
    ),
    entry(
        Section::Notifications,
        "notif-position",
        trk("Position"),
        "",
    ),
    entry(
        Section::Notifications,
        "notif-sound",
        trk("Play agent sounds"),
        trk("Uses shared sound paths and per-agent overrides."),
    ),
    entry(
        Section::Notifications,
        "notif-volume",
        trk("Volume"),
        trk("Sounds and Test play at this level, even when sounds are off."),
    ),
    entry(
        Section::Notifications,
        "notif-indicators",
        trk("Style"),
        trk("How agent status shows in the sidebar."),
    ),
    entry(
        Section::Notifications,
        "notif-icons",
        trk("Icons"),
        trk(
            "Solid, Tiles and Edge rail are drawn by OFA only; Herdr's terminal client keeps its dots or symbols.",
        ),
    ),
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
        Section::Companies,
        "companies-list",
        trk("Companies"),
        trk("Which company agents work for, and its file."),
    ),
    entry(
        Section::Companies,
        "companies-new",
        trk("New company"),
        trk("Creates a company file beside the GUI configuration."),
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
    #[cfg(feature = "cloud")]
    entry(
        Section::CloudDevices,
        "cloud-accounts",
        trk("Cloud accounts"),
        trk("Accounts for each cloud provider, and the machines saved as devices."),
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
        "config-reload",
        trk("Reload configuration"),
        trk("Re-reads both files. Does not restart the daemon."),
    ),
];

/// Whether `text`, as written or as shown in the current language, contains
/// the lowercased `query`.
fn matches(text: &'static str, query: &str) -> bool {
    let folded = |text: &str| crate::fold::fold(&text.to_lowercase());
    let query = crate::fold::fold(query);
    folded(text).contains(&query) || folded(tr(text)).contains(&query)
}

/// Indices into [`CATALOG`] of the entries whose title, description or page
/// name contains `query`, ignoring case, in catalog order.
pub(super) fn search(query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    CATALOG
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            [entry.title, entry.description, entry.section.label()]
                .iter()
                .any(|text| matches(text, &query))
        })
        .map(|(index, _)| index)
        .collect()
}
