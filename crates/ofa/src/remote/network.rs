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

/// Tailscale's IPv6 prefix. Unlike its IPv4 range, which carrier-grade NAT
/// also uses, it is specific to Tailscale.
fn is_tailscale_v6(ip: Ipv6Addr) -> bool {
    ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0]
}

/// The CGNAT range Tailscale hands out IPv4 addresses from. Other networks use
/// it too, so it only counts on an interface that is Tailscale's.
fn is_cgnat_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..128).contains(&b)
}

/// Whether an interface belongs to Tailscale: named by it on Linux and
/// Windows, or carrying its IPv6 address, which works on macOS too.
fn is_tailscale_interface(name: &str, ips: &[IpAddr]) -> bool {
    name.to_ascii_lowercase().starts_with("tailscale")
        || ips
            .iter()
            .any(|ip| matches!(ip, IpAddr::V6(ip) if is_tailscale_v6(*ip)))
}

fn is_tailscale(ip: IpAddr, on_tailscale_interface: bool) -> bool {
    match ip {
        IpAddr::V4(ip) => on_tailscale_interface && is_cgnat_v4(ip),
        IpAddr::V6(ip) => is_tailscale_v6(ip),
    }
}

/// A private IPv4 address of a LAN: not loopback, link-local or Tailscale.
fn is_lan(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.is_private() && !ip.is_loopback() && !ip.is_link_local())
}

/// A bind address carries no interface, so a CGNAT address is taken as
/// Tailscale's here. Only the detected addresses are checked against interfaces.
fn is_tailscale_bind(bind: IpAddr) -> bool {
    is_tailscale(bind, true)
}

impl Addresses {
    /// Reads the machine's interfaces. A failure to read them finds none.
    pub(crate) fn detect() -> Self {
        let found = if_addrs::get_if_addrs().unwrap_or_default();
        Self::from_interfaces(found.iter().map(|i| (i.name.as_str(), i.ip())))
    }

    /// The first LAN address and the first Tailscale address among the
    /// `(interface name, address)` pairs; Tailscale's IPv4 address wins over
    /// its IPv6 one.
    pub(crate) fn from_interfaces<'a>(
        interfaces: impl IntoIterator<Item = (&'a str, IpAddr)>,
    ) -> Self {
        let interfaces: Vec<(&str, IpAddr)> = interfaces.into_iter().collect();
        let mut found = Self::default();
        for &(name, ip) in &interfaces {
            let ips: Vec<IpAddr> = interfaces
                .iter()
                .filter(|(other, _)| *other == name)
                .map(|(_, ip)| *ip)
                .collect();
            if is_tailscale(ip, is_tailscale_interface(name, &ips)) {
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
    } else if is_tailscale_bind(bind) {
        Some(Reach::Tailscale)
    } else if is_lan(bind) {
        Some(Reach::LocalNetwork)
    } else {
        None
    }
}
