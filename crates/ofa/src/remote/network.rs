//! The addresses this machine could serve remote control on, so the settings
//! can offer "this machine", "local network" or "Tailscale" instead of making
//! the user find and type one.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Which network a phone reaches OFA over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Loopback: no phone can connect.
    ThisMachine,
    /// A private address on the local network, such as Wi-Fi.
    LocalNetwork,
    Tailscale,
}

/// The addresses found on this machine's interfaces. Absent means none was
/// found, for example Tailscale is not running.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Addresses {
    pub(crate) local: Option<IpAddr>,
    pub(crate) tailscale: Option<IpAddr>,
}

fn is_tailscale(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            a == 100 && (64..128).contains(&b)
        }
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// A private IPv4 address of a LAN: not loopback, link-local or Tailscale.
fn is_lan(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.is_private() && !ip.is_loopback() && !ip.is_link_local())
}

impl Addresses {
    /// Reads the machine's interfaces. A failure to read them finds none.
    pub(crate) fn detect() -> Self {
        let found = if_addrs::get_if_addrs().unwrap_or_default();
        Self::from_interfaces(found.iter().map(if_addrs::Interface::ip))
    }

    /// The first LAN address and the first Tailscale address among `ips`;
    /// Tailscale's IPv4 address wins over its IPv6 one.
    pub(crate) fn from_interfaces(ips: impl IntoIterator<Item = IpAddr>) -> Self {
        let mut found = Self::default();
        for ip in ips {
            if is_tailscale(ip) {
                // An IPv4 address is easier to type on a phone than an IPv6 one.
                if found
                    .tailscale
                    .is_none_or(|kept| kept.is_ipv6() && ip.is_ipv4())
                {
                    found.tailscale = Some(ip);
                }
            } else if is_lan(ip) && found.local.is_none() {
                found.local = Some(ip);
            }
        }
        found
    }

    /// The address to bind for `reach`, when there is one.
    pub(crate) fn address(&self, reach: Reach) -> Option<IpAddr> {
        match reach {
            Reach::ThisMachine => Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
            Reach::LocalNetwork => self.local,
            Reach::Tailscale => self.tailscale,
        }
    }
}

/// The network `bind` belongs to, if it is one of the three. Another
/// permitted address, such as `0.0.0.0`-style wildcards or a public one, is none.
pub(crate) fn reach_of(bind: IpAddr) -> Option<Reach> {
    if bind == IpAddr::V4(Ipv4Addr::LOCALHOST) || bind == IpAddr::V6(Ipv6Addr::LOCALHOST) {
        Some(Reach::ThisMachine)
    } else if is_tailscale(bind) {
        Some(Reach::Tailscale)
    } else if is_lan(bind) {
        Some(Reach::LocalNetwork)
    } else {
        None
    }
}
