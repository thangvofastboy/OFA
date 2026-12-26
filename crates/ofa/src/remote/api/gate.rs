//! The secret-key gates on calls as weighty as typing into a shell.
use super::{Api, error};
use crate::remote::{
    config::tailnet_or_loopback,
    http::{Request, Response},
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
                    self.fail(now, request.peer);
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
}
