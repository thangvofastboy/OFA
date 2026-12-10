//! `[right_bar]`: a narrow strip on the window's right edge with one-click
//! access to a few features. Off by default, and hidden in zen mode. Each
//! icon is declared once below, which generates its config key, its `Item`
//! variant, and the debug selector, icon and label the strip draws it with.
use serde::Deserialize;

macro_rules! items {
    ($($field:ident: $variant:ident, $icon:literal, trk($label:literal), $default:literal;)+) => {
        #[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
        #[serde(default, deny_unknown_fields)]
        pub struct RightBar {
            pub show: bool,
            $(pub $field: bool,)+
        }

        /// The strip itself is off; once on, each icon follows its declared
        /// default until its own key sets it.
        impl Default for RightBar {
            fn default() -> Self {
                Self {
                    show: false,
                    $($field: Item::$variant.default_shown(),)+
                }
            }
        }

        /// One icon of the strip, for code that lists or edits them all.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Item {
            $($variant,)+
        }

        impl Item {
            /// Every icon, top to bottom as the strip draws them.
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            /// The key under `[right_bar]`.
            pub const fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($field),)+
                }
            }

            /// The icon's debug selector on the strip.
            pub const fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("right-bar-", stringify!($field)),)+
                }
            }

            /// The id of the icon's row in Settings > General, which its
            /// search entry and debug selector share.
            pub const fn setting_id(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("general-right-bar-", stringify!($field)),)+
                }
            }

            /// Whether the icon shows when its key is not set.
            pub const fn default_shown(self) -> bool {
                match self {
                    $(Self::$variant => $default,)+
                }
            }

            pub const fn icon(self) -> &'static str {
                match self {
                    $(Self::$variant => $icon,)+
                }
            }

            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)+
                }
            }
        }

        impl RightBar {
            pub fn shows(&self, item: Item) -> bool {
                match item {
                    $(Item::$variant => self.$field,)+
                }
            }
        }
    };
}

// The strip draws the icons in this order, so it is not sorted.
items! {
    project: Project, "icons/diff-split.svg", trk("Project files"), true;
    files: Files, "icons/code.svg", trk("Go to file"), true;
    review: Review, "icons/diff-unified.svg", trk("Review changes"), true;
    palette: Palette, "icons/search.svg", trk("Command palette"), true;
    notes: Notes, "icons/file.svg", trk("Notes"), true;
    databases: Databases, "icons/database.svg", trk("Databases"), true;
    kubernetes: Kubernetes, "icons/fan-out.svg", trk("Kubernetes"), false;
    argocd: ArgoCd, "icons/git-branch.svg", trk("Argo CD"), false;
    grafana: Grafana, "icons/chart.svg", trk("Grafana"), false;
    security: Security, "icons/lock.svg", trk("Security"), false;
    orchestrator: Orchestrator, "icons/sessions.svg", trk("Orchestrator"), true;
    linear: Linear, "icons/linear.svg", trk("Linear issues"), true;
    companies: Companies, "icons/user.svg", trk("Companies"), true;
    profiles: Profiles, "icons/devices.svg", trk("Claude profiles"), true;
    claude: Claude, "icons/agent-claude.svg", trk("Claude session"), true;
    e2e: E2e, "icons/pass.svg", trk("E2E dashboard"), true;
    cleanup: Cleanup, "icons/trash.svg", trk("Clean up"), true;
    remote: Remote, "icons/device-mobile.svg", trk("Remote control"), true;
    zen: Zen, "icons/window-maximize.svg", trk("Toggle Zen Mode"), true;
    settings: Settings, "icons/settings.svg", trk("Settings"), true;
}

impl Item {
    /// The text under each icon's row in Settings > General.
    pub const fn description(self) -> &'static str {
        crate::i18n::trk("Show this icon on the quick access bar.")
    }
}
