//! The status bar's autopilot chip: whether the active company's autopilot
//! is off or supervised and how many proposals wait, opening the queue
//! window, with a one-click emergency stop while it proposes. The implicit
//! company has no autopilot, so it shows no chip.
use super::{Autopilot, mode, waiting};
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

impl HerdrWindow {
    pub(crate) fn render_autopilot_chip(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !cx.has_global::<Autopilot>() {
            return None;
        }
        let company = crate::company::active(cx);
        if company.implicit {
            return None;
        }
        let mode = mode(&company, cx);
        let waiting = waiting(cx);
        let theme = &self.theme;
        let hover = theme.active;
        let label = if mode.proposes() {
            if mode.acts() {
                trf("Autopilot auto · {} waiting", &[&waiting])
            } else {
                trf("Autopilot supervised · {} waiting", &[&waiting])
            }
        } else {
            tr("Autopilot off").to_owned()
        };
        let color = if mode.proposes() && waiting > 0 {
            theme.primary()
        } else {
            theme.muted
        };
        let chip = div()
            .id("status-autopilot")
            .debug_selector(|| "status-autopilot".into())
            .flex_shrink_1()
            .min_w(px(40.))
            .px_2()
            .whitespace_nowrap()
            .cursor_pointer()
            .text_color(rgb(color))
            .hover(move |style| style.bg(rgb(hover)))
            .child(div().min_w_0().truncate().child(label))
            .on_click(cx.listener(|this, _, _, cx| {
                super::open_panel(this.theme.clone(), this.config.ui.clone(), cx);
            }));
        let red = theme.ink(0xd96b6b);
        Some(
            div()
                .flex()
                .flex_shrink_1()
                .min_w_0()
                .items_center()
                .child(chip)
                .when(mode.proposes(), |row| {
                    row.child(
                        div()
                            .id("status-autopilot-stop")
                            .debug_selector(|| "status-autopilot-stop".into())
                            .flex_none()
                            .px_1()
                            .cursor_pointer()
                            .text_color(rgb(red))
                            .hover(move |style| style.bg(rgb(hover)))
                            .child(tr("Stop"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                match super::emergency_stop(cx) {
                                    Ok(_) => this.show_flash(
                                        crate::window::Flash::success(tr("Autopilot stopped")),
                                        cx,
                                    ),
                                    Err(error) => this.show_flash(
                                        crate::window::Flash::warning(error.to_string()),
                                        cx,
                                    ),
                                }
                            })),
                    )
                }),
        )
    }
}
