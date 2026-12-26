//! General: interface toggles, the optional `[features]` flags, clipboard
//! feedback, merged worktrees, the browser skill and the update channel.
use super::text_fields::TextKey;
use super::{CLIPBOARD_POSITIONS, SettingsWindow, on_off, on_value, ui};
use crate::settings_window::inputs::DropdownField;
use crate::{
    agent_skill::{AgentSkill, Choice},
    config::{
        ClipboardToast, Feature, FileTarget, Interface, LinkTarget, OptionAsAlt, RightBarItem,
        UpdateChannel, preferences::Preference,
    },
    herdr_settings::Edit,
    i18n::{Language, tr, trk},
    power::Profile,
};
use gpui::{prelude::*, *};

impl SettingsWindow {
    pub(in crate::settings_window) fn render_general(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let ready = self.controls_shared_ready();
        let copy = self
            .shared
            .as_ref()
            .is_none_or(|shared| shared.copy_on_select);
        let kitty = self
            .shared
            .as_ref()
            .is_none_or(|shared| shared.kitty_graphics);
        let base = self.shared.as_ref().map_or_else(
            || {
                let default = ClipboardToast::default();
                (default.enabled, default.position)
            },
            |shared| (shared.clipboard.enabled, shared.clipboard.position),
        );
        let overrides = self.config.clipboard_overrides;
        let position = overrides
            .position()
            .and_then(|p| CLIPBOARD_POSITIONS.iter().position(|(c, _)| *c == p));
        let position_names = CLIPBOARD_POSITIONS.map(|(_, name)| name);
        let base_position = CLIPBOARD_POSITIONS
            .iter()
            .find_map(|(p, name)| (*p == base.1).then_some(*name))
            .unwrap_or_default();
        let merged = self.config.remove_merged_worktrees;
        let beta = self.config.updates.channel == UpdateChannel::Beta;
        let installed = AgentSkill::choice(cx) == Some(Choice::Installed);
        let (skill_id, skill_label, choice) = if installed {
            (
                "general-browser-skill-remove",
                tr("Remove"),
                Choice::Declined,
            )
        } else {
            (
                "general-browser-skill-install",
                tr("Install"),
                Choice::Installed,
            )
        };
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Language"), None))
            .child(
                ui::row(theme, "general-language", "Language / Ngôn ngữ")
                    .description(tr("The language of menus, settings, and dialogs."))
                    .control(ui::segmented(
                        theme,
                        "general-language-control",
                        &Language::ALL.map(|language| (language, language.native_name())),
                        Some(self.config.language),
                        true,
                        on_value(cx, |this, language, _, cx| {
                            this.save_preference(Preference::Language(language), cx)
                        }),
                    )),
            )
            .child(ui::section(theme, trk("Power"), None))
            .child(
                ui::row(theme, "general-power-profile", tr("Power profile"))
                    .description(tr(
                        "Power saver stops animations and polls background probes four times less often; Performance refreshes the window fastest.",
                    ))
                    .control(ui::segmented(
                        theme,
                        "general-power-profile-control",
                        &Profile::ALL.map(|profile| (profile, profile.label())),
                        Some(self.config.power.profile),
                        true,
                        on_value(cx, |this, profile, _, cx| {
                            this.save_preference(Preference::PowerProfile(profile), cx)
                        }),
                    )),
            )
            .child(ui::section(theme, trk("Look"), None))
            .child(
                ui::row(theme, "general-interface", tr("Interface"))
                    .description(tr(
                        "Chat and IDE draw the sidebar and tabs in the interface font with rounded tabs. Chat opens Claude Code on this machine as a chat; IDE keeps its terminal until you press Chat over it. Other agents keep their terminal.",
                    ))
                    .control(ui::segmented(
                        theme,
                        "general-interface-control",
                        &[
                            (Interface::Terminal, tr("Terminal")),
                            (Interface::App, tr("Chat")),
                            (Interface::Ide, tr("IDE")),
                        ],
                        Some(self.config.interface),
                        true,
                        on_value(cx, |this, view, _, cx| {
                            this.save_preference(Preference::Interface(view), cx)
                        }),
                    )),
            )
            .child(ui::section(theme, trk("Code"), None))
            .children(self.code_rows(cx))
            .child(self.terminal_side_row(cx))
            .child(ui::section(theme, trk("Links & files"), None))
            .child(
                ui::row(theme, "general-open-links", tr("Open web links in"))
                    .description(tr(
                        "Where a Cmd-click (Ctrl-click elsewhere) on a link opens it. Alt opens it in the other.",
                    ))
                    .when(cfg!(target_os = "linux"), |row| {
                        row.disabled(tr("Browser tabs are not available on Linux."))
                    })
                    .control(ui::segmented(
                        theme,
                        "general-open-links-control",
                        &[
                            (LinkTarget::System, tr("Default browser")),
                            (LinkTarget::BrowserTab, tr("Browser tab")),
                        ],
                        Some(self.config.open_links_in),
                        !cfg!(target_os = "linux"),
                        on_value(cx, |this, target, _, cx| {
                            this.save_preference(Preference::OpenLinksIn(target), cx)
                        }),
                    )),
            )
            .child(
                ui::row(theme, "general-open-files", tr("Open file paths in"))
                    .description(tr(
                        "Where a Cmd-click (Ctrl-click elsewhere) on a printed path opens it. Folders, images, and PDFs always use the system.",
                    ))
                    .control(ui::segmented(
                        theme,
                        "general-open-files-control",
                        &[
                            (FileTarget::Editor, tr("Terminal editor")),
                            (FileTarget::System, tr("System application")),
                        ],
                        Some(self.config.open_files_in),
                        true,
                        on_value(cx, |this, target, _, cx| {
                            this.save_preference(Preference::OpenFilesIn(target), cx)
                        }),
                    )),
            )
            .child(self.editor_command_row(cx))
            .children(self.option_as_alt_row(cx))
            .child(ui::section(theme, trk("Interface"), None))
            .child(
                ui::row(theme, "general-hide-menu-bar", tr("Hide the menu bar"))
                    .description(tr(
                        "Hides File, Edit and View on Linux; Zen mode hides the top of the window either way.",
                    ))
                    .control(self.preference_toggle(
                        "general-hide-menu-bar-toggle",
                        self.config.hide_menu_bar,
                        Preference::HideMenuBar(!self.config.hide_menu_bar),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "general-double-shift", tr("Double Shift opens the palette"))
                    .description(tr("Two short Shift taps open the command palette."))
                    .control(self.preference_toggle(
                        "general-double-shift-toggle",
                        self.config.palette.double_shift,
                        Preference::PaletteDoubleShift(!self.config.palette.double_shift),
                        cx,
                    )),
            )
            .child(self.text_row(
                TextKey::ProjectRoots,
                "general-project-roots",
                tr("Project folders"),
                tr("Folders whose subfolders the palette offers to open, comma separated."),
                tr("At most 16 folders, without control characters."),
                cx,
            ))
            .child(
                ui::row(theme, "general-ports", tr("Show listening ports"))
                    .description(tr("Port chips on workspaces with a dev server."))
                    .control(self.preference_toggle(
                        "general-ports-toggle",
                        self.config.show_listening_ports,
                        Preference::ShowListeningPorts(!self.config.show_listening_ports),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "general-checkpoints", tr("Checkpoint agent turns"))
                    .description(tr("Snapshot the worktree after each agent turn."))
                    .control(self.preference_toggle(
                        "general-checkpoints-toggle",
                        self.config.agent_checkpoints,
                        Preference::AgentCheckpoints(!self.config.agent_checkpoints),
                        cx,
                    )),
            )
            .child(self.checkpoint_limit_row(cx))
            .child(
                ui::row(theme, "general-right-bar", tr("Quick access bar"))
                    .description(tr(
                        "A strip on the right edge with the command palette, Notes, Orchestrator, Companies and Settings.",
                    ))
                    .control(self.preference_toggle(
                        "general-right-bar-toggle",
                        self.config.right_bar.show,
                        Preference::RightBarShow(!self.config.right_bar.show),
                        cx,
                    )),
            )
            .children(self.right_bar_rows(cx))
            .child(
                ui::row(theme, "general-smooth-scroll", tr("Smooth scrolling"))
                    .description(tr(
                        "Scroll terminal history between rows; off steps whole rows.",
                    ))
                    .control(self.preference_toggle(
                        "general-smooth-scroll-toggle",
                        self.config.smooth_scroll,
                        Preference::SmoothScroll(!self.config.smooth_scroll),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "general-ctrl-scroll-zoom", tr("Ctrl + scroll to zoom"))
                    .description(tr(
                        "Hold Ctrl and turn the wheel to make terminal and editor text larger or smaller.",
                    ))
                    .control(self.preference_toggle(
                        "general-ctrl-scroll-zoom-toggle",
                        self.config.input.ctrl_scroll_zoom,
                        Preference::CtrlScrollZoom(!self.config.input.ctrl_scroll_zoom),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "general-zoom-per-tab", tr("Font size per tab"))
                    .description(tr(
                        "Each terminal tab keeps the size it was zoomed to; switching tabs puts it back.",
                    ))
                    .control(self.preference_toggle(
                        "general-zoom-per-tab-toggle",
                        self.config.input.zoom_per_tab,
                        Preference::ZoomPerTab(!self.config.input.zoom_per_tab),
                        cx,
                    )),
            )
            .child(
                self.gate_shared(
                    ui::row(theme, "general-kitty-graphics", tr("Show images in terminal"))
                        .tag(ui::Source::Shared)
                        .description(tr(
                            "Pane images through the Kitty graphics protocol. Applies after Herdr restarts or reattaches.",
                        )),
                )
                .control(
                    ui::toggle(theme, "general-kitty-graphics-toggle", kitty, ready).when(
                        ready,
                        |toggle| {
                            toggle.on_click(cx.listener(move |this, _, _, cx| {
                                this.save_shared(Edit::KittyGraphics(!kitty), cx)
                            }))
                        },
                    ),
                ),
            )
            .child(ui::section(theme, trk("Features"), None))
            .children(self.feature_rows(cx))
            .child(ui::section(theme, trk("Clipboard"), None))
            .child(
                self.gate_shared(
                    ui::row(theme, "general-copy-on-select", tr("Copy on select"))
                        .tag(ui::Source::Shared)
                        .description(tr(
                            "Off: \u{2318}C / Ctrl-C copies the highlighted selection.",
                        )),
                )
                .control(
                    ui::toggle(theme, "general-copy-on-select-toggle", copy, ready).when(
                        ready,
                        |toggle| {
                            toggle.on_click(cx.listener(move |this, _, _, cx| {
                                this.save_shared(Edit::CopyOnSelect(!copy), cx)
                            }))
                        },
                    ),
                ),
            )
            .child(
                ui::row(
                    theme,
                    "general-keep-selection",
                    tr("Keep selection after copy"),
                )
                .description(tr(
                    "The copied text stays highlighted until the next click or keystroke.",
                ))
                .control(self.preference_toggle(
                    "general-keep-selection-toggle",
                    self.config.keep_selection_after_copy,
                    Preference::KeepSelectionAfterCopy(!self.config.keep_selection_after_copy),
                    cx,
                )),
            )
            .child(
                ui::row(theme, "general-copied-toast", tr("Copied notification"))
                    .tag(ui::Source::Local)
                    .control(self.override_dropdown(
                        DropdownField::ClipboardEnabled,
                        on_off(base.0),
                        &[trk("On"), trk("Off")],
                        overrides.enabled().map(|on| usize::from(!on)),
                        cx,
                    )),
            )
            .child(
                ui::row(
                    theme,
                    "general-clipboard-position",
                    tr("Notification position"),
                )
                .tag(ui::Source::Local)
                .control(self.override_dropdown(
                    DropdownField::ClipboardPosition,
                    base_position,
                    &position_names,
                    position,
                    cx,
                )),
            )
            .child(ui::section(theme, trk("Worktrees"), None))
            .child(
                ui::row(
                    theme,
                    "general-merged-worktrees",
                    tr("Remove worktrees of merged PRs"),
                )
                .description(tr(
                    "Deletes a clean linked worktree and closes its workspace once its PR is \
                     merged. The focused workspace asks first.",
                ))
                .control(self.preference_toggle(
                    "general-merged-worktrees-toggle",
                    merged,
                    Preference::RemoveMergedWorktrees(!merged),
                    cx,
                )),
            )
            .child(ui::section(theme, trk("Browser skill"), None))
            .child(
                ui::row(
                    theme,
                    "general-browser-skill",
                    tr("Teach local agents to use browser tabs"),
                )
                .description(if installed {
                    tr("Installed in ~/.claude and ~/.agents, kept up to date.")
                } else {
                    tr("Not installed.")
                })
                .control(
                    ui::button(theme, skill_id, skill_label, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.save_skill(choice, cx))),
                ),
            )
            .child(ui::section(theme, trk("Quality gates"), None))
            .children(self.gate_rows(cx))
            .child(ui::section(theme, trk("Updates"), None))
            .child(
                ui::row(theme, "general-update-beta", tr("Install beta releases"))
                    .description(tr(
                        "Betas ship before they are promoted to stable. Turning this off never \
                         downgrades; Homebrew installations always follow stable.",
                    ))
                    .control(self.preference_toggle(
                        "general-update-beta-toggle",
                        beta,
                        Preference::UpdateChannel(if beta {
                            UpdateChannel::Stable
                        } else {
                            UpdateChannel::Beta
                        }),
                        cx,
                    )),
            )
            .children(self.auto_update_rows(cx))
    }

    /// What each launch updates on its own: this app, Herdr and the
    /// extensions, each a `[updates]` switch.
    fn auto_update_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        let updates = self.config.updates;
        let ready = !self.busy();
        let row = |id: &'static str,
                   key: &'static str,
                   title: &'static str,
                   description: &'static str,
                   on: bool,
                   cx: &mut Context<Self>| {
            ui::row(&self.theme, id, title)
                .description(description)
                .control(
                    ui::toggle(&self.theme, format!("{id}-toggle"), on, ready).when(
                        ready,
                        |toggle| {
                            toggle.on_click(cx.listener(move |this, _, _, cx| {
                                this.save_native(
                                    move || crate::config::Config::set_key(key, (!on).into()),
                                    cx,
                                );
                            }))
                        },
                    ),
                )
        };
        vec![
            row(
                "general-update-auto",
                "updates.auto",
                tr("Update the app when it opens"),
                tr(
                    "A newer release found at launch is downloaded, installed and restarted into. Later checks only download it.",
                ),
                updates.auto,
                cx,
            ),
            row(
                "general-update-herdr",
                "updates.herdr",
                tr("Update Herdr when the app opens"),
                tr(
                    "Runs herdr update at launch when Herdr reports a newer release. Terminals keep running in the daemon.",
                ),
                updates.herdr,
                cx,
            ),
            row(
                "general-update-extensions",
                "updates.extensions",
                tr("Update extensions when the app opens"),
                tr("Updates the installed Herdr and Claude Code plugins at launch."),
                updates.extensions,
                cx,
            ),
        ]
    }

    /// One row per `[features]` flag, generated from [`Feature::ALL`] so a
    /// flag added to the table shows up here on its own.
    fn feature_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        let features = self.config.features;
        Feature::ALL
            .iter()
            .map(|&feature| {
                let id = feature.setting_id();
                let on = features.enabled(feature);
                ui::row(&self.theme, id, tr(feature.label()))
                    .description(tr(feature.description()))
                    .control(self.preference_toggle(
                        format!("{id}-toggle"),
                        on,
                        Preference::Feature(feature, !on),
                        cx,
                    ))
            })
            .collect()
    }

    /// One row per `[code]` switch.
    fn code_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        let code = self.config.code;
        crate::config::CodeSwitch::ALL
            .iter()
            .map(|&switch| {
                let id = format!("general-code-{}", switch.key());
                let on = switch.of(&code);
                ui::row(&self.theme, id.clone(), tr(switch.label()))
                    .description(tr(switch.description()))
                    .control(self.preference_toggle(
                        format!("{id}-toggle"),
                        on,
                        Preference::Code(switch, !on),
                        cx,
                    ))
            })
            .collect()
    }

    /// Where IDE mode puts the terminal against the code.
    fn terminal_side_row(&self, cx: &mut Context<Self>) -> ui::Row {
        use crate::config::TerminalSide;
        let options: Vec<(TerminalSide, &'static str)> = TerminalSide::ALL
            .iter()
            .map(|side| (*side, tr(side.label())))
            .collect();
        ui::row(&self.theme, "general-code-terminal", tr("IDE terminal"))
            .description(tr(
                "Where IDE mode shows the terminal: below, beside or above the code.",
            ))
            .control(ui::segmented(
                &self.theme,
                "general-code-terminal-control",
                &options,
                Some(self.config.code.terminal),
                true,
                on_value(cx, |this, side, _, cx| {
                    this.save_preference(Preference::CodeTerminal(side), cx)
                }),
            ))
    }

    /// One row per quick access bar icon while the bar is shown, generated
    /// from [`RightBarItem::ALL`] so an icon added to the strip shows up here.
    fn right_bar_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        let bar = self.config.right_bar;
        // Icons on a hidden bar change nothing, so their rows wait for it.
        if !bar.show {
            return Vec::new();
        }
        RightBarItem::ALL
            .iter()
            .map(|&item| {
                let id = item.setting_id();
                let on = bar.shows(item);
                ui::row(&self.theme, id, tr(item.label()))
                    .description(tr(item.description()))
                    .control(self.preference_toggle(
                        format!("{id}-toggle"),
                        on,
                        Preference::RightBarItem(item, !on),
                        cx,
                    ))
            })
            .collect()
    }

    pub(in crate::settings_window) fn save_skill(
        &mut self,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        self.save_skill_with(
            choice,
            move || {
                let home = crate::config::home()?;
                match choice {
                    Choice::Installed => {
                        let text =
                            crate::agent_skill::text(std::env::current_exe().ok().as_deref());
                        crate::agent_skill::install(&home, &text)?;
                    }
                    Choice::Declined => {
                        crate::agent_skill::remove(&home)?;
                    }
                }
                Ok(())
            },
            self.loader(cx),
            cx,
        );
    }

    pub(in crate::settings_window) fn save_skill_with(
        &mut self,
        choice: Choice,
        operation: impl FnOnce() -> crate::Result<()> + Send + 'static,
        load: impl FnOnce() -> crate::Result<super::super::Loaded> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.save_with_completion(
            operation,
            load,
            false,
            move |_, saved, cx| {
                if saved {
                    AgentSkill::choose(choice, cx);
                }
            },
            cx,
        );
    }

    /// macOS only: elsewhere Alt always reaches the pane.
    fn option_as_alt_row(&self, cx: &mut Context<Self>) -> Option<ui::Row> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        Some(
            ui::row(&self.theme, "general-option-as-alt", tr("Option as Alt"))
                .description(tr(
                    "Which Option key sends Alt to the pane; the other types accents. Auto uses the left one on U.S. and ABC layouts.",
                ))
                .control(ui::segmented(
                    &self.theme,
                    "general-option-as-alt-control",
                    &[
                        (OptionAsAlt::Auto, tr("Auto")),
                        (OptionAsAlt::Left, tr("Left")),
                        (OptionAsAlt::Right, tr("Right")),
                        (OptionAsAlt::Always, tr("Both")),
                        (OptionAsAlt::Never, tr("Neither")),
                    ],
                    Some(self.config.option_as_alt),
                    true,
                    on_value(cx, |this, choice, _, cx| {
                        this.save_preference(Preference::OptionAsAlt(choice), cx)
                    }),
                )),
        )
    }
}
