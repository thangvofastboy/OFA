//! The fan-out dialog's persona section: with its switch on, each lane may
//! put a bundled persona's role ahead of the shared prompt. The switch is
//! off and no lane has one by default, so every agent gets the prompt
//! exactly as written.

use super::state::{FanOut, Stage};
use crate::i18n::tr;
use crate::{HerdrWindow, icons::AgentIcon, personas, toggles::checkbox};
use gpui::{prelude::*, *};

impl FanOut {
    /// Lane `lane`'s persona id, if one is chosen.
    pub(super) fn persona(&self, lane: usize) -> Option<&'static str> {
        self.personas.get(lane).copied().flatten()
    }

    #[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
    pub(crate) fn persona_for_test(&self, lane: usize) -> Option<&'static str> {
        self.persona(lane)
    }

    /// Offer lanes personas, or stop and forget every choice, so nothing
    /// hidden reaches an agent.
    pub(super) fn toggle_persona_lanes(&mut self) -> bool {
        if !self.composing() {
            return false;
        }
        self.persona_lanes = !self.persona_lanes;
        self.personas.clear();
        self.persona_list = None;
        true
    }

    /// Choose `persona` for lane `lane` while composing; `None` clears it.
    pub(super) fn set_persona(&mut self, lane: usize, persona: Option<&'static str>) -> bool {
        self.persona_list = None;
        if !self.composing()
            || !self.persona_lanes
            || lane >= self.picks.total()
            || persona.is_some_and(|id| personas::find(id).is_none())
        {
            return false;
        }
        self.personas.resize(self.picks.total(), None);
        self.personas[lane] = persona;
        true
    }

    /// Open lane `lane`'s persona list, or close it if it is open.
    pub(super) fn toggle_persona_list(&mut self, lane: usize) -> bool {
        if !self.composing() || !self.persona_lanes || lane >= self.picks.total() {
            return false;
        }
        self.persona_list = (self.persona_list != Some(lane)).then_some(lane);
        true
    }
}

impl HerdrWindow {
    /// The persona switch once the host's agents are known and, while it
    /// is on, each picked lane with its persona chip and the open list.
    pub(super) fn render_fan_out_personas(
        &self,
        fan_out: &FanOut,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !matches!(&fan_out.stage, Stage::Compose(Some(Ok(kinds))) if !kinds.is_empty()) {
            return None;
        }
        let theme = &self.theme;
        let size = self.config.ui.size;
        let switch = div()
            .id("fan-out-personas")
            .debug_selector(|| "fan-out-personas".into())
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                if let Some(fan_out) = &mut this.fan_out
                    && fan_out.toggle_persona_lanes()
                {
                    cx.notify();
                }
            }))
            .child(checkbox(theme, size, fan_out.persona_lanes))
            .child(div().flex_1().min_w_0().child(tr("Give lanes personas")))
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Role ahead of the prompt")),
            );
        let mut section = div().flex().flex_col().gap(px(4.)).child(switch);
        if !fan_out.persona_lanes {
            return Some(section);
        }
        for (lane, kind) in fan_out.picks.kinds().enumerate() {
            let chosen = fan_out.persona(lane).and_then(personas::find);
            let open = fan_out.persona_list == Some(lane);
            let hover = theme.active;
            let chip = div()
                .id(("fan-out-persona", lane))
                .debug_selector(move || format!("fan-out-persona-{lane}"))
                .flex_none()
                .w(px(size * 14.))
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .py(px(2.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(if open { theme.primary() } else { theme.active }))
                .cursor_pointer()
                .hover(move |chip| chip.bg(rgb(hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(fan_out) = &mut this.fan_out
                        && fan_out.toggle_persona_list(lane)
                    {
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(chosen.is_none(), |text| text.text_color(rgb(theme.muted)))
                        .child(chosen.map_or(tr("No persona"), |persona| tr(persona.name))),
                )
                .child(
                    svg()
                        .path("icons/chevron-down.svg")
                        .size(px(10.))
                        .flex_none()
                        .text_color(rgb(crate::icons::tint_for(
                            "icons/chevron-down.svg",
                            theme.muted,
                        ))),
                );
            section = section.child(
                div()
                    .debug_selector(move || format!("fan-out-lane-persona-{lane}"))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .py(px(3.))
                    .rounded(px(crate::config::corners::control()))
                    .bg(rgb(theme.surface))
                    .child(
                        svg()
                            .path(AgentIcon::from_identity(Some(kind.name())).path())
                            .size(px(14.))
                            .flex_none()
                            .text_color(rgb(crate::icons::tint_for(
                                AgentIcon::from_identity(Some(kind.name())).path(),
                                theme.foreground,
                            ))),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(kind.name()))
                    .child(chip),
            );
            if open {
                section = section.child(self.render_persona_list(lane, chosen, cx));
            }
        }
        Some(section)
    }

    fn render_persona_list(
        &self,
        lane: usize,
        chosen: Option<&personas::Persona>,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let size = self.config.ui.size;
        let hover = theme.active;
        let choices = std::iter::once(None).chain(personas::all().iter().map(Some));
        div()
            .ml(px(size * 6.))
            .flex()
            .flex_col()
            .p(px(2.))
            .rounded(px(crate::config::corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .children(choices.enumerate().map(|(index, persona)| {
                let id = persona.map(|persona| persona.id);
                let on = id == chosen.map(|persona| persona.id);
                div()
                    .id(("fan-out-persona-choice", index))
                    .debug_selector(move || format!("fan-out-persona-choice-{index}"))
                    .flex()
                    .flex_col()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(crate::config::corners::small()))
                    .cursor_pointer()
                    .when(on, |row| row.bg(rgb(theme.active)))
                    .hover(move |row| row.bg(rgb(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(fan_out) = &mut this.fan_out
                            && fan_out.set_persona(lane, id)
                        {
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .truncate()
                            .child(persona.map_or(tr("No persona"), |persona| tr(persona.name))),
                    )
                    .children(persona.map(|persona| {
                        div()
                            .truncate()
                            .text_color(rgb(theme.subtext()))
                            .child(tr(persona.description))
                    }))
            }))
    }
}
