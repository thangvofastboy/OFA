//! The power profile: how much of the machine the app may spend on things the
//! terminal in front of the user does not need. Power saver stops the effects
//! (smooth scrolling) and polls the background probes four
//! times less often; Performance drives the window's refresh loop faster.
//! The profile is process-wide so the probes and the window loop, which run
//! on their own timers, read the same one each time they wake. So is whether
//! any window is in front: probes that only feed what the user is looking at
//! (open files on disk, the IDE tree, Claude's status) skip their reads while
//! the app is in the background and catch up on their next tick after.
use serde::Deserialize;
use std::{
    sync::atomic::{AtomicBool, AtomicU8, Ordering},
    time::Duration,
};

pub(crate) mod battery;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    /// Effects off, background probes slowed.
    Saver,
    #[default]
    Balanced,
    /// Effects on, the window loop at its fastest.
    Performance,
}

impl Profile {
    pub const ALL: [Self; 3] = [Self::Saver, Self::Balanced, Self::Performance];

    /// The config file spelling.
    pub fn key(self) -> &'static str {
        match self {
            Self::Saver => "saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    /// The name Settings shows.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Saver => crate::i18n::tr("Power saver"),
            Self::Balanced => crate::i18n::tr("Balanced"),
            Self::Performance => crate::i18n::tr("Performance"),
        }
    }

    /// How many times longer a background probe waits between runs.
    fn slowdown(self) -> u32 {
        match self {
            Self::Saver => 4,
            Self::Balanced | Self::Performance => 1,
        }
    }

    /// `base`, stretched for this profile.
    pub(crate) fn scale(self, base: Duration) -> Duration {
        base.saturating_mul(self.slowdown())
    }

    /// Whether animations may run.
    pub(crate) fn effects(self) -> bool {
        self != Self::Saver
    }

    /// How often the window folds worker results into what it draws.
    pub(crate) fn tick(self) -> Duration {
        match self {
            Self::Saver => Duration::from_millis(50),
            Self::Balanced => Duration::from_millis(16),
            Self::Performance => Duration::from_millis(8),
        }
    }

    /// [`tick`](Self::tick) for a window in front, and no faster than
    /// power saver's for one behind.
    pub(crate) fn window_tick(self, active: bool) -> Duration {
        match active {
            true => self.tick(),
            false => self.tick().max(Self::Saver.tick()),
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Saver => 0,
            Self::Balanced => 1,
            Self::Performance => 2,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Saver,
            2 => Self::Performance,
            _ => Self::Balanced,
        }
    }
}

static ACTIVE: AtomicU8 = AtomicU8::new(1);

/// Makes `profile` the one every probe and the window loop use from now on.
pub(crate) fn set(profile: Profile) {
    ACTIVE.store(profile.code(), Ordering::Relaxed);
}

pub(crate) fn profile() -> Profile {
    Profile::from_code(ACTIVE.load(Ordering::Relaxed))
}

static FOREGROUND: AtomicBool = AtomicBool::new(true);

/// Records whether any of the app's windows is in front.
pub(crate) fn set_foreground(foreground: bool) {
    FOREGROUND.store(foreground, Ordering::Relaxed);
}

/// Whether any of the app's windows is in front, so a probe that only feeds
/// what is on screen is worth its read.
pub(crate) fn foreground() -> bool {
    FOREGROUND.load(Ordering::Relaxed)
}

/// How often a window folds worker results in: the profile's pace while
/// the window is in front, and no faster than power saver's while it is
/// not, so windows left behind keep their terminals current, at 20 frames
/// a second, without spending the CPU of the one being used. This is the
/// pace while something happens; a quiet window waits longer
/// (`window::tick_pace`).
pub(crate) fn window_tick(active: bool) -> Duration {
    profile().window_tick(active)
}

/// `base`, stretched for the active profile. For a background probe's wait.
pub(crate) fn scale(base: Duration) -> Duration {
    profile().scale(base)
}

/// [`scale`] for a probe that only feeds what is on screen (load, ports):
/// as power saver slows it, so does every window being behind others.
pub(crate) fn scale_unseen(base: Duration) -> Duration {
    unseen(profile(), foreground(), base)
}

fn unseen(profile: Profile, foreground: bool, base: Duration) -> Duration {
    let base = profile.scale(base);
    if foreground {
        base
    } else {
        base.saturating_mul(Profile::Saver.slowdown())
    }
}

/// Whether animations may run.under the active profile.
pub(crate) fn effects() -> bool {
    profile().effects()
}
