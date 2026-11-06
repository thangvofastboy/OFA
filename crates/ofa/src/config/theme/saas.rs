//! Dark themes in the look of the phone remote: a near-black canvas, slate
//! cards, one accent, and a Liquid Glass feel where the chrome sits a step
//! above the canvas. They use the same colors as the phone's app, so the
//! desktop and the phone match.
use super::Theme;

/// One theme's colors: canvas, card (surface), raised (active), text, muted,
/// accent, and the danger and warning colors of the role palette.
pub(crate) struct Look {
    canvas: u32,
    card: u32,
    raised: u32,
    text: u32,
    muted: u32,
    accent: u32,
    danger: u32,
    warning: u32,
}

/// Every SaaS theme, by the name shown in Settings: the one place each is
/// declared. `Theme::BUILTIN_NAMES` lists the same names, which a test checks.
pub(crate) const LOOKS: &[(&str, Look)] = &[
    (
        "SaaS Midnight",
        Look {
            canvas: 0x0b0f17,
            card: 0x111827,
            raised: 0x1a2232,
            text: 0xe5e7eb,
            muted: 0x8b95a7,
            accent: 0x6366f1,
            danger: 0xef4444,
            warning: 0xf59e0b,
        },
    ),
    (
        "SaaS OFA",
        Look {
            canvas: 0x0d121d,
            card: 0x111827,
            raised: 0x192232,
            text: 0xf4f1e9,
            muted: 0x8e98a8,
            accent: 0x2dd4bf,
            danger: 0xef4444,
            warning: 0xf59e0b,
        },
    ),
    (
        "SaaS AMOLED",
        Look {
            canvas: 0x000000,
            card: 0x0a0a0a,
            raised: 0x161616,
            text: 0xededed,
            muted: 0x8a8a8a,
            accent: 0x60a5fa,
            danger: 0xef4444,
            warning: 0xf59e0b,
        },
    ),
    (
        "SaaS Nord",
        Look {
            canvas: 0x242933,
            card: 0x2e3440,
            raised: 0x3b4252,
            text: 0xeceff4,
            muted: 0x9aa5b8,
            accent: 0x88c0d0,
            danger: 0xbf616a,
            warning: 0xebcb8b,
        },
    ),
    (
        "SaaS Dracula",
        Look {
            canvas: 0x1e1f29,
            card: 0x282a36,
            raised: 0x343746,
            text: 0xf8f8f2,
            muted: 0x9a9fbf,
            accent: 0xbd93f9,
            danger: 0xff5555,
            warning: 0xffb86c,
        },
    ),
    (
        "SaaS Forest",
        Look {
            canvas: 0x0c1410,
            card: 0x111c16,
            raised: 0x18261e,
            text: 0xe3ede6,
            muted: 0x88a193,
            accent: 0x4ade80,
            danger: 0xef4444,
            warning: 0xf59e0b,
        },
    ),
    // The Matrices-window GRUB theme: a black canvas, slate panels, and one
    // vivid blue for the selected row.
    (
        "Matrices",
        Look {
            canvas: 0x02050c,
            card: 0x282e3c,
            raised: 0x343b4d,
            text: 0xefefef,
            muted: 0x9aa1b3,
            accent: 0x2845f8,
            danger: 0xef4444,
            warning: 0xf59e0b,
        },
    ),
];

fn look(name: &str) -> Option<&'static Look> {
    LOOKS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, look)| look)
}

/// The theme called `name`, or `None` when it is not one of these.
pub(super) fn builtin(name: &str) -> Option<Theme> {
    let look = look(name)?;
    let mut theme = Theme {
        background: look.canvas,
        foreground: look.text,
        cursor: look.accent,
        surface: look.card,
        active: look.raised,
        muted: look.muted,
        sidebar: Some(look.canvas),
        accent: Some(look.accent),
        danger: Some(look.danger),
        warning: Some(look.warning),
        ..Theme::default()
    };
    // One ANSI set for every SaaS theme: readable on all six canvases, with the
    // accent kept for the bright blue and magenta slots.
    theme.palette[..16].copy_from_slice(&[
        look.raised,
        0xf87171,
        0x4ade80,
        0xfbbf24,
        0x60a5fa,
        0xc4b5fd,
        0x22d3ee,
        0xd5deeb,
        0x4a5d80,
        0xfca5a5,
        0x86efac,
        0xfcd34d,
        0x93c5fd,
        0xddd6fe,
        0x67e8f9,
        0xf8fafc,
    ]);
    Some(theme)
}
