//! `[code]`: how code tabs edit and save.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Code {
    // keep-sorted start
    /// Type brackets and quotes in pairs, and step over the closing one.
    pub auto_close_brackets: bool,
    /// Save a file a second after typing in it stops.
    pub auto_save: bool,
    /// Format a file with its language server each time it is saved.
    pub format_on_save: bool,
    /// Write the caret line's author, age and commit after its text.
    pub inline_blame: bool,
    /// Start the language server a file's language has installed, for
    /// diagnostics, definitions, completion and formatting.
    pub language_servers: bool,
    /// Where IDE mode puts the terminal against the code.
    pub terminal: TerminalSide,
    /// Wrap lines longer than the tab is wide; Alt-Z switches a tab.
    pub word_wrap: bool,
    // keep-sorted end
}

/// Which side of the code IDE mode puts the terminal on.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TerminalSide {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

impl TerminalSide {
    /// Every side, in the order Settings and the IDE's button offer them.
    pub(crate) const ALL: &[Self] = &[Self::Bottom, Self::Right, Self::Top, Self::Left];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        use crate::i18n::trk;
        match self {
            Self::Bottom => trk("Below"),
            Self::Top => trk("Above"),
            Self::Left => trk("Left"),
            Self::Right => trk("Right"),
        }
    }

    /// The groups stack top to bottom, rather than side by side.
    pub(crate) const fn stacked(self) -> bool {
        matches!(self, Self::Bottom | Self::Top)
    }

    /// The terminal is drawn before the code, so the groups run reversed.
    pub(crate) const fn first(self) -> bool {
        matches!(self, Self::Top | Self::Left)
    }

    /// The next side the IDE's button moves the terminal to.
    pub(crate) fn next(self) -> Self {
        let at = Self::ALL.iter().position(|side| *side == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

impl Default for Code {
    fn default() -> Self {
        Self {
            auto_close_brackets: true,
            auto_save: false,
            format_on_save: false,
            inline_blame: true,
            language_servers: true,
            terminal: TerminalSide::default(),
            word_wrap: false,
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
    AutoClose,
    WordWrap,
}

impl Switch {
    /// Every switch, in the order Settings lists them.
    pub(crate) const ALL: &[Self] = &[
        Self::LanguageServers,
        Self::FormatOnSave,
        Self::AutoSave,
        Self::InlineBlame,
        Self::AutoClose,
        Self::WordWrap,
    ];

    /// The key under `[code]`.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::LanguageServers => "language_servers",
            Self::FormatOnSave => "format_on_save",
            Self::AutoSave => "auto_save",
            Self::InlineBlame => "inline_blame",
            Self::AutoClose => "auto_close_brackets",
            Self::WordWrap => "word_wrap",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        use crate::i18n::trk;
        match self {
            Self::LanguageServers => trk("Language servers"),
            Self::FormatOnSave => trk("Format on save"),
            Self::AutoSave => trk("Auto save"),
            Self::InlineBlame => trk("Inline blame"),
            Self::AutoClose => trk("Close brackets"),
            Self::WordWrap => trk("Word wrap"),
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
            Self::AutoClose => trk(
                "Type brackets and quotes in pairs, wrap a selection in them, and step over the closing one.",
            ),
            Self::WordWrap => {
                trk("Wrap lines longer than the tab is wide. Alt-Z switches one tab.")
            }
        }
    }

    pub(crate) const fn of(self, code: &Code) -> bool {
        match self {
            Self::LanguageServers => code.language_servers,
            Self::FormatOnSave => code.format_on_save,
            Self::AutoSave => code.auto_save,
            Self::InlineBlame => code.inline_blame,
            Self::AutoClose => code.auto_close_brackets,
            Self::WordWrap => code.word_wrap,
        }
    }
}
