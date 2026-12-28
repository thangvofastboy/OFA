//! An SSH forward reaches the loopback listener on whatever local port the
//! controlling computer chose, so a loopback IP literal is served on any
//! port. Names keep the port rule, which is what stops DNS rebinding: a page
//! on `evil:port` resolved to 127.0.0.1 still sends its own name.
use crate::remote::api::host_allowed;
use crate::remote::config::Settings;

fn settings() -> Settings {
    Settings {
        allowed_hosts: vec!["mac.tail1234.ts.net".into()],
        ..Settings::default()
    }
}

#[test]
fn a_loopback_ip_literal_is_served_on_any_port() {
    let settings = settings();
    for ok in [
        "127.0.0.1:7878",
        "127.0.0.1:17879",
        "127.0.0.1:1",
        "127.0.0.1:65535",
        "127.0.0.1",
        "127.0.0.1:80",
        "127.1.2.3:4000",
        "[::1]:17879",
        "[::1]",
    ] {
        assert!(host_allowed(&settings, ok), "{ok}");
    }
}

#[test]
fn a_loopback_literal_still_needs_a_well_formed_port() {
    let settings = settings();
    for bad in [
        "127.0.0.1:",
        "127.0.0.1:abc",
        "127.0.0.1:65536",
        "127.0.0.1:7878:1",
        "[::1]:",
        "[::1]17879",
        "[::1",
    ] {
        assert!(!host_allowed(&settings, bad), "{bad:?}");
    }
}

#[test]
fn names_and_other_addresses_keep_the_port_rule() {
    let settings = settings();
    for bad in [
        // DNS rebinding: a name resolved to loopback sends its own name.
        "localhost:17879",
        "LOCALHOST:1",
        "evil.example:7878",
        "evil.example:17879",
        "mac.tail1234.ts.net:17879",
        // A LAN or tailnet address is not loopback.
        "192.168.1.5:17879",
        "100.101.102.103:17879",
        "[fd7a:115c:a1e0::1]:17879",
        "127.0.0.1.evil.example:17879",
    ] {
        assert!(!host_allowed(&settings, bad), "{bad:?}");
    }
    for ok in [
        "localhost:7878",
        "192.168.1.5:7878",
        "mac.tail1234.ts.net:7878",
    ] {
        assert!(host_allowed(&settings, ok), "{ok}");
    }
}
