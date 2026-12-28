//! The secret-key gates on calls as weighty as typing into a shell.
use super::{
    Api, error,
    route_spec::{Approval, RouteSpec},
};
use crate::remote::{
    config::tailnet_or_loopback,
    devices::{Device, Kind},
    http::{Method, Request, Response},
    lockout::Attempt,
};
use std::time::Instant;

impl Api {
    /// The terminal is served only when allowed. A phone holding a token can
    /// type into a shell, so a local network address also needs the secret key
    /// (`terminal_secret`); where a key is set it is required on every
    /// address, and a wrong one counts toward the lockout.
    pub(in crate::remote) fn terminal_gate(
        &self,
        request: &Request,
        now: Instant,
    ) -> Result<(), Response> {
        if !self.settings.allow_terminal {
            return Err(error(
                403,
                "terminal_disabled",
                "The terminal is off; set allow_terminal = true in ofa-remote.toml",
            ));
        }
        self.secret_gate(request, now)
    }

    /// The terminal's secret key without its `allow_terminal` check, for
    /// calls as weighty as typing into a shell, such as removing files: off
    /// a tailnet or loopback address the key is required, and a wrong one
    /// counts toward the lockout.
    pub(in crate::remote) fn secret_gate(
        &self,
        request: &Request,
        now: Instant,
    ) -> Result<(), Response> {
        let secret = &self.settings.terminal_secret;
        if !tailnet_or_loopback(self.settings.bind) && !secret.is_set() {
            return Err(error(
                403,
                "terminal_network",
                "A local network address needs terminal_secret in ofa-remote.toml",
            ));
        }
        if secret.is_set() {
            // A missing key is the page asking for one, not a guess.
            let given = request.header("x-ofa-terminal-secret");
            if !given.is_some_and(|given| secret.matches(given)) {
                if given.is_some() {
                    self.fail(now, request.peer, Attempt::Token);
                }
                return Err(error(
                    403,
                    "terminal_secret",
                    "Enter the terminal secret key",
                ));
            }
        }
        Ok(())
    }

    /// A device's own policy on a route it reached: an unapproved device is
    /// refused the routes only an approved one may use, and a peer's writes
    /// need `terminal_secret` set and sent, on any bind, since `secret_gate`
    /// passes without one on a tailnet or loopback address.
    pub(in crate::remote) fn device_gate(
        &self,
        spec: &RouteSpec,
        request: &Request,
        device: &Device,
        now: Instant,
    ) -> Result<(), Response> {
        if spec.approval == Approval::ApprovedOnly && !device.approved {
            return Err(error(
                403,
                "needs_approval",
                "Approve this device on the computer first",
            ));
        }
        if device.kind == Kind::Peer && request.method == Method::Post {
            self.peer_secret(request, now)?;
        }
        Ok(())
    }

    /// The terminal secret a peer's write must carry; a wrong one counts
    /// toward the lockout.
    pub(in crate::remote) fn peer_secret(
        &self,
        request: &Request,
        now: Instant,
    ) -> Result<(), Response> {
        let secret = &self.settings.terminal_secret;
        if !secret.is_set() {
            return Err(error(
                403,
                "secret_required",
                "A peer computer needs terminal_secret in ofa-remote.toml",
            ));
        }
        let given = request.header("x-ofa-terminal-secret");
        if given.is_some_and(|given| secret.matches(given)) {
            return Ok(());
        }
        if given.is_some() {
            self.fail(now, request.peer, Attempt::Token);
        }
        Err(error(
            403,
            "terminal_secret",
            "Enter the terminal secret key",
        ))
    }
}
