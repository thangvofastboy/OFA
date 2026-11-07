//! The main window's side of `[backdrop]`: its platform appearance, its
//! picture, and the colors its terminals and chrome paint with. The rules
//! are in `crate::backdrop`.
use super::HerdrWindow;
use crate::{
    backdrop::{self, Fill, Picture},
    terminal_painter::Ground,
};
use gpui::{prelude::*, *};

#[cfg(target_os = "macos")]
mod macos;

/// What one window has done about its backdrop so far.
#[derive(Default)]
pub(crate) struct State {
    picture: Picture,
    /// The running decode; replacing it cancels the one before.
    load: Option<Task<()>>,
    /// Set only when it changes: the platform call is not free.
    #[cfg(not(target_os = "macos"))]
    appearance: WindowBackgroundAppearance,
    /// Whether the window was full screen, and how big, when the appearance
    /// was last told to the platform. A compositor keeps the opaque region it
    /// was given, so leaving full screen or coming back from minimized at
    /// another size would leave a black margin until the call is made again.
    #[cfg(not(target_os = "macos"))]
    shape: Option<(bool, Size<Pixels>)>,
    /// The same on macOS, with the color an opaque window fills with; none
    /// before the first frame sets it.
    #[cfg(target_os = "macos")]
    surface: Option<macos::Surface>,
}

impl HerdrWindow {
    pub(crate) fn fill(&self) -> Fill {
        Fill::new(&self.theme, &self.config.backdrop)
    }

    pub(crate) fn ground(&self) -> Ground {
        match self.fill().translucent() {
            true => Ground::Backdrop,
            false => Ground::Opaque,
        }
    }

    /// Brings the platform appearance and the picture in line with the
    /// config. Called while rendering, where the window is at hand; each
    /// changes only when the config does, and the decode runs off this thread.
    pub(super) fn sync_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let config = &self.config.backdrop;
        // An opaque ground hides a picture, so none is decoded for it.
        let path = config.translucent().then(|| config.image_path()).flatten();
        let state = &mut self.backdrop;
        if let Some(path) = state.picture.want(path) {
            let decode = cx.background_executor().spawn({
                let path = path.clone();
                async move { backdrop::decode_toned(&path) }
            });
            state.load = Some(cx.spawn(async move |this, cx| {
                let result = decode.await;
                let _ = this.update(cx, |this, cx| {
                    this.backdrop.picture.finish(path, result);
                    this.backdrop.load = None;
                    cx.notify();
                });
            }));
        }
        for texture in state.picture.take_released() {
            let _ = window.drop_image(texture);
        }
        // Through `ink`, as the theme's accents are, so a pale picture still
        // gives icons that read on a light theme. One tone for the app, as
        // the accents are: every window shows the same configured picture.
        let tone = state.picture.tone();
        // A window still decoding leaves the tone another window found, so
        // opening one does not flash every icon back to the accents.
        if !(config.tint_icons && tone.is_none() && state.picture.covers()) {
            let tone = tone.filter(|_| config.tint_icons);
            crate::icons::set_picture(tone.map(|tone| self.theme.ink(tone)));
        }
        let appearance = backdrop::appearance(config, state.picture.covers());
        #[cfg(target_os = "macos")]
        {
            let surface = macos::Surface {
                appearance,
                ground: self.theme.background,
            };
            if state.surface != Some(surface) {
                macos::apply(window, state.surface, surface);
                state.surface = Some(surface);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let shape = Some((window.is_fullscreen(), window.viewport_size()));
            if appearance != state.appearance || shape != state.shape {
                window.set_background_appearance(appearance);
                state.appearance = appearance;
                state.shape = shape;
            }
        }
    }

    /// Paints what lies behind everything on `root`. An opaque window takes
    /// the theme's background there. A translucent one leaves the root clear,
    /// or shows the picture, and each region paints its own translucent
    /// color instead: a panel over a translucent ground would cover twice and
    /// read as more solid than the opacity chosen. On macOS neither paints
    /// where a page shows from beneath the window's drawing.
    pub(super) fn with_backdrop(&self, root: Div) -> Div {
        #[cfg(target_os = "macos")]
        let pages = self.browser.drawn_pages();
        if !self.fill().translucent() {
            // First, so everything else paints over it.
            #[cfg(target_os = "macos")]
            return root.child(crate::browser::ground_around_pages(
                rgb(self.theme.background).into(),
                pages,
            ));
            #[cfg(not(target_os = "macos"))]
            return root.bg(rgb(self.theme.background));
        }
        let Some(texture) = self.backdrop.picture.texture() else {
            return root;
        };
        // Absolute, so it takes no part in the column's layout, and first, so
        // everything else paints over it.
        #[cfg(target_os = "macos")]
        return root.child(crate::browser::picture_around_pages(texture, pages));
        #[cfg(not(target_os = "macos"))]
        root.child(
            img(texture)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover),
        )
    }

    /// `content` with `color` painted under it, as `.bg(color)` on it would
    /// paint, except on macOS where a page shows from beneath the window's
    /// drawing: every background under a page leaves it unpainted.
    pub(crate) fn with_ground(
        &self,
        content: impl IntoElement + Styled,
        color: impl Into<Hsla>,
    ) -> AnyElement {
        #[cfg(target_os = "macos")]
        return crate::browser::AroundPages::new(content, color.into(), self.browser.drawn_pages())
            .into_any_element();
        #[cfg(not(target_os = "macos"))]
        content.bg(color.into()).into_any_element()
    }
}
