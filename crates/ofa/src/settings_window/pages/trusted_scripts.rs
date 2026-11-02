//! The worktree script files trusted to run, listed on the Configuration
//! page so a grant can be taken back.
use super::super::{SettingsWindow, ui};
use crate::{i18n::tr, worktree_scripts::Trust};
use gpui::{prelude::*, *};
impl SettingsWindow {
    /// The `.herdr/worktree.toml` files trusted to run, and a way to forget
    /// them; a forgotten file asks again before it next runs.
    pub(in crate::settings_window) fn trusted_script_rows(
        &self,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = &self.theme;
        let grants = cx.default_global::<Trust>().grants().to_vec();
        let any = !grants.is_empty();
        let mut rows = vec![
            ui::row(theme, "config-trusted-scripts", tr("Trusted script files"))
                .description(tr(
                    "Worktree scripts you allowed to run. Forgetting one asks again before it next runs.",
                ))
                .control(
                    ui::danger_button(theme, "config-trusted-scripts-forget-all", tr("Forget all"), any)
                        .when(any, |button| {
                            button.on_click(cx.listener(|_, _, _, cx| {
                                cx.default_global::<Trust>()
                                    .revoke(None);
                                cx.notify();
                            }))
                        }),
                )
                .into_any_element(),
        ];
        for (index, grant) in grants.into_iter().rev().enumerate() {
            let digest: String = grant.digest.chars().take(12).collect();
            let title = format!("{} \u{b7} {}", grant.endpoint, grant.repo_key);
            rows.push(
                ui::row(theme, format!("config-trusted-script-{index}"), title)
                    .description(digest)
                    .control(
                        ui::danger_button(
                            theme,
                            format!("config-trusted-script-{index}-forget"),
                            tr("Forget"),
                            true,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.default_global::<Trust>().revoke(Some(&grant));
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
        }
        rows
    }
}
