//! The app's companies and the one it works for, as a GPUI global. The
//! choice is saved in `<state dir>/company.json`; the company files and that
//! choice are polled off the UI thread, so an edit in an editor, in
//! Settings, or `ofa company use` takes effect in a running app.
use super::{
    load::{self, Listing},
    model::{Company, DEFAULT_SLUG},
};
use crate::{config::watch, state_file};
use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};

const STATE_FILE: &str = "company.json";
const MAX_STATE_FILE: u64 = 4 * 1024;
const POLL: Duration = Duration::from_secs(1);

/// Between looks at the company files: [`POLL`], stretched by power saver.
/// Not by the windows being behind: autopilot and alerts follow the policy
/// these files hold while no window is in front.
pub(super) fn watch_wait(profile: crate::power::Profile) -> Duration {
    profile.scale(POLL)
}

/// The saved choice. `None` or an unknown slug is the implicit company.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Saved {
    pub(crate) company: Option<String>,
}

/// Where the choice is saved.
pub(crate) fn state_path() -> Option<PathBuf> {
    crate::preferences::state_dir().map(|dir| dir.join(STATE_FILE))
}

/// The saved choice at `path`; a missing or damaged file is no choice.
pub(crate) fn read_choice(path: &Path) -> Option<String> {
    let bytes = state_file::read(path, MAX_STATE_FILE).ok()??;
    serde_json::from_slice::<Saved>(&bytes)
        .ok()?
        .company
        .filter(|slug| slug != DEFAULT_SLUG)
}

/// Saves `slug` as the choice. Blocking: run it off the UI thread.
pub(crate) fn write_choice(path: &Path, slug: Option<&str>) -> crate::Result<()> {
    state_file::write(
        path,
        &Saved {
            company: slug.filter(|slug| *slug != DEFAULT_SLUG).map(str::to_owned),
        },
    )
}

fn implicit() -> Arc<Company> {
    static IMPLICIT: OnceLock<Arc<Company>> = OnceLock::new();
    IMPLICIT
        .get_or_init(|| Arc::new(Company::implicit()))
        .clone()
}

/// What one poll read: the company files and the saved choice.
struct Sample {
    listing: Listing,
    choice: Option<String>,
}

#[derive(Clone, Debug)]
struct Paths {
    dir: PathBuf,
    state: PathBuf,
}

impl Paths {
    fn find() -> Option<Self> {
        Some(Self {
            dir: load::directory().ok()?,
            state: state_path()?,
        })
    }

    fn read(&self) -> Sample {
        Sample {
            listing: load::load_all(&self.dir),
            choice: read_choice(&self.state),
        }
    }

    /// One value for every company file and the choice: editing, adding, or
    /// removing any of them changes it.
    fn fingerprint(&self) -> u64 {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .take(load::MAX_COMPANIES * 4)
            .collect();
        files.sort();
        files.push(self.state.clone());
        watch::fingerprint_all(files)
    }
}

/// The app's companies. Fixtures and tests never install one, so they use
/// the implicit company and never read the user's files.
#[derive(Default)]
pub(crate) struct Companies {
    active: Option<Arc<Company>>,
    /// The saved slug; kept when its file is briefly missing or invalid, so
    /// fixing the file brings the choice back.
    choice: Option<String>,
    companies: Vec<Arc<Company>>,
    paths: Option<Paths>,
    /// Choice writes not yet on disk; a poll keeps the in-memory choice
    /// until they land, so it never reads back an older one.
    pending_writes: usize,
    /// Why company files were skipped, as the interface shows it.
    skipped: Vec<String>,
}

impl Global for Companies {}

impl Companies {
    /// Reads the user's companies. Called before GPUI starts, as the other
    /// state files are, by the normal app only.
    pub(crate) fn load() -> Self {
        let Some(paths) = Paths::find() else {
            return Self::default();
        };
        let mut companies = Self {
            paths: Some(paths.clone()),
            ..Self::default()
        };
        companies.apply(paths.read());
        companies
    }

    fn apply(&mut self, sample: Sample) {
        if self.pending_writes == 0 {
            self.choice = sample.choice;
        }
        self.companies = sample.listing.companies.into_iter().map(Arc::new).collect();
        self.skipped = sample
            .listing
            .skipped
            .iter()
            .map(|error| super::describe(error))
            .collect();
        self.resolve();
    }

    fn resolve(&mut self) {
        self.active = self.choice.as_deref().and_then(|slug| {
            self.companies
                .iter()
                .find(|company| company.slug == slug)
                .cloned()
        });
    }

    /// Installs these companies and, when they came from the user's files,
    /// starts following changes to them.
    pub(crate) fn install(self, cx: &mut App) {
        let paths = self.paths.clone();
        cx.set_global(self);
        let Some(paths) = paths else {
            return;
        };
        cx.spawn(async move |cx| {
            let mut watch = watch::Watch::<u64>::default();
            loop {
                let wait = watch_wait(crate::power::profile());
                cx.background_executor().timer(wait).await;
                let sampled = paths.clone();
                let sample = cx
                    .background_executor()
                    .spawn(async move { sampled.fingerprint() })
                    .await;
                if !watch.observe(sample) {
                    continue;
                }
                let reading = paths.clone();
                let read = cx
                    .background_executor()
                    .spawn(async move { reading.read() })
                    .await;
                watch.accept(sample);
                cx.update(|cx| {
                    cx.global_mut::<Self>().apply(read);
                    cx.refresh_windows();
                });
            }
        })
        .detach();
    }

    /// Reads the files again now, as after an edit made in Settings.
    pub(crate) fn reload(cx: &mut App) {
        let Some(paths) = cx.try_global::<Self>().and_then(|this| this.paths.clone()) else {
            return;
        };
        let read = cx.background_executor().spawn(async move { paths.read() });
        cx.spawn(async move |cx| {
            let read = read.await;
            cx.update(|cx| {
                cx.global_mut::<Self>().apply(read);
                cx.refresh_windows();
            });
        })
        .detach();
    }

    /// Works for the company `slug` from now on (the implicit one for
    /// [`DEFAULT_SLUG`]), and saves the choice off the UI thread.
    pub(crate) fn choose(slug: &str, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let this = cx.global_mut::<Self>();
        this.choice = (slug != DEFAULT_SLUG).then(|| slug.to_owned());
        this.resolve();
        cx.refresh_windows();
        let this = cx.global_mut::<Self>();
        let Some(path) = this.paths.as_ref().map(|paths| paths.state.clone()) else {
            return;
        };
        this.pending_writes += 1;
        let choice = this.choice.clone();
        let write = cx
            .background_executor()
            .spawn(async move { write_choice(&path, choice.as_deref()) });
        cx.spawn(async move |cx| {
            if let Err(error) = write.await {
                tracing::warn!(%error, "Cannot save the chosen company");
            }
            cx.update(|cx| {
                let this = cx.global_mut::<Self>();
                this.pending_writes = this.pending_writes.saturating_sub(1);
            });
        })
        .detach();
    }

    /// The company directory, when the app follows the user's files.
    pub(crate) fn directory(cx: &App) -> Option<PathBuf> {
        cx.try_global::<Self>()?
            .paths
            .as_ref()
            .map(|paths| paths.dir.clone())
    }
}

/// The company the app works for: the chosen one, or the implicit one.
pub(crate) fn active(cx: &App) -> Arc<Company> {
    cx.try_global::<Companies>()
        .and_then(|this| this.active.clone())
        .unwrap_or_else(implicit)
}

/// The implicit company, then every loaded one by slug.
pub(crate) fn all(cx: &App) -> Vec<Arc<Company>> {
    std::iter::once(implicit())
        .chain(
            cx.try_global::<Companies>()
                .into_iter()
                .flat_map(|this| this.companies.iter().cloned()),
        )
        .collect()
}

/// Why company files were skipped, for Settings to show.
pub(crate) fn skipped(cx: &App) -> Vec<String> {
    cx.try_global::<Companies>()
        .map(|this| this.skipped.clone())
        .unwrap_or_default()
}

#[cfg(test)]
impl Companies {
    /// Companies as a test sets them up, with no files behind them.
    pub(crate) fn fixture(companies: Vec<Company>, choice: Option<&str>) -> Self {
        let mut this = Self {
            choice: choice.map(str::to_owned),
            companies: companies.into_iter().map(Arc::new).collect(),
            ..Self::default()
        };
        this.resolve();
        this
    }

    /// The companies in `dir`, as the app reads them, so a test can write
    /// and read real company files without the user's.
    pub(crate) fn fixture_in(dir: &Path) -> Self {
        let paths = Paths {
            dir: dir.to_owned(),
            state: dir.join("company.json"),
        };
        let mut this = Self {
            paths: Some(paths.clone()),
            ..Self::default()
        };
        this.apply(paths.read());
        this
    }
}

/// The active company's repository rules that name a Linear team.
pub(crate) fn tracker_rules(cx: &App) -> Vec<super::RepoRule> {
    active(cx)
        .repos
        .iter()
        .filter(|rule| rule.linear_team.is_some())
        .cloned()
        .collect()
}
