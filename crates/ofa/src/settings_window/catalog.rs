//! Every Settings row, in page order, so search can find it from any page.
//! Ids are the rows' own selectors; a test renders each page and checks they
//! still exist.
use super::Section;
use crate::config::{Feature, RightBarItem};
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
    /// Only while the quick access bar is on; its icon rows hide otherwise.
    RightBarShown,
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

/// A quick access bar icon's row on the General page.
const fn right_bar(item: RightBarItem) -> Entry {
    entry(
        Section::General,
        item.setting_id(),
        item.label(),
        item.description(),
    )
    .only(Availability::RightBarShown)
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
        "theme-schedule",
        trk("Switch by time"),
        trk(
            "When System is chosen, show the light side between these times and the dark side otherwise, such as 07:00-19:00. Empty follows the system.",
        ),
    ),
    entry(
        Section::Theme,
        "theme-corners",
        trk("Corners"),
        trk("How round buttons, fields, cards and panels are drawn."),
    ),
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
        "theme-terminal-cursor-width",
        trk("Terminal cursor width"),
        trk(
            "How much of a character cell the terminal's block cursor covers. Bars and underlines keep their thickness.",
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
        "theme-window-layout",
        trk("Window layout"),
        trk("Focus, Standard or Workbench: which strips show around the terminal."),
    ),
    entry(
        Section::Theme,
        "theme-pane-layout",
        trk("Pane layout"),
        trk(
            "Splits the focused pane of the main window into 2 or 3 columns, rows, a grid, or main + 2.",
        ),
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
        "sidebar-show-sub-agents",
        trk("Show sub-agents"),
        trk("Under Claude Code agents, their sub-agents and how long each ran."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-show-sub-agents-all",
        trk("Sub-agents of every agent"),
        trk("Under every Claude Code agent, not only the focused one. Needs Show sub-agents."),
    ),
    entry(
        Section::Sidebar,
        "sidebar-show-sub-agents-expanded",
        trk("Expand sub-agents"),
        trk("Show each agent's sub-agents open. When off, a summary line opens them on click."),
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
        trk("A mark before each device's name: this machine or SSH."),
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
    entry(
        Section::Fonts,
        "fonts-orchestrator",
        trk("Orchestrator"),
        "",
    ),
    entry(Section::Fonts, "fonts-sidebar", trk("Sidebar"), ""),
    entry(Section::Fonts, "fonts-tabs", trk("Tabs"), ""),
    entry(Section::Fonts, "fonts-ui", trk("Interface"), ""),
    entry(Section::Fonts, "fonts-all-row", trk("All faces"), ""),
    entry(
        Section::Fonts,
        "fonts-line-height",
        trk("Terminal line height"),
        trk("Row height as a share of the font size."),
    ),
    entry(
        Section::Fonts,
        "fonts-weight",
        trk("Terminal font weight"),
        trk("400 is regular, 700 bold. Bold text draws heavier still."),
    ),
    entry(
        Section::Fonts,
        "fonts-fallback",
        trk("Terminal fallback fonts"),
        trk("Families tried for glyphs the terminal font lacks, comma separated."),
    ),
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
    entry(
        Section::StatusBar,
        "status-usage-topbar",
        trk("Usage in the title bar"),
        trk("Plan usage beside the tabs in the window's title bar."),
    ),
    entry(
        Section::StatusBar,
        "status-usage-detected",
        trk("Every detected agent"),
        trk("A tab for each installed agent, saying why when it is not signed in."),
    ),
    #[cfg(target_os = "macos")]
    entry(
        Section::StatusBar,
        "status-usage-cookies",
        trk("Read browser sign-ins"),
        trk("Providers you always show may read their web sign-in from Chrome or Safari."),
    ),
    entry(
        Section::StatusBar,
        "status-usage-show-providers",
        trk("Always show providers"),
        trk("Provider ids shown even without a sign-in here, comma separated."),
    ),
    entry(
        Section::StatusBar,
        "status-usage-refresh",
        trk("Check usage every"),
        trk(
            "How often the services' usage is read again. The services limit how often they answer, so shorter is not always better.",
        ),
    ),
    entry(
        Section::StatusBar,
        "status-usage-hide-providers",
        trk("Never show providers"),
        trk("Provider ids hidden even when detected, comma separated."),
    ),
    entry(
        Section::StatusBar,
        "status-show",
        trk("Show the status bar"),
        trk("View > Toggle Status Bar still hides it for the session."),
    ),
    entry(
        Section::StatusBar,
        "status-processes",
        trk("App Processes"),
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
        "general-open-links",
        trk("Open web links in"),
        trk(
            "Where a Cmd-click (Ctrl-click elsewhere) on a link opens it. Alt opens it in the other.",
        ),
    ),
    entry(
        Section::General,
        "general-open-files",
        trk("Open file paths in"),
        trk(
            "Where a Cmd-click (Ctrl-click elsewhere) on a printed path opens it. Folders, images, and PDFs always use the system.",
        ),
    ),
    entry(
        Section::General,
        "general-editor-command",
        trk("Editor command"),
        trk("How the editor starts for a clicked path. Empty uses $VISUAL or $EDITOR."),
    ),
    #[cfg(target_os = "macos")]
    entry(
        Section::General,
        "general-option-as-alt",
        trk("Option as Alt"),
        trk(
            "Which Option key sends Alt to the pane; the other types accents. Auto uses the left one on U.S. and ABC layouts.",
        ),
    ),
    entry(
        Section::General,
        "general-ports",
        trk("Show listening ports"),
        trk("Port chips on workspaces with a dev server."),
    ),
    entry(
        Section::General,
        "general-double-shift",
        trk("Double Shift opens the palette"),
        trk("Two short Shift taps open the command palette."),
    ),
    entry(
        Section::General,
        "general-project-roots",
        trk("Project folders"),
        trk("Folders whose subfolders the palette offers to open, comma separated."),
    ),
    entry(
        Section::General,
        "general-checkpoints",
        trk("Checkpoint agent turns"),
        trk("Snapshot the worktree after each agent turn."),
    ),
    entry(
        Section::General,
        "general-sandbox-image",
        trk("Check container image"),
        trk(
            "Runs each gate's check command in this container image. Empty runs it on this machine.",
        ),
    ),
    entry(
        Section::General,
        "general-sandbox-memory",
        trk("Container memory (MB)"),
        trk("The most memory the check container may use. Empty sets no limit."),
    ),
    entry(
        Section::General,
        "general-sandbox-cpus",
        trk("Container CPUs"),
        trk("How many CPUs the check container may use, such as 1.5. Empty sets no limit."),
    ),
    entry(
        Section::General,
        "general-undo-patterns",
        trk("Risky command patterns"),
        trk(
            "Extra text that marks a check command as risky, comma separated. A risky check gets a checkpoint first.",
        ),
    ),
    entry(
        Section::General,
        "general-right-bar",
        trk("Quick access bar"),
        trk(
            "A strip on the right edge with the command palette, Notes, Orchestrator, Companies and Settings.",
        ),
    ),
    // One per quick access bar icon; a test checks none is missing.
    right_bar(RightBarItem::Project),
    right_bar(RightBarItem::Files),
    right_bar(RightBarItem::Review),
    right_bar(RightBarItem::Palette),
    right_bar(RightBarItem::Notes),
    right_bar(RightBarItem::Databases),
    right_bar(RightBarItem::Kubernetes),
    right_bar(RightBarItem::ArgoCd),
    right_bar(RightBarItem::Grafana),
    right_bar(RightBarItem::Security),
    right_bar(RightBarItem::Orchestrator),
    right_bar(RightBarItem::Linear),
    right_bar(RightBarItem::Companies),
    right_bar(RightBarItem::Profiles),
    right_bar(RightBarItem::Claude),
    right_bar(RightBarItem::E2e),
    right_bar(RightBarItem::Cleanup),
    right_bar(RightBarItem::Remote),
    right_bar(RightBarItem::Zen),
    right_bar(RightBarItem::Settings),
    entry(
        Section::General,
        "general-smooth-scroll",
        trk("Smooth scrolling"),
        trk("Scroll terminal history between rows; off steps whole rows."),
    ),
    entry(
        Section::General,
        "general-ctrl-scroll-zoom",
        trk("Ctrl + scroll to zoom"),
        trk("Hold Ctrl and turn the wheel to make terminal and editor text larger or smaller."),
    ),
    entry(
        Section::General,
        "general-zoom-per-tab",
        trk("Font size per tab"),
        trk("Each terminal tab keeps the size it was zoomed to; switching tabs puts it back."),
    ),
    // One per `[features]` flag; a test checks none is missing.
    // keep-sorted start
    feature(Feature::Mcp),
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
        "general-keep-selection",
        trk("Keep selection after copy"),
        trk("The copied text stays highlighted until the next click or keystroke."),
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
        "tabs-dim-unfocused",
        trk("Dim unfocused panes"),
        trk("Fade every pane but the one in focus when a tab is split."),
    ),
    entry(
        Section::Tabs,
        "tabs-focus-ring",
        trk("Ring the focused pane"),
        trk("Draw the accent colour around the pane in focus when a tab is split."),
    ),
    entry(
        Section::Tabs,
        "tabs-confirm-workspace",
        trk("Confirm before closing a workspace"),
        "",
    ),
    entry(
        Section::Tabs,
        "tabs-pane-keys",
        trk("Remap a key for panes"),
        trk(
            "Type key = what the pane receives, such as cmd-left = ctrl-a or alt-7 = text:|. Enter adds it.",
        ),
    ),
    entry(
        Section::Tabs,
        "tabs-default-shell",
        trk("Default shell"),
        trk("What a new terminal runs, such as /bin/zsh or /usr/bin/fish. Empty uses $SHELL."),
    ),
    entry(
        Section::Tabs,
        "tabs-focus-follows-mouse",
        trk("Focus follows mouse"),
        trk("The pointer chooses the active pane within a split terminal tab."),
    ),
    entry(
        Section::Tabs,
        "tabs-zen-fullscreen",
        trk("Full screen in zen mode"),
        trk("Zen mode also enters full screen, and leaves it again on the way out."),
    ),
    entry(
        Section::Tabs,
        "tabs-zen-font-size",
        trk("Zen font size"),
        trk("The terminal font size while in zen mode."),
    ),
    entry(
        Section::Tabs,
        "tabs-zen-width",
        trk("Zen column width"),
        trk("Centre a column this many terminal columns wide. Reset uses the whole width."),
    ),
    entry(
        Section::Tabs,
        "tabs-zen-share",
        trk("Zen width share"),
        trk("Or centre a column this share of the window wide."),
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
    entry(
        Section::Notifications,
        "notif-bell-attention",
        trk("Ask for attention"),
        trk("A pane's bell asks for attention while the window is in the background."),
    ),
    entry(
        Section::Notifications,
        "notif-bell-sound",
        trk("Play the alert sound"),
        trk("A pane's bell plays the system alert sound."),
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
