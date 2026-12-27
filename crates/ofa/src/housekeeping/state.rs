//! `<state_dir>/housekeeping.json`: what the user confirmed for automatic
//! clean ups, when each job last ran, and the runs' history.
//!
//! The file fails closed. A missing, torn, oversized or foreign file reads
//! as no consent, so nothing runs on its own until the user confirms again.
//! A file another OFA version wrote is never written over; a broken file of
//! this version is moved aside to `housekeeping.json.bad` by the writer.
//!
//! Every change goes through [`update`], which takes the state lock
//! (`housekeeping.json.lock`), reads the file again, applies the change and
//! replaces the file atomically, so two processes never lose each other's
//! change. All of it blocks: call it off the UI thread.
//!
//! Consent per scope is an `armed` bit and stamps. A scope acts only when
//! its config flag is on and it is armed; any turn-off disarms it, so a flag
//! turned on again by hand or by `ofa config set` waits for a new confirm.
//! Stamps are kept forever and only spare a phone its first-time confirm.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Settings (P3.T8), the scheduler (P5.T10) and the phone (P5.T13) use it"
    )
)]

pub(crate) mod junk;

use junk::JunkConsent;

use super::{JobKind, MAX_RECORD_ITEMS, Record};
use crate::config::{AutoScopes, JunkScopes};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// The file's format; another number is another OFA's file.
pub(crate) const VERSION: u32 = 1;
/// The most bytes read; the writer keeps the file under it.
pub(crate) const MAX_BYTES: u64 = 256 * 1024;
/// Records kept per job kind, newest first.
pub(crate) const MAX_RECORDS: usize = 20;
/// The most characters an item name in a record keeps.
pub(crate) const MAX_ITEM_CHARS: usize = 200;
/// Phone stamps kept per scope, the newest by stamp time.
pub(crate) const MAX_PHONES: usize = 32;

/// Why the housekeeping state refused a change.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Turn Docker stopping on in Settings > Clean up on the computer")]
    DockerSettingsOnly,
    #[error("The automatic clean up state was written by another OFA version")]
    OtherVersion,
    #[error("Turn SSH devices on in Settings > Clean up on the computer")]
    SshSettingsOnly,
    // keep-sorted end
}

/// An automatic clean up the user confirms on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    // keep-sorted start
    AfterScan,
    Schedule,
    Ssh,
    // keep-sorted end
}

impl Scope {
    pub(crate) const ALL: [Self; 3] = [Self::AfterScan, Self::Schedule, Self::Ssh];

    fn of(self, scopes: AutoScopes) -> bool {
        match self {
            Self::AfterScan => scopes.after_scan,
            Self::Schedule => scopes.schedule,
            Self::Ssh => scopes.ssh,
        }
    }
}

/// The scopes for which `has` holds.
fn scopes_where(has: impl Fn(Scope) -> bool) -> AutoScopes {
    AutoScopes {
        after_scan: has(Scope::AfterScan),
        schedule: has(Scope::Schedule),
        ssh: has(Scope::Ssh),
    }
}

/// Who confirmed a scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Granter {
    /// A paired phone, by its `Device.id`; its name is only for display.
    Phone(String),
    /// The computer's Settings > Clean up.
    Settings,
}

/// What a phone turning a scope on gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PhoneTurnOn {
    /// That phone confirmed it before: armed now.
    Armed,
    /// The phone shows its confirm first.
    NeedsConfirm,
}

/// One scope's consent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Consent {
    pub(crate) armed: bool,
    /// When each phone, by `Device.id`, last confirmed it.
    pub(crate) phones: BTreeMap<String, DateTime<Utc>>,
    /// When Settings last confirmed it.
    pub(crate) settings: Option<DateTime<Utc>>,
}

impl Consent {
    /// `granter` confirmed it: stamped and armed.
    fn stamp(&mut self, granter: &Granter, now: DateTime<Utc>) {
        match granter {
            Granter::Phone(device) => {
                self.phones.insert(device.clone(), now);
            }
            Granter::Settings => self.settings = Some(now),
        }
        self.armed = true;
    }

    /// A phone, by its `Device.id`, turns it on: armed at once only with
    /// that phone's own stamp.
    fn phone_turn_on(&mut self, device: &str) -> PhoneTurnOn {
        if !self.phones.contains_key(device) {
            return PhoneTurnOn::NeedsConfirm;
        }
        self.armed = true;
        PhoneTurnOn::Armed
    }

    /// Disarms it, keeping its stamps. Returns whether it was armed.
    fn disarm(&mut self) -> bool {
        std::mem::replace(&mut self.armed, false)
    }

    /// Keeps the [`MAX_PHONES`] newest phone stamps, so the consent alone
    /// never outgrows the file.
    fn cap_phones(&mut self) {
        if self.phones.len() <= MAX_PHONES {
            return;
        }
        let mut stamps: Vec<(String, DateTime<Utc>)> =
            std::mem::take(&mut self.phones).into_iter().collect();
        // Newest first; a tie keeps the lower id, so the cut is stable.
        stamps.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        stamps.truncate(MAX_PHONES);
        self.phones = stamps.into_iter().collect();
    }
}

/// The file clean up's consent, per scope.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FileConsent {
    pub(crate) after_scan: Consent,
    pub(crate) schedule: Consent,
    /// Settings only: a phone never confirms it.
    pub(crate) ssh: Consent,
}

impl FileConsent {
    fn get(&self, scope: Scope) -> &Consent {
        match scope {
            Scope::AfterScan => &self.after_scan,
            Scope::Schedule => &self.schedule,
            Scope::Ssh => &self.ssh,
        }
    }

    fn get_mut(&mut self, scope: Scope) -> &mut Consent {
        match scope {
            Scope::AfterScan => &mut self.after_scan,
            Scope::Schedule => &mut self.schedule,
            Scope::Ssh => &mut self.ssh,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Consents {
    pub(crate) files: FileConsent,
    /// Junk process clean up's; an OFA without it drops it on a rewrite,
    /// which disarms junk clean up.
    pub(crate) processes: JunkConsent,
}

/// Why a due job did not run; it tries again at the next check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SkipReason {
    // keep-sorted start
    /// Another clean up held the run or the scan.
    Busy,
    /// A clean up waited out its countdown.
    Countdown,
    /// A clean up drawer was open.
    DrawerOpen,
    /// No window was on this machine's verified daemon.
    NoLocalPeer,
    /// On in the config file but not confirmed.
    NotConfirmed,
    OnBattery,
    /// Another OFA process held the run lock.
    OtherProcess,
    /// OFA runs as root, and junk clean up never does.
    RunsAsRoot,
    /// Junk clean up does not run on this platform.
    Unsupported,
    // keep-sorted end
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Skip {
    pub(crate) at: DateTime<Utc>,
    pub(crate) reason: SkipReason,
}

/// When a job kind last ran.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct JobStamps {
    pub(crate) last_attempt: Option<DateTime<Utc>>,
    pub(crate) last_finished: Option<DateTime<Utc>>,
    /// A newer OFA's reason reads as none.
    #[serde(deserialize_with = "lenient_skip")]
    pub(crate) last_skip: Option<Skip>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Jobs {
    pub(crate) files: JobStamps,
    pub(crate) processes: JobStamps,
}

impl Jobs {
    /// The stamps of `kind`'s job.
    pub(crate) fn get(&self, kind: JobKind) -> &JobStamps {
        match kind {
            JobKind::Files => &self.files,
            JobKind::Processes => &self.processes,
        }
    }

    pub(crate) fn get_mut(&mut self, kind: JobKind) -> &mut JobStamps {
        match kind {
            JobKind::Files => &mut self.files,
            JobKind::Processes => &mut self.processes,
        }
    }
}

/// The whole file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    pub(crate) consent: Consents,
    /// Newest first, at most [`MAX_RECORDS`] per kind. A record this OFA
    /// cannot read (a newer kind, trigger or outcome) is left out, never
    /// the whole file.
    #[serde(deserialize_with = "lenient_records")]
    pub(crate) history: Vec<Record>,
    pub(crate) jobs: Jobs,
    pub(crate) version: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            consent: Consents::default(),
            history: Vec::new(),
            jobs: Jobs::default(),
            version: VERSION,
        }
    }
}

/// What reading the file found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Found {
    // keep-sorted start
    /// Torn, oversized, or not this version's shape.
    Bad,
    /// Not there yet.
    Missing,
    Ok,
    /// Another OFA version's file.
    OtherVersion,
    /// There, but it could not be read now (permissions, an I/O error):
    /// left alone, never taken for broken.
    Unreadable,
    // keep-sorted end
}

/// The state as read, and what the file was. Only [`Found::Ok`] carries
/// the file's content; anything else reads as an empty state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) found: Found,
    pub(crate) state: State,
}

impl State {
    /// The scopes that act: on in `scopes`, the effective config, and armed.
    pub(crate) fn active(&self, scopes: AutoScopes) -> AutoScopes {
        scopes_where(|scope| scope.of(scopes) && self.consent.files.get(scope).armed)
    }

    /// The scopes on in the config but not confirmed, which do nothing.
    pub(crate) fn not_confirmed(&self, scopes: AutoScopes) -> AutoScopes {
        scopes_where(|scope| scope.of(scopes) && !self.consent.files.get(scope).armed)
    }

    /// What Settings asks to confirm when the effective config goes from
    /// `before` to `after`: every scope the change turns on, and every scope
    /// on afterwards that is not armed. Whole scopes are compared, so an
    /// `auto_ssh` set while nothing was on is asked about once a run is.
    pub(crate) fn to_confirm(&self, before: AutoScopes, after: AutoScopes) -> AutoScopes {
        let newly = after.newly_on(before);
        let unarmed = self.not_confirmed(after);
        scopes_where(|scope| scope.of(newly) || scope.of(unarmed))
    }

    /// Settings confirmed `scopes`: stamped and armed.
    pub(crate) fn grant_settings(&mut self, scopes: AutoScopes, now: DateTime<Utc>) {
        for scope in Scope::ALL.into_iter().filter(|scope| scope.of(scopes)) {
            self.consent
                .files
                .get_mut(scope)
                .stamp(&Granter::Settings, now);
        }
    }

    /// `granter` confirmed `scope`: stamped and armed. A phone never
    /// confirms SSH devices.
    pub(crate) fn grant(
        &mut self,
        scope: Scope,
        granter: &Granter,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        if scope == Scope::Ssh && matches!(granter, Granter::Phone(_)) {
            return Err(Error::SshSettingsOnly);
        }
        self.consent.files.get_mut(scope).stamp(granter, now);
        Ok(())
    }

    /// A phone, by its `Device.id`, turns `scope` on: armed at once when
    /// that phone confirmed it before, otherwise it confirms first. Another
    /// phone's stamp, or Settings', does not count.
    pub(crate) fn phone_turn_on(
        &mut self,
        scope: Scope,
        device: &str,
    ) -> Result<PhoneTurnOn, Error> {
        if scope == Scope::Ssh {
            return Err(Error::SshSettingsOnly);
        }
        Ok(self.consent.files.get_mut(scope).phone_turn_on(device))
    }

    /// [`Self::follow_config`] and [`Self::follow_junk_config`] in one
    /// change. Returns whether either changed anything.
    pub(crate) fn follow_cleanup(&mut self, files: AutoScopes, junk: JunkScopes) -> bool {
        let files = self.follow_config(files);
        let junk = self.follow_junk_config(junk);
        files || junk
    }

    /// Disarms every scope off in `scopes`, the effective config, keeping
    /// its stamps. Returns whether anything changed.
    pub(crate) fn follow_config(&mut self, scopes: AutoScopes) -> bool {
        let mut changed = false;
        for scope in Scope::ALL.into_iter().filter(|scope| !scope.of(scopes)) {
            changed |= self.consent.files.get_mut(scope).disarm();
        }
        changed
    }

    /// Adds `record` as the newest, keeping [`MAX_RECORDS`] of its kind and
    /// at most [`MAX_RECORD_ITEMS`] names of [`MAX_ITEM_CHARS`] each.
    pub(crate) fn push_record(&mut self, mut record: Record) {
        if record.items.len() > MAX_RECORD_ITEMS {
            record.more = record
                .more
                .saturating_add(record.items.len() - MAX_RECORD_ITEMS);
            record.items.truncate(MAX_RECORD_ITEMS);
        }
        for item in &mut record.items {
            clip(item);
        }
        self.history.insert(0, record);
        self.cap_history();
    }

    /// Keeps each scope's [`MAX_PHONES`] newest phone stamps, file and
    /// junk clean up alike.
    fn cap_phones(&mut self) {
        for scope in Scope::ALL {
            self.consent.files.get_mut(scope).cap_phones();
        }
        self.consent.processes.cap_phones();
    }

    fn cap_history(&mut self) {
        let mut kept = within_cap();
        self.history.retain(|record| kept(record));
    }

    /// The newest [`MAX_RECORDS`] records of each kind, as the writer keeps
    /// them, even from a file edited by hand to hold more.
    pub(crate) fn recent_history(&self) -> impl Iterator<Item = &Record> {
        let mut kept = within_cap();
        self.history.iter().filter(move |record| kept(record))
    }
}

/// Whether each record in turn, newest first, is within its kind's cap.
fn within_cap() -> impl FnMut(&Record) -> bool {
    let mut kept: BTreeMap<u8, usize> = BTreeMap::new();
    move |record| {
        let count = kept.entry(kind_key(record.kind)).or_default();
        *count += 1;
        *count <= MAX_RECORDS
    }
}

fn kind_key(kind: JobKind) -> u8 {
    match kind {
        JobKind::Files => 0,
        JobKind::Processes => 1,
    }
}

fn clip(item: &mut String) {
    if let Some((end, _)) = item.char_indices().nth(MAX_ITEM_CHARS) {
        item.truncate(end);
    }
}

/// `housekeeping.json` in the app's state directory.
pub(crate) fn path() -> crate::Result<PathBuf> {
    crate::preferences::state_dir()
        .map(|dir| dir.join("housekeeping.json"))
        .ok_or(crate::Error::MissingStateRoot)
}

/// `path` with `suffix` after its whole name, never in place of its
/// extension: `housekeeping.lock` is the run lock's.
pub(super) fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// Reads the state as it is now. Blocking.
pub(crate) fn read() -> crate::Result<Read> {
    Ok(read_at(&path()?))
}

/// Reads `path`: anything but this version's readable file is an empty
/// state, which has no consent. Never writes.
pub(crate) fn read_at(path: &Path) -> Read {
    load(path).unwrap_or_else(|_| empty(Found::Unreadable))
}

/// [`read_at`], with the error of a file that is there but could not be
/// read kept for the writer.
fn load(path: &Path) -> crate::Result<Read> {
    let bytes = match crate::state_file::read(path, MAX_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(empty(Found::Missing)),
        Err(crate::Error::StateFileSize { .. }) => return Ok(empty(Found::Bad)),
        Err(error) => return Err(error),
    };
    Ok(parse(&bytes))
}

fn parse(bytes: &[u8]) -> Read {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return empty(Found::Bad);
    };
    // Another version is an object whose `version` is a number other than
    // ours; anything else that does not parse is this version's, broken.
    match value.get("version").and_then(serde_json::Value::as_u64) {
        Some(version) if version != u64::from(VERSION) => return empty(Found::OtherVersion),
        Some(_) => {}
        None => return empty(Found::Bad),
    }
    match serde_json::from_value::<State>(value) {
        Ok(state) => Read {
            found: Found::Ok,
            state,
        },
        Err(_) => empty(Found::Bad),
    }
}

fn lenient_records<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Record>, D::Error> {
    let values = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

fn lenient_skip<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Skip>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

fn empty(found: Found) -> Read {
    Read {
        found,
        state: State::default(),
    }
}

/// Applies `change` to the state as it is now, under the state lock, and
/// writes it. Refused when another OFA version wrote the file. Blocking.
pub(crate) fn update<T>(change: impl FnOnce(&mut State) -> T) -> crate::Result<T> {
    update_at(&path()?, change)
}

pub(crate) fn update_at<T>(path: &Path, change: impl FnOnce(&mut State) -> T) -> crate::Result<T> {
    update_if_at(path, |state| (change(state), true))
}

/// [`update_at`], writing only when `change` says it changed the state: a
/// check made again under the lock, so a writer that lost a race to the
/// same change leaves the file as it is. Blocking.
pub(crate) fn update_if_at<T>(
    path: &Path,
    change: impl FnOnce(&mut State) -> (T, bool),
) -> crate::Result<T> {
    let parent = path.parent().ok_or(crate::Error::MissingStateRoot)?;
    fs::create_dir_all(parent)?;
    // The file is replaced by a rename, so the lock is a sibling that stays
    // put, never truncated. It is released when `lock` drops.
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(beside(path, ".lock"))?;
    lock.lock()?;
    // A file that could not be read is never written over: its error is
    // the answer.
    let Read { found, mut state } = load(path)?;
    if found == Found::OtherVersion {
        return Err(Error::OtherVersion.into());
    }
    let (answer, changed) = change(&mut state);
    if !changed {
        return Ok(answer);
    }
    if found == Found::Bad {
        fs::rename(path, beside(path, ".bad"))?;
    }
    state.version = VERSION;
    state.cap_phones();
    state.cap_history();
    fit(&mut state)?;
    crate::state_file::write(path, &state)?;
    Ok(answer)
}

/// Drops the oldest records until the file is under [`MAX_BYTES`], so the
/// writer never writes a file its reader takes for broken.
fn fit(state: &mut State) -> crate::Result<()> {
    while serde_json::to_vec(state)?.len() as u64 >= MAX_BYTES && state.history.pop().is_some() {}
    Ok(())
}
