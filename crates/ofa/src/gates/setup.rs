//! Whether a repository is set up for the e2e gate: the e2e skill the
//! agent writes tests with, and the package in its `package.json`. The app
//! only looks; installing is the user's step.
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::Read, path::Path};

/// The largest `package.json` read.
const MAX_PACKAGE: u64 = 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    #[serde(default)]
    dependencies: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    dev_dependencies: BTreeMap<String, serde_json::Value>,
}

/// Whether `package.json`'s text lists the `e2e` package.
pub(crate) fn lists_e2e(text: &[u8]) -> bool {
    serde_json::from_slice::<Package>(text).is_ok_and(|package| {
        package.dependencies.contains_key("e2e") || package.dev_dependencies.contains_key("e2e")
    })
}

/// Whether the checkout at `worktree` has the e2e skill and package.
/// Blocks: call it off the UI thread.
pub(crate) fn e2e_ready(worktree: &Path) -> bool {
    if !worktree.join(".claude").join("skills").join("e2e").is_dir() {
        return false;
    }
    let Ok(file) = fs::File::open(worktree.join("package.json")) else {
        return false;
    };
    let mut text = Vec::new();
    if file.take(MAX_PACKAGE).read_to_end(&mut text).is_err() {
        return false;
    }
    lists_e2e(&text)
}
