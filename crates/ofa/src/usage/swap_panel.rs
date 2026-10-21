//! The claude-swap profiles in the Claude usage panel: each profile's two main
//! windows on one line, and a click opens that profile's usage in full. The
//! numbers are claude-swap's own cache, so nothing here asks Claude's API.
use super::{render::ago, ui::Ui};
use crate::{
    claude_swap::Profile,
    i18n::{tr, trf},
    window::HerdrWindow,
};
use gpui::{prelude::*, *};
use std::time::SystemTime;

/// claude-swap writes its labels in Vietnamese; these are its two main windows.
const LABEL_5H: &str = "5 giờ";
const LABEL_7D: &str = "7 ngày";

/// A window label in the app's language, keeping any model name after it.
pub(super) fn label(raw: &str) -> String {
    if raw == LABEL_5H {
        return tr("Session").to_owned();
    }
    match raw.strip_prefix(LABEL_7D) {
        Some("") => tr("Weekly").to_owned(),
        Some(rest) => format!("{}{rest}", tr("Weekly")),
        None => raw.to_owned(),
    }
}

fn left(used: f64) -> u32 {
    100 - (used.round() as u32).min(100)
}

impl HerdrWindow {
    /// Reads claude-swap's profiles off the UI thread and shows them when done.
    pub(crate) fn load_swap_profiles(&mut self, cx: &mut Context<Self>) {
        let Ok(home) = crate::config::home() else {
            return;
        };
        let read = cx
            .background_executor()
            .spawn(async move { crate::claude_swap::profiles(&home) });
        cx.spawn(async move |this, cx| {
            let profiles = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.menu.swap_profiles == profiles {
                    return;
                }
                let selected = this.menu.swap_selected.take();
                this.menu.swap_selected =
                    selected.filter(|name| profiles.iter().any(|profile| &profile.name == name));
                this.menu.swap_profiles = profiles;
                cx.notify();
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
                .child(ui.heading(tr("Profiles (claude-swap)")))
                .children(profiles.iter().map(|profile| {
                    let name = profile.name.clone();
                    let chosen = selected == Some(profile.name.as_str());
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
                        .rounded(px(crate::config::corners::CONTROL))
                        .cursor_pointer()
                        .when(chosen, |row| row.bg(rgb(theme.active)))
                        .when(!chosen, |row| row.hover(|s| s.bg(rgb(theme.active))))
                        .child(self.swap_summary(profile, chosen, ui))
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

    /// The profile's name and what is left of its session and weekly windows.
    fn swap_summary(&self, profile: &Profile, chosen: bool, ui: &Ui) -> Div {
        let part = |label: &str, used: Option<f64>| {
            used.map(|used| {
                div()
                    .text_color(ui.severity_color(used as f32))
                    .child(format!("{label} {}%", left(used)))
            })
        };
        let numbers: Vec<Div> = [
            part(tr("Session"), profile.five_hour),
            part(tr("Weekly"), profile.seven_day),
        ]
        .into_iter()
        .flatten()
        .collect();
        div()
            .flex()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .truncate()
                    .when(chosen, |name| name.font_weight(FontWeight::SEMIBOLD))
                    .child(profile.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(ui.small())
                    .flex()
                    .gap(px(6.))
                    .text_color(ui.muted())
                    .when(profile.disabled, |row| row.child(tr("disabled")))
                    .when(!profile.disabled && numbers.is_empty(), |row| {
                        row.child(tr("no usage"))
                    })
                    .when(!profile.disabled, |row| row.children(numbers)),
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
                            .text_color(ui.muted())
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
