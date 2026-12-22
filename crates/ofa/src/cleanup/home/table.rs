//! The home groups and what each one offers, in the order they are shown.
//! The order is what users see, so the table is not kept sorted.

use super::{ItemKind, Scope};

/// The folder a source's path starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) enum Base {
    // keep-sorted start
    Cache,
    Cargo,
    Config,
    Data,
    Go,
    Gradle,
    Home,
    Npm,
    Pip,
    Rustup,
    State,
    Tmp,
    VarTmp,
    // keep-sorted end
}

/// A program whose running keeps a source's entries unticked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) enum Running {
    /// Any argument contains this text, such as a Java main class.
    Contains(&'static str),
    /// The process is named this, or an argument's file name is this: a
    /// script run by an interpreter shows up as the interpreter.
    Program(&'static str),
}

/// How a source finds its entries under its base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) enum Find {
    /// This path under the base; a `*` component stands for each folder
    /// there.
    At(&'static str),
    /// The base itself, a cache folder the environment may name; its
    /// parent is the root it must stay under.
    Itself,
    /// The Trash at the top of each local mount other than the home
    /// folder's.
    MountTrash,
    /// Each child of the base that no other source names. Never ticked.
    Others,
    /// Snap leftovers in the user's folder.
    Snap(SnapFind),
    /// Each top-level entry the user owns whose whole tree is older than
    /// [`super::OLD`] and holds no socket or FIFO.
    Temp,
    /// Each Rust toolchain that is neither rustup's default nor an
    /// override.
    Toolchains,
}

/// Which snap leftovers a [`Find::Snap`] source lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) enum SnapFind {
    /// App caches: `common/.cache`, and `REV/.cache` for a mounted `REV`.
    Caches,
    /// The data of each revision snapd no longer mounts.
    OldRevisions,
}

/// What a folder must hold to start ticked, so a folder the environment
/// names is shown to be the tool's own cache before it is picked for the
/// user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) enum Marker {
    /// Every one of these names is in it.
    All(&'static [&'static str]),
    /// At least one of these names is in it.
    Any(&'static [&'static str]),
    /// Nothing: where it is says what it is.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Source {
    pub(in crate::cleanup) base: Base,
    pub(in crate::cleanup) find: Find,
    pub(in crate::cleanup) kind: ItemKind,
    /// Without it an entry is still offered, unticked.
    pub(in crate::cleanup) marker: Marker,
    /// What its entries are called; one found through a `*` adds the
    /// folders it matched.
    pub(in crate::cleanup) name: &'static str,
    pub(in crate::cleanup) running: &'static [Running],
    pub(in crate::cleanup) scope: Scope,
    /// Starts ticked unless one of `running` runs.
    pub(in crate::cleanup) ticked: bool,
}

/// A source of `kind` removed whole, ticked unless `running` runs.
const fn whole(
    kind: ItemKind,
    name: &'static str,
    base: Base,
    find: Find,
    running: &'static [Running],
) -> Source {
    Source {
        base,
        find,
        kind,
        marker: Marker::None,
        name,
        running,
        scope: Scope::Whole,
        ticked: true,
    }
}

const fn dev(name: &'static str, base: Base, find: Find, running: &'static [Running]) -> Source {
    whole(ItemKind::DevCache, name, base, find, running)
}

const fn app(name: &'static str, find: Find, running: &'static [Running]) -> Source {
    whole(ItemKind::AppCache, name, Base::Cache, find, running)
}

const fn ide(name: &'static str, base: Base, find: Find, running: &'static [Running]) -> Source {
    whole(ItemKind::IdeCache, name, base, find, running)
}

const CARGO: &[Running] = &[Running::Program("cargo"), Running::Program("rustc")];
const CHROME: &[Running] = &[
    Running::Program("chrome"),
    Running::Program("google-chrome"),
];
const CHROMIUM: &[Running] = &[
    Running::Program("chromium"),
    Running::Program("chromium-browser"),
];
const COMPOSER: &[Running] = &[Running::Program("composer")];
const FIREFOX: &[Running] = &[Running::Program("firefox"), Running::Program("firefox-bin")];
/// Every JetBrains IDE runs a Java main class in this package, started
/// by its launcher.
const JETBRAINS: &[Running] = &[
    Running::Contains("com.intellij"),
    Running::Program("clion"),
    Running::Program("datagrip"),
    Running::Program("goland"),
    Running::Program("idea"),
    Running::Program("phpstorm"),
    Running::Program("pycharm"),
    Running::Program("rider"),
    Running::Program("rubymine"),
    Running::Program("rustrover"),
    Running::Program("webstorm"),
];
/// Plain `node` is not npm: Claude Code and VS Code run as it too.
const NPM: &[Running] = &[Running::Program("npm"), Running::Program("npm-cli.js")];
/// Its browsers run from inside the cache, under any program name.
const PNPM: &[Running] = &[Running::Program("pnpm"), Running::Program("pnpm.cjs")];
const POETRY: &[Running] = &[Running::Program("poetry")];
/// Running a toolchain runs one of these, from inside it.
pub(in crate::cleanup) const TOOLCHAINS: &[Running] = &[
    Running::Program("cargo"),
    Running::Program("rustc"),
    Running::Program("rustup"),
];
const UV: &[Running] = &[Running::Program("uv")];
const VS_CODE: &[Running] = &[Running::Program("code")];

/// The old entries of `/tmp`, never ticked.
const TEMP: Source = Source {
    base: Base::Tmp,
    find: Find::Temp,
    kind: ItemKind::TempEntry,
    marker: Marker::None,
    name: "",
    running: &[],
    scope: Scope::Temp,
    ticked: false,
};

/// A log source: never ticked, so the user picks logs by hand.
const fn log(name: &'static str, base: Base, find: Find, scope: Scope) -> Source {
    Source {
        scope,
        ticked: false,
        ..whole(ItemKind::UserLog, name, base, find, &[])
    }
}

/// The groups, each a run of sources: dev tool caches, app caches, Trash
/// and old temp files, logs, IDE and agent caches.
pub(in crate::cleanup) const HOME_GROUPS: &[&[Source]] = &[
    &[
        dev(
            "cargo registry cache",
            Base::Cargo,
            Find::At("registry/cache"),
            CARGO,
        ),
        dev(
            "cargo registry sources",
            Base::Cargo,
            Find::At("registry/src"),
            CARGO,
        ),
        dev(
            "cargo git checkouts",
            Base::Cargo,
            Find::At("git/checkouts"),
            CARGO,
        ),
        // A project may pin a toolchain that is not the default, and each
        // is slow to download again, so none starts ticked.
        Source {
            scope: Scope::Toolchain,
            ticked: false,
            ..dev("Rust toolchain", Base::Rustup, Find::Toolchains, TOOLCHAINS)
        },
        dev("npm", Base::Npm, Find::At("_cacache"), NPM),
        dev(
            "yarn",
            Base::Cache,
            Find::At("yarn"),
            &[Running::Program("yarn"), Running::Program("yarn.js")],
        ),
        Source {
            marker: Marker::Any(&["http", "http-v2", "wheels"]),
            ..dev(
                "pip",
                Base::Pip,
                Find::Itself,
                &[Running::Program("pip"), Running::Program("pip3")],
            )
        },
        dev(
            "gradle",
            Base::Gradle,
            Find::At("caches"),
            &[Running::Contains("GradleDaemon")],
        ),
        // Maven never expires what it downloads, so the whole repository
        // goes; that is costly to fetch again, so it starts unticked.
        Source {
            ticked: false,
            ..dev(
                "maven",
                Base::Home,
                Find::At(".m2/repository"),
                &[
                    Running::Contains("org.codehaus.plexus.classworlds"),
                    Running::Program("mvn"),
                ],
            )
        },
        Source {
            marker: Marker::All(&["README", "trim.txt"]),
            ..dev("go", Base::Go, Find::Itself, &[Running::Program("go")])
        },
        // Installed packages link to the store's files, so it starts
        // unticked; the marker only shows it is pnpm's own.
        Source {
            marker: Marker::Any(&["v3", "v10", "v11"]),
            ticked: false,
            ..dev(super::PNPM_STORE, Base::Data, Find::At("pnpm/store"), PNPM)
        },
        dev("pnpm metadata", Base::Cache, Find::At("pnpm"), PNPM),
        Source {
            marker: Marker::All(&["CACHEDIR.TAG"]),
            ..dev("uv", Base::Cache, Find::At("uv"), UV)
        },
        // Never `pypoetry/virtualenvs`: those hold what the user installed.
        dev(
            "poetry cache",
            Base::Cache,
            Find::At("pypoetry/cache"),
            POETRY,
        ),
        dev(
            "poetry artifacts",
            Base::Cache,
            Find::At("pypoetry/artifacts"),
            POETRY,
        ),
        Source {
            marker: Marker::Any(&["repo", "files"]),
            ..dev("composer", Base::Cache, Find::At("composer"), COMPOSER)
        },
        // Compiler caches and test browsers are slow to fill again. They
        // never start ticked, so no running program is looked for.
        Source {
            ticked: false,
            ..dev("ccache", Base::Cache, Find::At("ccache"), &[])
        },
        Source {
            ticked: false,
            ..dev("sccache", Base::Cache, Find::At("sccache"), &[])
        },
        Source {
            ticked: false,
            ..dev(
                super::PLAYWRIGHT_BROWSERS,
                Base::Cache,
                Find::At("ms-playwright"),
                &[],
            )
        },
        Source {
            ticked: false,
            ..dev("Cypress", Base::Cache, Find::At("Cypress"), &[])
        },
    ],
    &[
        app("thumbnails", Find::At("thumbnails"), &[]),
        app("fontconfig", Find::At("fontconfig"), &[]),
        app("mesa_shader_cache", Find::At("mesa_shader_cache"), &[]),
        app("Chrome", Find::At("google-chrome/*/Cache"), CHROME),
        app("Firefox", Find::At("mozilla/firefox/*/cache2"), FIREFOX),
        app("Chromium", Find::At("chromium/*/Cache"), CHROMIUM),
        Source {
            base: Base::Home,
            ticked: false,
            ..app("flatpak cache", Find::At(".var/app/*/cache"), &[])
        },
        Source {
            base: Base::Home,
            ticked: false,
            ..app("snap cache", Find::Snap(SnapFind::Caches), &[])
        },
        // The phone never picks these: the data may be the user's own.
        Source {
            base: Base::Home,
            kind: ItemKind::SnapUserData,
            scope: Scope::OldRevision,
            ticked: false,
            ..app("snap data", Find::Snap(SnapFind::OldRevisions), &[])
        },
        Source {
            ticked: false,
            ..app("", Find::Others, &[])
        },
    ],
    &[
        Source {
            base: Base::Data,
            find: Find::At("Trash"),
            kind: ItemKind::Trash,
            marker: Marker::None,
            name: "",
            running: &[],
            scope: Scope::Trash,
            ticked: false,
        },
        TEMP,
        // Each entry is named by its path; the name only tells the rows
        // apart.
        Source {
            base: Base::VarTmp,
            name: "/var/tmp",
            ..TEMP
        },
        // Each entry is named by its mount; the name only tells the rows
        // apart.
        Source {
            base: Base::Home,
            find: Find::MountTrash,
            kind: ItemKind::Trash,
            marker: Marker::None,
            name: "other mounts",
            running: &[],
            scope: Scope::Trash,
            ticked: false,
        },
    ],
    &[
        log(
            "~/.xsession-errors.old",
            Base::Home,
            Find::At(".xsession-errors.old"),
            Scope::Whole,
        ),
        log("state log", Base::State, Find::At("*/log"), Scope::OldFiles),
        log(
            "state logs",
            Base::State,
            Find::At("*/logs"),
            Scope::OldFiles,
        ),
    ],
    &[
        ide(
            "VS Code Cache",
            Base::Config,
            Find::At("Code/Cache"),
            VS_CODE,
        ),
        ide(
            "VS Code CachedData",
            Base::Config,
            Find::At("Code/CachedData"),
            VS_CODE,
        ),
        ide(
            "VS Code CachedExtensionVSIXs",
            Base::Config,
            Find::At("Code/CachedExtensionVSIXs"),
            VS_CODE,
        ),
        ide("VS Code logs", Base::Config, Find::At("Code/logs"), VS_CODE),
        ide(
            "JetBrains caches",
            Base::Cache,
            Find::At("JetBrains/*/caches"),
            JETBRAINS,
        ),
        ide(
            "JetBrains logs",
            Base::Cache,
            Find::At("JetBrains/*/log"),
            JETBRAINS,
        ),
        Source {
            scope: Scope::OldFiles,
            ..ide(
                "Claude Code shell snapshots",
                Base::Home,
                Find::At(".claude/shell-snapshots"),
                &[],
            )
        },
        Source {
            scope: Scope::OldFiles,
            ..ide(
                "Claude Code debug logs",
                Base::Home,
                Find::At(".claude/debug"),
                &[],
            )
        },
    ],
];
