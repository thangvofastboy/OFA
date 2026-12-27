//! A drawer's bars and marks as plain flex boxes, so their labels lay out
//! like any other text. Each animation is short; the only one that repeats
//! is the pulse on the row that runs now. Each takes the debug selector it
//! is found by, which also names its animation.
use gpui::{prelude::*, *};
use std::{cell::Cell, time::Duration};

/// How long a bar takes to grow in or to move to a new value.
const GROW: Duration = Duration::from_millis(300);
/// One beat of the running row's pulse.
const PULSE: Duration = Duration::from_millis(1200);

/// A small square in `colors`, side by side: one colour for most rows,
/// several for a row that feeds several bars.
pub(in crate::window) fn swatch(name: &'static str, colors: impl IntoIterator<Item = Hsla>) -> Div {
    div()
        .debug_selector(move || name.into())
        .flex()
        .flex_none()
        .size(px(10.))
        .rounded(px(2.))
        .overflow_hidden()
        .children(
            colors
                .into_iter()
                .map(|color| div().flex_1().h_full().bg(color)),
        )
}

/// The shares of `segments`, stacked in one bar that grows in once per
/// `key`. Segments keep a hairline gap, so neighbours never rely on colour
/// alone.
pub(in crate::window) fn stacked(
    name: &'static str,
    key: u64,
    segments: Vec<(Hsla, f32)>,
    track: Hsla,
) -> impl IntoElement {
    let inner = div().flex().h_full().gap(px(1.)).children(
        segments
            .into_iter()
            .filter(|(_, share)| *share > 0.)
            .map(|(color, share)| div().h_full().w(relative(share.clamp(0., 1.))).bg(color)),
    );
    div()
        .debug_selector(move || name.into())
        .w_full()
        .h(px(10.))
        .rounded(px(3.))
        .overflow_hidden()
        .bg(track)
        .child(inner.with_animation(
            ElementId::Name(format!("{name}-{key}").into()),
            Animation::new(GROW).with_easing(ease_out_quint()),
            |inner, delta| inner.w(relative(delta)),
        ))
}

/// One row's share of a whole, growing in once per `key`.
pub(in crate::window) fn share(
    name: &'static str,
    key: u64,
    position: usize,
    color: Hsla,
    share: f32,
    track: Hsla,
) -> impl IntoElement {
    let share = share.clamp(0., 1.);
    div()
        .debug_selector(move || name.into())
        .w_full()
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(track)
        .child(div().h_full().rounded_full().bg(color).with_animation(
            ElementId::Name(format!("{name}-{key}-{position}").into()),
            Animation::new(GROW).with_easing(ease_out_quint()),
            move |fill, delta| fill.w(relative(share * delta)),
        ))
}

/// Where the progress bar was last drawn going, so the next value eases
/// from the value last shown rather than from a guess.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::window) struct Eased {
    from: f32,
    to: f32,
}

impl Eased {
    /// The span to draw for `to`: from the value last shown when `to` is
    /// new, the same span again when it is not. Written while drawing, as
    /// only drawing knows what was shown, and safe there: it is idempotent
    /// per `to`, touched on the UI thread only, and no event exists per
    /// value that could write it instead.
    pub(in crate::window) fn toward(shown: &Cell<Self>, to: f32) -> (f32, f32) {
        let last = shown.get();
        if last.to == to {
            return (last.from, last.to);
        }
        let next = Self { from: last.to, to };
        shown.set(next);
        (next.from, next.to)
    }
}

/// A progress bar selectable as `name`, with its fill as `{name}-fill`,
/// easing from `from` to `to`. The animation is keyed on `to`, so each new
/// value moves the fill once and a repaint at the same value does not.
pub(in crate::window) fn eased(
    name: &'static str,
    from: f32,
    to: f32,
    accent: Hsla,
    track: Hsla,
) -> Div {
    let (from, to) = (from.clamp(0., 1.), to.clamp(0., 1.));
    let fill = div()
        .debug_selector(move || format!("{name}-fill"))
        .h_full()
        .rounded_full()
        .bg(accent)
        .with_animation(
            ElementId::Name(format!("{name}-{}", to.to_bits()).into()),
            Animation::new(GROW).with_easing(ease_out_quint()),
            move |fill, delta| fill.w(relative(from + (to - from) * delta)),
        );
    div()
        .debug_selector(move || name.into())
        .flex_none()
        .w_full()
        .h(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(track)
        .child(fill)
}

/// The dot that beats beside the row being worked on: a drawer's one
/// repeating animation while it works.
pub(in crate::window) fn pulse(name: &'static str, color: Hsla) -> impl IntoElement {
    crate::motion::repeating(
        div()
            .debug_selector(move || name.into())
            .flex_none()
            .size(px(8.))
            .rounded_full()
            .bg(color),
        crate::power::effects(),
        name,
        PULSE,
        0.,
        |dot, delta| dot.opacity(0.65 + 0.35 * (delta * std::f32::consts::TAU).cos()),
    )
}
