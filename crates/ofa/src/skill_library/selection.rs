//! Which skills are on, saved as `skill-library.json`, and putting the
//! installed files in line with it.
use super::{Category, Error, Result, catalog::ENTRIES};
use crate::state_file;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(super) const MARKER: &str = "<!-- ofa-managed-skill v1 library -->";
const ROOTS: [&str; 2] = [".claude", ".agents"];
const LIMIT: u64 = 16 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Selection {
    enabled: BTreeSet<String>,
}

/// How much of a category is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Share {
    All,
    None,
    Some,
}

impl Selection {
    fn path() -> Result<PathBuf> {
        crate::preferences::state_dir()
            .map(|dir| dir.join("skill-library.json"))
            .ok_or(Error::NoAgentFolder)
    }

    /// The saved choice; names the catalog no longer has are dropped.
    /// Blocking.
    pub(crate) fn load() -> Self {
        let saved = Self::path()
            .ok()
            .and_then(|path| state_file::read(&path, LIMIT).ok().flatten())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default();
        Self {
            enabled: saved
                .enabled
                .into_iter()
                .filter(|name| ENTRIES.iter().any(|entry| entry.name == *name))
                .collect(),
        }
    }

    /// Blocking.
    pub(crate) fn save(&self) -> crate::Result<()> {
        let path = Self::path()?;
        state_file::write(&path, self)
    }

    pub(crate) fn enabled_count(&self) -> usize {
        self.enabled.len()
    }

    pub(crate) fn is_on(&self, name: &str) -> bool {
        self.enabled.contains(name)
    }

    pub(crate) fn set(&mut self, name: &str, on: bool) -> Result<()> {
        let entry = ENTRIES
            .iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| Error::NoSkill(name.to_owned()))?;
        self.toggle(entry.name, on);
        Ok(())
    }

    pub(crate) fn set_category(&mut self, category: Category, on: bool) {
        for entry in ENTRIES.iter().filter(|entry| entry.category == category) {
            self.toggle(entry.name, on);
        }
    }

    pub(crate) fn set_pack(&mut self, pack: super::Pack, on: bool) {
        for category in pack.categories {
            self.set_category(*category, on);
        }
    }

    fn toggle(&mut self, name: &str, on: bool) {
        if on {
            self.enabled.insert(name.to_owned());
        } else {
            self.enabled.remove(name);
        }
    }

    pub(crate) fn share(&self, category: Category) -> Share {
        let mut all = true;
        let mut any = false;
        for entry in ENTRIES.iter().filter(|entry| entry.category == category) {
            let on = self.is_on(entry.name);
            all &= on;
            any |= on;
        }
        match (all, any) {
            (true, _) => Share::All,
            (_, true) => Share::Some,
            _ => Share::None,
        }
    }
}

/// The skill's text with the marker after its front matter, so the file is
/// recognized as ours and the front matter stays first.
fn marked(text: &str) -> String {
    match text
        .strip_prefix("---\n")
        .and_then(|rest| rest.find("\n---\n"))
    {
        Some(end) => {
            let at = 4 + end + 5;
            format!("{}{MARKER}\n{}", &text[..at], &text[at..])
        }
        None => format!("{MARKER}\n{text}"),
    }
}

fn write_error(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Write {
        path: path.to_owned(),
        source,
    }
}

/// Installs the skills that are on and removes those that are off, in each
/// agent folder under `home`. A file the user wrote under a skill's name is
/// left alone. Returns the skills now installed. Blocking.
pub(crate) fn apply(home: &Path, selection: &Selection) -> Result<Vec<&'static str>> {
    let roots: Vec<PathBuf> = ROOTS
        .iter()
        .map(|root| home.join(root))
        .filter(|root| root.is_dir())
        .collect();
    if roots.is_empty() {
        return Err(Error::NoAgentFolder);
    }
    let mut installed = Vec::new();
    for entry in ENTRIES {
        let on = selection.is_on(entry.name);
        let text = marked(entry.text);
        for root in &roots {
            let path = root.join("skills").join(entry.name).join("SKILL.md");
            let current = std::fs::read_to_string(&path).ok();
            if current
                .as_deref()
                .is_some_and(|text| !text.contains(MARKER))
            {
                continue;
            }
            if on {
                if current.as_deref() != Some(text.as_str()) {
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir).map_err(write_error(&path))?;
                    }
                    std::fs::write(&path, &text).map_err(write_error(&path))?;
                }
            } else if current.is_some() {
                std::fs::remove_file(&path).map_err(write_error(&path))?;
                if let Some(dir) = path.parent() {
                    // Fails while the folder holds other files, which is wanted.
                    let _ = std::fs::remove_dir(dir);
                }
            }
        }
        if on {
            installed.push(entry.name);
        }
    }
    Ok(installed)
}
