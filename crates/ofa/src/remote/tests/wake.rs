//! Wake-on-LAN details: which card and bind give them, and that only a phone
//! that has paired is ever given the hardware address.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Method, Request},
    wake::{Address, Link, Wake, choose},
};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Instant,
};

const LAN: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);
const MAC: [u8; 6] = [0x3c, 0x52, 0x82, 0x0a, 0xb1, 0xc2];
const MAC_TEXT: &str = "3c:52:82:0a:b1:c2";

fn address(name: &str, ip: Ipv4Addr, netmask: Ipv4Addr) -> Address {
    Address {
        ip,
        name: name.to_owned(),
        netmask,
    }
}

fn link(name: &str, mac: [u8; 6]) -> Link {
    Link {
        mac,
        name: name.to_owned(),
    }
}

fn machine() -> (Vec<Address>, Vec<Link>) {
    (
        vec![
            address("lo", Ipv4Addr::LOCALHOST, Ipv4Addr::new(255, 0, 0, 0)),
            address(
                "tailscale0",
                Ipv4Addr::new(100, 101, 102, 103),
                Ipv4Addr::BROADCAST,
            ),
            address("wlan0", LAN, Ipv4Addr::new(255, 255, 255, 0)),
            address(
                "docker0",
                Ipv4Addr::new(172, 17, 0, 1),
                Ipv4Addr::new(255, 255, 0, 0),
            ),
        ],
        vec![
            link("lo", [0; 6]),
            link("wlan0", MAC),
            link("docker0", [0x02, 0x42, 0xac, 0x11, 0x00, 0x01]),
        ],
    )
}

fn wake_of(bind: IpAddr, addresses: &[Address], links: &[Link]) -> Option<Value> {
    choose(bind, addresses, links).map(Wake::to_json)
}

#[test]
fn a_lan_bind_gives_its_own_cards_address_and_broadcast() {
    let (addresses, links) = machine();
    assert_eq!(
        wake_of(IpAddr::V4(LAN), &addresses, &links),
        Some(json!({ "mac": MAC_TEXT, "broadcast": "192.168.1.255" }))
    );
    // Another subnet size on the same kind of card.
    let wide = [address(
        "eth0",
        Ipv4Addr::new(10, 1, 2, 3),
        Ipv4Addr::new(255, 255, 252, 0),
    )];
    assert_eq!(
        wake_of(
            IpAddr::V4(Ipv4Addr::new(10, 1, 2, 3)),
            &wide,
            &[link("eth0", MAC)]
        ),
        Some(json!({ "mac": MAC_TEXT, "broadcast": "10.1.3.255" }))
    );
}

#[test]
fn loopback_tailscale_public_and_ipv6_binds_give_nothing() {
    let (addresses, links) = machine();
    for bind in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::new(100, 101, 102, 103)),
        IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1)),
        "fd7a:115c:a1e0::1".parse().unwrap(),
        "fe80::1".parse().unwrap(),
    ] {
        assert_eq!(choose(bind, &addresses, &links), None, "{bind}");
    }
}

#[test]
fn a_card_that_cannot_be_woken_gives_nothing() {
    let bind = IpAddr::V4(LAN);
    let mask = Ipv4Addr::new(255, 255, 255, 0);
    let on = |address: Address, link: Link| choose(bind, &[address], &[link]);
    assert!(on(address("e", LAN, mask), link("e", MAC)).is_some());
    // No such address, or no hardware address for its interface.
    assert_eq!(choose(bind, &[], &[link("e", MAC)]), None);
    assert_eq!(on(address("e", LAN, mask), link("other", MAC)), None);
    // A virtual interface's all-zero placeholder, and a group address.
    assert_eq!(on(address("e", LAN, mask), link("e", [0; 6])), None);
    assert_eq!(
        on(address("e", LAN, mask), link("e", [0x01, 0, 0x5e, 0, 0, 1])),
        None
    );
    // A mask with no room for hosts, a hole in it, or a huge or empty one.
    for bad in [
        Ipv4Addr::BROADCAST,
        Ipv4Addr::new(255, 255, 255, 254),
        Ipv4Addr::new(255, 0, 255, 0),
        Ipv4Addr::new(128, 0, 0, 0),
        Ipv4Addr::UNSPECIFIED,
    ] {
        assert_eq!(on(address("e", LAN, bad), link("e", MAC)), None, "{bad}");
    }
}

fn lan_card(_: IpAddr) -> Option<Wake> {
    let (addresses, links) = machine();
    choose(IpAddr::V4(LAN), &addresses, &links)
}

fn no_card(_: IpAddr) -> Option<Wake> {
    None
}

struct Phone {
    api: Api,
    now: Instant,
    store: Arc<Store>,
    _dir: tempfile::TempDir,
}

fn phone(wake: fn(IpAddr) -> Option<Wake>) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    )
    .with_wake(wake);
    Phone {
        api,
        now: Instant::now(),
        store,
        _dir: dir,
    }
}

impl Phone {
    fn send(&self, request: &Request) -> (u16, Value) {
        let response = self.api.handle(request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn pair_with(&self, code: &str) -> (u16, Value) {
        let body = json!({ "code": code, "name": "Phone" }).to_string();
        self.send(&request(Method::Post, "/api/pair", HOST, None, Some(&body)))
    }

    fn pair(&self) -> (u16, Value) {
        let code = self.store.begin_pairing(self.now).unwrap();
        self.pair_with(&code.digits)
    }

    fn get(&self, path: &str, token: Option<&str>) -> (u16, Value) {
        self.send(&request(Method::Get, path, HOST, token, None))
    }
}

#[test]
fn pairing_hands_a_phone_the_wake_details() {
    let phone = phone(lan_card);
    let (status, body) = phone.pair();
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["device"]["wake"],
        json!({ "mac": MAC_TEXT, "broadcast": "192.168.1.255" })
    );
}

#[test]
fn a_computer_with_no_card_to_wake_pairs_without_a_wake_key() {
    let phone = phone(no_card);
    let (status, body) = phone.pair();
    assert_eq!(status, 200, "{body}");
    assert!(body["device"].get("wake").is_none(), "{body}");
}

#[test]
fn an_earlier_phone_reads_the_details_with_its_token() {
    let phone = phone(lan_card);
    let token = phone.pair().1["token"].as_str().unwrap().to_owned();
    let (status, body) = phone.get("/api/wake-info", Some(&token));
    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({ "wake": { "mac": MAC_TEXT, "broadcast": "192.168.1.255" } })
    );
    let none = self::phone(no_card);
    let token = none.pair().1["token"].as_str().unwrap().to_owned();
    assert_eq!(
        none.get("/api/wake-info", Some(&token)),
        (200, json!({ "wake": null }))
    );
}

#[test]
fn the_hardware_address_goes_to_no_one_who_has_not_paired() {
    let phone = phone(lan_card);
    for token in [None, Some("not-a-token")] {
        let (status, body) = phone.get("/api/wake-info", token);
        assert_eq!(status, 401);
        assert!(!body.to_string().contains(MAC_TEXT), "{body}");
    }
    let (status, body) = phone.pair_with("000000");
    assert_eq!(status, 401);
    assert!(!body.to_string().contains(MAC_TEXT), "{body}");
}

#[test]
fn the_overview_and_every_other_answer_leave_the_address_out() {
    let phone = phone(lan_card);
    let token = phone.pair().1["token"].as_str().unwrap().to_owned();
    for path in ["/api/overview", "/api/queue", "/api/agents", "/api/health"] {
        let (_, body) = phone.get(path, Some(&token));
        assert!(!body.to_string().contains(MAC_TEXT), "{path}: {body}");
    }
    let post = request(
        Method::Post,
        "/api/wake-info",
        HOST,
        Some(&token),
        Some("{}"),
    );
    assert_eq!(phone.send(&post).0, 405);
}

#[cfg(target_os = "linux")]
#[test]
fn the_real_interfaces_give_nothing_for_loopback() {
    assert!(crate::remote::wake::detect(IpAddr::V4(Ipv4Addr::LOCALHOST)).is_none());
}
