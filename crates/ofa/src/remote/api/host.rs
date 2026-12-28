//! The `Host` check every request passes first, which stops a web page on
//! another origin reaching OFA through DNS rebinding.
use super::{Api, Request, Response, Settings, error, permitted};
use std::net::IpAddr;

/// The refusal for a `Host` this server does not serve.
pub(super) fn host_refused() -> Response {
    error(403, "host", "This address is not one OFA serves")
}

/// Whether the `Host` header names this server by an address or name it
/// accepts, on the port it listens on. A loopback IP literal is accepted on
/// any port, since an SSH forward reaches the loopback listener through
/// whatever local port the other computer chose. Names, `localhost` too,
/// keep the port rule: a rebound page sends its own name, never a literal.
pub(in crate::remote) fn host_allowed(settings: &Settings, host: &str) -> bool {
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        match after.strip_prefix(':') {
            Some(port) => (inside, Some(port)),
            None if after.is_empty() => (inside, None),
            None => return false,
        }
    } else {
        match host.split_once(':') {
            Some((name, port)) if !port.contains(':') => (name, Some(port)),
            Some(_) => return false,
            None => (host, None),
        }
    };
    let port = match port.map(str::parse::<u16>) {
        Some(Ok(port)) => port,
        Some(Err(_)) => return false,
        None => 80,
    };
    let ip = name.parse::<IpAddr>();
    if ip.as_ref().is_ok_and(IpAddr::is_loopback) {
        return true;
    }
    if port != settings.port {
        return false;
    }
    match ip {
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
