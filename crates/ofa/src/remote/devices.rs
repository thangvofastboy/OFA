//! Pairing codes and device tokens. A code is six digits, valid for two
//! minutes and five tries, and held only in memory. Pairing hands the phone a
//! random token whose SHA-256 is all that is kept, in the state directory, so
//! a stolen state file cannot act as a phone. Methods take the time as a
//! value, and the file is written by [`Store::save`], which blocks: call it
//! off the UI thread.
use super::{Error, Result, http::Listener};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

pub(crate) const MAX_DEVICES: usize = 8;
const CODE_LIFETIME: Duration = Duration::from_secs(120);
const CODE_TRIES: u8 = 5;
const MAX_NAME: usize = 40;
const MAX_FILE: u64 = 64 * 1024;
const FILE: &str = "remote-devices.json";
/// Unapproved, SSH-paired and peer devices. An older OFA never reads it, so
/// a downgrade drops them rather than taking them for full phones.
const EXT_FILE: &str = "remote-devices-ext.json";
/// Random bytes of the `rev` both files carry.
const REV_BYTES: usize = 8;

/// What a paired device is, from where it paired, never from what it sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    #[default]
    Phone,
    /// Another computer's OFA: paired on the peer listener or with a code
    /// issued over SSH. Its token works only on the peer listener.
    Peer,
}

/// Which live codes a pairing takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Codes {
    /// The screen's code and, on the peer listener, the SSH one.
    Any,
    /// Only the SSH code, on the peer listener.
    SshOnly,
}

/// Where a device's pairing code was shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Origin {
    /// On this computer's screen.
    #[default]
    Screen,
    /// In a terminal reached over SSH (`ofa remote pair-code`).
    Ssh,
}

/// One paired device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    /// Whether the user approved it on this computer; an unapproved device
    /// gets only the routes open to any device.
    pub(crate) approved: bool,
    /// Unix seconds when its SSH code was issued; none for a screen code.
    pub(crate) code_issued: Option<i64>,
    /// Unix seconds when it paired.
    pub(crate) created: i64,
    pub(crate) id: String,
    pub(crate) kind: Kind,
    pub(crate) name: String,
    pub(crate) origin: Origin,
    /// The SSH client address the shell that asked for its code reported in
    /// `SSH_CONNECTION`. That shell could set it to anything: shown only as
    /// reported, never trusted.
    pub(crate) reported_from: Option<IpAddr>,
    token_sha256: String,
}

impl Device {
    /// Whether it belongs in the first file, which an older OFA reads: an
    /// approved phone paired with a code on this computer's screen.
    fn is_plain_phone(&self) -> bool {
        self.kind == Kind::Phone && self.origin == Origin::Screen && self.approved
    }
}

/// A device in the first file, in the shape it has always had. Whatever else
/// an entry holds is ignored, as it is screen-paired and approved by place.
#[derive(Serialize, Deserialize)]
struct PlainEntry {
    created: i64,
    id: String,
    name: String,
    token_sha256: String,
}

/// A device in the second file, with everything it is.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtEntry {
    approved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code_issued: Option<i64>,
    created: i64,
    id: String,
    kind: Kind,
    name: String,
    origin: Origin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reported_from: Option<IpAddr>,
    token_sha256: String,
}

/// A file's devices and the `rev` of the save that wrote it. Both files get
/// the same `rev`; an older OFA ignores the key and drops it when it saves
/// the first file, which is how a later OFA sees it ran.
#[derive(Serialize, Deserialize)]
struct Saved<T> {
    devices: Vec<T>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rev: Option<String>,
}

impl From<PlainEntry> for Device {
    fn from(entry: PlainEntry) -> Self {
        let PlainEntry {
            created,
            id,
            name,
            token_sha256,
        } = entry;
        Self {
            approved: true,
            code_issued: None,
            created,
            id,
            kind: Kind::Phone,
            name,
            origin: Origin::Screen,
            reported_from: None,
            token_sha256,
        }
    }
}

impl From<ExtEntry> for Device {
    fn from(entry: ExtEntry) -> Self {
        let ExtEntry {
            approved,
            code_issued,
            created,
            id,
            kind,
            name,
            origin,
            reported_from,
            token_sha256,
        } = entry;
        Self {
            approved,
            code_issued,
            created,
            id,
            kind,
            name,
            origin,
            reported_from,
            token_sha256,
        }
    }
}

/// One file's devices and its `rev`; a missing or damaged file holds none.
/// Blocks.
fn read_file<T: serde::de::DeserializeOwned + Into<Device>>(
    path: Option<&Path>,
) -> (Vec<Device>, Option<String>) {
    path.and_then(|path| crate::state_file::read(path, MAX_FILE).ok().flatten())
        .and_then(|bytes| serde_json::from_slice::<Saved<T>>(&bytes).ok())
        .map(|saved| {
            (
                saved.devices.into_iter().map(Into::into).collect(),
                saved.rev,
            )
        })
        .unwrap_or_default()
}

fn write_file<T: Serialize>(path: &Path, devices: Vec<T>, rev: &str) -> Result<()> {
    let saved = Saved {
        devices,
        rev: Some(rev.to_owned()),
    };
    crate::state_file::write(path, &saved).map_err(|error| Error::StateWrite {
        path: path.to_owned(),
        source: match error {
            crate::Error::Io(source) => source,
            other => std::io::Error::other(other),
        },
    })
}

/// The code on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Code {
    pub(crate) digits: String,
    pub(crate) expires: Instant,
}

struct Pairing {
    code: Code,
    tries: u8,
}

/// A code printed to a shell reached over SSH, with what is known of it.
struct SshPairing {
    /// Unix seconds when it was issued.
    issued: i64,
    pairing: Pairing,
    reported: Option<IpAddr>,
}

/// When a paired phone last made a request in this run, and from where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) at: Instant,
    pub(crate) peer: Option<IpAddr>,
}

/// A paired phone and whether it has been heard from since OFA started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Presence {
    pub(crate) device: Device,
    pub(crate) seen: Option<Seen>,
}

/// A phone that made a request within this long counts as connected.
pub(crate) const CONNECTED_WITHIN: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Inner {
    devices: Vec<Device>,
    pairing: Option<Pairing>,
    seen: HashMap<String, Seen>,
    /// A code printed only to a shell reached over SSH, beside the screen's.
    ssh_pairing: Option<SshPairing>,
}

pub(crate) struct Store {
    inner: Mutex<Inner>,
    /// The state directory both files are kept in.
    dir: Option<PathBuf>,
    /// Held across copy and write, so a pair and an unpair on two threads
    /// cannot write their copies in the wrong order and bring a revoked
    /// phone back.
    saving: Mutex<()>,
}

/// Counts only: a token's hash, and above all a pairing code, stay out of logs.
impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("devices", &self.lock().devices.len())
            .finish_non_exhaustive()
    }
}

/// `a == b` without stopping at the first difference.
pub(super) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `N` random bytes as lowercase hex.
pub(super) fn random_hex<const N: usize>() -> Result<String> {
    random::<N>().map(|bytes| hex(&bytes))
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(Error::Random)?;
    Ok(bytes)
}

fn digest(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// A uniformly random six-digit code.
fn new_digits() -> Result<String> {
    // The largest multiple of a million below 2^32, so `%` adds no bias.
    const LIMIT: u32 = 4_294_000_000;
    loop {
        let value = u32::from_le_bytes(random::<4>()?);
        if value < LIMIT {
            return Ok(format!("{:06}", value % 1_000_000));
        }
    }
}

impl Store {
    /// The store kept in `state_dir`, with the devices it holds; a missing or
    /// damaged file holds none. Blocks.
    pub(crate) fn open(state_dir: Option<PathBuf>) -> Self {
        let main = state_dir.as_ref().map(|dir| dir.join(FILE));
        let ext = state_dir.as_ref().map(|dir| dir.join(EXT_FILE));
        let (mut devices, main_rev) = read_file::<PlainEntry>(main.as_deref());
        let (mut extra, ext_rev) = read_file::<ExtEntry>(ext.as_deref());
        // Another save wrote the first file since the second: an older OFA,
        // which could not see these devices to remove them, or a crash
        // between the two writes. Either way they wait for approval again.
        if main_rev.is_none() || main_rev != ext_rev {
            for device in &mut extra {
                device.approved = false;
            }
        }
        devices.extend(extra);
        // The cap counts both files, the first file's phones first.
        devices.truncate(MAX_DEVICES);
        Self {
            inner: Mutex::new(Inner {
                devices,
                ..Inner::default()
            }),
            dir: state_dir,
            saving: Mutex::new(()),
        }
    }

    /// The state directory both files are kept in.
    pub(crate) fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the devices to their file. Blocks.
    /// Approved screen-paired phones go to the first file and every other
    /// device to the second; a device never moves between them, as nothing
    /// changes its kind or origin and approval only applies to the second's.
    pub(crate) fn save(&self) -> Result<()> {
        let Some(dir) = &self.dir else {
            return Err(Error::NoStateDirectory);
        };
        let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let (plain, ext): (Vec<Device>, Vec<Device>) = self
            .lock()
            .devices
            .iter()
            .cloned()
            .partition(Device::is_plain_phone);
        let ext = ext
            .into_iter()
            .map(|device| ExtEntry {
                approved: device.approved,
                code_issued: device.code_issued,
                created: device.created,
                id: device.id,
                kind: device.kind,
                name: device.name,
                origin: device.origin,
                reported_from: device.reported_from,
                token_sha256: device.token_sha256,
            })
            .collect();
        let plain = plain
            .into_iter()
            .map(|device| PlainEntry {
                created: device.created,
                id: device.id,
                name: device.name,
                token_sha256: device.token_sha256,
            })
            .collect();
        // The second file first: a crash before the first is written leaves
        // the revs apart, which loads the second's devices unapproved.
        let rev = random_hex::<REV_BYTES>()?;
        write_file::<ExtEntry>(&dir.join(EXT_FILE), ext, &rev)?;
        write_file::<PlainEntry>(&dir.join(FILE), plain, &rev)
    }

    /// Starts a pairing, replacing any earlier one, and returns its code.
    pub(crate) fn begin_pairing(&self, now: Instant) -> Result<Code> {
        let code = Code {
            digits: new_digits()?,
            expires: now + CODE_LIFETIME,
        };
        self.lock().pairing = Some(Pairing {
            code: code.clone(),
            tries: 0,
        });
        Ok(code)
    }

    /// Starts a pairing whose code is shown only in a shell reached over SSH,
    /// beside any on-screen one, and returns its code. `unix` is when it was
    /// issued and `reported` the client address that shell reported.
    pub(crate) fn begin_ssh_pairing(
        &self,
        now: Instant,
        unix: i64,
        reported: Option<IpAddr>,
    ) -> Result<Code> {
        let code = Code {
            digits: new_digits()?,
            expires: now + CODE_LIFETIME,
        };
        self.lock().ssh_pairing = Some(SshPairing {
            issued: unix,
            pairing: Pairing {
                code: code.clone(),
                tries: 0,
            },
            reported,
        });
        Ok(code)
    }

    /// The code waiting to be used, if it has not expired.
    pub(crate) fn code(&self, now: Instant) -> Option<Code> {
        let mut inner = self.lock();
        if inner
            .pairing
            .as_ref()
            .is_some_and(|pairing| now >= pairing.code.expires)
        {
            inner.pairing = None;
        }
        inner.pairing.as_ref().map(|pairing| pairing.code.clone())
    }

    /// Pairs a phone through the phone listener, as the tests do.
    #[cfg(test)]
    pub(crate) fn redeem(
        &self,
        digits: &str,
        name: &str,
        now: Instant,
        unix: i64,
    ) -> Result<(String, Device)> {
        self.redeem_on(digits, name, now, unix, Listener::Main)
    }

    /// Pairs a device that sent the right code through `listener`, giving it
    /// a token that is shown once. A wrong code counts as a try on every live
    /// code, the screen's and the SSH one, and five end each.
    #[cfg(test)]
    pub(crate) fn redeem_on(
        &self,
        digits: &str,
        name: &str,
        now: Instant,
        unix: i64,
        listener: Listener,
    ) -> Result<(String, Device)> {
        self.redeem_with(digits, name, (now, unix), listener, Codes::Any)
    }

    /// [`Self::redeem_on`] taking only the codes `codes` names: before login
    /// a screen code proves nobody is at the screen, so only an SSH code pairs.
    pub(crate) fn redeem_with(
        &self,
        digits: &str,
        name: &str,
        (now, unix): (Instant, i64),
        listener: Listener,
        codes: Codes,
    ) -> Result<(String, Device)> {
        let mut guard = self.lock();
        let inner = &mut *guard;
        if inner
            .pairing
            .as_ref()
            .is_some_and(|pairing| now >= pairing.code.expires)
        {
            inner.pairing = None;
        }
        if inner
            .ssh_pairing
            .as_ref()
            .is_some_and(|ssh| now >= ssh.pairing.code.expires)
        {
            inner.ssh_pairing = None;
        }
        let matches = |pairing: &Pairing| same(digits.as_bytes(), pairing.code.digits.as_bytes());
        // Compared either way, so timing does not say whether it was refused.
        let screen = inner.pairing.as_ref().is_some_and(matches) && codes == Codes::Any;
        // Only the peer listener compares the SSH code: to the phone listener
        // it is one more wrong code. Both comparisons run there whichever
        // matches, so timing does not say which code a guess was close to.
        let ssh = listener == Listener::Peer
            && inner
                .ssh_pairing
                .as_ref()
                .is_some_and(|ssh| matches(&ssh.pairing));
        if !screen && !ssh {
            if let Some(pairing) = inner.pairing.as_mut() {
                pairing.tries += 1;
                if pairing.tries >= CODE_TRIES {
                    inner.pairing = None;
                }
            }
            if let Some(ssh) = inner.ssh_pairing.as_mut() {
                ssh.pairing.tries += 1;
                if ssh.pairing.tries >= CODE_TRIES {
                    inner.ssh_pairing = None;
                }
            }
            return Err(Error::NotPaired);
        }
        if inner.devices.len() >= MAX_DEVICES {
            return Err(Error::DeviceLimit { limit: MAX_DEVICES });
        }
        let token = hex(&random::<32>()?);
        // A screen code was read off this computer by someone at it, so the
        // device starts approved and the listener says whether it is a peer.
        // An SSH code proves only a login, so it pairs a peer that waits for
        // approval at the screen.
        let issued = if ssh { inner.ssh_pairing.take() } else { None };
        let device = match issued {
            Some(issued) => Device {
                approved: false,
                code_issued: Some(issued.issued),
                created: unix,
                id: hex(&random::<8>()?),
                kind: Kind::Peer,
                name: clean_name(name),
                origin: Origin::Ssh,
                reported_from: issued.reported,
                token_sha256: digest(&token),
            },
            None => {
                inner.pairing = None;
                Device {
                    approved: true,
                    code_issued: None,
                    created: unix,
                    id: hex(&random::<8>()?),
                    kind: match listener {
                        Listener::Main => Kind::Phone,
                        Listener::Peer => Kind::Peer,
                    },
                    name: clean_name(name),
                    origin: Origin::Screen,
                    reported_from: None,
                    token_sha256: digest(&token),
                }
            }
        };
        inner.devices.push(device.clone());
        Ok((token, device))
    }

    /// The device `token` belongs to, noted as seen at `now` from `peer`.
    pub(crate) fn authenticate(
        &self,
        token: &str,
        now: Instant,
        peer: Option<IpAddr>,
    ) -> Option<Device> {
        let wanted = digest(token);
        let mut inner = self.lock();
        let device = inner
            .devices
            .iter()
            .find(|device| same(device.token_sha256.as_bytes(), wanted.as_bytes()))
            .cloned()?;
        inner.seen.insert(device.id.clone(), Seen { at: now, peer });
        Some(device)
    }

    /// Whether device `id` is still paired; a live feed asks on every turn.
    pub(crate) fn is_paired(&self, id: &str) -> bool {
        self.lock().devices.iter().any(|device| device.id == id)
    }

    pub(crate) fn devices(&self) -> Vec<Device> {
        self.lock().devices.clone()
    }

    /// Every paired phone with when it was last heard from in this run.
    pub(crate) fn presence(&self) -> Vec<Presence> {
        let inner = self.lock();
        inner
            .devices
            .iter()
            .map(|device| Presence {
                device: device.clone(),
                seen: inner.seen.get(&device.id).copied(),
            })
            .collect()
    }

    /// Forgets device `id`, which stops its token working at once; whether it
    /// was paired.
    pub(crate) fn revoke(&self, id: &str) -> bool {
        let mut inner = self.lock();
        let before = inner.devices.len();
        inner.devices.retain(|device| device.id != id);
        inner.seen.remove(id);
        inner.devices.len() != before
    }

    /// Approves device `id`, as only the Settings button does; whether it
    /// was paired.
    pub(crate) fn approve(&self, id: &str) -> bool {
        let mut inner = self.lock();
        let Some(device) = inner.devices.iter_mut().find(|device| device.id == id) else {
            return false;
        };
        device.approved = true;
        true
    }

    pub(crate) fn revoke_all(&self) -> usize {
        let mut inner = self.lock();
        inner.seen.clear();
        std::mem::take(&mut inner.devices).len()
    }
}

/// A phone's name as shown: printable, short, never empty.
fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "Phone".to_owned()
    } else {
        name.to_owned()
    }
}
