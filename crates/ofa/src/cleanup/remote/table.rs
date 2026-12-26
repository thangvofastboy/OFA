//! The rows an SSH device's scan looks at: the dev tool caches of the first
//! home group that start ticked, read from `HOME_GROUPS` so the list is
//! declared once. A row whose base the script cannot derive is left out,
//! which the table test would show.
use crate::cleanup::{
    ItemKind,
    home::{Base, Find, HOME_GROUPS, Marker, Running},
};

/// One row: the folder `suffix` under `base` (empty for the base itself),
/// what it must hold, and the programs whose running marks it busy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Row {
    pub(in crate::cleanup) base: Base,
    pub(in crate::cleanup) marker: Marker,
    pub(in crate::cleanup) name: &'static str,
    pub(in crate::cleanup) running: &'static [Running],
    pub(in crate::cleanup) suffix: &'static str,
}

/// The rows, in the order the drawer shows them; a row's number is its
/// index here.
pub(in crate::cleanup) fn rows() -> Vec<Row> {
    HOME_GROUPS
        .first()
        .into_iter()
        .flat_map(|group| group.iter())
        .filter(|source| source.ticked && source.kind == ItemKind::DevCache)
        .filter(|source| base_var(source.base).is_some())
        .filter_map(|source| {
            let suffix = match source.find {
                Find::At(path) if !path.contains('*') => path,
                Find::Itself => "",
                _ => return None,
            };
            Some(Row {
                base: source.base,
                marker: source.marker,
                name: source.name,
                running: source.running,
                suffix,
            })
        })
        .collect()
}

/// The script's variable holding `base`, as `home/dirs.rs` derives it.
pub(super) fn base_var(base: Base) -> Option<&'static str> {
    match base {
        Base::Cache => Some("cache"),
        Base::Cargo => Some("cargo"),
        Base::Go => Some("go"),
        Base::Gradle => Some("gradle"),
        Base::Npm => Some("npm"),
        Base::Pip => Some("pip"),
        Base::Config
        | Base::Data
        | Base::Home
        | Base::Rustup
        | Base::State
        | Base::Tmp
        | Base::VarTmp => None,
    }
}
