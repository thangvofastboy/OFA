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
        Some(
            ui.block()
                .debug_selector(|| "swap-profiles".into())
                .child(
                    ui.heading(tr("Profiles (claude-swap)"))
                        .text_color(rgb(theme.ink(theme.primary()))),
                )
                .children(profiles.iter().map(|profile| {
                    let name = profile.name.clone();
                    let chosen = selected == Some(profile.name.as_str());
                    let current = self.menu.swap_current.as_deref() == Some(profile.name.as_str());
                    let switch = (chosen && !current && !profile.disabled).then(|| {
                        let target = name.clone();
                        div()
                            .id(SharedString::from(format!("swap-switch-{name}")))
                            .debug_selector({
                                let name = name.clone();
                                move || format!("swap-switch-{name}")
                            })
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(crate::config::corners::control()))
                            .border_1()
                            .border_color(rgb(theme.active))
                            .bg(rgb(theme.surface))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme.active)))
                            .child(tr("Switch to this profile"))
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
                        .gap(px(4.))
                        .px(px(6.))
                        .py(px(4.))
                        .rounded(px(crate::config::corners::control()))
                        .cursor_pointer()
                        .when(chosen, |row| row.bg(rgb(theme.active)))
                        .when(!chosen, |row| row.hover(|s| s.bg(rgb(theme.active))))
                        .child(self.swap_summary(profile, chosen, current, ui))
                        .when(chosen, |row| row.child(self.swap_detail(profile, ui)))
                        .children(switch)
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

    /// The profile's name and what is left of its 5H and 7D windows, each in
    /// a fixed column so every row's numbers line up under the one above.
    fn swap_summary(&self, profile: &Profile, chosen: bool, current: bool, ui: &Ui) -> Div {
        let theme = &self.theme;
        let part = |label: &'static str, used: Option<f64>| {
            div()
                .w(px(64.))
                .flex_none()
                .flex()
                .justify_between()
                .children(
                    used.filter(|_| !profile.disabled)
                        .map(|used| {
                            [
                                div().text_color(ui.muted()).child(label),
                                div()
                                    .text_color(ui.severity_color(used as f32))
                                    .child(format!("{}%", left(used))),
                            ]
                        })
                        .into_iter()
                        .flatten(),
                )
        };
        let empty = profile.five_hour.is_none() && profile.seven_day.is_none();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(chosen || current, |name| {
                        name.font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(current, |name| {
                        name.text_color(rgb(theme.ink(theme.primary())))
                    })
                    .child(profile.name.clone()),
            )
            .child(
                div()
                    .w(px(56.))
                    .flex_none()
                    .text_size(ui.small())
                    .text_color(rgb(theme.ink(theme.palette[2])))
                    .when(current, |tag| tag.child(tr("in use"))),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(ui.small())
                    .flex()
                    .gap(px(12.))
                    .text_color(ui.muted())
                    .when(profile.disabled, |row| row.child(tr("disabled")))
                    .when(!profile.disabled && empty, |row| row.child(tr("no usage")))
                    .when(!profile.disabled && !empty, |row| {
                        row.child(part(SHORT_5H, profile.five_hour))
                            .child(part(SHORT_7D, profile.seven_day))
                    }),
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
