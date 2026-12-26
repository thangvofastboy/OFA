//! The small buttons at the far end of a tab strip.

use crate::i18n::tr;
use crate::{HerdrWindow, TAB_HEIGHT, browser::Slot, controls::Command};
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// Adds a group's end buttons to its `strip`: splitting it and its menu,
    /// and on the rightmost group the one that assigns a task.
    pub(super) fn strip_end_buttons(&self, strip: Div, slot: Slot, cx: &mut Context<Self>) -> Div {
        strip
            // At the row's far corner only, so split groups do not repeat it.
            .when(slot.index == self.rightmost_group(), |strip| {
                strip.child(
                    self.strip_button(
                        slot,
                        "assign-task",
                        "icons/play.svg",
                        cx,
                        |this, _, window, cx| this.command(Command::AssignTask, window, cx),
                    )
                    .tooltip(self.hint(tr("Assign Task"))),
                )
            })
            .child(self.strip_button(
                slot,
                "split-editor",
                "icons/split.svg",
                cx,
                move |this, _, window, cx| this.split_group(slot.id, window, cx),
            ))
            .child(self.strip_button(
                slot,
                "tab-actions",
                "icons/more.svg",
                cx,
                move |this, event, window, cx| {
                    this.open_group_menu(slot.id, event.position(), window, cx);
                },
            ))
    }

    fn strip_button(
        &self,
        slot: Slot,
        id: &'static str,
        icon: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(SharedString::from(slot.selector(id)))
            .debug_selector(move || slot.selector(id))
            .w(px(30.))
            .min_h(px(TAB_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(self.theme.active)))
            .child(
                svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(rgb(crate::icons::tint_for(icon, self.theme.muted))),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, event, window, cx| {
                cx.stop_propagation();
                action(this, event, window, cx);
            }))
    }
}
