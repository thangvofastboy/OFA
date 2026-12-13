//! Provider logos from CodexBar (MIT), monochrome so they tint like the
//! other embedded icons. See `assets/icons/providers/README.md`.

pub(crate) static PROVIDER_ICONS: &[(&str, &[u8])] = &[
    (
        "icons/providers/anthropic.svg",
        include_bytes!("../../../../assets/icons/providers/anthropic.svg"),
    ),
    (
        "icons/providers/cursor.svg",
        include_bytes!("../../../../assets/icons/providers/cursor.svg"),
    ),
    (
        "icons/providers/gemini.svg",
        include_bytes!("../../../../assets/icons/providers/gemini.svg"),
    ),
    (
        "icons/providers/copilot.svg",
        include_bytes!("../../../../assets/icons/providers/copilot.svg"),
    ),
    (
        "icons/providers/zai.svg",
        include_bytes!("../../../../assets/icons/providers/zai.svg"),
    ),
    (
        "icons/providers/kimi.svg",
        include_bytes!("../../../../assets/icons/providers/kimi.svg"),
    ),
    (
        "icons/providers/openrouter.svg",
        include_bytes!("../../../../assets/icons/providers/openrouter.svg"),
    ),
    (
        "icons/providers/deepseek.svg",
        include_bytes!("../../../../assets/icons/providers/deepseek.svg"),
    ),
    (
        "icons/providers/grok.svg",
        include_bytes!("../../../../assets/icons/providers/grok.svg"),
    ),
    (
        "icons/providers/minimax.svg",
        include_bytes!("../../../../assets/icons/providers/minimax.svg"),
    ),
    (
        "icons/providers/moonshot.svg",
        include_bytes!("../../../../assets/icons/providers/moonshot.svg"),
    ),
    (
        "icons/providers/siliconflow.svg",
        include_bytes!("../../../../assets/icons/providers/siliconflow.svg"),
    ),
];

/// The logo for a provider id, when one ships.
pub(crate) fn for_id(id: &str) -> Option<&'static str> {
    PROVIDER_ICONS.iter().map(|(path, _)| *path).find(|path| {
        path.strip_prefix("icons/providers/")
            .and_then(|file| file.strip_suffix(".svg"))
            == Some(id)
    })
}
