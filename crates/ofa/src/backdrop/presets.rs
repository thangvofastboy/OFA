//! Pictures that ship with the app for the backdrop. Picking one writes it to
//! `backdrops/` beside the GUI config and points `backdrop.image` at that
//! file, so it paints, decodes and is checked exactly as a picture the user
//! chose; a file already there with the same bytes is left as it is.

use super::Error;
use std::path::{Path, PathBuf};

/// One picture: the file name it is written as, the name shown, the picture
/// itself, and a small copy for Settings.
pub(crate) struct Preset {
    pub(crate) file: &'static str,
    pub(crate) label: &'static str,
    image: &'static [u8],
    pub(crate) thumbnail: &'static [u8],
}

/// In the order Settings shows them.
pub(crate) const PRESETS: &[Preset] = &[
    Preset {
        file: "yin-yang-glow.jpg",
        label: "Yin and yang, glowing",
        image: include_bytes!("../../../../assets/backdrops/yin-yang-glow.jpg"),
        thumbnail: include_bytes!("../../../../assets/backdrops/yin-yang-glow-thumb.jpg"),
    },
    Preset {
        file: "yin-yang-rings.jpg",
        label: "Yin and yang, rings of light",
        image: include_bytes!("../../../../assets/backdrops/yin-yang-rings.jpg"),
        thumbnail: include_bytes!("../../../../assets/backdrops/yin-yang-rings-thumb.jpg"),
    },
];

/// The folder presets are written to, beside the GUI config.
pub(crate) fn folder() -> Option<PathBuf> {
    Some(
        crate::config::Config::path()
            .ok()?
            .parent()?
            .join("backdrops"),
    )
}

/// Writes `preset` into `folder`, unless the same bytes are there already,
/// and returns its path. Blocking: run it on a background thread.
pub(crate) fn install(preset: &Preset, folder: &Path) -> Result<PathBuf, Error> {
    let path = folder.join(preset.file);
    if std::fs::read(&path).is_ok_and(|bytes| bytes == preset.image) {
        return Ok(path);
    }
    let write = |source| Error::Write {
        path: path.clone(),
        source,
    };
    std::fs::create_dir_all(folder).map_err(write)?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(write)?;
    std::io::Write::write_all(&mut file, preset.image).map_err(write)?;
    file.persist(&path).map_err(|error| write(error.error))?;
    Ok(path)
}

/// The preset `path` is a copy of, judged by its file name in the presets'
/// folder, for showing which one is in use.
pub(crate) fn of(path: &Path) -> Option<&'static Preset> {
    let folder = folder()?;
    (path.parent()? == folder)
        .then(|| path.file_name())
        .flatten()
        .and_then(|name| PRESETS.iter().find(|preset| name == preset.file))
}
