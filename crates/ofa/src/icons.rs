use gpui::{AssetSource, SharedString};
use std::{
    borrow::Cow,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

/// Whether icons take their accent; `Config` sets it on every load, so a
/// reload from Settings reaches every icon without threading a flag through.
static COLORFUL: AtomicBool = AtomicBool::new(true);

pub(crate) fn set_colorful(on: bool) {
    COLORFUL.store(on, Ordering::Relaxed);
}

/// The chrome theme's six accents (ANSI red through cyan), as last rendered.
/// Each window's render records its theme here, so icons paint in the colors
/// on screen without threading the theme through every helper.
static ACCENTS: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];

/// Records `theme`'s accents for the icons painted after this call.
pub(crate) fn set_accents(theme: &crate::config::Theme) {
    for (index, accent) in ACCENTS.iter().enumerate() {
        accent.store(theme.ink(theme.palette[index + 1]), Ordering::Relaxed);
    }
}

/// The backdrop picture's tone, plus one so 0 means none, while
/// `[backdrop] tint_icons` is on. It stands in for every accent.
static PICTURE: AtomicU32 = AtomicU32::new(0);

/// Makes every icon's accent `tone`, or gives them back the theme's.
pub(crate) fn set_picture(tone: Option<u32>) {
    PICTURE.store(
        tone.map_or(0, |tone| (tone & 0xff_ffff) + 1),
        Ordering::Relaxed,
    );
}

pub(crate) fn picture() -> Option<u32> {
    PICTURE.load(Ordering::Relaxed).checked_sub(1)
}

/// Whether icons take an accent: `colorful`, or a picture they follow.
fn tinted(colorful: bool) -> bool {
    colorful || picture().is_some()
}

fn accent(slot: usize) -> u32 {
    if let Some(tone) = picture() {
        return tone;
    }
    ACCENTS
        .get(slot.wrapping_sub(1))
        .map_or(0, |accent| accent.load(Ordering::Relaxed))
}

/// An icon's color: its accent blended into `plain` when colorful, else
/// `plain`. The accent is fixed per asset path, so an icon keeps its color
/// wherever it appears; blending keeps the state colors (selected, muted)
/// distinguishable, which a full replacement would erase.
pub(crate) fn tint_for(path: &str, plain: u32) -> u32 {
    let colorful = tinted(COLORFUL.load(Ordering::Relaxed));
    match brand(path) {
        Some(brand) if colorful => brand,
        _ => tint(colorful, slot_of(path), plain),
    }
}

/// The brand colour of an agent mark, for the marks that have one. These are
/// fixed so each provider is recognisable at a glance; a mark without an entry
/// keeps the blended accent. Marks are monochrome assets, so the colour is
/// applied here, not in the SVG.
fn brand(path: &str) -> Option<u32> {
    Some(match path {
        "icons/agent-claude.svg" => 0xD97757,
        "icons/agent-codex.svg" => 0x10A37F,
        "icons/agent-gemini.svg" => 0x4285F4,
        "icons/agent-copilot.svg" => 0x8534F3,
        "icons/agent-kimi.svg" => 0x1783FF,
        "icons/agent-qwen.svg" => 0x615CED,
        _ => return None,
    })
}

/// `tint_for` for colors that are already GPUI `Rgba`.
pub(crate) fn tint_rgba(path: &str, plain: gpui::Rgba) -> gpui::Rgba {
    if !tinted(COLORFUL.load(Ordering::Relaxed)) {
        return plain;
    }
    if let Some(brand) = brand(path) {
        return gpui::Rgba {
            a: plain.a,
            ..gpui::rgb(brand)
        };
    }
    let accent = gpui::rgb(accent(slot_of(path)));
    let share = ACCENT_SHARE as f32 / 100.;
    let mix = |from: f32, to: f32| from + (to - from) * share;
    gpui::Rgba {
        r: mix(plain.r, accent.r),
        g: mix(plain.g, accent.g),
        b: mix(plain.b, accent.b),
        a: plain.a,
    }
}

/// `plain` with the accent in `slot` blended in, when `colorful`.
pub(crate) fn tint(colorful: bool, slot: usize, plain: u32) -> u32 {
    if tinted(colorful) {
        crate::config::mix(plain, accent(slot), ACCENT_SHARE)
    } else {
        plain
    }
}

/// `plain` with the accent a name hashes to, when colorful: a group header's
/// colour, the same for a name wherever it appears.
pub(crate) fn name_tint(name: &str, plain: u32) -> u32 {
    tint(COLORFUL.load(Ordering::Relaxed), slot_of(name), plain)
}

/// `tint` for text and bars that pick an accent slot (1..=6) themselves,
/// honouring the colorful setting.
pub(crate) fn tint_slot(slot: usize, plain: u32) -> u32 {
    tint(COLORFUL.load(Ordering::Relaxed), slot, plain)
}

/// How much of an icon's color is its accent, in percent.
const ACCENT_SHARE: u32 = 65;

pub(super) struct Icons;

/// Declares each agent mark once: its variant, Herdr's canonical
/// `agent_label` identity, and the embedded asset named after that identity.
macro_rules! agent_icons {
    ($($variant:ident => $label:literal,)+) => {
        /// Canonical daemon identities, independent of editable display names.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum AgentIcon {
            $($variant,)+
            Generic,
        }

        impl AgentIcon {
            const ALL: &[Self] = &[$(Self::$variant,)+ Self::Generic];

            pub(crate) fn from_identity(identity: Option<&str>) -> Self {
                match identity {
                    $(Some($label) => Self::$variant,)+
                    _ => Self::Generic,
                }
            }

            pub(crate) fn path(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("icons/agent-", $label, ".svg"),)+
                    Self::Generic => "icons/agent-generic.svg",
                }
            }

            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$variant => include_bytes!(concat!(
                        "../../../assets/icons/agent-", $label, ".svg"
                    )),)+
                    Self::Generic => include_bytes!("../../../assets/icons/agent-generic.svg"),
                }
            }
        }
    };
}

// Keyed on Herdr's `src/detect/mod.rs` `agent_label`, in its declaration order.
agent_icons! {
    Pi => "pi",
    Claude => "claude",
    Codex => "codex",
    Gemini => "gemini",
    Cursor => "cursor",
    Devin => "devin",
    Antigravity => "agy",
    Cline => "cline",
    Omp => "omp",
    Mastracode => "mastracode",
    OpenCode => "opencode",
    Copilot => "copilot",
    Kimi => "kimi",
    Kiro => "kiro",
    Droid => "droid",
    Amp => "amp",
    Grok => "grok",
    Hermes => "hermes",
    Kilo => "kilo",
    Qodercli => "qodercli",
    Qwen => "qwen",
    Letta => "letta",
    Maki => "maki",
    Muse => "muse",
}

/// Embeds each `status_icons` set, one asset per status, in the order
/// `status_icon` indexes: sets as `StatusIcons` declares them, then statuses.
macro_rules! status_icons {
    ($($set:literal),+) => {
        const STATUS_ICONS: [(&str, &[u8]); 15] = [$(
            status_icons!(@one $set, "idle"),
            status_icons!(@one $set, "working"),
            status_icons!(@one $set, "done"),
            status_icons!(@one $set, "blocked"),
            status_icons!(@one $set, "unknown"),
        )+];
    };
    (@one $set:literal, $status:literal) => {
        (
            concat!("icons/status-", $set, "-", $status, ".svg"),
            include_bytes!(concat!("../../../assets/icons/status-", $set, "-", $status, ".svg")),
        )
    };
}

// Solid, then tiles' inner mark, then the rail's outline.
status_icons!("solid", "mark", "outline");

/// The asset that draws `status` in a `status_icons` set.
pub(crate) fn status_icon(
    icons: crate::config::StatusIcons,
    status: herdr_client::protocol::AgentStatus,
) -> &'static str {
    use crate::config::StatusIcons;
    use herdr_client::protocol::AgentStatus;
    let set = match icons {
        StatusIcons::Solid => 0,
        StatusIcons::Tiles => 1,
        StatusIcons::Rail => 2,
    };
    let status = match status {
        AgentStatus::Idle => 0,
        AgentStatus::Working => 1,
        AgentStatus::Done => 2,
        AgentStatus::Blocked => 3,
        AgentStatus::Unknown => 4,
    };
    STATUS_ICONS[set * 5 + status].0
}

/// A stable accent slot (ANSI red through cyan) for an agent identity, so each
/// agent keeps its color across rows and sessions.
pub(crate) fn agent_slot(identity: Option<&str>) -> usize {
    slot_of(identity.unwrap_or_default())
}

/// The ANSI accent (red through cyan) that `text` hashes to.
fn slot_of(text: &str) -> usize {
    let hash = text.bytes().fold(0usize, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(usize::from(byte))
    });
    1 + hash % 6
}

/// Shared working-tree marker, distinct from the daemon's activity dots.
pub(super) fn uncommitted(theme: &crate::config::Theme, size: f32) -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb, rgba, svg};
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(crate::config::corners::small()))
        .bg(rgba((theme.palette[3] << 8) | 0x30))
        .border_1()
        .border_color(rgba((theme.palette[3] << 8) | 0x90))
        .child(
            svg()
                .path("icons/pencil.svg")
                .size(px(size - 4.))
                .text_color(rgb(tint_for(
                    "icons/pencil.svg",
                    theme.ink(theme.palette[3]),
                ))),
        )
}

/// A checkout the user keeps a note on, beside the working-tree marker and
/// in a hue of its own so the two never read as one.
pub(super) fn note(theme: &crate::config::Theme, size: f32) -> gpui::Div {
    use gpui::{div, prelude::*, px, rgb, rgba, svg};
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(crate::config::corners::small()))
        .bg(rgba((theme.palette[4] << 8) | 0x30))
        .border_1()
        .border_color(rgba((theme.palette[4] << 8) | 0x90))
        .child(
            svg()
                .path("icons/note.svg")
                .size(px(size - 4.))
                .text_color(rgb(tint_for("icons/note.svg", theme.ink(theme.palette[4])))),
        )
}

/// A checkout whose work was teleported to another host.
pub(super) fn teleported(theme: &crate::config::Theme, size: f32) -> gpui::Div {
    use gpui::{Rgba, div, prelude::*, px, svg};
    let color = crate::menu::teleported(theme);
    let faded = |a: f32| Rgba { a, ..color };
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(crate::config::corners::small()))
        .bg(faded(0.22))
        .border_1()
        .border_color(faded(0.7))
        .child(
            svg()
                .path("icons/teleport.svg")
                .size(px(size - 4.))
                .text_color(tint_rgba("icons/teleport.svg", color)),
        )
}

/// Declares each embedded UI icon once, so loading and listing cannot drift.
macro_rules! embedded_icons {
    ($($path:literal,)+) => {
        const EMBEDDED: &[(&str, &[u8])] = &[$((
            concat!("icons/", $path),
            include_bytes!(concat!("../../../assets/icons/", $path)),
        ),)+];
    };
}

// Embedded UI icons under assets/icons, one per line; agent marks and usage
// providers declare their own. Keep the list sorted so parallel additions land
// on different lines.
embedded_icons! {
    // keep-sorted start
    "arrow-left.svg",
    "arrow-right.svg",
    "bell.svg",
    "chart.svg",
    "check.svg",
    "chevron-down.svg",
    "chevron-right.svg",
    "chevron-up.svg",
    "close.svg",
    "code.svg",
    "coffee-full.svg",
    "coffee.svg",
    "computer.svg",
    "copy.svg",
    "database.svg",
    "device-mobile.svg",
    "devices.svg",
    "diff-split.svg",
    "diff-unified.svg",
    "external.svg",
    "fan-out.svg",
    "file.svg",
    "folder-open.svg",
    "folder.svg",
    "git-branch.svg",
    "github.svg",
    "globe.svg",
    "keyboard.svg",
    "linear.svg",
    "lock.svg",
    "more.svg",
    "network/tailscale.svg",
    "note.svg",
    "panel-left.svg",
    "panel-right.svg",
    "pass.svg",
    "pencil.svg",
    "play.svg",
    "plug.svg",
    "plus.svg",
    "pulse.svg",
    "refresh.svg",
    "search.svg",
    "sessions.svg",
    "settings.svg",
    "split.svg",
    "star.svg",
    "status-bar.svg",
    "teleport-back.svg",
    "teleport.svg",
    "terminal.svg",
    "theme.svg",
    "trash.svg",
    "user.svg",
    "whitespace.svg",
    "window-maximize.svg",
    "window-minimize.svg",
    "window-restore.svg",
    "x.svg",
    "zoom.svg",
    // keep-sorted end
}

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(icon) = AgentIcon::ALL.iter().find(|icon| icon.path() == path) {
            return Ok(Some(Cow::Borrowed(icon.bytes())));
        }
        let bytes = EMBEDDED
            .iter()
            .chain(&STATUS_ICONS)
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| *bytes)
            .or_else(|| crate::usage::icon(path));
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(EMBEDDED
            .iter()
            .map(|(name, _)| *name)
            .chain(AgentIcon::ALL.iter().map(|icon| icon.path()))
            .chain(STATUS_ICONS.iter().map(|(name, _)| *name))
            .chain(crate::usage::icon_paths())
            .filter(|name| name.starts_with(path))
            .map(Into::into)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn brand_marks_keep_their_colour_whatever_the_state() {
        // Each brand colour names an asset that exists; the state colour is ignored.
        let (path, colour) = ("icons/agent-claude.svg", 0xD97757);
        assert_eq!(tint_for(path, 0x000000), colour, "{path}");
        assert!(
            AgentIcon::ALL.iter().any(|icon| icon.path() == path),
            "{path}"
        );
    }
    use gpui::{DevicePixels, Image, ImageFormat, TestAppContext};

    #[gpui::test]
    fn embedded_icons_render_nonempty_masks(cx: &mut TestAppContext) {
        let renderer = cx.update(|cx| cx.svg_renderer());
        for path in Icons.list("icons/").unwrap() {
            let bytes = Icons.load(&path).unwrap().unwrap();
            // Decode through GPUI's SVG renderer; production uses svg() for tinting.
            let image = Image::from_bytes(ImageFormat::Svg, bytes.into_owned())
                .to_image_data(renderer.clone())
                .unwrap();
            // Square at its own scale: the tab and menu glyphs are drawn on a
            // 24px grid, GitHub's mark on its own 16px one.
            let rendered = image.size(0);
            assert_eq!(rendered.width, rendered.height, "{path}");
            assert!(rendered.width >= DevicePixels(16), "{path}");
            let pixels = image.as_bytes(0).unwrap();
            assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] > 0));
            assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] == 0));
        }
        assert!(Icons.load("unknown.svg").unwrap().is_none());
        // Every asset is listed once, whichever table declares it.
        let listed = Icons.list("icons/").unwrap();
        let unique: std::collections::HashSet<_> = listed.iter().collect();
        assert_eq!(unique.len(), listed.len());
        for (name, _) in STATUS_ICONS {
            assert!(listed.iter().any(|path| path.as_ref() == name), "{name}");
        }
    }

    /// Herdr's `agent_label` values, copied from `src/detect/mod.rs` at
    /// herdrdev/herdr 65e35a38. Update this list when Herdr adds an agent.
    const HERDR_AGENT_LABELS: [&str; 24] = [
        "pi",
        "claude",
        "codex",
        "gemini",
        "cursor",
        "devin",
        "agy",
        "cline",
        "omp",
        "mastracode",
        "opencode",
        "copilot",
        "kimi",
        "kiro",
        "droid",
        "amp",
        "grok",
        "hermes",
        "kilo",
        "qodercli",
        "qwen",
        "letta",
        "maki",
        "muse",
    ];

    #[test]
    fn every_herdr_agent_label_has_its_own_embedded_mark() {
        let listed = Icons.list("icons/agent-").unwrap();
        let mut seen = Vec::new();
        for label in HERDR_AGENT_LABELS {
            let icon = AgentIcon::from_identity(Some(label));
            assert_ne!(icon, AgentIcon::Generic, "{label}");
            assert_eq!(icon.path(), format!("icons/agent-{label}.svg"));
            assert!(Icons.load(icon.path()).unwrap().is_some(), "{label}");
            assert!(listed.iter().any(|path| path == icon.path()), "{label}");
            assert!(!seen.contains(&icon), "{label}");
            seen.push(icon);
        }
        // No marks for labels Herdr does not emit, beyond the fallback.
        assert_eq!(AgentIcon::ALL.len(), HERDR_AGENT_LABELS.len() + 1);
        assert_eq!(listed.len(), AgentIcon::ALL.len());
    }

    #[test]
    fn unknown_or_display_identities_use_the_generic_mark() {
        for identity in [
            Some("future-agent"),
            Some("Claude Code"),
            Some("kiro-cli"),
            Some("antigravity"),
            Some(""),
            None,
        ] {
            assert_eq!(AgentIcon::from_identity(identity), AgentIcon::Generic);
        }
        assert!(Icons.load(AgentIcon::Generic.path()).unwrap().is_some());
    }
}
