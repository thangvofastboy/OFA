// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/menu/workspace/creations/row.rs.
// Changes: one text line under the workspace row instead of a progress bar; Retry and Dismiss only on a refusal.
//! The line under a workspace row for each worktree Herdr is creating from
//! it in the background (`crate::menu::Creations`): the branch, the seconds
//! it has taken and what is under way, or Herdr's refusal with Retry and
//! Dismiss.

use super::{label_text, line_height};
use crate::HerdrWindow;
use crate::config::{FontConfig, Theme};
use crate::i18n::{tr, trf};
use crate::menu::{Creation, CreationPhase};
use gpui::{prelude::*, *};

/// The creations under `workspace` on `endpoint`, one line each, starting at
/// `padding.0` and ending `padding.1` before the row's edge. `None` when
/// there are none, so the row keeps its plain layout.
pub(super) fn lines(
    view: &HerdrWindow,
    (endpoint, workspace): (&str, &str),
    padding: (f32, f32),
    font: &FontConfig,
    theme: &Theme,
    cx: &mut Context<HerdrWindow>,
) -> Option<Div> {
    let mut items = view.creations.under(endpoint, workspace).peekable();
    items.peek()?;
    let lines: Vec<_> = items
        .map(|item| line(item, endpoint, padding, font, theme, cx))
        .collect();
    Some(div().flex().flex_col().w_full().children(lines))
}

fn line(
    item: &Creation,
    endpoint: &str,
    padding: (f32, f32),
    font: &FontConfig,
    theme: &Theme,
    cx: &mut Context<HerdrWindow>,
) -> Stateful<Div> {
    let key = item.key();
    let selector = format!("creation-{endpoint}-{key}");
    let row = div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .h(px(line_height(font)))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .w_full()
        .min_w_0()
        .pl(px(padding.0))
        .pr(px(padding.1))
        .text_size(px((font.size * 0.85).round()))
        .text_color(rgb(theme.subtext()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(label_text(item.label())),
        );
    match item.phase() {
        CreationPhase::Creating => row
            .child(
                div()
                    .flex_none()
                    .child(label_text(&trf("{} s", &[&item.elapsed().as_secs()]))),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(label_text(tr("Checking out files"))),
            ),
        CreationPhase::Failed(error) => row
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(crate::menu::danger(theme))
                    .child(label_text(error)),
            )
            .child(
                button(
                    format!("creation-retry-{endpoint}-{key}"),
                    tr("Retry"),
                    theme,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.retry_creation(key, cx);
                })),
            )
            .child(
                button(
                    format!("creation-dismiss-{endpoint}-{key}"),
                    tr("Dismiss"),
                    theme,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.dismiss_creation(key, cx);
                })),
            ),
    }
}

fn button(selector: String, label: &'static str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .flex_none()
        .px_1()
        .rounded(px(crate::config::corners::control()))
        .cursor_pointer()
        .text_color(crate::menu::accent(theme))
        .hover(|style| style.bg(rgb(theme.active)))
        .child(label_text(label))
}
