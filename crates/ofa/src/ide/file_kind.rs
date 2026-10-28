//! The colour the file tree gives a file's icon, by what kind of file its
//! name says it is, so a folder of mixed files reads at a glance. Hues name
//! the terminal palette's slots, so every theme colours them its own way.

/// One of the theme palette's six colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hue {
    Red = 1,
    Green = 2,
    Yellow = 3,
    Blue = 4,
    Magenta = 5,
    Cyan = 6,
}

/// Extensions, lowercase, and the hue each file of that kind takes.
const EXTENSIONS: &[(&str, Hue)] = &[
    // keep-sorted start
    ("bash", Hue::Green),
    ("c", Hue::Blue),
    ("cc", Hue::Blue),
    ("cjs", Hue::Yellow),
    ("conf", Hue::Magenta),
    ("cpp", Hue::Blue),
    ("cs", Hue::Magenta),
    ("css", Hue::Magenta),
    ("cts", Hue::Blue),
    ("dart", Hue::Cyan),
    ("ex", Hue::Magenta),
    ("exs", Hue::Magenta),
    ("fish", Hue::Green),
    ("gif", Hue::Magenta),
    ("go", Hue::Cyan),
    ("h", Hue::Blue),
    ("hpp", Hue::Blue),
    ("htm", Hue::Red),
    ("html", Hue::Red),
    ("ico", Hue::Magenta),
    ("ini", Hue::Magenta),
    ("java", Hue::Red),
    ("jpeg", Hue::Magenta),
    ("jpg", Hue::Magenta),
    ("js", Hue::Yellow),
    ("json", Hue::Yellow),
    ("jsonc", Hue::Yellow),
    ("jsx", Hue::Yellow),
    ("kt", Hue::Magenta),
    ("kts", Hue::Magenta),
    ("less", Hue::Magenta),
    ("lua", Hue::Blue),
    ("md", Hue::Cyan),
    ("mdx", Hue::Cyan),
    ("mjs", Hue::Yellow),
    ("mts", Hue::Blue),
    ("nix", Hue::Blue),
    ("php", Hue::Magenta),
    ("png", Hue::Magenta),
    ("ps1", Hue::Blue),
    ("py", Hue::Green),
    ("pyi", Hue::Green),
    ("rb", Hue::Red),
    ("rs", Hue::Red),
    ("sass", Hue::Magenta),
    ("scss", Hue::Magenta),
    ("sh", Hue::Green),
    ("sql", Hue::Yellow),
    ("svelte", Hue::Red),
    ("svg", Hue::Yellow),
    ("swift", Hue::Red),
    ("toml", Hue::Magenta),
    ("ts", Hue::Blue),
    ("tsv", Hue::Green),
    ("tsx", Hue::Blue),
    ("twig", Hue::Green),
    ("txt", Hue::Cyan),
    ("vue", Hue::Green),
    ("webp", Hue::Magenta),
    ("xml", Hue::Red),
    ("yaml", Hue::Magenta),
    ("yml", Hue::Magenta),
    ("zig", Hue::Yellow),
    ("zsh", Hue::Green),
    // keep-sorted end
];

/// Whole file names, lowercase, for files known by name rather than by an
/// extension.
const NAMES: &[(&str, Hue)] = &[
    // keep-sorted start
    ("dockerfile", Hue::Cyan),
    ("justfile", Hue::Cyan),
    ("makefile", Hue::Cyan),
    // keep-sorted end
];

/// The hue for a file named `name`, or `None` for a kind the tree leaves
/// plain, such as a lockfile or a dotfile.
pub(crate) fn hue(name: &str) -> Option<Hue> {
    let lower = name.to_ascii_lowercase();
    let find = |table: &[(&str, Hue)], key: &str| {
        table
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, hue)| *hue)
    };
    if let Some(hue) = find(NAMES, &lower) {
        return Some(hue);
    }
    let (stem, extension) = lower.rsplit_once('.')?;
    // `.gitignore` is a dotfile, not a file of kind "gitignore".
    if stem.is_empty() {
        return None;
    }
    find(EXTENSIONS, extension)
}

#[cfg(test)]
mod tests;
