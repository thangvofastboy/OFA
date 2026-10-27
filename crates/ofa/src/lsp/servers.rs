//! Which language server a file is for. Each language lists the servers
//! that speak it, in order of preference; the first one installed on the
//! login shell's `PATH` is started, and a language with none installed is
//! edited without one. Nothing is installed for you.

/// A language server and how it is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Server {
    /// The program, found on `PATH`.
    pub(crate) command: &'static str,
    pub(crate) args: &'static [&'static str],
}

/// A language: the id servers know it by, and the servers to try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Language {
    pub(crate) id: &'static str,
    pub(crate) servers: &'static [Server],
}

const RUST: &[Server] = &[Server {
    command: "rust-analyzer",
    args: &[],
}];
const GO: &[Server] = &[Server {
    command: "gopls",
    args: &[],
}];
const TYPESCRIPT: &[Server] = &[Server {
    command: "typescript-language-server",
    args: &["--stdio"],
}];
const PYTHON: &[Server] = &[
    Server {
        command: "pyright-langserver",
        args: &["--stdio"],
    },
    Server {
        command: "basedpyright-langserver",
        args: &["--stdio"],
    },
    Server {
        command: "pylsp",
        args: &[],
    },
];
const C: &[Server] = &[Server {
    command: "clangd",
    args: &[],
}];
const ZIG: &[Server] = &[Server {
    command: "zls",
    args: &[],
}];
const LUA: &[Server] = &[Server {
    command: "lua-language-server",
    args: &[],
}];

/// Extensions, lowercase, the language id servers know, and its servers.
const EXTENSIONS: &[(&str, &str, &[Server])] = &[
    // keep-sorted start
    ("c", "c", C),
    ("cc", "cpp", C),
    ("cjs", "javascript", TYPESCRIPT),
    ("cpp", "cpp", C),
    ("cts", "typescript", TYPESCRIPT),
    ("cxx", "cpp", C),
    ("go", "go", GO),
    ("h", "c", C),
    ("hpp", "cpp", C),
    ("js", "javascript", TYPESCRIPT),
    ("jsx", "javascriptreact", TYPESCRIPT),
    ("lua", "lua", LUA),
    ("mjs", "javascript", TYPESCRIPT),
    ("mts", "typescript", TYPESCRIPT),
    ("py", "python", PYTHON),
    ("pyi", "python", PYTHON),
    ("rs", "rust", RUST),
    ("ts", "typescript", TYPESCRIPT),
    ("tsx", "typescriptreact", TYPESCRIPT),
    ("zig", "zig", ZIG),
    // keep-sorted end
];

/// The language of a file named `name`, if a server could speak it.
pub(crate) fn language(name: &str) -> Option<Language> {
    let lower = name.to_ascii_lowercase();
    let (stem, extension) = lower.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    EXTENSIONS
        .iter()
        .find(|(known, _, _)| *known == extension)
        .map(|(_, id, servers)| Language { id, servers })
}

/// The first of `language`'s servers that `installed` says is there.
pub(crate) fn pick(language: Language, installed: impl Fn(&str) -> bool) -> Option<Server> {
    language
        .servers
        .iter()
        .find(|server| installed(server.command))
        .copied()
}

/// The folder a server for `file` works in: the nearest one above it
/// holding `.git`, else the file's own folder. Reads the disk: call it off
/// the UI thread.
pub(crate) fn root(file: &std::path::Path) -> Option<std::path::PathBuf> {
    let folder = file.parent()?;
    let found = folder
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(folder);
    Some(found.to_owned())
}

#[cfg(test)]
mod tests;
