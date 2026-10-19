//! `ofa-remote.toml`: whether remote control runs, where it listens, and what
//! a paired phone may do. Missing means off.
use super::{Error, Result};
use serde::Deserialize;
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::Path,
};

/// The file's name, beside `config-gpui.toml`.
pub(crate) const FILE: &str = "ofa-remote.toml";
pub(crate) const DEFAULT_PORT: u16 = 7878;
const MAX_FILE: u64 = 16 * 1024;
const MAX_HOSTS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    /// Whether a phone may approve what the autopilot proposes; rejecting a
    /// proposal and the emergency stop never need it.
    pub(crate) allow_approve: bool,
    /// Extra host names a phone may reach OFA by, such as a Tailscale MagicDNS
    /// name; addresses in a permitted range are always accepted.
    pub(crate) allowed_hosts: Vec<String>,
    pub(crate) bind: IpAddr,
    pub(crate) enabled: bool,
    pub(crate) port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            allow_approve: false,
            allowed_hosts: Vec::new(),
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            enabled: false,
            port: DEFAULT_PORT,
        }
    }
}

impl Settings {
    pub(crate) fn address(&self) -> SocketAddr {
        SocketAddr::new(self.bind, self.port)
    }

    /// Reads `path`; a missing file is the defaults, which are off.
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let text = match crate::state_file::read(path, MAX_FILE) {
            Ok(Some(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
            Ok(None) => return Ok(Self::default()),
            Err(crate::Error::Io(source)) => {
                return Err(Error::ConfigRead {
                    path: path.to_owned(),
                    source,
                });
            }
            Err(_) => {
                return Err(Error::ConfigRead {
                    path: path.to_owned(),
                    source: std::io::Error::other("the file is too large"),
                });
            }
        };
        Self::parse(&text).map_err(|error| match error {
            Parse::Toml(source) => Error::ConfigParse {
                path: path.to_owned(),
                source,
            },
            Parse::Invalid(error) => error,
        })
    }

    pub(crate) fn parse(text: &str) -> std::result::Result<Self, Parse> {
        let settings: Self = toml::from_str(text).map_err(Parse::Toml)?;
        settings.validate().map_err(Parse::Invalid)?;
        Ok(settings)
    }

    fn validate(&self) -> Result<()> {
        if self.port == 0 {
            return Err(Error::ZeroPort);
        }
        if !permitted(self.bind) {
            return Err(Error::PublicBind { addr: self.bind });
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

/// Why the file did not parse: not TOML of this shape, or a bad value.
#[derive(Debug)]
pub(crate) enum Parse {
    Toml(toml::de::Error),
    Invalid(Error),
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

/// A plain DNS name: letters, digits, dots, and dashes.
fn host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}
