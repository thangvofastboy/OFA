//! Text rows for keys a person types: the editor command, the palette's
//! project roots, the usage providers shown or hidden, the terminal's
//! fallback fonts, the custom colours' hex codes, the theme schedule, and the
//! gate sandbox and risky-command patterns. Lists are typed comma separated. A field saves on Enter
//! or blur; an empty one removes its key; Escape puts the saved text back.
use super::super::{SettingsWindow, ui};
use super::cleanup::{self, Change};
use crate::{
    config::{
        AUTO_DELAY_SECS, AUTO_MAX_GIB, Config,
        colors::{self, ColorKey, Scope},
        linear,
        preferences::Preference,
    },
    herdr_settings::{self, Edit},
    i18n::tr,
    search_input::SearchInput,
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum TextKey {
    EditorCommand,
    ProjectRoots,
    ShowProviders,
    HideProviders,
    TerminalFallback,
    /// Herdr's shared `terminal.default_shell`.
    DefaultShell,
    GitHubClientId,
    /// `[grafana] url`: the server the Grafana tab reads.
    GrafanaUrl,
    /// `[linear] assignees`: emails, comma separated.
    LinearAssignees,
    /// `[linear] statuses`: workflow state names, comma separated.
    LinearStatuses,
    /// `[linear] teams`: team keys, comma separated.
    LinearTeams,
    /// A new `[pane_keys]` entry, typed `key = sends`; empty once saved.
    PaneKey,
    /// `[colors] <key>`, typed `#rrggbb`; empty follows the theme.
    Color(ColorKey, Scope),
    /// `[theme_schedule]`, typed `07:00-19:00`; empty follows the system.
    ThemeSchedule,
    /// A name to save the theme in use as; empty once saved.
    ThemeName,
    /// `[sandbox] image`: the container a gate's check runs in.
    SandboxImage,
    /// `[sandbox] memory_mb`.
    SandboxMemory,
    /// `[sandbox] cpus`.
    SandboxCpus,
    /// `[undo] patterns`: text that marks a check as risky, comma separated.
    UndoPatterns,
    /// `[cleanup] auto_every_hours`; empty turns the schedule off.
    CleanupEveryHours,
    /// `[cleanup] auto_delay_secs`.
    CleanupDelay,
    /// `[cleanup] auto_max_gib`.
    CleanupMaxGib,
    /// `[cleanup] junk_term_secs`.
    JunkTermSecs,
    /// `[cleanup] docker_idle_hours`.
    DockerIdleHours,
    /// `[cleanup] docker_max_uptime_days`.
    DockerUptimeDays,
    /// `[cleanup] docker_keep`: names, comma separated.
    DockerKeep,
}

/// Where a field's text is saved: this GUI's file, or Herdr's shared one.
enum Save {
    Local(Preference),
    Shared(Edit),
    /// A theme file of the user's own, written by name.
    Theme(String),
    /// One key of this GUI's file, or its removal. Loading the edited file
    /// checks the value, so a wrong one is refused.
    Key(&'static str, Option<toml_edit::Value>),
    /// An automatic clean up key, which may ask to confirm first.
    Cleanup(Change),
}

impl TextKey {
    const PLAIN: &[Self] = &[
        Self::EditorCommand,
        Self::ProjectRoots,
        Self::ShowProviders,
        Self::HideProviders,
        Self::TerminalFallback,
        Self::DefaultShell,
        Self::GitHubClientId,
        Self::GrafanaUrl,
        Self::LinearAssignees,
        Self::LinearStatuses,
        Self::LinearTeams,
        Self::PaneKey,
        Self::ThemeSchedule,
        Self::ThemeName,
        Self::SandboxImage,
        Self::SandboxMemory,
        Self::SandboxCpus,
        Self::UndoPatterns,
        Self::CleanupEveryHours,
        Self::CleanupDelay,
        Self::CleanupMaxGib,
        Self::JunkTermSecs,
        Self::DockerIdleHours,
        Self::DockerUptimeDays,
        Self::DockerKeep,
    ];

    /// Every field, in the order they are made.
    fn all() -> impl Iterator<Item = Self> {
        let colors = Scope::ALL.into_iter().flat_map(|scope| {
            ColorKey::ALL
                .iter()
                .map(move |&key| Self::Color(key, scope))
        });
        Self::PLAIN.iter().copied().chain(colors)
    }

    fn index(self) -> usize {
        Self::all().position(|key| key == self).unwrap_or_default()
    }

    fn saved(self, config: &Config, shared: Option<&herdr_settings::Settings>) -> String {
        let list = |items: &[String]| items.join(", ");
        match self {
            Self::EditorCommand => config
                .editor_command
                .as_ref()
                .map_or_else(String::new, |command| command.as_str().to_owned()),
            Self::ProjectRoots => list(&config.palette.project_roots),
            Self::ShowProviders => list(&config.usage.show_providers),
            Self::HideProviders => list(&config.usage.hide_providers),
            Self::LinearAssignees => list(&config.linear.assignees),
            Self::LinearStatuses => list(&config.linear.statuses),
            Self::LinearTeams => list(&config.linear.teams),
            Self::TerminalFallback => list(config.terminal.fallbacks.as_deref().unwrap_or(&[])),
            Self::PaneKey => String::new(),
            Self::Color(key, scope) => key
                .chosen(&config.colors, scope)
                .map(colors::format)
                .unwrap_or_default(),
            Self::ThemeSchedule => config.theme_schedule.range_text(),
            Self::ThemeName => String::new(),
            Self::GitHubClientId => config.github.oauth_client_id.clone().unwrap_or_default(),
            Self::GrafanaUrl => config.grafana.url.clone(),
            Self::DefaultShell => {
                shared.map_or_else(String::new, |shared| shared.default_shell.clone())
            }
            Self::SandboxImage => config.sandbox.image.clone().unwrap_or_default(),
            Self::SandboxMemory => config
                .sandbox
                .memory_mb
                .map_or_else(String::new, |mb| mb.to_string()),
            Self::SandboxCpus => config
                .sandbox
                .cpus
                .map_or_else(String::new, |cpus| cpus.to_string()),
            Self::UndoPatterns => list(&config.undo.patterns),
            Self::CleanupEveryHours => match config.cleanup.auto_every_hours {
                0 => String::new(),
                hours => hours.to_string(),
            },
            Self::CleanupDelay => config.cleanup.auto_delay_secs.to_string(),
            Self::CleanupMaxGib => config.cleanup.auto_max_gib.to_string(),
            Self::JunkTermSecs => config.cleanup.junk_term_secs.to_string(),
            Self::DockerIdleHours => config.cleanup.docker_idle_hours.to_string(),
            Self::DockerUptimeDays => config.cleanup.docker_max_uptime_days.to_string(),
            Self::DockerKeep => list(&config.cleanup.docker_keep),
        }
    }

    /// The edit that saves `text`, or `None` when the text is not valid.
    fn edit(self, text: &str, config: &Config) -> Option<Save> {
        if self == Self::PaneKey {
            let (key, value) = text.split_once('=')?;
            let (key, value) = (key.trim().to_owned(), value.trim().to_owned());
            let mut keys = config.pane_keys.clone();
            keys.insert(key.clone(), value.clone());
            crate::keymap::check_pane_keys(&config.keybinding_overrides, &keys).ok()?;
            return Some(Save::Local(Preference::PaneKey {
                key,
                value: Some(value),
            }));
        }
        if self == Self::ThemeName {
            let fine = crate::config::my_theme::valid_name(text);
            return fine.then(|| Save::Theme(text.trim().to_owned()));
        }
        if self == Self::CleanupEveryHours {
            return cleanup::every_hours(text)
                .map(|hours| Save::Cleanup(Change::EveryHours(hours)));
        }
        if let Some(save) = self.key_edit(text) {
            return save;
        }
        if self == Self::DefaultShell {
            let fine = text.len() <= 4096 && !text.chars().any(char::is_control);
            return fine.then(|| Save::Shared(Edit::DefaultShell(text.to_owned())));
        }
        self.local_edit(text).map(Save::Local)
    }

    /// The `[sandbox]` and `[undo]` fields, saved as plain keys; `None` for
    /// every other field. An empty field removes its key.
    fn key_edit(self, text: &str) -> Option<Option<Save>> {
        let key = match self {
            Self::SandboxImage => "sandbox.image",
            Self::SandboxMemory => "sandbox.memory_mb",
            Self::SandboxCpus => "sandbox.cpus",
            Self::UndoPatterns => "undo.patterns",
            Self::CleanupDelay => "cleanup.auto_delay_secs",
            Self::CleanupMaxGib => "cleanup.auto_max_gib",
            Self::JunkTermSecs => "cleanup.junk_term_secs",
            Self::DockerIdleHours => "cleanup.docker_idle_hours",
            Self::DockerUptimeDays => "cleanup.docker_max_uptime_days",
            Self::DockerKeep => "cleanup.docker_keep",
            _ => return None,
        };
        if text.is_empty() {
            return Some(Some(Save::Key(key, None)));
        }
        let value = match self {
            Self::SandboxImage => (text.len() <= 256
                && !text.starts_with('-')
                && !text.chars().any(char::is_whitespace))
            .then(|| toml_edit::Value::from(text)),
            Self::SandboxMemory => text
                .parse::<i64>()
                .ok()
                .filter(|mb| *mb > 0)
                .map(toml_edit::Value::from),
            Self::SandboxCpus => text
                .parse::<f64>()
                .ok()
                .filter(|cpus| cpus.is_finite() && *cpus > 0.)
                .map(toml_edit::Value::from),
            Self::CleanupDelay => cleanup::whole(text, AUTO_DELAY_SECS),
            Self::CleanupMaxGib => cleanup::whole(text, AUTO_MAX_GIB),
            Self::JunkTermSecs => cleanup::whole(text, crate::config::JUNK_TERM_SECS),
            Self::DockerIdleHours | Self::DockerUptimeDays => {
                cleanup::whole(text, 1..=i64::MAX.unsigned_abs())
            }
            _ => {
                let items: Vec<&str> = text
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .collect();
                let names = self != Self::DockerKeep
                    || items
                        .iter()
                        .all(|name| crate::cleanup::valid_docker_name(name));
                (names && items.len() <= 64)
                    .then(|| toml_edit::Value::Array(items.into_iter().collect()))
            }
        };
        Some(value.map(|value| Save::Key(key, Some(value))))
    }

    fn local_edit(self, text: &str) -> Option<Preference> {
        let items: Vec<String> = text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        let providers = |items: &[String]| {
            items
                .iter()
                .all(|id| crate::usage::find_provider(id).is_some())
        };
        match self {
            Self::EditorCommand if text.is_empty() => Some(Preference::EditorCommand(None)),
            Self::EditorCommand => crate::editor::EditorCommand::try_from(text.to_owned())
                .ok()
                .map(|command| Preference::EditorCommand(Some(command))),
            Self::ProjectRoots => {
                let config = crate::palette::PaletteConfig {
                    double_shift: true,
                    project_roots: items,
                };
                config.validate().ok()?;
                Some(Preference::ProjectRoots(config.project_roots))
            }
            Self::ShowProviders => {
                providers(&items).then_some(Preference::UsageShowProviders(items))
            }
            Self::HideProviders => {
                providers(&items).then_some(Preference::UsageHideProviders(items))
            }
            Self::TerminalFallback => {
                (items.len() <= 8).then_some(Preference::TerminalFallback(items))
            }
            Self::LinearAssignees => (items.len() <= linear::MAX_ENTRIES
                && items.iter().all(|item| linear::valid_email(item)))
            .then_some(Preference::LinearAssignees(items)),
            Self::LinearStatuses => (items.len() <= linear::MAX_ENTRIES
                && items.iter().all(|item| linear::valid_status(item)))
            .then_some(Preference::LinearStatuses(items)),
            Self::LinearTeams => (items.len() <= linear::MAX_ENTRIES
                && items.iter().all(|item| linear::valid_team_key(item)))
            .then_some(Preference::LinearTeams(items)),
            Self::GrafanaUrl if text.is_empty() => Some(Preference::GrafanaUrl(None)),
            Self::GrafanaUrl => crate::config::grafana::Grafana {
                url: text.to_owned(),
            }
            .validate()
            .ok()
            .map(|()| Preference::GrafanaUrl(Some(text.to_owned()))),
            Self::GitHubClientId if text.is_empty() => Some(Preference::GitHubClientId(None)),
            Self::GitHubClientId => {
                let config = crate::config::GitHubConfig {
                    oauth_client_id: Some(text.to_owned()),
                    ..Default::default()
                };
                config.client_id_with_override(None).ok()?;
                Some(Preference::GitHubClientId(Some(text.to_owned())))
            }
            Self::Color(key, scope) if text.is_empty() => Some(Preference::Color(key, scope, None)),
            Self::Color(key, scope) => {
                colors::parse(text).map(|color| Preference::Color(key, scope, Some(color)))
            }
            Self::ThemeSchedule => crate::config::theme_schedule::ThemeSchedule::parse_range(text)
                .map(Preference::ThemeSchedule),
            Self::DefaultShell
            | Self::PaneKey
            | Self::ThemeName
            | Self::SandboxImage
            | Self::SandboxMemory
            | Self::SandboxCpus
            | Self::UndoPatterns
            | Self::CleanupEveryHours
            | Self::CleanupDelay
            | Self::CleanupMaxGib
            | Self::JunkTermSecs
            | Self::DockerIdleHours
            | Self::DockerUptimeDays
            | Self::DockerKeep => None,
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::EditorCommand => "hx {file}:{line}",
            Self::ProjectRoots => "~/Code, $HOME/Projects",
            Self::ShowProviders => "claude, codex",
            Self::HideProviders => "gemini",
            Self::LinearAssignees => "ada@example.com, grace@example.com",
            Self::LinearStatuses => "In Progress, Todo",
            Self::LinearTeams => "ENG, OPS",
            Self::TerminalFallback => "Symbols Nerd Font Mono",
            Self::DefaultShell => "$SHELL",
            Self::GitHubClientId => "Iv23li…",
            Self::GrafanaUrl => "https://grafana.example.com",
            Self::PaneKey => "alt-7 = text:|",
            Self::Color(..) => "#3b82f6",
            Self::ThemeSchedule => "07:00-19:00",
            Self::ThemeName => "My theme",
            Self::SandboxImage => "node:22",
            Self::SandboxMemory => "4096",
            Self::SandboxCpus => "2",
            Self::UndoPatterns => "migrate, db:reset",
            Self::CleanupEveryHours => "24",
            Self::CleanupDelay => "60",
            Self::CleanupMaxGib => "50",
            Self::JunkTermSecs => "10",
            Self::DockerIdleHours => "24",
            Self::DockerUptimeDays => "14",
            Self::DockerKeep => "postgres, my-compose-project",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::EditorCommand => "settings-editor-command",
            Self::ProjectRoots => "settings-project-roots",
            Self::ShowProviders => "settings-usage-show-providers",
            Self::HideProviders => "settings-usage-hide-providers",
            Self::LinearAssignees => "settings-linear-assignees",
            Self::LinearStatuses => "settings-linear-statuses",
            Self::LinearTeams => "settings-linear-teams",
            Self::TerminalFallback => "settings-terminal-fallback",
            Self::DefaultShell => "settings-default-shell",
            Self::GitHubClientId => "settings-github-client-id",
            Self::GrafanaUrl => "settings-grafana-url",
            Self::PaneKey => "settings-pane-key",
            Self::Color(key, _) => key.hex_selector(),
            Self::ThemeSchedule => "settings-theme-schedule",
            Self::ThemeName => "settings-theme-name",
            Self::SandboxImage => "settings-sandbox-image",
            Self::SandboxMemory => "settings-sandbox-memory",
            Self::SandboxCpus => "settings-sandbox-cpus",
            Self::UndoPatterns => "settings-undo-patterns",
            Self::CleanupEveryHours => "cleanup-every-hours-control",
            Self::CleanupDelay => "cleanup-delay-control",
            Self::CleanupMaxGib => "cleanup-max-gib-control",
            Self::JunkTermSecs => "cleanup-junk-term-control",
            Self::DockerIdleHours => "cleanup-docker-idle-control",
            Self::DockerUptimeDays => "cleanup-docker-uptime-control",
            Self::DockerKeep => "cleanup-docker-keep-control",
        }
    }
}

struct Field {
    input: Entity<SearchInput>,
    /// The text the page last put in the field; any other text is an edit
    /// in progress, which a reload must not replace.
    shown: String,
    _blur: Subscription,
}

/// The fields, made the first time a page that shows one opens.
#[derive(Default)]
pub(in crate::settings_window) struct TextFields {
    fields: Option<Vec<Field>>,
    invalid: Option<TextKey>,
}

impl SettingsWindow {
    pub(in crate::settings_window) fn open_text_fields(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.text_fields.fields.is_some() {
            self.sync_text_fields(cx);
            return;
        }
        let fields = TextKey::all()
            .map(|key| {
                let shown = key.saved(&self.config, self.shared.as_ref());
                let input = cx.new(SearchInput::new);
                input.update(cx, |input, cx| {
                    input.set_text_selected(&shown, cx);
                    input.set_placeholder(key.placeholder(), cx);
                    input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
                });
                let focus = input.read(cx).focus.clone();
                let blur = cx.on_blur(&focus, window, move |this, _, cx| {
                    this.finish_text_edit(key, true, cx);
                });
                Field {
                    input,
                    shown,
                    _blur: blur,
                }
            })
            .collect();
        self.text_fields.fields = Some(fields);
        cx.notify();
    }

    pub(in crate::settings_window) fn refresh_text_appearance(&mut self, cx: &mut Context<Self>) {
        for field in self.text_fields.fields.iter().flatten() {
            field.input.update(cx, |input, cx| {
                input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
            });
        }
    }

    /// Shows the saved text in fields that are not being edited.
    pub(in crate::settings_window) fn sync_text_fields(&mut self, cx: &mut Context<Self>) {
        let invalid = self.text_fields.invalid;
        let Some(fields) = &mut self.text_fields.fields else {
            return;
        };
        for (key, field) in TextKey::all().zip(fields.iter_mut()) {
            let saved = key.saved(&self.config, self.shared.as_ref());
            if invalid == Some(key) || field.input.read(cx).text() != field.shown {
                continue;
            }
            field
                .input
                .update(cx, |input, cx| input.set_text_selected(&saved, cx));
            field.shown = saved;
        }
    }

    /// Saves every field's edit when `save`, else puts the saved text back.
    /// Returns false while a field holds what it does not take.
    pub(in crate::settings_window) fn finish_text_edits(
        &mut self,
        save: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // Every field finishes, even after one that does not.
        let mut finished = true;
        for key in TextKey::all() {
            finished &= self.finish_text_edit(key, save, cx);
        }
        finished
    }

    fn finish_text_edit(&mut self, key: TextKey, save: bool, cx: &mut Context<Self>) -> bool {
        let busy = self.busy();
        let saved = key.saved(&self.config, self.shared.as_ref());
        let shared_ready = self.controls_shared_ready();
        let Some(fields) = &mut self.text_fields.fields else {
            return true;
        };
        let Some(field) = fields.get_mut(key.index()) else {
            return true;
        };
        let input = field.input.read(cx);
        if input.is_composing() {
            return false;
        }
        let text = input.text().trim().to_owned();
        if !save || text == field.shown {
            field
                .input
                .update(cx, |input, cx| input.set_text_selected(&saved, cx));
            field.shown = saved;
            if self.text_fields.invalid == Some(key) {
                self.text_fields.invalid = None;
            }
            cx.notify();
            return true;
        }
        let Some(edit) = key.edit(&text, &self.config) else {
            self.text_fields.invalid = Some(key);
            cx.notify();
            return false;
        };
        // Another save or a reload is running, or the shared file cannot be
        // written: the text stays an edit, which the next blur or Enter saves.
        if busy || (matches!(edit, Save::Shared(_)) && !shared_ready) {
            return true;
        }
        field.shown = text;
        if self.text_fields.invalid == Some(key) {
            self.text_fields.invalid = None;
        }
        match edit {
            Save::Local(edit) => self.save_preference(edit, cx),
            Save::Shared(edit) => self.save_shared(edit, cx),
            Save::Theme(name) => self.save_my_theme(name, cx),
            Save::Cleanup(change) => self.change_cleanup(change, cx),
            Save::Key(key, value) => self.save_native(
                move || match value {
                    Some(value) => Config::set_key(key, value),
                    None => Config::unset_key(key).map(drop),
                },
                cx,
            ),
        }
        true
    }

    fn text_key(
        &mut self,
        key: TextKey,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event.keystroke.key.as_str(), "enter" | "escape") {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        if self.finish_text_edit(key, event.keystroke.key == "enter", cx) {
            window.focus(&self.focus, cx);
        }
    }

    /// One text row; `invalid` replaces the description while the field
    /// holds text it does not take.
    pub(in crate::settings_window) fn text_row(
        &self,
        key: TextKey,
        row: &'static str,
        title: &'static str,
        description: &'static str,
        invalid: &'static str,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let wrong = self.text_fields.invalid == Some(key);
        ui::row(&self.theme, row, title)
            .description(if wrong { invalid } else { description })
            .control(self.text_input(key, px(220.), cx))
    }

    /// The field `key` is typed into, underlined while its text is refused.
    pub(in crate::settings_window) fn text_input(
        &self,
        key: TextKey,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let wrong = self.text_fields.invalid == Some(key);
        let input = self
            .text_fields
            .fields
            .as_ref()
            .and_then(|fields| fields.get(key.index()))
            .map(|field| field.input.clone());
        let selector = key.selector();
        div()
            .debug_selector(move || selector.into())
            .w(width)
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.text_key(key, event, window, cx);
            }))
            .when(wrong, |field| {
                field.border_b_1().border_color(rgb(self.theme.primary()))
            })
            .children(input)
    }

    /// Empties `key`'s field, as after the name it held was used.
    pub(in crate::settings_window) fn clear_text_field(
        &mut self,
        key: TextKey,
        cx: &mut Context<Self>,
    ) {
        if let Some(field) = self
            .text_fields
            .fields
            .as_mut()
            .and_then(|fields| fields.get_mut(key.index()))
        {
            field
                .input
                .update(cx, |input, cx| input.set_text_selected("", cx));
            field.shown.clear();
        }
    }

    /// Whether `key`'s field holds text it does not take.
    pub(in crate::settings_window) fn text_refused(&self, key: TextKey) -> bool {
        self.text_fields.invalid == Some(key)
    }

    /// The text `key`'s field shows now.
    #[cfg(test)]
    pub(in crate::settings_window) fn text_shown(&self, key: TextKey, cx: &App) -> Option<String> {
        let field = self.text_fields.fields.as_ref()?.get(key.index())?;
        Some(field.input.read(cx).text().to_string())
    }

    pub(in crate::settings_window) fn editor_command_row(&self, cx: &mut Context<Self>) -> ui::Row {
        let row = self.text_row(
            TextKey::EditorCommand,
            "general-editor-command",
            tr("Editor command"),
            tr("How the editor starts for a clicked path. Empty uses $VISUAL or $EDITOR."),
            tr("Use a command line without quotes or control characters."),
            cx,
        );
        if crate::editor::SUPPORTED {
            row
        } else {
            row.disabled(tr("The editor command needs a POSIX shell."))
        }
    }

    /// The gate sandbox and the risky-command patterns, from `[sandbox]` and
    /// `[undo]`.
    pub(in crate::settings_window) fn gate_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        vec![
            self.text_row(
                TextKey::SandboxImage,
                "general-sandbox-image",
                tr("Check container image"),
                tr("Runs each gate's check command in this container image. Empty runs it on this machine."),
                tr("Use one image name without spaces, such as node:22."),
                cx,
            ),
            self.text_row(
                TextKey::SandboxMemory,
                "general-sandbox-memory",
                tr("Container memory (MB)"),
                tr("The most memory the check container may use. Empty sets no limit."),
                tr("Use a whole number above zero."),
                cx,
            ),
            self.text_row(
                TextKey::SandboxCpus,
                "general-sandbox-cpus",
                tr("Container CPUs"),
                tr("How many CPUs the check container may use, such as 1.5. Empty sets no limit."),
                tr("Use a number above zero."),
                cx,
            ),
            self.text_row(
                TextKey::UndoPatterns,
                "general-undo-patterns",
                tr("Risky command patterns"),
                tr("Extra text that marks a check command as risky, comma separated. A risky check gets a checkpoint first."),
                tr("Use at most 64 patterns."),
                cx,
            ),
        ]
    }

    pub(in crate::settings_window) fn default_shell_row(&self, cx: &mut Context<Self>) -> ui::Row {
        self.text_row(
            TextKey::DefaultShell,
            "tabs-default-shell",
            tr("Default shell"),
            tr("What a new terminal runs, such as /bin/zsh or /usr/bin/fish. Empty uses $SHELL."),
            tr("Use one line, without control characters."),
            cx,
        )
        .tag(ui::Source::Shared)
    }

    /// The `[pane_keys]` entries, each with a way to remove it, and the field
    /// that adds one.
    pub(in crate::settings_window) fn pane_key_rows(
        &self,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = vec![
            self.text_row(
                TextKey::PaneKey,
                "tabs-pane-keys",
                tr("Remap a key for panes"),
                tr("Type key = what the pane receives, such as cmd-left = ctrl-a or alt-7 = text:|. Enter adds it."),
                tr("Use key = keystroke or text:…, with a key no command already has."),
                cx,
            )
            .into_any_element(),
        ];
        for (index, (key, value)) in self.config.pane_keys.iter().enumerate() {
            let key = key.clone();
            rows.push(
                ui::row(
                    &self.theme,
                    format!("tabs-pane-key-{index}"),
                    format!("{key} \u{2192} {value}"),
                )
                .control(
                    ui::danger_button(
                        &self.theme,
                        format!("tabs-pane-key-{index}-remove"),
                        tr("Remove"),
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.save_preference(
                            Preference::PaneKey {
                                key: key.clone(),
                                value: None,
                            },
                            cx,
                        );
                    })),
                )
                .into_any_element(),
            );
        }
        rows
    }
}
