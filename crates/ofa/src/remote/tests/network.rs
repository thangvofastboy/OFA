use crate::remote::{Addresses, Reach, reach_of};
use std::net::IpAddr;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn named(name: &'static str, text: &str) -> (&'static str, IpAddr) {
    (name, ip(text))
}

#[test]
fn the_first_lan_and_tailscale_addresses_are_found() {
    let found = Addresses::from_interfaces([
        named("lo", "127.0.0.1"),
        named("eth0", "169.254.1.2"),
        named("eth0", "8.8.8.8"),
        named("eth0", "192.168.1.20"),
        named("eth0", "10.0.0.5"),
        named("tailscale0", "100.101.102.103"),
    ]);
    assert_eq!(found.local, Some(ip("192.168.1.20")));
    assert_eq!(found.tailscale, Some(ip("100.101.102.103")));
}

#[test]
fn a_cgnat_address_off_the_tailscale_interface_is_not_tailscale() {
    // A carrier's CGNAT address on an ordinary interface is not Tailscale's.
    let found = Addresses::from_interfaces([named("ppp0", "100.101.102.103")]);
    assert_eq!(found, Addresses::default());
    // It is Tailscale's once the same interface carries Tailscale's IPv6.
    let found = Addresses::from_interfaces([
        named("utun4", "100.101.102.103"),
        named("utun4", "fd7a:115c:a1e0::1"),
    ]);
    assert_eq!(found.tailscale, Some(ip("100.101.102.103")));
}

#[test]
fn tailscale_ipv4_wins_over_ipv6_and_neither_is_a_lan_address() {
    let found = Addresses::from_interfaces([
        named("tailscale0", "fd7a:115c:a1e0::1"),
        named("tailscale0", "100.64.0.9"),
    ]);
    assert_eq!(found.tailscale, Some(ip("100.64.0.9")));
    assert_eq!(found.local, None);
    let only_v6 = Addresses::from_interfaces([named("tailscale0", "fd7a:115c:a1e0:ab12::7")]);
    assert_eq!(only_v6.tailscale, Some(ip("fd7a:115c:a1e0:ab12::7")));
    // 100.128.0.0 is outside Tailscale's 100.64.0.0/10.
    assert_eq!(
        Addresses::from_interfaces([named("tailscale0", "100.128.0.1")]),
        Addresses::default()
    );
}

#[test]
fn an_address_is_offered_only_when_found() {
    let none = Addresses::default();
    assert_eq!(none.address(Reach::ThisMachine), Some(ip("127.0.0.1")));
    assert_eq!(none.address(Reach::LocalNetwork), None);
    assert_eq!(none.address(Reach::Tailscale), None);
}

#[test]
fn a_bind_address_belongs_to_one_network() {
    assert_eq!(reach_of(ip("127.0.0.1")), Some(Reach::ThisMachine));
    assert_eq!(reach_of(ip("::1")), Some(Reach::ThisMachine));
    assert_eq!(reach_of(ip("192.168.1.20")), Some(Reach::LocalNetwork));
    assert_eq!(reach_of(ip("100.100.1.1")), Some(Reach::Tailscale));
    assert_eq!(reach_of(ip("8.8.8.8")), None);
    assert_eq!(reach_of(ip("169.254.0.1")), None);
}
