//! What a sync would do, decided before anything is sent or written, and the
//! checks the files pass first.
use super::{Error, MAX_FILE, MAX_FILES, Result};
use crate::company;
use std::{fs, path::Path};

/// One company file: its slug (the file's stem) and text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) slug: String,
    pub(crate) content: String,
}

/// What pulling would do to one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Changed(String),
    New(String),
    Same(String),
}

impl Change {
    pub(crate) fn slug(&self) -> &str {
        match self {
            Self::Changed(slug) | Self::New(slug) | Self::Same(slug) => slug,
        }
    }
}

fn file_error(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::File {
        path: path.to_owned(),
        source,
    }
}

/// The company files in `dir`, by slug. A missing folder is no files; a file
/// over the limit or with an unusable name is an error, not skipped, so a
/// push never quietly leaves one behind. Blocking.
pub(crate) fn local_entries(dir: &Path) -> Result<Vec<Entry>> {
    let Ok(listing) = fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut paths: Vec<_> = listing
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml") && path.is_file())
        .collect();
    paths.sort();
    if paths.len() > MAX_FILES {
        return Err(Error::TooMuch);
    }
    paths
        .iter()
        .map(|path| {
            let slug = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .filter(|slug| usable(slug))
                .ok_or_else(|| Error::Rejected {
                    slug: path.display().to_string(),
                    reason: "its name is not a company slug".into(),
                })?;
            let size = fs::metadata(path).map_err(file_error(path))?.len();
            if size > MAX_FILE as u64 {
                return Err(Error::TooMuch);
            }
            Ok(Entry {
                slug: slug.to_owned(),
                content: fs::read_to_string(path).map_err(file_error(path))?,
            })
        })
        .collect()
}

fn usable(slug: &str) -> bool {
    company::valid_id(slug) && slug != company::DEFAULT_SLUG
}

/// Words that start a credential, in files that should name only variables.
const MARKERS: [&str; 10] = [
    "-----BEGIN",
    "ghp_",
    "github_pat_",
    "glpat-",
    "lin_api_",
    "lin_oauth_",
    "sk-ant-",
    "sk-proj-",
    "xoxb-",
    "AKIA",
];

/// Refuses files that look like they hold a secret: company files name
/// environment variables, never their values.
pub(crate) fn refuse_secrets(entries: &[Entry]) -> Result<()> {
    match entries
        .iter()
        .find(|entry| MARKERS.iter().any(|marker| entry.content.contains(marker)))
    {
        Some(entry) => Err(Error::LooksSecret {
            slug: entry.slug.clone(),
        }),
        None => Ok(()),
    }
}

/// What pulling `remote` over `local` would do to each remote file.
pub(crate) fn plan_pull(local: &[Entry], remote: &[Entry]) -> Vec<Change> {
    remote
        .iter()
        .map(
            |entry| match local.iter().find(|have| have.slug == entry.slug) {
                None => Change::New(entry.slug.clone()),
                Some(have) if have.content == entry.content => Change::Same(entry.slug.clone()),
                Some(_) => Change::Changed(entry.slug.clone()),
            },
        )
        .collect()
}

/// Writes the files of `remote` into `dir`, all or none: each must have a
/// usable slug and parse as a company, and none looks like it holds a
/// secret. A file that changes is first copied to `<slug>.toml.bak`.
/// Blocking.
pub(crate) fn apply_pull(dir: &Path, remote: &[Entry]) -> Result<Vec<Change>> {
    refuse_secrets(remote)?;
    for entry in remote {
        if !usable(&entry.slug) {
            return Err(Error::Rejected {
                slug: entry.slug.clone(),
                reason: "not a company slug".into(),
            });
        }
        company::check_text(&entry.slug, &entry.content).map_err(|error| Error::Rejected {
            slug: entry.slug.clone(),
            reason: error.to_string(),
        })?;
    }
    let local = local_entries(dir).unwrap_or_default();
    let changes = plan_pull(&local, remote);
    fs::create_dir_all(dir).map_err(file_error(dir))?;
    for (entry, change) in remote.iter().zip(&changes) {
        if matches!(change, Change::Same(_)) {
            continue;
        }
        let path = company::file(dir, &entry.slug);
        if matches!(change, Change::Changed(_)) {
            let backup = path.with_extension("toml.bak");
            fs::copy(&path, &backup).map_err(file_error(&backup))?;
        }
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(file_error(dir))?;
        std::io::Write::write_all(&mut file, entry.content.as_bytes())
            .map_err(file_error(&path))?;
        file.persist(&path)
            .map_err(|error| file_error(&path)(error.error))?;
    }
    Ok(changes)
}
