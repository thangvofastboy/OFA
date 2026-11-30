//! The computer's look as the phone app takes it, in the overview: the
//! frontmost window's resolved theme colours, its corner radius and its
//! backdrop. The UI thread only reads the window ([`Shown::of`]); the picture
//! is checked on disk on the HTTP thread ([`FileChecks`]), and [`of`] builds
//! the payload. The picture's path never leaves the computer.
use crate::config::{Config, Theme, colors, corners};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How long a picture's check is reused: the live feed asks every second,
/// and a picture changed on disk reaches the phone a moment later.
const CHECK_FOR: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Its text never names the picture, so it may reach a phone.
    #[error("The backdrop picture could not be checked")]
    Check(#[source] io::Error),
}

/// A colour as the payload writes it, `#rrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rgb(u32);

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&colors::format(self.0 & 0xff_ffff))
    }
}

/// The chrome's colours, after contrast and `[colors]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Colors {
    background: Rgb,
    surface: Rgb,
    active: Rgb,
    foreground: Rgb,
    muted: Rgb,
    subtext: Rgb,
    primary: Rgb,
    primary_wash: Rgb,
    on_primary: Rgb,
    danger: Rgb,
    warning: Rgb,
    /// ANSI green: the chrome has no green of its own.
    good: Rgb,
}

impl Colors {
    fn of(theme: &Theme) -> Self {
        let primary = theme.primary();
        Self {
            background: Rgb(theme.background),
            surface: Rgb(theme.surface),
            active: Rgb(theme.active),
            foreground: Rgb(theme.foreground),
            muted: Rgb(theme.muted),
            subtext: Rgb(theme.subtext()),
            primary: Rgb(primary),
            primary_wash: Rgb(theme.primary_wash()),
            on_primary: Rgb(theme.text_on(primary)),
            danger: Rgb(theme.danger()),
            warning: Rgb(theme.warning()),
            good: Rgb(theme.palette[2]),
        }
    }
}

/// What the frontmost window shows, read on the UI thread without touching
/// the disk.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    colors: Colors,
    corner_radius: u16,
    light: bool,
    opacity: f32,
    picture: Option<PathBuf>,
}

impl Shown {
    /// `theme` is the window's resolved one, never `Config::theme`, which
    /// reads theme files.
    pub(super) fn of(theme: &Theme, config: &Config) -> Self {
        Self {
            colors: Colors::of(theme),
            corner_radius: config.corner_radius.min(*corners::RANGE.end()),
            light: colors::light(theme),
            opacity: config.backdrop.opacity,
            picture: config.backdrop.shown_image(),
        }
    }

    pub(super) fn picture(&self) -> Option<&Path> {
        self.picture.as_deref()
    }
}

/// A picture as last found on disk; it names a revision of the picture.
/// Only that the file is there is known, not that it decodes: a picture
/// that cannot be prepared still has a revision, and the phone treats its
/// failed fetch (`422 unprepared` from `/api/backdrop`) as no picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
    path: PathBuf,
}

impl Stamp {
    fn read(path: &Path) -> io::Result<Self> {
        let metadata = fs::metadata(path)?;
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            path: path.to_owned(),
        })
    }

    /// A hash of the path, time and length: it changes with the picture and
    /// says nothing of where it is.
    pub(super) fn revision(&self) -> String {
        let path = self.path.as_os_str().as_encoded_bytes();
        let since = self
            .modified
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .unwrap_or_default();
        let mut hash = Sha256::new();
        hash.update((path.len() as u64).to_le_bytes());
        hash.update(path);
        hash.update(since.as_secs().to_le_bytes());
        hash.update(since.subsec_nanos().to_le_bytes());
        hash.update(self.len.to_le_bytes());
        short(&hash.finalize())
    }
}

/// The last picture checked, shared by everything that names its revision
/// so they agree: the overview asks every second, and these are files.
#[derive(Debug, Default)]
pub(super) struct FileChecks {
    last: Mutex<Option<Checked>>,
}

#[derive(Debug)]
struct Checked {
    at: Instant,
    path: PathBuf,
    /// A failure is kept too, so a missing picture is not looked for on
    /// every call.
    stamp: Result<Stamp, io::ErrorKind>,
}

impl FileChecks {
    /// `path`'s stamp, from the last check while it is fresh and for the
    /// same path.
    /// The lock is never held while the disk is asked, so calls do not queue
    /// behind one stalled stat; two calls at once may both stat, which is
    /// harmless.
    pub(super) fn check(&self, path: &Path, now: Instant) -> Result<Stamp, Error> {
        let was_failing = {
            let last = self.lock();
            let previous = last.as_ref().filter(|checked| checked.path == path);
            if let Some(checked) =
                previous.filter(|checked| now.saturating_duration_since(checked.at) < CHECK_FOR)
            {
                return checked
                    .stamp
                    .clone()
                    .map_err(|kind| Error::Check(kind.into()));
            }
            previous.is_some_and(|checked| checked.stamp.is_err())
        };
        let read = Stamp::read(path);
        let stamp = read.as_ref().map(Clone::clone).map_err(io::Error::kind);
        *self.lock() = Some(Checked {
            at: now,
            path: path.to_owned(),
            stamp,
        });
        read.map_err(|source| {
            // Once when it starts failing, not every second.
            if !was_failing {
                tracing::warn!(error = %source, "The backdrop picture could not be checked");
            }
            Error::Check(source)
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Checked>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The `look` the overview carries. `picture` is the stamp of the shown
/// picture; there is no backdrop without both.
pub(super) fn of(shown: &Shown, picture: Option<&Stamp>) -> Value {
    let backdrop = picture.filter(|_| shown.picture.is_some()).map(|stamp| {
        json!({
            "revision": stamp.revision(),
            // Two decimals: the float's binary tail is noise on the wire.
            "opacity": (f64::from(shown.opacity) * 100.).round() / 100.,
        })
    });
    let mut look = json!({
        "backdrop": backdrop,
        "colors": shown.colors,
        "corner_radius": shown.corner_radius,
        "light": shown.light,
    });
    // Over everything else, so any change reaches the phone.
    look["revision"] = short(&Sha256::digest(look.to_string().as_bytes())).into();
    look
}

/// The first eight bytes of a digest in hex: a JSON string, since a phone's
/// JSON numbers lose a u64's precision.
fn short(digest: &[u8]) -> String {
    digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
