//! Configuration: the files behind these settings, and reload.
use super::{SettingsWindow, text_fields::TextKey, ui};
use crate::{
    config::preferences::Preference,
    i18n::{tr, trk},
};
use gpui::{prelude::*, *};
use std::path::PathBuf;

/// Reveals `path` in the file manager, or opens it in the default editor.
/// Spawned on the background executor: waiting on the helper never blocks the UI.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(in crate::settings_window) fn open_path(reveal: bool, path: PathBuf, cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            #[cfg(target_os = "macos")]
            let mut command = {
                let mut command = std::process::Command::new("open");
                if reveal {
                    command.arg("-R");
                }
                command.arg(&path);
                command
            };
            #[cfg(target_os = "linux")]
            let mut command = {
                let mut command = std::process::Command::new("xdg-open");
                command.arg(if reveal {
                    path.parent().unwrap_or(&path)
                } else {
                    &path
                });
                command
            };
            if let Err(error) = command.status() {
                tracing::warn!("Unable to open {}: {error}", path.display());
            }
        })
        .detach();
}

impl SettingsWindow {
    /// Each key the overrides file sets, with Reset to take it back to its
    /// default.
    fn changed_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        if self.changed.is_empty() {
            return vec![
                self.control_note(tr("Nothing here differs from the defaults."))
                    .into_any_element(),
            ];
        }
        self.changed
            .iter()
            .enumerate()
            .map(|(index, changed)| {
                let path = changed.path.clone();
                ui::row(theme, format!("config-changed-{index}"), changed.key())
                    .description(changed.value.clone())
                    .control(
                        ui::button(
                            theme,
                            format!("config-changed-{index}-reset"),
                            tr("Reset"),
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.save_preference(Preference::Unset(path.clone()), cx);
                        })),
                    )
                    .into_any_element()
            })
            .collect()
    }

    pub(in crate::settings_window) fn render_configuration(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let shared_path = self.shared.as_ref().map(|shared| shared.path.clone());
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Files"), None))
            .child(self.file_row(
                "config-local",
                trk("GUI overrides"),
                ui::Source::Local,
                self.controls.local_path.clone(),
                self.controls.local_file.clone(),
            ))
            .child(self.gate_shared(self.file_row(
                "config-shared",
                trk("Herdr configuration"),
                ui::Source::Shared,
                shared_path.as_ref().map_or_else(
                    || tr("Unavailable").to_owned(),
                    |path| path.display().to_string(),
                ),
                shared_path.clone(),
            )))
            .child(self.file_row(
                "config-pricing",
                trk("Model prices"),
                ui::Source::Local,
                crate::cost::pricing_path().map_or_else(
                    || tr("Unavailable").to_owned(),
                    |path| path.display().to_string(),
                ),
                crate::cost::pricing_path().filter(|path| path.exists()),
            ))
            .child(ui::section(theme, trk("Changed settings"), Some(ui::Source::Local)))
            .children(self.changed_rows(cx))
            .child(ui::section(theme, trk("Trusted worktree scripts"), None))
            .children(self.trusted_script_rows(cx))
            .child(ui::section(theme, trk("GitHub"), None))
            .child(self.text_row(
                TextKey::GitHubClientId,
                "config-github-client-id",
                tr("GitHub app client ID"),
                tr("A GitHub App or OAuth App with Device Flow. Empty uses OFA's own app. Sign in from the GitHub page."),
                tr("Use letters, digits, dots, dashes, and underscores."),
                cx,
            ))
            .child(
                ui::row(theme, "config-github-plaintext", tr("Allow unencrypted GitHub tokens"))
                    .description(tr(
                        "Only for desktops without a keyring. Saves tokens unencrypted in a 0600 file that software running as you and backups can read.",
                    ))
                    .control(self.preference_toggle(
                        "config-github-plaintext-toggle",
                        self.config.github.allow_plaintext_credentials,
                        Preference::GitHubPlaintext(!self.config.github.allow_plaintext_credentials),
                        cx,
                    )),
            )
            .child({
                let ignored = !self.config.ignored_tools.is_empty();
                ui::row(theme, "config-ignored-tools", tr("Ignored tools"))
                    .description(tr(
                        "Tools the startup dialog no longer offers. Reset offers them all again.",
                    ))
                    .control(
                        ui::button(theme, "config-ignored-tools-button", tr("Reset"), ignored)
                            .when(ignored, |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    this.save_preference(Preference::ClearIgnoredTools, cx);
                                }))
                            }),
                    )
            })
            .child(
                ui::row(theme, "config-reload", tr("Reload configuration"))
                    .description(tr("Re-reads both files. Does not restart the daemon."))
                    .control(
                        ui::button(theme, "config-reload-button", tr("Reload"), true)
                            .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                    ),
            )
    }

    fn file_row_base(
        &self,
        id: &'static str,
        title: &'static str,
        source: ui::Source,
        path: String,
    ) -> ui::Row {
        ui::row(&self.theme, id, tr(title))
            .tag(source)
            .description(path)
    }

    /// A file's row with Reveal and Open buttons, which only exist where the
    /// platform has something to hand the path to.
    fn file_row(
        &self,
        id: &'static str,
        title: &'static str,
        source: ui::Source,
        text: String,
        file: Option<PathBuf>,
    ) -> ui::Row {
        let row = self.file_row_base(id, title, source, text);
        self.file_buttons(row, id, file)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(in crate::settings_window) fn file_buttons(
        &self,
        mut row: ui::Row,
        id: &'static str,
        file: Option<PathBuf>,
    ) -> ui::Row {
        for (suffix, label, reveal) in [("reveal", tr("Reveal"), true), ("open", tr("Open"), false)]
        {
            let enabled = file.is_some();
            let file = file.clone();
            row = row.control(
                ui::button(&self.theme, format!("{id}-{suffix}"), label, enabled).when(
                    enabled,
                    |button| {
                        button.on_click(move |_, _, cx| {
                            if let Some(file) = file.clone() {
                                open_path(reveal, file, cx);
                            }
                        })
                    },
                ),
            );
        }
        row
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub(in crate::settings_window) fn file_buttons(
        &self,
        row: ui::Row,
        _id: &'static str,
        _file: Option<PathBuf>,
    ) -> ui::Row {
        row
    }
}
