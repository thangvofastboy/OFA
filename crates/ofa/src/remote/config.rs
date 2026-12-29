//! `ofa-remote.toml`: whether remote control runs, where it listens, and what
//! a paired phone may do. Missing means off.
use super::{Error, Result, peer_consent::PeerError};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::Path,
};
use toml_edit::{DocumentMut, Key, value};

/// The file's name, beside `config-gpui.toml`.
pub(crate) const FILE: &str = "ofa-remote.toml";
pub(crate) const DEFAULT_PORT: u16 = 7878;
const MAX_FILE: u64 = 16 * 1024;
const MAX_HOSTS: usize = 8;
const MIN_SECRET: usize = 16;
const MAX_SECRET: usize = 128;

/// The terminal's secret key. Debug prints nothing of it, so a logged
/// `Settings` never leaks it.
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub(crate) struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() {
            "Secret(unset)"
        } else {
            "Secret(..)"
        })
    }
}

impl Secret {
    pub(crate) fn is_set(&self) -> bool {
        !self.0.is_empty()
    }

    /// Compares without stopping at the first differing byte.
    pub(crate) fn matches(&self, given: &str) -> bool {
        let (a, b) = (self.0.as_bytes(), given.as_bytes());
        let diff = a.len() ^ b.len();
        let diff = a
            .iter()
            .zip(b)
            .fold(diff, |diff, (x, y)| diff | usize::from(x ^ y));
        diff == 0
    }
}

/// What a paired phone may do with the computer's Clean up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PhoneCleanup {
    /// The phone cannot touch Clean up.
    #[default]
    Off,
    /// The phone may ask the computer to open its drawer; the person at the
    /// computer reviews and confirms there.
    Ask,
    /// The phone may also pick user-level items and confirm their removal
    /// itself. Root groups, Docker volumes and containers still confirm on
    /// the computer.
    ConfirmOnPhone,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "RawSettings")]
pub(crate) struct Settings {
    /// Whether a phone may approve what the autopilot proposes; rejecting a
    /// proposal and the emergency stop never need it.
    pub(crate) allow_approve: bool,
    /// Whether a phone may merge the focused pull request, after its own
    /// confirm sheet. Off by default and set only in the file.
    pub(crate) allow_merge: bool,
    /// Whether a paired device may confirm on itself the destructive or
    /// outward actions it asks of this computer. It counts only with the
    /// Settings dialog's confirmation (`remote_confirm_consent`) and while
    /// `terminal_secret` is set.
    pub(crate) allow_remote_confirm: bool,
    /// Whether a phone may see the focused terminal and type into it. Off by
    /// default: a paired phone then holds a shell, so it is served only on a
    /// loopback or Tailscale address (see [`tailnet_or_loopback`]).
    pub(crate) allow_terminal: bool,
    /// Extra host names a phone may reach OFA by, such as a Tailscale MagicDNS
    /// name; addresses in a permitted range are always accepted.
    pub(crate) allowed_hosts: Vec<String>,
    pub(crate) bind: IpAddr,
    pub(crate) enabled: bool,
    /// Whether a peer PC may be served on this computer's loopback. It counts
    /// only with the Settings dialog's confirmation (`peer_consent`).
    pub(crate) peer_link: bool,
    /// The peer listener's port on 127.0.0.1; `port + 1` when unset.
    pub(crate) peer_port: Option<u16>,
    /// Read from `phone_cleanup`, or from the older `allow_cleanup_request`
    /// when that is absent, so either spelling compares equal.
    pub(crate) phone_cleanup: PhoneCleanup,
    pub(crate) port: u16,
    /// Secret key a phone sends with every terminal request, set only in the
    /// file. A terminal on a local network address is served only with one,
    /// since that traffic is plain HTTP: it keeps other devices on the Wi-Fi
    /// out, but anyone who can read the traffic can still read the key.
    pub(crate) terminal_secret: Secret,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            allow_approve: false,
            allow_merge: false,
            allow_remote_confirm: false,
            allow_terminal: false,
            allowed_hosts: Vec::new(),
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            enabled: false,
            peer_link: false,
            peer_port: None,
            phone_cleanup: PhoneCleanup::Off,
            port: DEFAULT_PORT,
            terminal_secret: Secret::default(),
        }
    }
}

/// The file as written, which may hold the clean up mode under either key.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawSettings {
    allow_approve: bool,
    allow_cleanup_request: Option<bool>,
    allow_merge: bool,
    allow_remote_confirm: bool,
    allow_terminal: bool,
    allowed_hosts: Vec<String>,
    bind: IpAddr,
    enabled: bool,
    peer_link: bool,
    peer_port: Option<u16>,
    phone_cleanup: Option<PhoneCleanup>,
    port: u16,
    terminal_secret: Secret,
}

impl Default for RawSettings {
    fn default() -> Self {
        // Destructured in full, so a new field cannot miss its default here.
        let Settings {
            allow_approve,
            allow_merge,
            allow_remote_confirm,
            allow_terminal,
            allowed_hosts,
            bind,
            enabled,
            peer_link,
            peer_port,
            phone_cleanup: _,
            port,
            terminal_secret,
        } = Settings::default();
        Self {
            allow_approve,
            allow_cleanup_request: None,
            allow_merge,
            allow_remote_confirm,
            allow_terminal,
            allowed_hosts,
            bind,
            enabled,
            peer_link,
            peer_port,
            phone_cleanup: None,
            port,
            terminal_secret,
        }
    }
}

impl From<RawSettings> for Settings {
    fn from(raw: RawSettings) -> Self {
        let RawSettings {
            allow_approve,
            allow_cleanup_request,
            allow_merge,
            allow_remote_confirm,
            allow_terminal,
            allowed_hosts,
            bind,
            enabled,
            peer_link,
            peer_port,
            phone_cleanup,
            port,
            terminal_secret,
        } = raw;
        // `phone_cleanup` wins; the older key only ever meant Ask.
        let phone_cleanup = match (phone_cleanup, allow_cleanup_request) {
            (Some(mode), _) => mode,
            (None, Some(true)) => PhoneCleanup::Ask,
            (None, Some(false) | None) => PhoneCleanup::Off,
        };
        Self {
            allow_approve,
            allow_merge,
            allow_remote_confirm,
            allow_terminal,
            allowed_hosts,
            bind,
            enabled,
            peer_link,
            peer_port,
            phone_cleanup,
            port,
            terminal_secret,
        }
    }
}

impl Settings {
    pub(crate) fn address(&self) -> SocketAddr {
        SocketAddr::new(self.bind, self.port)
    }

    /// Where the peer listener would listen, whether or not it is on: always
    /// loopback, on `peer_port` or else the next port; none after 65535.
    pub(crate) fn peer_address(&self) -> Option<SocketAddr> {
        self.peer_port
            .or_else(|| self.port.checked_add(1))
            .map(|port| SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port))
    }

    /// Reads `path`; a missing file is the defaults, which are off.
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let Some(text) = read_text(path)? else {
            return Ok(Self::default());
        };
        Self::parse(&text).map_err(|error| match error {
            Parse::Toml(source) => Error::ConfigParse {
                path: path.to_owned(),
                source,
            },
            Parse::Invalid(error) => *error,
        })
    }

    /// Writes the fields Settings edits into `path`, keeping the rest of the
    /// file, such as `allowed_hosts` and comments, as it is.
    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let text = read_text(path)?.unwrap_or_default();
        let mut document: DocumentMut = text.parse().map_err(|source| Error::ConfigEdit {
            path: path.to_owned(),
            source,
        })?;
        document["enabled"] = value(self.enabled);
        document["bind"] = value(self.bind.to_string());
        document["port"] = value(i64::from(self.port));
        document["allow_approve"] = value(self.allow_approve);
        document["allow_terminal"] = value(self.allow_terminal);
        write_phone_cleanup(&mut document, self.phone_cleanup);
        // An older OFA refuses keys it does not know, so these are written
        // only once used.
        if self.allow_remote_confirm || document.contains_key("allow_remote_confirm") {
            document["allow_remote_confirm"] = value(self.allow_remote_confirm);
        }
        if self.peer_link || document.contains_key("peer_link") {
            document["peer_link"] = value(self.peer_link);
        }
        match self.peer_port {
            Some(port) => document["peer_port"] = value(i64::from(port)),
            None => {
                document.remove("peer_port");
            }
        }
        let failed = |source| Error::StateWrite {
            path: path.to_owned(),
            source,
        };
        // rename(2) replaces a symlink instead of writing through it, so
        // write to the file the link points at. A missing path keeps its name.
        let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let parent = target.parent().ok_or(Error::NoStateDirectory)?;
        std::fs::create_dir_all(parent).map_err(failed)?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(failed)?;
        file.write_all(document.to_string().as_bytes())
            .map_err(failed)?;
        file.persist(&target).map_err(|error| failed(error.error))?;
        Ok(())
    }

    pub(crate) fn parse(text: &str) -> std::result::Result<Self, Parse> {
        let settings: Self = toml::from_str(text).map_err(Parse::Toml)?;
        settings
            .validate()
            .map_err(|error| Parse::Invalid(Box::new(error)))?;
        Ok(settings)
    }

    fn validate(&self) -> Result<()> {
        if self.port == 0 {
            return Err(Error::ZeroPort);
        }
        if !permitted(self.bind) {
            return Err(Error::PublicBind { addr: self.bind });
        }
        match self.peer_port {
            Some(0) => return Err(PeerError::Zero.into()),
            Some(port) if port == self.port => return Err(PeerError::SameAsPort.into()),
            Some(_) => {}
            None if self.peer_link && self.peer_address().is_none() => {
                return Err(PeerError::Overflow.into());
            }
            None => {}
        }
        let secret = &self.terminal_secret.0;
        let sized = (MIN_SECRET..=MAX_SECRET).contains(&secret.len());
        if self.terminal_secret.is_set() && !(sized && secret.chars().all(|c| c.is_ascii_graphic()))
        {
            return Err(Error::BadSecret);
        }
        if self.allowed_hosts.len() > MAX_HOSTS {
            return Err(Error::BadHost {
                host: format!("{} entries", self.allowed_hosts.len()),
            });
        }
        if let Some(host) = self.allowed_hosts.iter().find(|host| !host_name(host)) {
            return Err(Error::BadHost { host: host.clone() });
        }
        Ok(())
    }
}

/// Writes `mode` under one key. Ask and Off keep the older key, so an older
/// OFA still reads them; only ConfirmOnPhone writes a key it would refuse. A
/// swapped key takes the old one's leading comments, which toml_edit keeps in
/// the key's decor.
fn write_phone_cleanup(document: &mut DocumentMut, mode: PhoneCleanup) {
    const OLD: &str = "allow_cleanup_request";
    const NEW: &str = "phone_cleanup";
    let (keep, swap, item) = match mode {
        PhoneCleanup::Off if !document.contains_key(OLD) && !document.contains_key(NEW) => return,
        PhoneCleanup::Off => (OLD, NEW, value(false)),
        PhoneCleanup::Ask => (OLD, NEW, value(true)),
        PhoneCleanup::ConfirmOnPhone => (NEW, OLD, value("confirm_on_phone")),
    };
    let swapped = document.remove_entry(swap).map(|(key, _)| key);
    match swapped {
        Some(old) if !document.contains_key(keep) => {
            let key = Key::new(keep).with_leaf_decor(old.leaf_decor().clone());
            document.insert_formatted(&key, item);
        }
        _ => document[keep] = item,
    }
}

fn read_text(path: &Path) -> Result<Option<String>> {
    match crate::state_file::read(path, MAX_FILE) {
        Ok(bytes) => Ok(bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())),
        Err(crate::Error::Io(source)) => Err(Error::ConfigRead {
            path: path.to_owned(),
            source,
        }),
        Err(_) => Err(Error::ConfigRead {
            path: path.to_owned(),
            source: std::io::Error::other("the file is too large"),
        }),
    }
}

/// Why the file did not parse: not TOML of this shape, or a bad value.
#[derive(Debug)]
pub(crate) enum Parse {
    Toml(toml::de::Error),
    /// Boxed: `Error` is within a word of the size clippy calls large on Windows.
    Invalid(Box<Error>),
}

/// Whether `ip` is this machine, a private network, or Tailscale's range.
pub(crate) fn permitted(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                // Tailscale's 100.64.0.0/10.
                || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => {
            let first = ip.segments()[0];
            ip == Ipv6Addr::LOCALHOST
                // fc00::/7 (unique local, which holds Tailscale's fd7a:...)
                // and fe80::/10 (link local).
                || first & 0xfe00 == 0xfc00
                || first & 0xffc0 == 0xfe80
        }
    }
}

/// Whether `ip` is this machine or Tailscale's fd7a:115c:a1e0::/48 or
/// 100.64.0.0/10. A terminal needs no secret key only here: a LAN address
/// carries plain HTTP that anyone on the Wi-Fi can read. The IPv4 range is
/// carrier-grade NAT space that Tailscale shares, so an address there on a
/// network that is not a tailnet is not told apart; set `terminal_secret` then.
pub(crate) fn tailnet_or_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => {
            ip == Ipv6Addr::LOCALHOST || ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0]
        }
    }
}

/// A plain DNS name: letters, digits, dots, and dashes.
fn host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}
