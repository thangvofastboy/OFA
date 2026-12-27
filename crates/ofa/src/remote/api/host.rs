//! The `Host` check every request passes first, which stops a web page on
//! another origin reaching OFA through DNS rebinding.
use super::{Api, Request, Response, Settings, error, permitted};
use std::net::IpAddr;

/// The refusal for a `Host` this server does not serve.
pub(super) fn host_refused() -> Response {
    error(403, "host", "This address is not one OFA serves")
}

/// Whether the `Host` header names this server by an address or name it
/// accepts, on the port it listens on.
pub(in crate::remote) fn host_allowed(settings: &Settings, host: &str) -> bool {
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        (inside, after.strip_prefix(':'))
    } else {
        match host.split_once(':') {
            Some((name, port)) if !port.contains(':') => (name, Some(port)),
            Some(_) => return false,
            None => (host, None),
        }
    };
    let port_ok = match port {
        Some(port) => port.parse::<u16>().is_ok_and(|port| port == settings.port),
        None => settings.port == 80,
    };
    if !port_ok {
        return false;
    }
    match name.parse::<IpAddr>() {
        Ok(ip) => permitted(ip),
        Err(_) => {
            name.eq_ignore_ascii_case("localhost")
                || settings
                    .allowed_hosts
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(name))
        }
    }
}

impl Api {
    pub(super) fn host_permitted(&self, request: &Request) -> bool {
        request
            .header("host")
            .is_some_and(|host| host_allowed(&self.settings, host))
    }
}
