//! The drawer as a cached child view, as the sidebar is (`sidebar/view.rs`).
//!
//! A scan's or a removal's spinner asks for a frame at the display's rate,
//! and an animation frame notifies the view that drew it. Drawn by the
//! window, that view was `HerdrWindow`: each frame rebuilt every drawer line
//! and, through the window's notification, the cached sidebar. Drawn here,
//! a frame notifies only this view, so the sidebar's cache holds; the root
//! window still renders, as every frame does. Terminal output, which redraws
//! the window without notifying it, reuses the drawer as it was.
//!
//! Everything the drawer shows still comes from `HerdrWindow`, so its state,
//! listeners and focus stay there. The window hands every notification of
//! its own to this view (`invalidate_cleanup_drawer`), so the drawer redraws
//! whenever it did as part of the window.

use super::HerdrWindow;
use gpui::{
    AnyView, AppContext as _, Context, Empty, Entity, IntoElement, Render, StyleRefinement, Styled,
    Subscription, ViewElement, WeakEntity, Window, px,
};

pub(crate) struct DrawerView {
    window: WeakEntity<HerdrWindow>,
    #[cfg(test)]
    pub(super) renders: usize,
}

impl Render for DrawerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.renders += 1;
        }
        // A closed window, or a closed drawer, leaves nothing to draw.
        self.window
            .update(cx, |view, cx| view.render_cleanup_drawer(cx))
            .ok()
            .flatten()
            .unwrap_or_else(|| Empty.into_any_element())
    }
}

impl HerdrWindow {
    /// The window's one drawer view. It outlives each drawer, as the window
    /// did when it drew them, so a rescan that replaces the drawer keeps its
    /// element state: the slide-in and the scroll.
    pub(crate) fn new_cleanup_view(cx: &mut Context<Self>) -> Entity<DrawerView> {
        let window = cx.weak_entity();
        cx.new(|_| DrawerView {
            window,
            #[cfg(test)]
            renders: 0,
        })
    }

    /// Every notification of this view reaches the open drawer's view.
    pub(crate) fn invalidate_cleanup_drawer(cx: &mut Context<Self>) -> Subscription {
        cx.observe_self(|this, cx| {
            if this.shown_cleanup_drawer().is_some() {
                this.cleanup_view.update(cx, |_, cx| cx.notify());
            }
        })
    }

    /// The open drawer over the window body, up to the right bar. The style
    /// is what GPUI lays out while the cache holds, so it places the drawer;
    /// its own root fills it.
    pub(in crate::window) fn cached_cleanup_drawer(&self) -> Option<ViewElement<AnyView>> {
        self.shown_cleanup_drawer()?;
        Some(
            AnyView::from(self.cleanup_view.clone()).cached(
                StyleRefinement::default()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right(px(self.right_bar_width())),
            ),
        )
    }
}
