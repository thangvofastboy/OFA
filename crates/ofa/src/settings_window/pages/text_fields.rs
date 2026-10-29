//! Text rows for keys a person types: the editor command, the palette's
//! project roots, the usage providers shown or hidden, and the terminal's
//! fallback fonts. Lists are typed comma separated. A field saves on Enter
//! or blur; an empty one removes its key; Escape puts the saved text back.
use super::super::{SettingsWindow, ui};
use crate::{
    config::{Config, linear, preferences::Preference},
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
    /// `[linear] assignees`: emails, comma separated.
    LinearAssignees,
    /// `[linear] statuses`: workflow state names, comma separated.
    LinearStatuses,
    /// A new `[pane_keys]` entry, typed `key = sends`; empty once saved.
    PaneKey,
}

/// Where a field's text is saved: this GUI's file, or Herdr's shared one.
enum Save {
    Local(Preference),
    Shared(Edit),
}

impl TextKey {
    const ALL: [Self; 10] = [
        Self::EditorCommand,
        Self::ProjectRoots,
        Self::ShowProviders,
        Self::HideProviders,
        Self::TerminalFallback,
        Self::DefaultShell,
        Self::GitHubClientId,
        Self::LinearAssignees,
        Self::LinearStatuses,
        Self::PaneKey,
    ];

    fn index(self) -> usize {
        self as usize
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
            Self::TerminalFallback => list(config.terminal.fallbacks.as_deref().unwrap_or(&[])),
            Self::PaneKey => String::new(),
            Self::GitHubClientId => config.github.oauth_client_id.clone().unwrap_or_default(),
            Self::DefaultShell => {
                shared.map_or_else(String::new, |shared| shared.default_shell.clone())
            }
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
        if self == Self::DefaultShell {
            let fine = text.len() <= 4096 && !text.chars().any(char::is_control);
            return fine.then(|| Save::Shared(Edit::DefaultShell(text.to_owned())));
        }
        self.local_edit(text).map(Save::Local)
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
            Self::GitHubClientId if text.is_empty() => Some(Preference::GitHubClientId(None)),
            Self::GitHubClientId => {
                let config = crate::config::GitHubConfig {
                    oauth_client_id: Some(text.to_owned()),
                    ..Default::default()
                };
                config.client_id_with_override(None).ok()?;
                Some(Preference::GitHubClientId(Some(text.to_owned())))
            }
            Self::DefaultShell | Self::PaneKey => None,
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
            Self::TerminalFallback => "Symbols Nerd Font Mono",
            Self::DefaultShell => "$SHELL",
            Self::GitHubClientId => "Iv23li…",
            Self::PaneKey => "alt-7 = text:|",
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
            Self::TerminalFallback => "settings-terminal-fallback",
            Self::DefaultShell => "settings-default-shell",
            Self::GitHubClientId => "settings-github-client-id",
            Self::PaneKey => "settings-pane-key",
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
        let fields = TextKey::ALL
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
            .into();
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
        for key in TextKey::ALL {
            let field = &mut fields[key.index()];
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
        for key in TextKey::ALL {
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
        let field = &mut fields[key.index()];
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
        let input = self
            .text_fields
            .fields
            .as_ref()
            .map(|fields| fields[key.index()].input.clone());
        let selector = key.selector();
        ui::row(&self.theme, row, title)
            .description(if wrong { invalid } else { description })
            .control(
                div()
                    .debug_selector(move || selector.into())
                    .w(px(220.))
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        this.text_key(key, event, window, cx);
                    }))
                    .when(wrong, |field| {
                        field.border_b_1().border_color(rgb(self.theme.primary()))
                    })
                    .children(input),
            )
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
