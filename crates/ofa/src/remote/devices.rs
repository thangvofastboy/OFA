//! Pairing codes and device tokens. A code is six digits, valid for two
//! minutes and five tries, and held only in memory. Pairing hands the phone a
//! random token whose SHA-256 is all that is kept, in the state directory, so
//! a stolen state file cannot act as a phone. Methods take the time as a
//! value, and the file is written by [`Store::save`], which blocks: call it
//! off the UI thread.
use super::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::IpAddr,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

pub(crate) const MAX_DEVICES: usize = 8;
const CODE_LIFETIME: Duration = Duration::from_secs(120);
const CODE_TRIES: u8 = 5;
const MAX_NAME: usize = 40;
const MAX_FILE: u64 = 64 * 1024;
const FILE: &str = "remote-devices.json";

/// One paired phone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Device {
    /// Unix seconds when it paired.
    pub(crate) created: i64,
    pub(crate) id: String,
    pub(crate) name: String,
    token_sha256: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    devices: Vec<Device>,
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
}

pub(crate) struct Store {
    inner: Mutex<Inner>,
    path: Option<PathBuf>,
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
        let path = state_dir.map(|dir| dir.join(FILE));
        let devices = path
            .as_deref()
            .and_then(|path| crate::state_file::read(path, MAX_FILE).ok().flatten())
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .map(|saved| saved.devices)
            .unwrap_or_default();
        Self {
            inner: Mutex::new(Inner {
                devices: devices.into_iter().take(MAX_DEVICES).collect(),
                ..Inner::default()
            }),
            path,
            saving: Mutex::new(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the devices to their file. Blocks.
    pub(crate) fn save(&self) -> Result<()> {
        let Some(path) = &self.path else {
            return Err(Error::NoStateDirectory);
        };
        let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let saved = Saved {
            devices: self.lock().devices.clone(),
        };
        crate::state_file::write(path, &saved).map_err(|error| match error {
            crate::Error::Io(source) => Error::StateWrite {
                path: path.clone(),
                source,
            },
            other => Error::StateWrite {
                path: path.clone(),
                source: std::io::Error::other(other.to_string()),
            },
        })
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

    /// Pairs a phone that sent the right code, giving it a token that is
    /// shown once. A wrong code counts as a try, and five end the pairing.
    pub(crate) fn redeem(
        &self,
        digits: &str,
        name: &str,
        now: Instant,
        unix: i64,
    ) -> Result<(String, Device)> {
        let mut inner = self.lock();
        let Some(pairing) = inner.pairing.as_mut() else {
            return Err(Error::NotPaired);
        };
        if now >= pairing.code.expires {
            inner.pairing = None;
            return Err(Error::NotPaired);
        }
        if !same(digits.as_bytes(), pairing.code.digits.as_bytes()) {
            pairing.tries += 1;
            if pairing.tries >= CODE_TRIES {
                inner.pairing = None;
            }
            return Err(Error::NotPaired);
        }
        if inner.devices.len() >= MAX_DEVICES {
            return Err(Error::DeviceLimit { limit: MAX_DEVICES });
        }
        let token = hex(&random::<32>()?);
        let device = Device {
            created: unix,
            id: hex(&random::<8>()?),
            name: clean_name(name),
            token_sha256: digest(&token),
        };
        inner.devices.push(device.clone());
        inner.pairing = None;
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
