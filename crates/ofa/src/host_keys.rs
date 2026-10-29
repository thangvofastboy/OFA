//! The host operating system's keyboard conventions, fixed when the app is
//! built. GPUI reads the host at run time (a browser on a Mac follows Mac
//! conventions), but this app is only ever native, so it knows its host
//! from its build target: `cmd` is the secondary modifier on macOS and
//! `ctrl` elsewhere, and keystrokes spell and show as that host's do. Code
//! without an `App` at hand (key tables, parsers, tests) asks here.
use gpui::{InvalidKeystrokeError, Keystroke, Modifiers, OperatingSystem};

/// The operating system this build runs on.
pub(crate) const OS: OperatingSystem = if cfg!(target_os = "macos") {
    OperatingSystem::Mac
} else if cfg!(target_os = "windows") {
    OperatingSystem::Windows
} else if cfg!(target_os = "freebsd") {
    OperatingSystem::FreeBsd
} else {
    OperatingSystem::Linux
};

/// Whether the host's secondary modifier (`cmd` on macOS, `ctrl` elsewhere)
/// is held.
pub(crate) fn secondary(modifiers: &Modifiers) -> bool {
    match OS {
        OperatingSystem::Mac => modifiers.platform,
        _ => modifiers.control,
    }
}

/// Only the host's secondary modifier, as tests press it.
#[cfg(test)]
pub(crate) fn secondary_key() -> Modifiers {
    match OS {
        OperatingSystem::Mac => Modifiers::command(),
        _ => Modifiers::control(),
    }
}

/// `source` as a keystroke, `secondary-` read as the host's modifier.
pub(crate) fn parse(source: &str) -> Result<Keystroke, InvalidKeystrokeError> {
    Keystroke::parse_with_os(source, OS)
}

#[cfg(test)]
mod tests;
