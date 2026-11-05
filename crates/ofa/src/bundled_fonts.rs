//! Fonts the app carries, so every machine has its default faces whatever it
//! has installed: JetBrains Mono for terminals, Inter for the interface, and
//! the Nerd Font symbols that prompts and status lines draw. All are under
//! the SIL Open Font License or MIT; the licenses sit beside them in
//! `assets/fonts`. Registered once, before any window resolves a family.
use gpui::App;
use std::borrow::Cow;

const FONTS: &[&[u8]] = &[
    // keep-sorted start
    include_bytes!("../../../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-BoldItalic.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/SymbolsNerdFontMono-Regular.ttf"),
    // keep-sorted end
];

/// Adds the bundled fonts to GPUI's text system. A failure leaves the
/// machine's own fonts, which the default-family substitution still covers.
pub(crate) fn install(cx: &mut App) {
    let fonts = FONTS.iter().map(|data| Cow::Borrowed(*data)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        tracing::warn!(category = "fonts", %error, "could not add the bundled fonts");
    }
}

#[cfg(test)]
mod tests;
