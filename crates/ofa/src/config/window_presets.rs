//! Main-window presets: one click sets the chrome around the terminal, the
//! right bar, the status bar, the sidebar's search and its system load, to a
//! known arrangement. Only this app's own keys: the tab bar's position is
//! Herdr's shared setting and stays out.
use super::{Config, preferences::Preference, status_bar};
use crate::i18n::trk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowPreset {
    /// The terminal and the sidebar's rows, nothing else.
    Focus,
    /// The app's defaults.
    Standard,
    /// Every strip on: the right bar's tools, the status bar, search and load.
    Workbench,
}

impl WindowPreset {
    /// In the order Settings shows them.
    pub(crate) const ALL: &[Self] = &[Self::Focus, Self::Standard, Self::Workbench];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Focus => trk("Focus"),
            Self::Standard => trk("Standard"),
            Self::Workbench => trk("Workbench"),
        }
    }

    /// Right bar, status bar, sidebar search, system load.
    const fn switches(self) -> [bool; 4] {
        match self {
            Self::Focus => [false, false, false, false],
            Self::Standard => [false, true, true, true],
            Self::Workbench => [true, true, true, true],
        }
    }

    /// The edits that set it.
    pub(crate) fn preferences(self) -> Vec<Preference> {
        let [right_bar, status, search, load] = self.switches();
        vec![
            Preference::RightBarShow(right_bar),
            Preference::StatusBar(status_bar::Edit::Show(status)),
            Preference::ShowSidebarSearch(search),
            Preference::ShowSystemLoad(load),
        ]
    }

    /// Writes the preset's edits under one hold of the config lock, so
    /// another save does not land between them; the first that fails stops
    /// the rest.
    pub(crate) fn save(self) -> crate::Result<()> {
        let (_lock, local) = Config::prepare_files(&Config::path()?)?;
        self.preferences()
            .into_iter()
            .try_for_each(|edit| Config::save_preference_path(edit, &local))
    }

    /// Whether `config` is arranged as this preset.
    pub(crate) fn matches(self, config: &Config) -> bool {
        self.switches()
            == [
                config.right_bar.show,
                config.status_bar.show,
                config.show_sidebar_search,
                config.show_system_load,
            ]
    }
}
