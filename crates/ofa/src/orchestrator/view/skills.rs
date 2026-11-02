//! The Skills tab: the bundled agent skills by category, each with a switch,
//! and a switch for a whole category. A change is saved and applied to the
//! agent folders off the UI thread.

use super::{OrchestratorView, look::GREEN};
use crate::{
    config::corners,
    i18n::tr,
    skill_library::{self, Category, ENTRIES, PACKS, Pack, Selection, Share},
};
use gpui::{prelude::*, *};

/// The longest description drawn under a skill, in characters.
const DESCRIPTION_CHARS: usize = 180;

/// What one click turns on or off.
#[derive(Clone, Copy)]
enum Change {
    Category(Category),
    Pack(Pack),
    Skill(&'static str),
}

impl OrchestratorView {
    /// Reads the saved choice off the UI thread.
    pub(super) fn load_skills(&mut self, cx: &mut Context<Self>) {
        let read = cx.background_executor().spawn(async { Selection::load() });
        cx.spawn(async move |this, cx| {
            let selection = read.await;
            let _ = this.update(cx, |this, cx| {
                this.skills = selection;
                cx.notify();
            });
        })
        .detach();
    }

    fn pack_is_on(&self, pack: Pack) -> bool {
        pack.categories
            .iter()
            .all(|category| self.skills.share(*category) == Share::All)
    }

    fn change_skills(&mut self, change: Change, cx: &mut Context<Self>) {
        match change {
            Change::Category(category) => {
                let on = self.skills.share(category) != Share::All;
                self.skills.set_category(category, on);
            }
            Change::Pack(pack) => {
                let on = !self.pack_is_on(pack);
                self.skills.set_pack(pack, on);
            }
            Change::Skill(name) => {
                let on = !self.skills.is_on(name);
                if self.skills.set(name, on).is_err() {
                    return;
                }
            }
        }
        let selection = self.skills.clone();
        let saved = cx.background_executor().spawn(async move {
            selection.save()?;
            skill_library::apply(&crate::config::home()?, &selection)?;
            Ok::<_, crate::Error>(())
        });
        cx.spawn(async move |this, cx| {
            let outcome = saved.await;
            let _ = this.update(cx, |this, cx| {
                this.skills_error = outcome.err().map(|error| error.to_string());
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_skills(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let query = self.query.trim().to_lowercase();
        let searching = !query.is_empty();
        div()
            .id("orchestrator-skills")
            .debug_selector(|| "orchestrator-skills".into())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .px_4()
            .py_3()
            .child(look.muted(tr(
                "Skills are installed for Claude Code when on. Each one adds its description to every agent's context, so turn on only what you use.",
            )))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(look.muted(tr("Packs")))
                    .children(PACKS.iter().enumerate().map(|(index, pack)| {
                        let pack = *pack;
                        look.toggle(
                            ("orchestrator-skill-pack", index),
                            tr(pack.label),
                            self.pack_is_on(pack),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_skills(Change::Pack(pack), cx)
                        }))
                    })),
            )
            .children(self.skills_error.clone().map(|error| {
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(super::look::RED)))
                    .child(error)
            }))
            .children(Category::ALL.into_iter().map(|category| {
                let share = self.skills.share(category);
                let open = searching || self.skills_open == Some(category);
                let shown: Vec<_> = ENTRIES
                    .iter()
                    .filter(|entry| entry.category == category && entry.matches(&query))
                    .collect();
                if searching && shown.is_empty() {
                    return div().hidden();
                }
                let total = ENTRIES.iter().filter(|e| e.category == category).count();
                let on = ENTRIES
                    .iter()
                    .filter(|e| e.category == category && self.skills.is_on(e.name))
                    .count();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id(("orchestrator-skill-heading", category as usize))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if open { "\u{25be}" } else { "\u{25b8}" })
                                    .child(tr(category.label()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.skills_open =
                                            (this.skills_open != Some(category)).then_some(category);
                                        cx.notify();
                                    })),
                            )
                            .child(look.muted(format!("{on}/{total}")))
                            .child(div().flex_1())
                            .child(
                                look.toggle(
                                    ("orchestrator-skill-category", category as usize),
                                    if share == Share::All {
                                        tr("Turn off all")
                                    } else {
                                        tr("Turn on all")
                                    },
                                    share == Share::All,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_skills(Change::Category(category), cx)
                                })),
                            ),
                    )
                    .children(shown.into_iter().filter(|_| open).map(|entry| {
                        let name = entry.name;
                        let on = self.skills.is_on(name);
                        let description: String =
                            entry.description().chars().take(DESCRIPTION_CHARS).collect();
                        div()
                            .flex()
                            .items_start()
                            .gap_3()
                            .p_2()
                            .rounded(px(corners::control()))
                            .bg(rgb(theme.surface))
                            .child(
                                look.toggle(
                                    ("orchestrator-skill", skill_index(name)),
                                    if on { tr("On") } else { tr("Off") },
                                    on,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_skills(Change::Skill(name), cx)
                                })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        look.mono(name.to_owned()).text_color(rgb(if on {
                                            look.hue(GREEN)
                                        } else {
                                            theme.foreground
                                        })),
                                    )
                                    .child(look.muted(description)),
                            )
                    }))
            }))
            .into_any_element()
    }
}

fn skill_index(name: &str) -> usize {
    ENTRIES
        .iter()
        .position(|entry| entry.name == name)
        .unwrap_or(0)
}
