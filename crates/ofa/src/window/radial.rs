//! The radial wheel overlay: eight action chips in a ring around the pointer
//! where the "Radial Wheel" command ran. Moving over a chip highlights it, a
//! click runs it, and a click in the middle or outside the ring, a right
//! click, or Escape closes the wheel without running anything.
use super::HerdrWindow;
use crate::{
    controls::Command,
    radial_menu::{DEADZONE, RADIUS, RadialAction, RadialWheel},
};
use gpui::{prelude::*, *};

/// How far from the center a chip's middle sits.
const CHIP_DISTANCE: f32 = 98.;
const CHIP_WIDTH: f32 = 104.;
const CHIP_HEIGHT: f32 = 30.;

/// The open wheel and the sector the pointer is over.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Radial {
    wheel: RadialWheel,
    hovered: Option<usize>,
}

impl HerdrWindow {
    /// Opens the wheel at the pointer, kept far enough from the window's
    /// edges for the whole ring to show.
    pub(crate) fn open_radial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let size = window.viewport_size();
        let keep = |value: Pixels, extent: Pixels| {
            let extent = f32::from(extent);
            f32::from(value).clamp(RADIUS, (extent - RADIUS).max(RADIUS))
        };
        self.radial = Some(Radial {
            wheel: RadialWheel::new(keep(at.x, size.width), keep(at.y, size.height)),
            hovered: None,
        });
        cx.notify();
    }

    pub(crate) fn close_radial(&mut self, cx: &mut Context<Self>) {
        if self.radial.take().is_some() {
            cx.notify();
        }
    }

    fn hover_radial(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(radial) = &mut self.radial else {
            return;
        };
        let hovered = radial
            .wheel
            .sector_at(f32::from(position.x), f32::from(position.y));
        if radial.hovered != hovered {
            radial.hovered = hovered;
            cx.notify();
        }
    }

    /// Closes the wheel, and runs the action under `position` when there is one.
    fn pick_radial(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(radial) = self.radial.take() else {
            return;
        };
        cx.notify();
        let Some(action) = radial
            .wheel
            .action_at(f32::from(position.x), f32::from(position.y))
        else {
            return;
        };
        match action {
            RadialAction::NewTab => self.command(Command::Tab, window, cx),
            RadialAction::SplitRight => self.command(Command::SplitRight, window, cx),
            RadialAction::SplitDown => self.command(Command::SplitDown, window, cx),
            RadialAction::Palette => self.command(Command::Palette, window, cx),
            RadialAction::ZenMode => self.command(Command::ToggleZenMode, window, cx),
            RadialAction::Notes => self.open_notes_tab(window, cx),
            RadialAction::Files => self.open_files_tab(window, cx),
            RadialAction::ReviewChanges => self.open_review(window, cx),
        }
    }

    /// The overlay, or nothing while the wheel is closed.
    pub(super) fn render_radial(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let radial = self.radial?;
        let theme = &self.theme;
        let (cx0, cy0) = (radial.wheel.center_x, radial.wheel.center_y);
        let mut overlay = div()
            .id("radial-overlay")
            .debug_selector(|| "radial-overlay".into())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.hover_radial(event.position, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.pick_radial(event.position, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| this.close_radial(cx)),
            )
            // The ring and the middle mark where the wheel sits.
            .child(
                div()
                    .absolute()
                    .left(px(cx0 - RADIUS))
                    .top(px(cy0 - RADIUS))
                    .size(px(RADIUS * 2.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgba((theme.surface << 8) | 0x99)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(cx0 - DEADZONE))
                    .top(px(cy0 - DEADZONE))
                    .size(px(DEADZONE * 2.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(theme.active)),
            );
        for (sector, action) in RadialAction::ALL.into_iter().enumerate() {
            let angle = sector as f32 * std::f32::consts::TAU / RadialAction::ALL.len() as f32;
            let x = cx0 + CHIP_DISTANCE * angle.sin();
            let y = cy0 - CHIP_DISTANCE * angle.cos();
            let hovered = radial.hovered == Some(sector);
            overlay = overlay.child(
                div()
                    .debug_selector(move || format!("radial-chip-{sector}"))
                    .absolute()
                    .left(px(x - CHIP_WIDTH / 2.))
                    .top(px(y - CHIP_HEIGHT / 2.))
                    .w(px(CHIP_WIDTH))
                    .h(px(CHIP_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if hovered {
                        theme.primary()
                    } else {
                        theme.active
                    }))
                    .bg(rgb(if hovered { theme.active } else { theme.surface }))
                    .text_color(rgb(theme.foreground))
                    .child(action.label()),
            );
        }
        Some(overlay.into_any_element())
    }
}
