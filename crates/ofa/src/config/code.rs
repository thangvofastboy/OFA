//! `[code]`: how code tabs edit and save.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Code {
    // keep-sorted start
    /// Save a file a second after typing in it stops.
    pub auto_save: bool,
    /// Format a file with its language server each time it is saved.
    pub format_on_save: bool,
    /// Write the caret line's author, age and commit after its text.
    pub inline_blame: bool,
    /// Start the language server a file's language has installed, for
    /// diagnostics, definitions, completion and formatting.
    pub language_servers: bool,
    // keep-sorted end
}

impl Default for Code {
    fn default() -> Self {
        Self {
            auto_save: false,
            format_on_save: false,
            inline_blame: true,
            language_servers: true,
        }
    }
}

/// One of the switches, for Settings to show and write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    LanguageServers,
    FormatOnSave,
    AutoSave,
    InlineBlame,
}

impl Switch {
    /// Every switch, in the order Settings lists them.
    pub(crate) const ALL: &[Self] = &[
        Self::LanguageServers,
        Self::FormatOnSave,
        Self::AutoSave,
        Self::InlineBlame,
    ];

    /// The key under `[code]`.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::LanguageServers => "language_servers",
            Self::FormatOnSave => "format_on_save",
            Self::AutoSave => "auto_save",
            Self::InlineBlame => "inline_blame",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        use crate::i18n::trk;
        match self {
            Self::LanguageServers => trk("Language servers"),
            Self::FormatOnSave => trk("Format on save"),
            Self::AutoSave => trk("Auto save"),
            Self::InlineBlame => trk("Inline blame"),
        }
    }

    pub(crate) const fn description(self) -> &'static str {
        use crate::i18n::trk;
        match self {
            Self::LanguageServers => trk(
                "Start the language server each language has installed, such as rust-analyzer or gopls, for errors as you type, Go to Definition (F12), completion (Ctrl-Space) and formatting (Shift-Alt-F).",
            ),
            Self::FormatOnSave => {
                trk("Format a file with its language server each time you save it.")
            }
            Self::AutoSave => trk("Save a file a second after you stop typing in it."),
            Self::InlineBlame => trk(
                "Show who last changed the caret's line, how long ago, and the commit's title after the line, as GitLens does.",
            ),
        }
    }

    pub(crate) const fn of(self, code: &Code) -> bool {
        match self {
            Self::LanguageServers => code.language_servers,
            Self::FormatOnSave => code.format_on_save,
            Self::AutoSave => code.auto_save,
            Self::InlineBlame => code.inline_blame,
        }
    }
}
