//! `peers.json` in the state directory: the computers this one paired with,
//! each with the token its peer issued and the peer's pinned public key.
//! Never in a config file. It is written atomically with mode 0600, and a
//! file that is not a regular file owned by this user with mode 0600 is
//! refused rather than read, so a token another user could have planted or
//! read is never used.
use super::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    num::NonZeroU16,
    path::{Path, PathBuf},
};

pub(crate) const FILE: &str = "peers.json";
pub(crate) const MAX_PEERS: usize = 16;
const MAX_FILE: u64 = 64 * 1024;

/// The bearer token a peer issued. Its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Token(String);

impl Token {
    pub(crate) fn new(token: String) -> Self {
        Self(token)
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

/// How the peer's code reached this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PairedWith {
    /// Fetched with `ofa remote pair-code` over SSH: the peer keeps it
    /// unapproved until someone approves it at that computer.
    SshCode,
    /// Typed in from the peer's screen.
    ScreenCode,
}

/// One paired computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Peer {
    /// The id the peer gave this computer, which its proof route names.
    pub(crate) device_id: String,
    /// The saved SSH device it is reached through, by its endpoint id.
    pub(crate) host: String,
    pub(crate) name: String,
    /// Unix seconds when it paired.
    pub(crate) paired: i64,
    pub(crate) paired_with: PairedWith,
    /// The peer's `127.0.0.1` port the forward reaches; never its phone port.
    pub(crate) peer_port: NonZeroU16,
    /// The peer's Ed25519 public key, hex, read over SSH before pairing.
    pub(crate) server_key: String,
    pub(crate) token: Token,
}

/// What `ofa remote peers` shows of a peer: everything but its token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Listed {
    pub(crate) host: String,
    pub(crate) name: String,
    pub(crate) paired: i64,
    pub(crate) paired_with: PairedWith,
    pub(crate) peer_port: NonZeroU16,
}

impl From<&Peer> for Listed {
    fn from(peer: &Peer) -> Self {
        Self {
            host: peer.host.clone(),
            name: peer.name.clone(),
            paired: peer.paired,
            paired_with: peer.paired_with,
            peer_port: peer.peer_port,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    peers: Vec<Peer>,
}

/// Unix seconds as this computer's local date and time, for the lists.
pub(crate) fn paired_date(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0).map_or_else(
        || unix.to_string(),
        |at| {
            at.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

pub(crate) fn path(state_dir: &Path) -> PathBuf {
    state_dir.join(FILE)
}

/// The paired computers; none when the file does not exist. Blocks.
pub(crate) fn load(state_dir: &Path) -> Result<Vec<Peer>> {
    let path = path(state_dir);
    let Some(bytes) = read_private(&path)? else {
        return Ok(Vec::new());
    };
    let saved: Saved = serde_json::from_slice(&bytes).map_err(|source| Error::PeersShape {
        path: path.clone(),
        source,
    })?;
    if saved.peers.len() > MAX_PEERS {
        return Err(Error::TooMany { limit: MAX_PEERS });
    }
    Ok(saved.peers)
}

/// Replaces the file with `peers`, atomically and with mode 0600. Blocks.
pub(crate) fn save(state_dir: &Path, peers: &[Peer]) -> Result<()> {
    if peers.len() > MAX_PEERS {
        return Err(Error::TooMany { limit: MAX_PEERS });
    }
    let path = path(state_dir);
    let saved = Saved {
        peers: peers.to_vec(),
    };
    // The temporary file `state_file::write` renames into place is created
    // with mode 0600, so the token is never readable by others, even briefly.
    crate::state_file::write(&path, &saved).map_err(|error| Error::PeersWrite {
        path: path.clone(),
        source: match error {
            crate::Error::Io(source) => source,
            other => std::io::Error::other(other),
        },
    })
}

/// Pairing again through the same host replaces its entry.
pub(crate) fn upsert(peers: &mut Vec<Peer>, peer: Peer) -> Result<()> {
    if let Some(slot) = peers.iter_mut().find(|known| known.host == peer.host) {
        *slot = peer;
        return Ok(());
    }
    if peers.len() >= MAX_PEERS {
        return Err(Error::TooMany { limit: MAX_PEERS });
    }
    peers.push(peer);
    Ok(())
}

/// Forgets the peer reached through `host`; whether there was one.
pub(crate) fn forget(peers: &mut Vec<Peer>, host: &str) -> bool {
    let before = peers.len();
    peers.retain(|peer| peer.host != host);
    peers.len() != before
}

/// The file's bytes, read only if it is a regular file, not a link, owned by
/// this user and readable by no one else. The checks are made on the open
/// file and matched to the path's own entry, so a swap between them is seen.
#[cfg(unix)]
fn read_private(path: &Path) -> Result<Option<Vec<u8>>> {
    use std::{
        io::Read,
        os::unix::fs::{MetadataExt, PermissionsExt},
    };
    let read_error = |source| Error::PeersRead {
        path: path.to_owned(),
        source,
    };
    let unsafe_file = || Error::PeersFileUnsafe {
        path: path.to_owned(),
    };
    let entry = match std::fs::symlink_metadata(path) {
        Ok(entry) => entry,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(read_error(error)),
    };
    if !entry.file_type().is_file() {
        return Err(unsafe_file());
    }
    let file = std::fs::File::open(path).map_err(read_error)?;
    let opened = file.metadata().map_err(read_error)?;
    let me = rustix::process::getuid().as_raw();
    if !opened.is_file()
        || opened.dev() != entry.dev()
        || opened.ino() != entry.ino()
        || opened.uid() != me
        || opened.permissions().mode() & 0o077 != 0
    {
        return Err(unsafe_file());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::PeersSize {
            path: path.to_owned(),
        });
    }
    Ok(Some(bytes))
}

/// Without Unix ownership and modes there is nothing to check the file by,
/// and the SSH forward the link needs is not available either.
#[cfg(not(unix))]
fn read_private(_: &Path) -> Result<Option<Vec<u8>>> {
    Err(Error::Unsupported)
}
