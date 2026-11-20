//! What a paired phone needs to wake this computer with a Wake-on-LAN magic
//! packet: the hardware address of the network card OFA listens on and that
//! network's broadcast address. The address identifies a device, so it goes
//! only to a phone that has paired, in the pairing answer and in
//! `GET /api/wake-info`, and never in the overview or the live feed.
//!
//! A packet reaches this computer only across its own LAN, so a computer
//! bound to Tailscale or to loopback has nothing to give. Reading the
//! interfaces is supported on Linux and macOS, through `getifaddrs`; other
//! systems give none.
use super::network::{Reach, reach_of};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr};

/// Where and to what a magic packet goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wake {
    broadcast: Ipv4Addr,
    mac: [u8; 6],
}

impl Wake {
    /// The phone's view: `{"mac": "aa:bb:cc:dd:ee:ff", "broadcast": "192.168.1.255"}`.
    pub(super) fn to_json(self) -> Value {
        let [a, b, c, d, e, f] = self.mac;
        json!({
            "mac": format!("{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{f:02x}"),
            "broadcast": self.broadcast.to_string(),
        })
    }
}

/// An IPv4 address of an interface, with its netmask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Address {
    pub(super) ip: Ipv4Addr,
    pub(super) name: String,
    pub(super) netmask: Ipv4Addr,
}

/// An interface's hardware address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Link {
    pub(super) mac: [u8; 6],
    pub(super) name: String,
}

/// The wake details of the card that holds `bind`, when it is a LAN address
/// and the card has a usable hardware address.
pub(super) fn choose(bind: IpAddr, addresses: &[Address], links: &[Link]) -> Option<Wake> {
    let IpAddr::V4(bind) = bind else { return None };
    if reach_of(IpAddr::V4(bind)) != Some(Reach::LocalNetwork) {
        return None;
    }
    let address = addresses.iter().find(|address| address.ip == bind)?;
    let mask = u32::from(address.netmask);
    // A real subnet: contiguous ones, and room for hosts besides a broadcast
    // address (so not a /31 or /32).
    let prefix = mask.leading_ones();
    if prefix + mask.trailing_zeros() != 32 || !(8..=30).contains(&prefix) {
        return None;
    }
    let broadcast = Ipv4Addr::from(u32::from(address.ip) | !mask);
    let link = links.iter().find(|link| link.name == address.name)?;
    // All zeros is a virtual interface's placeholder, and the low bit of the
    // first byte marks a group address, which no card has.
    if link.mac == [0; 6] || link.mac[0] & 1 == 1 {
        return None;
    }
    Some(Wake {
        broadcast,
        mac: link.mac,
    })
}

/// The wake details for a server bound to `bind`, read from the interfaces now.
pub(super) fn detect(bind: IpAddr) -> Option<Wake> {
    let (addresses, links) = interfaces();
    choose(bind, &addresses, &links)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn interfaces() -> (Vec<Address>, Vec<Link>) {
    let (mut addresses, mut links) = (Vec::new(), Vec::new());
    for found in nix::ifaddrs::getifaddrs().into_iter().flatten() {
        let Some(address) = &found.address else {
            continue;
        };
        if let Some(link) = address.as_link_addr() {
            if let Some(mac) = link.addr() {
                links.push(Link {
                    mac,
                    name: found.interface_name,
                });
            }
        } else if let (Some(ip), Some(mask)) = (
            address.as_sockaddr_in(),
            found
                .netmask
                .as_ref()
                .and_then(|mask| mask.as_sockaddr_in()),
        ) {
            addresses.push(Address {
                ip: ip.ip(),
                name: found.interface_name,
                netmask: mask.ip(),
            });
        }
    }
    (addresses, links)
}

/// Windows and other systems: not supported, so a phone is given none.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn interfaces() -> (Vec<Address>, Vec<Link>) {
    (Vec::new(), Vec::new())
}
