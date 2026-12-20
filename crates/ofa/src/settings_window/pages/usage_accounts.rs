//! Usage accounts: the keys, cookies and ids usage providers read, pasted from
//! the clipboard into the system keyring. Values are never drawn; each row
//! says where the value the provider would read comes from. The config file
//! and the setting's environment variables win over a saved value. Saving
//! and removing block on the keyring, so they run through `save_native`.
use super::super::{SettingsWindow, ui};
use crate::{i18n::tr, usage::saved};
use gpui::{prelude::*, *};

/// Where the value a provider would read comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Config,
    Environment,
    Keyring,
    Missing,
}

impl SettingsWindow {
    pub(in crate::settings_window) fn render_usage_accounts(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut page = div().flex().flex_col().child(
            ui::row(theme, "usage-accounts", tr("System keyring")).description(tr(
                "Copy a value, then paste it into its row. Refresh usage to read it.",
            )),
        );
        for (provider, name, settings) in saved::configurable() {
            page = page.child(ui::section(theme, name, None));
            for setting in settings {
                let source = self.usage_source(provider, setting);
                let label = match source {
                    Source::Config => tr("Set in the config file"),
                    Source::Environment => tr("Set by an environment variable"),
                    Source::Keyring => tr("Saved in the system keyring"),
                    Source::Missing => tr("Not set"),
                };
                let id = format!("usage-acct-{provider}-{}", setting.name);
                let key = setting.name;
                let can_paste = true;
                let can_remove = source == Source::Keyring;
                page = page.child(
                    ui::row(
                        theme,
                        id.clone(),
                        format!("{} \u{b7} {label}", setting.name),
                    )
                    .description(tr(setting.help))
                    .control(
                        ui::button(theme, format!("{id}-paste"), tr("Paste"), can_paste).when(
                            can_paste,
                            |button| {
                                button.on_click(cx.listener(move |this, _, _, cx| {
                                    let Some(text) =
                                        cx.read_from_clipboard().and_then(|item| item.text())
                                    else {
                                        return;
                                    };
                                    this.save_native(
                                        move || Ok(saved::save(provider, key, Some(&text))?),
                                        cx,
                                    );
                                }))
                            },
                        ),
                    )
                    .control(self.remove_controls(
                        format!("{id}-remove"),
                        can_remove,
                        move || Ok(saved::save(provider, key, None)?),
                        cx,
                    )),
                );
            }
        }
        page
    }

    /// A Remove button that only arms on the first click; the Confirm button
    /// beside it then runs `remove`, as the Extensions page asks before it
    /// uninstalls. A removed secret has to be pasted again, so one stray
    /// click must not erase it. `id` names the button and the armed row.
    pub(in crate::settings_window) fn remove_controls(
        &self,
        id: String,
        enabled: bool,
        remove: impl Fn() -> crate::Result<()> + Clone + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let armed = enabled && self.pending_removal.as_ref() == Some(&id);
        let confirm_id = format!("{id}-confirm");
        let mut controls = div().flex().gap(px(6.)).child(
            ui::danger_button(&self.theme, id.clone(), tr("Remove"), enabled).when(
                enabled,
                |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        this.pending_removal = if this.pending_removal.as_ref() == Some(&id) {
                            None
                        } else {
                            Some(id.clone())
                        };
                        cx.notify();
                    }))
                },
            ),
        );
        if armed {
            controls = controls.child(
                ui::button(&self.theme, confirm_id, tr("Confirm remove"), true).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.pending_removal = None;
                        this.save_native(remove.clone(), cx);
                    }),
                ),
            );
        }
        controls
    }

    fn usage_source(&self, provider: &str, setting: &crate::usage::Setting) -> Source {
        let in_config = crate::usage::find_provider(provider)
            .and_then(|provider| self.config.usage.settings(provider))
            .is_some_and(|values| values.get(setting.name).is_some());
        if in_config {
            Source::Config
        } else if setting
            .env
            .iter()
            .any(|name| self.usage_keys.env.contains(name))
        {
            Source::Environment
        } else if self
            .usage_keys
            .saved
            .contains(&(provider.to_owned(), setting.name.to_owned()))
        {
            Source::Keyring
        } else {
            Source::Missing
        }
    }
}
