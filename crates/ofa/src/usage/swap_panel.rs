//! The claude-swap profiles in the Claude usage panel: each profile's two main
//! windows on one line, and a click opens that profile's usage in full. The
//! numbers are claude-swap's own cache, so nothing here asks Claude's API.
use super::{render::ago, ui::Ui};
use crate::{
    claude_swap::{self, Profile},
    i18n::{tr, trf},
    window::{Flash, HerdrWindow},
};
use gpui::{prelude::*, *};
use std::time::SystemTime;

/// claude-swap writes its labels in Vietnamese; these are its two main windows.
const LABEL_5H: &str = "5 giờ";
const LABEL_7D: &str = "7 ngày";

const SHORT_5H: &str = "5H";
const SHORT_7D: &str = "7D";

/// A window label shortened to `5H` or `7D`, keeping any model name after it.
pub(super) fn label(raw: &str) -> String {
    if raw == LABEL_5H {
        return SHORT_5H.to_owned();
    }
    match raw.strip_prefix(LABEL_7D) {
        Some(rest) => format!("{SHORT_7D}{rest}"),
        None => raw.to_owned(),
    }
}

fn left(used: f64) -> u32 {
    100 - (used.round() as u32).min(100)
}

impl HerdrWindow {
    /// Reads claude-swap's profiles and the one in use off the UI thread, and
    /// shows them when done.
    pub(crate) fn load_swap_profiles(&mut self, cx: &mut Context<Self>) {
        let Ok(home) = crate::config::home() else {
            return;
        };
        let read = cx.background_executor().spawn(async move {
            let current = claude_swap::current(&home);
            (claude_swap::profiles(&home), current)
        });
        cx.spawn(async move |this, cx| {
            let (profiles, current) = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.menu.swap_profiles == profiles && this.menu.swap_current == current {
                    return;
                }
                this.menu.swap_current = current;
                let selected = this.menu.swap_selected.take();
                this.menu.swap_selected =
                    selected.filter(|name| profiles.iter().any(|profile| &profile.name == name));
                this.menu.swap_profiles = profiles;
                cx.notify();
            });
        })
        .detach();
    }

    /// Switches Claude Code to `profile`, as `/profile <name>` does, and says
    /// how it went. This changes the account every Claude Code here uses next.
    pub(crate) fn switch_swap_profile(&mut self, profile: String, cx: &mut Context<Self>) {
        let Ok(home) = crate::config::home() else {
            return;
        };
        let swap_js = claude_swap::find_swap_js(
            &home,
            std::env::var_os("CLAUDE_SWAP_JS")
                .as_deref()
                .map(std::path::Path::new),
        );
        let work = cx.background_executor().spawn({
            let profile = profile.clone();
            async move { claude_swap::switch(&home, &profile, swap_js.as_deref()) }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let flash = match result {
                    Ok(()) => Flash::success(trf("Switched Claude Code to {}.", &[&profile])),
                    Err(error) => Flash::warning(error.to_string()),
                };
                this.show_flash(flash, cx);
                this.load_swap_profiles(cx);
            });
        })
        .detach();
    }

    /// The profiles section, or nothing when claude-swap has none.
    pub(super) fn render_swap_profiles(
        &self,
        ui: &Ui,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let profiles = &self.menu.swap_profiles;
        if profiles.is_empty() {
            return None;
        }
        let theme = &self.theme;
        let selected = self.menu.swap_selected.as_deref();
        let current_name = self.menu.swap_current.as_deref();
        let enabled_count = profiles.iter().filter(|p| !p.disabled).count();
        let best_name = claude_swap::least_used(profiles, &[])
            .map(|p| p.name.clone())
            .filter(|name| Some(name.as_str()) != current_name);
        let ordered = claude_swap::sort_for_display(profiles, current_name);

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        ui.heading(tr("Profiles (claude-swap)"))
                            .text_color(rgb(theme.ink(theme.primary()))),
                    )
                    .child(
                        div()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(crate::config::corners::control()))
                            .bg(rgb(theme.active))
                            .text_size(ui.small())
                            .text_color(ui.muted())
                            .child(format!("{enabled_count}/{}", profiles.len())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .children(best_name.clone().map(|best| {
                        let target = best.clone();
                        div()
                            .id("swap-auto-best")
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(crate::config::corners::control()))
                            .border_1()
                            .border_color(rgb(theme.ink(theme.palette[2])))
                            .text_size(ui.small())
                            .text_color(rgb(theme.ink(theme.palette[2])))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.active)))
                            .child(tr("Best quota"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.switch_swap_profile(target.clone(), cx);
                            }))
                    }))
                    .child(
                        div()
                            .id("swap-refresh")
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(crate::config::corners::control()))
                            .text_size(ui.small())
                            .text_color(ui.muted())
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.active)))
                            .child(tr("Refresh"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.load_swap_profiles(cx);
                            })),
                    ),
            );

        Some(
            ui.block()
                .debug_selector(|| "swap-profiles".into())
                .child(header)
                .children(ordered.into_iter().map(|profile| {
                    let name = profile.name.clone();
                    let chosen = selected == Some(profile.name.as_str());
                    let current = current_name == Some(profile.name.as_str());
                    let is_best = best_name.as_deref() == Some(profile.name.as_str());
                    let switch = (!current && !profile.disabled).then(|| {
                        let target = name.clone();
                        div()
                            .id(SharedString::from(format!("swap-switch-{name}")))
                            .debug_selector({
                                let name = name.clone();
                                move || format!("swap-switch-{name}")
                            })
                            .flex_none()
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(crate::config::corners::control()))
                            .border_1()
                            .border_color(if is_best {
                                rgb(theme.ink(theme.palette[2]))
                            } else {
                                rgb(theme.active)
                            })
                            .bg(rgb(theme.surface))
                            .text_size(ui.small())
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme.active)))
                            .child(tr("Use"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.switch_swap_profile(target.clone(), cx);
                            }))
                    });
                    div()
                        .id(SharedString::from(format!("swap-profile-{name}")))
                        .debug_selector({
                            let name = name.clone();
                            move || format!("swap-profile-{name}")
                        })
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(crate::config::corners::control()))
                        .border_1()
                        .border_color(if current {
                            rgb(theme.ink(theme.palette[2]))
                        } else {
                            rgb(theme.active)
                        })
                        .cursor_pointer()
                        .when(chosen, |row| row.bg(rgb(theme.active)))
                        .when(!chosen, |row| row.hover(|s| s.bg(rgb(theme.active))))
                        .child(self.swap_summary(profile, chosen, current, is_best, switch, ui))
                        .when(chosen, |row| row.child(self.swap_detail(profile, ui)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.menu.swap_selected = (this.menu.swap_selected.as_deref()
                                != Some(name.as_str()))
                            .then(|| name.clone());
                            cx.notify();
                        }))
                }))
                .into_any_element(),
        )
    }

    /// The profile's status dot, name, optional email, compact 5H/7D meters and Use button.
    fn swap_summary(
        &self,
        profile: &Profile,
        chosen: bool,
        current: bool,
        is_best: bool,
        switch: Option<Stateful<Div>>,
        ui: &Ui,
    ) -> Div {
        let theme = &self.theme;
        let dot_color = if profile.disabled {
            ui.muted()
        } else if current {
            rgb(theme.ink(theme.palette[2]))
        } else if let Some(used) = profile.five_hour.or(profile.seven_day) {
            ui.severity_color(used as f32)
        } else {
            ui.muted()
        };
        let mini_meter = |tag: &'static str, used: Option<f64>| {
            used.filter(|_| !profile.disabled).map(|used| {
                let left_pct = left(used);
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(ui.small())
                            .text_color(ui.muted())
                            .child(tag),
                    )
                    .child(
                        div()
                            .w(px(34.))
                            .child(ui.bar(100. - used as f32, used as f32, None)),
                    )
                    .child(
                        div()
                            .w(px(30.))
                            .flex()
                            .justify_end()
                            .text_size(ui.small())
                            .text_color(ui.severity_color(used as f32))
                            .child(format!("{left_pct}%")),
                    )
            })
        };
        let empty = profile.five_hour.is_none() && profile.seven_day.is_none();
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().size(px(7.)).rounded_full().flex_none().bg(dot_color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(chosen || current, |name| {
                                        name.font_weight(FontWeight::SEMIBOLD)
                                    })
                                    .when(current, |name| {
                                        name.text_color(rgb(theme.ink(theme.primary())))
                                    })
                                    .when(profile.disabled, |name| name.text_color(ui.muted()))
                                    .child(profile.name.clone()),
                            )
                            .when(current, |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .px(px(5.))
                                        .rounded(px(4.))
                                        .bg(rgb(theme.active))
                                        .text_size(ui.small())
                                        .text_color(rgb(theme.ink(theme.palette[2])))
                                        .child(tr("in use")),
                                )
                            })
                            .when(!current && is_best, |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .px(px(5.))
                                        .rounded(px(4.))
                                        .bg(rgb(theme.active))
                                        .text_size(ui.small())
                                        .text_color(rgb(theme.ink(theme.palette[2])))
                                        .child(tr("best")),
                                )
                            }),
                    )
                    .children(profile.email.clone().map(|email| {
                        div()
                            .truncate()
                            .text_size(ui.small())
                            .text_color(ui.muted())
                            .child(email)
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(profile.disabled, |row| {
                        row.child(
                            div()
                                .text_size(ui.small())
                                .text_color(ui.muted())
                                .child(tr("disabled")),
                        )
                    })
                    .when(!profile.disabled && empty, |row| {
                        row.child(
                            div()
                                .text_size(ui.small())
                                .text_color(ui.muted())
                                .child(tr("no usage")),
                        )
                    })
                    .when(!profile.disabled && !empty, |row| {
                        row.children(mini_meter(SHORT_5H, profile.five_hour))
                            .children(mini_meter(SHORT_7D, profile.seven_day))
                    })
                    .children(switch),
            )
    }

    /// Every window the cache has for the profile, with when it was read.
    fn swap_detail(&self, profile: &Profile, ui: &Ui) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(profile.limits.iter().map(|(raw, used)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(ui.small())
                    .child(
                        div()
                            .w(px(96.))
                            .flex_none()
                            .truncate()
                            .text_color(rgb(self.theme.ink(self.theme.primary())))
                            .child(label(raw)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(ui.bar(100. - *used as f32, *used as f32, None)),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(ui.severity_color(*used as f32))
                            .child(trf("{}% left", &[&left(*used)])),
                    )
            }))
            .children(profile.updated.map(|at| {
                let elapsed = SystemTime::now().duration_since(at).unwrap_or_default();
                div()
                    .text_size(ui.small())
                    .text_color(ui.muted())
                    .child(trf("Updated {} ago", &[&ago(elapsed)]))
            }))
            .children(profile.note.clone().map(|note| {
                div()
                    .text_size(ui.small())
                    .text_color(ui.muted())
                    .child(note)
            }))
    }
}
