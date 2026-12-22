//! Where each group's folders are, read from the environment once when a
//! scan starts. A variable that is unset, empty, or relative is ignored,
//! as the XDG base directory rules say, and its default is used instead.

use super::{Error, table::Base};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Dirs {
    /// `$XDG_CACHE_HOME`, or `~/.cache`.
    pub(in crate::cleanup) cache: PathBuf,
    /// `$CARGO_HOME`, or `~/.cargo`.
    pub(in crate::cleanup) cargo: PathBuf,
    /// `$XDG_CONFIG_HOME`, or `~/.config`.
    pub(in crate::cleanup) config: PathBuf,
    /// `$XDG_DATA_HOME`, or `~/.local/share`.
    pub(in crate::cleanup) data: PathBuf,
    /// `$GOCACHE`, or `go-build` in the cache folder.
    pub(in crate::cleanup) go: PathBuf,
    /// `$GRADLE_USER_HOME`, or `~/.gradle`.
    pub(in crate::cleanup) gradle: PathBuf,
    pub(in crate::cleanup) home: PathBuf,
    /// `$npm_config_cache`, or `~/.npm`; its `_cacache` is the entry.
    pub(in crate::cleanup) npm: PathBuf,
    /// The user whose temp entries are offered and whose named caches
    /// start ticked: who this app runs as, but in tests.
    pub(in crate::cleanup) owner: u32,
    /// `$PIP_CACHE_DIR`, or `pip` in the cache folder.
    pub(in crate::cleanup) pip: PathBuf,
    /// Where running processes are listed; `/proc` but in tests.
    pub(in crate::cleanup) proc: PathBuf,
    /// `$RUSTUP_HOME`, or `~/.rustup`.
    pub(in crate::cleanup) rustup: PathBuf,
    /// `$XDG_STATE_HOME`, or `~/.local/state`.
    pub(in crate::cleanup) state: PathBuf,
    /// The temp folder whose old entries are offered; `/tmp` but in tests.
    pub(in crate::cleanup) tmp: PathBuf,
    /// The other temp folder whose old entries are offered; `/var/tmp` but
    /// in tests.
    pub(in crate::cleanup) var_tmp: PathBuf,
    /// `$XAUTHORITY`, the display's key, which is never offered even when
    /// it sits old in the temp folder.
    pub(in crate::cleanup) xauthority: Option<PathBuf>,
}

impl Dirs {
    /// The folders `var` names. Without an absolute `HOME` there is no
    /// home group to scan.
    pub(in crate::cleanup) fn from_env(
        var: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, Error> {
        let absolute = |name: &str| {
            var(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let home = absolute("HOME").ok_or(Error::NoHome)?;
        let cache = absolute("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
        Ok(Self {
            cargo: absolute("CARGO_HOME").unwrap_or_else(|| home.join(".cargo")),
            config: absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
            data: absolute("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
            go: absolute("GOCACHE").unwrap_or_else(|| cache.join("go-build")),
            gradle: absolute("GRADLE_USER_HOME").unwrap_or_else(|| home.join(".gradle")),
            npm: absolute("npm_config_cache")
                .or_else(|| absolute("NPM_CONFIG_CACHE"))
                .unwrap_or_else(|| home.join(".npm")),
            owner: rustix::process::geteuid().as_raw(),
            pip: absolute("PIP_CACHE_DIR").unwrap_or_else(|| cache.join("pip")),
            proc: PathBuf::from("/proc"),
            rustup: absolute("RUSTUP_HOME").unwrap_or_else(|| home.join(".rustup")),
            state: absolute("XDG_STATE_HOME").unwrap_or_else(|| home.join(".local/state")),
            tmp: PathBuf::from("/tmp"),
            var_tmp: PathBuf::from("/var/tmp"),
            xauthority: absolute("XAUTHORITY"),
            cache,
            home,
        })
    }

    pub(super) fn base(&self, base: Base) -> &Path {
        match base {
            Base::Cache => &self.cache,
            Base::Cargo => &self.cargo,
            Base::Config => &self.config,
            Base::Data => &self.data,
            Base::Go => &self.go,
            Base::Gradle => &self.gradle,
            Base::Home => &self.home,
            Base::Npm => &self.npm,
            Base::Pip => &self.pip,
            Base::Rustup => &self.rustup,
            Base::State => &self.state,
            Base::Tmp => &self.tmp,
            Base::VarTmp => &self.var_tmp,
        }
    }

    /// The folders an entry must never be or hold: removing it would take
    /// the home folder or a whole group root with it. `pip` and `go` are
    /// left out, since those are themselves entries.
    pub(in crate::cleanup) fn protected(&self) -> [&Path; 11] {
        [
            &self.cache,
            &self.cargo,
            &self.config,
            &self.data,
            &self.gradle,
            &self.home,
            &self.npm,
            &self.rustup,
            &self.state,
            &self.tmp,
            &self.var_tmp,
        ]
    }
}
