//! A command line read as what it runs: argv0's basename, or the script
//! or module an interpreter runs, and the arguments after it. Untrusted
//! text: anything unclear reads as no program.

use Needs::{Any, First, Flag};
use std::path::Path;

/// What a process's argument must be for a row to match.
#[derive(Clone, Copy, Debug)]
pub(super) enum Needs {
    Any,
    /// Its first argument that is not an option is one of these.
    First(&'static [&'static str]),
    /// One of its arguments is one of these options, alone or with `=`.
    Flag(&'static [&'static str]),
}

/// Package managers whose dev scripts start a server.
const PACKAGE_MANAGERS: &[&str] = &["bun", "npm", "npm-cli", "pnpm", "yarn"];
const DEV_SCRIPTS: &[&str] = &["dev", "serve", "start", "watch"];
/// Programs that run a package by name.
const PACKAGE_RUNNERS: &[(&str, Option<&str>)] = &[
    ("bunx", None),
    ("npm", Some("exec")),
    ("npx", None),
    ("pnpm", Some("dlx")),
    ("uvx", None),
];
/// What ends an argument cut at the bound (`facts::bounded_argv`).
pub(super) const CUT: char = '…';
/// Script extensions dropped from a script's name.
const SCRIPT_EXTENSIONS: &[&str] = &["cjs", "js", "mjs", "mts", "py", "ts"];

/// The command line as words. A process that rewrote its title (Node's
/// `process.title`, Puma) shows one argument holding the whole line.
/// `None` when any word holds a control character.
pub(super) fn words(argv: &[String]) -> Option<Vec<&str>> {
    // Checked before a title is split, which would drop tabs and newlines.
    let clean = argv.iter().all(|arg| !arg.chars().any(char::is_control));
    let words: Vec<&str> = match argv {
        [line] if line.contains(' ') => line.split(' ').filter(|w| !w.is_empty()).collect(),
        _ => argv.iter().map(String::as_str).collect(),
    };
    (clean && !words.is_empty()).then_some(words)
}

pub(super) fn basename(path: &str) -> &str {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    name.strip_prefix('-').unwrap_or(name)
}

fn is_interpreter(name: &str) -> bool {
    matches!(name, "bun" | "deno" | "node" | "nodejs" | "php" | "ruby")
        || name
            .strip_prefix("python")
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// A command line split into what it runs and the arguments after it.
pub(super) struct Command<'a> {
    /// argv0's basename, before any interpreter is looked through.
    first: &'a str,
    /// The words after argv0.
    after: &'a [&'a str],
    /// The program: the script or module an interpreter runs, else argv0.
    path: &'a str,
    rest: &'a [&'a str],
}

impl<'a> Command<'a> {
    /// `None` when the program word was cut at the argument bound: its
    /// start alone would match a prefix rule.
    pub(super) fn of(words: &'a [&'a str]) -> Option<Self> {
        let command = Self::read(words)?;
        (!command.path.ends_with(CUT)).then_some(command)
    }

    fn read(words: &'a [&'a str]) -> Option<Self> {
        let (argv0, after) = words.split_first()?;
        let first = basename(argv0);
        let mut command = Self {
            first,
            after,
            path: argv0,
            rest: after,
        };
        if !is_interpreter(first) {
            return Some(command);
        }
        let deno_run = first == "deno" && after.first() == Some(&"run");
        let skip = usize::from(deno_run || (first == "bun" && after.first() == Some(&"run")));
        let mut index = skip;
        while let Some(word) = after.get(index) {
            if *word == "-m" && first.starts_with("python") {
                let module = after.get(index + 1)?;
                command.path = module;
                command.rest = &after[index + 2..];
                return Some(command);
            }
            if !word.starts_with('-') {
                command.path = word;
                command.rest = &after[index + 1..];
                return Some(command);
            }
            index += 1;
        }
        // An interpreter running nothing named, such as a bare `node`.
        command.path = "";
        command.rest = &[];
        Some(command)
    }

    pub(super) fn program(&self) -> Program<'a> {
        let base = basename(self.path);
        let name = match base.rsplit_once('.') {
            Some((stem, extension)) if SCRIPT_EXTENSIONS.contains(&extension) => stem,
            _ => base,
        };
        Program {
            base,
            name,
            rest: self.rest,
        }
    }

    /// `npm run dev`, `pnpm dev`, and the like. `bun` is also an
    /// interpreter, so a package manager is first looked for as argv0.
    pub(super) fn dev_script(&self) -> bool {
        let program = self.program();
        let rest = if PACKAGE_MANAGERS.contains(&self.first) {
            self.after
        } else if PACKAGE_MANAGERS.contains(&program.name) {
            program.rest
        } else {
            return false;
        };
        let script = match rest {
            ["run", script, ..] | [script, ..] => script,
            [] => return false,
        };
        DEV_SCRIPTS.contains(script)
    }

    pub(super) fn php_server(&self) -> bool {
        self.first == "php" && self.after.first() == Some(&"-S")
    }

    /// A Rust test binary: `target/<profile>/deps/…`, or with a target
    /// triple, `target/<triple>/<profile>/deps/…`.
    pub(super) fn test_binary(&self) -> bool {
        let names: Vec<Option<&str>> = Path::new(self.path)
            .ancestors()
            .skip(1)
            .take(4)
            .map(|path| path.file_name().and_then(|name| name.to_str()))
            .collect();
        // The folder above `deps` is the profile; `target` is above it,
        // or above a target triple.
        match names.as_slice() {
            [Some("deps"), _, above @ ..] => above.contains(&Some("target")),
            _ => false,
        }
    }

    pub(super) fn mcp_server(&self) -> bool {
        let program = self.program();
        if mcp_name(program.name) || in_mcp_package(self.path) {
            return true;
        }
        PACKAGE_RUNNERS.iter().any(|(runner, verb)| {
            let after = match verb {
                Some(verb) if program.name == *runner && program.rest.first() == Some(verb) => {
                    &program.rest[1..]
                }
                None if program.name == *runner => program.rest,
                _ => return false,
            };
            after
                .iter()
                .find(|word| !word.starts_with('-'))
                .is_some_and(|package| mcp_package(package))
        })
    }

    pub(super) fn claude_code(&self) -> bool {
        let segments: Vec<&str> = self.path.split('/').collect();
        segments
            .windows(3)
            .any(|window| window == ["@anthropic-ai", "claude-code", "cli.js"])
    }
}

/// A program's name, with and without its script extension.
pub(super) struct Program<'a> {
    base: &'a str,
    pub(super) name: &'a str,
    rest: &'a [&'a str],
}

impl Program<'_> {
    pub(super) fn is(&self, name: &str) -> bool {
        !name.is_empty() && (self.name == name || self.base == name)
    }

    pub(super) fn needs(&self, needs: Needs) -> bool {
        match needs {
            Any => true,
            First(words) => self
                .rest
                .iter()
                .find(|word| !word.starts_with('-') && !word.starts_with('+'))
                .is_some_and(|word| words.contains(word)),
            Flag(flags) => self.rest.iter().any(|word| {
                let flag = word.split_once('=').map_or(*word, |(flag, _)| flag);
                flags.contains(&flag)
            }),
        }
    }
}

/// `mcp-server-*`, `mcp-*` or `*-mcp`.
fn mcp_name(name: &str) -> bool {
    name.starts_with("mcp-") || name.ends_with("-mcp")
}

/// A package name, with its scope and version: `@modelcontextprotocol/…`
/// or a name [`mcp_name`] accepts.
fn mcp_package(package: &str) -> bool {
    if package.ends_with(CUT) {
        return false;
    }
    let (scope, name) = match package.strip_prefix('@') {
        Some(scoped) => match scoped.split_once('/') {
            Some((scope, name)) => (Some(scope), name),
            None => return false,
        },
        None => (None, package),
    };
    let name = name.split_once('@').map_or(name, |(name, _)| name);
    scope == Some("modelcontextprotocol") || mcp_name(name)
}

/// A script inside an installed MCP package: the folder right after a
/// `node_modules` (and its scope) names the package. Other folders of the
/// path, such as a project's, say nothing.
fn in_mcp_package(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    segments.windows(3).any(|window| match window {
        ["node_modules", scope, name] if scope.starts_with('@') => {
            mcp_package(&format!("{scope}/{name}"))
        }
        ["node_modules", name, _] => mcp_package(name),
        _ => false,
    })
}
