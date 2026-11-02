//! What the status bar shows and how much room each item takes. Whether
//! usage and CPU/memory appear at all stays with `[usage] show` and
//! `show_system_load`, which also gate their sampling.
use serde::Deserialize;

mod order;
pub use order::{Order, Slot};

/// How much of a reading an item spells out.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// Meters and every figure.
    #[default]
    Detailed,
    /// One number per item.
    Compact,
}

/// How a status bar button appears.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    /// Icon and name.
    #[default]
    Label,
    /// Icon alone, named by its tooltip.
    Icon,
    Hidden,
}

impl Button {
    pub(crate) fn shown(self) -> bool {
        self != Self::Hidden
    }

    fn name(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Icon => "icon",
            Self::Hidden => "hidden",
        }
    }
}

impl Detail {
    fn name(self) -> &'static str {
        match self {
            Self::Detailed => "detailed",
            Self::Compact => "compact",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StatusBar {
    /// The bar at all; `toggle_status_bar` hides or shows it for the session.
    pub show: bool,
    pub usage: Detail,
    /// The money or credit balance of a service that meters no window.
    pub usage_credits: bool,
    pub system_load: Detail,
    pub keep_awake: bool,
    /// Read and ignored: the quick-launch icons were removed from the bar,
    /// as the right bar opens the same pages. Kept so a config that saved
    /// it is not warned about.
    pub quick_launch: bool,
    /// The process monitor's pulse at the bar's left end.
    pub processes: Button,
    pub theme: Button,
    pub shortcuts: Button,
    pub report_issue: Button,
    /// The order of the buttons at the bar's right end.
    pub order: Order,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self {
            show: true,
            usage: Detail::default(),
            usage_credits: true,
            system_load: Detail::default(),
            keep_awake: true,
            quick_launch: true,
            processes: Button::Icon,
            theme: Button::default(),
            shortcuts: Button::default(),
            report_issue: Button::default(),
            order: Order::default(),
        }
    }
}

/// One `[status_bar]` key, as the Settings window saves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Show(bool),
    Usage(Detail),
    UsageCredits(bool),
    SystemLoad(Detail),
    KeepAwake(bool),
    Processes(Button),
    Theme(Button),
    Shortcuts(Button),
    ReportIssue(Button),
    Order(Order),
}

impl Edit {
    pub(super) fn entry(self) -> (&'static str, toml_edit::Value) {
        match self {
            Self::Show(shown) => ("show", shown.into()),
            Self::Usage(detail) => ("usage", detail.name().into()),
            Self::UsageCredits(shown) => ("usage_credits", shown.into()),
            Self::SystemLoad(detail) => ("system_load", detail.name().into()),
            Self::KeepAwake(shown) => ("keep_awake", shown.into()),
            Self::Processes(button) => ("processes", button.name().into()),
            Self::Theme(button) => ("theme", button.name().into()),
            Self::Shortcuts(button) => ("shortcuts", button.name().into()),
            Self::ReportIssue(button) => ("report_issue", button.name().into()),
            Self::Order(order) => ("order", order.value()),
        }
    }
}
