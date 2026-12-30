//! The drawer as a cached child view, as the Clean up drawer is
//! (`cleanup_drawer/cached.rs`): terminal output that redraws the window
//! reuses the drawer as it was, and the window hands it each notification
//! of its own so it redraws whenever the window would have.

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
        self.window
            .update(cx, |view, cx| view.render_peer_drawer(cx))
            .ok()
            .flatten()
            .unwrap_or_else(|| Empty.into_any_element())
    }
}

impl HerdrWindow {
    pub(crate) fn new_peer_view(cx: &mut Context<Self>) -> Entity<DrawerView> {
        let window = cx.weak_entity();
        cx.new(|_| DrawerView {
            window,
            #[cfg(test)]
            renders: 0,
        })
    }

    /// Every notification of this view reaches the open drawer's view.
    pub(crate) fn invalidate_peer_drawer(cx: &mut Context<Self>) -> Subscription {
        cx.observe_self(|this, cx| {
            if this.peer_drawer.is_some() {
                this.peer_view.update(cx, |_, cx| cx.notify());
            }
        })
    }

    /// The open drawer over the window body, up to the right bar.
    pub(in crate::window) fn cached_peer_drawer(&self) -> Option<ViewElement<AnyView>> {
        self.peer_drawer.as_ref()?;
        Some(
            AnyView::from(self.peer_view.clone()).cached(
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
