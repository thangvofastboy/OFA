//! Which file names this app, and the `ofa` launcher an AppImage puts on
//! `PATH`.
//!
//! An AppImage runs from a mount under `/tmp` whose name changes on every
//! launch, so `current_exe` names a file that is gone once the app quits.
//! The AppImage runtime sets `APPIMAGE` to the image itself, which is what
//! the agent skill, the pre-push guard, and the device setup must name
//! instead. The image is on no `PATH` either, so on start the app writes a
//! launcher at `~/.local/bin/ofa` that runs it. Only a launcher carrying
//! this app's marker is ever rewritten; a file the user put there is left
//! alone.
use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

/// Marks a launcher this app manages.
#[cfg(unix)]
const MARKER: &str = "# ofa-managed-launcher v1";

#[cfg(unix)]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not write the ofa launcher {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// The AppImage `current` runs from. Its runtime names the image and the
/// mount the executable loads from; a child of the app, such as a build
/// started from a Herdr pane, inherits both but loads from elsewhere.
fn image(
    appimage: Option<&OsStr>,
    appdir: Option<&OsStr>,
    current: Option<&Path>,
) -> Option<PathBuf> {
    let mounted = current
        .zip(appdir)
        .is_some_and(|(executable, dir)| executable.starts_with(dir));
    if !mounted {
        return None;
    }
    appimage
        .map(Path::new)
        .filter(|image| image.is_absolute() && image.is_file())
        .map(Path::to_owned)
}

/// The AppImage this process runs from, if any.
fn running_image() -> Option<PathBuf> {
    let current = std::env::current_exe().ok();
    image(
        std::env::var_os("APPIMAGE").as_deref(),
        std::env::var_os("APPDIR").as_deref(),
        current.as_deref(),
    )
}

/// The file to name as this app: the AppImage when run from one, else the
/// loaded executable.
pub(crate) fn path() -> io::Result<PathBuf> {
    running_image().map_or_else(std::env::current_exe, Ok)
}

#[cfg(unix)]
fn file(home: &Path) -> PathBuf {
    home.join(".local").join("bin").join("ofa")
}

/// The launcher running `image`; none for a path no shell script can name.
#[cfg(unix)]
fn text(image: &Path) -> Option<String> {
    let image = herdr_client::shell_quote(image.to_str()?);
    Some(format!(
        "#!/bin/sh\n{MARKER}: OFA rewrites this file when its AppImage moves. Edit a copy under another name to keep your changes.\nexec {image} \"$@\"\n"
    ))
}

/// Writes the launcher under `home` unless the user has a file of their own
/// there. Returns its path when this app's launcher is now in place.
/// Blocking; run off the UI thread.
#[cfg(unix)]
pub(crate) fn install(home: &Path, image: &Path) -> crate::Result<Option<PathBuf>> {
    use std::os::unix::fs::PermissionsExt;

    let path = file(home);
    let Some(text) = text(image) else {
        return Ok(None);
    };
    let write = |source| Error::Write {
        path: path.clone(),
        source,
    };
    match std::fs::read_to_string(&path) {
        Ok(current) if current == text => return Ok(Some(path)),
        // The user's own script, or a binary they put there.
        Ok(current) if !current.contains(MARKER) => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(None),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(write(error).into()),
    }
    let dir = path
        .parent()
        .ok_or_else(|| write(io::ErrorKind::NotFound.into()))?;
    std::fs::create_dir_all(dir).map_err(write)?;
    // Written beside, then renamed, so a shell never runs a half-written file.
    let staged = dir.join(format!(".ofa.new.{}", std::process::id()));
    let result = std::fs::write(&staged, &text)
        .and_then(|()| std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)))
        .and_then(|()| std::fs::rename(&staged, &path));
    if let Err(error) = result {
        let _ = std::fs::remove_file(&staged);
        return Err(write(error).into());
    }
    Ok(Some(path))
}

/// Started from an AppImage, puts the launcher on `PATH`, off the UI thread.
#[cfg(unix)]
pub(crate) fn install_on_start(cx: &mut gpui::App) {
    let Some(image) = running_image() else {
        return;
    };
    let Ok(home) = crate::config::home() else {
        return;
    };
    cx.background_executor()
        .spawn(async move {
            match install(&home, &image) {
                Ok(Some(path)) => tracing::debug!(path = %path.display(), "ofa launcher in place"),
                Ok(None) => tracing::debug!("ofa launcher left to the user's file"),
                Err(error) => tracing::warn!(%error, "Cannot write the ofa launcher"),
            }
        })
        .detach();
}

#[cfg(test)]
mod tests;
