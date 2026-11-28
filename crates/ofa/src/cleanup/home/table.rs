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
    Tmp,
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
    /// Each child of the base that no other source names. Never ticked.
    Others,
    /// Each top-level entry the user owns whose whole tree is older than
    /// [`super::OLD`] and holds no socket or FIFO.
    Temp,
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
const VS_CODE: &[Running] = &[Running::Program("code")];

/// The groups, each a run of sources: dev tool caches, app caches, Trash
/// and old temp files, IDE and agent caches.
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
    ],
    &[
        app("thumbnails", Find::At("thumbnails"), &[]),
        app("fontconfig", Find::At("fontconfig"), &[]),
        app("mesa_shader_cache", Find::At("mesa_shader_cache"), &[]),
        app("Chrome", Find::At("google-chrome/*/Cache"), CHROME),
        app("Firefox", Find::At("mozilla/firefox/*/cache2"), FIREFOX),
        app("Chromium", Find::At("chromium/*/Cache"), CHROMIUM),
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
        Source {
            base: Base::Tmp,
            find: Find::Temp,
            kind: ItemKind::TempEntry,
            marker: Marker::None,
            name: "",
            running: &[],
            scope: Scope::Temp,
            ticked: false,
        },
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
