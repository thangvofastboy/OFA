use std::net::SocketAddr;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Autostart(#[from] crate::autostart::Error),
    /// The address remote control binds is not on this computer yet: at
    /// boot, before Tailscale or the LAN is up. `remote::boot_wait` retries.
    #[error("Waiting for {addr} to come up on this computer")]
    WaitingForAddress {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    // keep-sorted end
}
