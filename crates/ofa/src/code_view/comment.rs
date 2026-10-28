//! The line comment each kind of file uses, for Toggle Comment. A kind with
//! only block comments, such as HTML or CSS, has none, and the command does
//! nothing there.

/// Extensions, lowercase, and their line comment.
const EXTENSIONS: &[(&str, &str)] = &[
    // keep-sorted start
    ("bash", "#"),
    ("c", "//"),
    ("cc", "//"),
    ("cjs", "//"),
    ("clj", ";"),
    ("conf", "#"),
    ("cpp", "//"),
    ("cs", "//"),
    ("cts", "//"),
    ("dart", "//"),
    ("el", ";"),
    ("ex", "#"),
    ("exs", "#"),
    ("fish", "#"),
    ("go", "//"),
    ("h", "//"),
    ("hpp", "//"),
    ("hs", "--"),
    ("ini", ";"),
    ("java", "//"),
    ("js", "//"),
    ("jsonc", "//"),
    ("jsx", "//"),
    ("kt", "//"),
    ("kts", "//"),
    ("lua", "--"),
    ("mjs", "//"),
    ("mts", "//"),
    ("nix", "#"),
    ("php", "//"),
    ("pl", "#"),
    ("ps1", "#"),
    ("py", "#"),
    ("pyi", "#"),
    ("r", "#"),
    ("rb", "#"),
    ("rs", "//"),
    ("scala", "//"),
    ("scss", "//"),
    ("sh", "#"),
    ("sql", "--"),
    ("swift", "//"),
    ("tex", "%"),
    ("toml", "#"),
    ("ts", "//"),
    ("tsx", "//"),
    ("vim", "\""),
    ("yaml", "#"),
    ("yml", "#"),
    ("zig", "//"),
    ("zsh", "#"),
    // keep-sorted end
];

/// Whole file names, lowercase, for files known by name.
const NAMES: &[(&str, &str)] = &[
    // keep-sorted start
    ("dockerfile", "#"),
    ("justfile", "#"),
    ("makefile", "#"),
    // keep-sorted end
];

/// The line comment for a file named `name`, if its kind has one.
pub(crate) fn prefix(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let find = |table: &[(&'static str, &'static str)], key: &str| {
        table
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, prefix)| *prefix)
    };
    find(NAMES, &lower).or_else(|| {
        let (stem, extension) = lower.rsplit_once('.')?;
        (!stem.is_empty())
            .then(|| find(EXTENSIONS, extension))
            .flatten()
    })
}

#[cfg(test)]
mod tests;
