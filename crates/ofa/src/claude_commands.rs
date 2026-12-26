//! The claude-swap (`/profile`), terminal-polish (`/mods`) and tutien
//! (`/tutien`) commands OFA can type into a Claude pane, declared once for the
//! palette and the phone.
//!
//! All three plugins register their command as `immediate`, so Claude Code
//! runs it at once, even mid-turn, and nothing reaches the model. The text is
//! the only contract: [`render`] builds it from fixed words and checked slot
//! values, and its danger and idle rule are read back from that final text,
//! so a Custom row and a catalog row are judged alike.
use crate::i18n::trk;
use herdr_client::protocol::{AgentStatus, ClientShellSnapshot};

/// One catalog row per tuple: `id, section, label, template, [slots], surface;`.
/// Each label is a literal `trk("…")` so the translation check finds it.
macro_rules! rows {
    ($group:ident; $($id:literal, $section:ident, $label:expr, $template:literal,
        [$($slot:expr),* $(,)?], $surface:ident;)*) => {
        &[$(Row {
            group: Group::$group,
            id: $id,
            label: $label,
            section: Section::$section,
            slots: &[$($slot),*],
            surface: Surface::$surface,
            template: $template,
        },)*]
    };
}

mod mods;
mod profile;
mod render;
mod tutien;
mod typing;

#[cfg(test)]
use render::judge;
pub(crate) use render::{Rendered, is_word, render};
pub(crate) use typing::{Guard as TypingGuard, TypingLock};

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The command is longer than {max} characters.")]
    CustomLength { max: usize },
    #[error(
        "Only letters, digits, '.', '_' and '-' can be typed, and words are split by spaces: {word}"
    )]
    CustomWord { word: String },
    #[error("Type something for {slot}.")]
    Empty { slot: &'static str },
    #[error("{word} carries a secret, so OFA never types it.")]
    Excluded { word: String },
    #[error("Too many values for {row}.")]
    ExtraValue { row: &'static str },
    #[error("{slot} must not start with '-'.")]
    LeadingDash { slot: &'static str },
    #[error("Missing a value for {slot}.")]
    MissingValue { slot: &'static str },
    #[error("That is not one of the choices for {slot}.")]
    NotAChoice { slot: &'static str },
    #[error("{slot} must be a whole number.")]
    NotANumber { slot: &'static str },
    #[error("{slot} must be between {min} and {max}.")]
    NumberRange {
        slot: &'static str,
        min: u32,
        max: u32,
    },
    #[error("{slot} must be one line without quotes, backslashes or '@'.")]
    ProseCharacter { slot: &'static str },
    #[error("{slot} is longer than {max} characters.")]
    ProseLength { slot: &'static str, max: usize },
    #[error(transparent)]
    Refused(#[from] Refusal),
    #[error("{word} is a command word, so it cannot be used as {slot}.")]
    ReservedWord { slot: &'static str, word: String },
    #[error("The catalog row {row} takes free text only after its fixed subcommand.")]
    Template { row: &'static str },
    #[error("No Claude command is called {id}.")]
    UnknownCommand { id: String },
    #[error("{slot} takes 1 to 64 letters, digits, '.', '_' or '-'.")]
    Word { slot: &'static str },
    // keep-sorted end
}

/// Why a pane cannot take a command now; [`Refusal::code`] is its wire name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    // keep-sorted start
    #[error("Claude is waiting for an answer in that tab.")]
    AgentBlocked,
    #[error("This command waits until Claude finishes its turn.")]
    AgentBusy,
    #[error("That tab is not running Claude.")]
    NotClaude,
    // keep-sorted end
}

impl Refusal {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::AgentBlocked => "agent_blocked",
            Self::AgentBusy => "agent_busy",
            Self::NotClaude => "not_claude",
        }
    }
}

/// How the user confirms a command before it is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Danger {
    // keep-sorted start
    /// A plain confirm: it spends points or quota, changes a setting that
    /// guards the user, removes a rule or limit, or hands work to another
    /// session.
    Confirm,
    /// A red confirm that shows the exact text.
    Destructive,
    None,
    // keep-sorted end
}

/// The plugin a row belongs to. `ALL` is the order the groups are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Profile,
    Mods,
    Tutien,
}

impl Group {
    pub(crate) const ALL: &'static [Self] = &[Self::Profile, Self::Mods, Self::Tutien];

    /// The slash command every row of the group starts with.
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            Self::Mods => "/mods",
            Self::Profile => "/profile",
            Self::Tutien => "/tutien",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Mods => "Mods",
            Self::Profile => "Profile",
            Self::Tutien => "Tutien",
        }
    }

    pub(crate) fn rows(self) -> &'static [Row] {
        match self {
            Self::Mods => mods::ROWS,
            Self::Profile => profile::ROWS,
            Self::Tutien => tutien::ROWS,
        }
    }

    fn words(self) -> &'static Words {
        match self {
            Self::Mods => &mods::WORDS,
            Self::Profile => &profile::WORDS,
            Self::Tutien => &tutien::WORDS,
        }
    }
}

/// A group's word lists, each matched case-insensitively against the words
/// after the group's prefix. A multi-word entry such as `changelog write`
/// matches those leading words.
struct Words {
    /// A plain confirm, for the uses [`Danger::Confirm`] lists.
    confirm: &'static [&'static str],
    /// Delete, overwrite or replace something; a red confirm.
    destructive: &'static [&'static str],
    /// Never typed: they carry or print a secret, or run any program.
    excluded: &'static [&'static str],
    /// A first word excluded unless the next word is one of these.
    excluded_except: &'static [(&'static str, &'static [&'static str])],
    /// Open something on the computer running Claude, or print a URL with
    /// its token: never sent from the phone or to an SSH host.
    host_desktop: &'static [&'static str],
    /// Refused unless the agent is idle or done.
    idle_only: &'static [&'static str],
    /// A first word outside `subcommands` switches the account, as
    /// claude-swap's `toArgv` reads `/profile work`, so it is idle-only too.
    other_word_switches: bool,
    /// Subcommands whose last argument may be free text.
    prose: &'static [&'static str],
    /// Every first word the plugin's parser treats as a subcommand.
    subcommands: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    // keep-sorted start
    Auto,
    Custom,
    Info,
    Manage,
    Notes,
    Panels,
    Play,
    Settings,
    Shop,
    Social,
    Switch,
    Tools,
    Updates,
    // keep-sorted end
}

impl Section {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Auto => trk("Auto-switch"),
            Self::Custom => trk("Custom command"),
            Self::Info => trk("Info"),
            Self::Manage => trk("Manage profiles"),
            Self::Notes => trk("Notes"),
            Self::Panels => trk("Panels"),
            Self::Play => trk("Cultivation"),
            Self::Settings => trk("Settings"),
            Self::Shop => trk("Market"),
            Self::Social => trk("Fellow cultivators"),
            Self::Switch => trk("Switch account"),
            Self::Tools => trk("Tools"),
            Self::Updates => trk("Updates"),
        }
    }
}

/// Where a row's result shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    // keep-sorted start
    /// Opens something on the computer running Claude, so it is PC-local and
    /// never sent to an SSH host or listed on the phone.
    HostDesktop,
    /// Answers in Claude's transcript.
    Inline,
    /// Opens a picker or pane inside Claude that wants the keyboard.
    PaneInteractive,
    // keep-sorted end
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotKind {
    // keep-sorted start
    /// One of these words, offered as chips.
    Choice(&'static [&'static str]),
    /// The rest of a Custom row's line, typed by the user.
    Custom {
        max: usize,
    },
    Number {
        min: u32,
        max: u32,
    },
    /// A word, offered from this computer's claude-swap profiles.
    ProfileName,
    /// One line of free text, only as a prose row's last slot.
    Prose {
        max: usize,
    },
    Word,
    // keep-sorted end
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) kind: SlotKind,
    /// The placeholder in the template, `{name}`.
    pub(crate) name: &'static str,
}

const ON_OFF: &[&str] = &["on", "off"];
const PROSE_MAX: usize = 200;

const fn choice(name: &'static str, options: &'static [&'static str]) -> Slot {
    Slot {
        kind: SlotKind::Choice(options),
        name,
    }
}

const fn custom() -> Slot {
    Slot {
        kind: SlotKind::Custom { max: PROSE_MAX },
        name: "rest",
    }
}

const fn number(name: &'static str, min: u32, max: u32) -> Slot {
    Slot {
        kind: SlotKind::Number { min, max },
        name,
    }
}

const fn profile_name(name: &'static str) -> Slot {
    Slot {
        kind: SlotKind::ProfileName,
        name,
    }
}

const fn prose(name: &'static str) -> Slot {
    Slot {
        kind: SlotKind::Prose { max: PROSE_MAX },
        name,
    }
}

const fn word(name: &'static str) -> Slot {
    Slot {
        kind: SlotKind::Word,
        name,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) group: Group,
    /// `group.name`, stable across releases: the phone sends it back.
    pub(crate) id: &'static str,
    /// English; show it with `tr`.
    pub(crate) label: &'static str,
    pub(crate) section: Section,
    pub(crate) slots: &'static [Slot],
    pub(crate) surface: Surface,
    /// Fixed words and `{slot}` placeholders, separated by single spaces.
    pub(crate) template: &'static str,
}

impl Row {
    /// The group's free-form row, always confirmed as destructive.
    pub(crate) fn is_custom(&self) -> bool {
        matches!(
            self.slots,
            [Slot {
                kind: SlotKind::Custom { .. },
                ..
            }]
        )
    }

    /// The template's words after the prefix, up to its first slot.
    fn fixed_words(&self) -> Vec<&'static str> {
        self.template
            .split(' ')
            .skip(1)
            .take_while(|word| !word.starts_with('{'))
            .collect()
    }

    /// Whether the command opens a picker or board in Claude's pane, which
    /// then wants the keyboard there.
    pub(crate) fn opens_in_pane(&self) -> bool {
        self.surface == Surface::PaneInteractive
    }

    /// How the row is confirmed, read from its words, where a slot fills an
    /// entry's `*`; a Custom row is always destructive.
    /// [`render::Rendered::danger`] is the one that counts.
    pub(crate) fn danger(&self) -> Danger {
        if self.is_custom() {
            return Danger::Destructive;
        }
        let words: Vec<_> = self.template.split(' ').skip(1).collect();
        render::danger_of(self.group, &words)
    }

    /// Whether the row is PC-local, so the phone's catalog leaves it out. A
    /// Custom row is judged on the text it types, through
    /// [`render::Rendered::host_desktop`].
    pub(crate) fn host_desktop(&self) -> bool {
        let fixed = self.fixed_words();
        self.surface == Surface::HostDesktop
            || fixed
                .first()
                .is_some_and(|first| render::opens_on_host(self.group, first))
    }

    /// Whether the row's fixed words wait for an idle agent. A Custom row is
    /// judged on the text it types, through [`render::Rendered::idle_only`].
    pub(crate) fn idle_only(&self) -> bool {
        render::waits_for_idle(self.group, &self.fixed_words())
    }
}

/// Every row, group by group, in the order they are shown.
pub(crate) fn all() -> impl Iterator<Item = &'static Row> {
    Group::ALL.iter().flat_map(|group| group.rows())
}

pub(crate) fn find(id: &str) -> Result<&'static Row> {
    all()
        .find(|row| row.id == id)
        .ok_or_else(|| Error::UnknownCommand { id: id.to_owned() })
}

/// Whether `pane_id` holds a Claude agent that may take a command now: never
/// while it waits on a permission or question dialog, which the text would
/// answer, and for an `idle_only` command only once its turn is over.
pub(crate) fn claude_target(
    snapshot: &ClientShellSnapshot,
    pane_id: &str,
    idle_only: bool,
) -> Result<(), Refusal> {
    let agent = snapshot
        .agents
        .iter()
        .find(|agent| agent.pane_id == pane_id)
        .filter(|agent| agent.agent.as_deref() == Some("claude"))
        .ok_or(Refusal::NotClaude)?;
    match agent.agent_status {
        AgentStatus::Blocked => Err(Refusal::AgentBlocked),
        AgentStatus::Idle | AgentStatus::Done => Ok(()),
        AgentStatus::Working | AgentStatus::Unknown if idle_only => Err(Refusal::AgentBusy),
        AgentStatus::Working | AgentStatus::Unknown => Ok(()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
