//! A peer's terminal secret, which its OFA wants on every write. It is asked
//! for in this computer's window, kept in memory for the session per peer,
//! and dropped when the peer is forgotten, when OFA quits, or after three
//! refusals in a row. It is never written to disk or printed.
use std::collections::HashMap;

/// Refusals in a row after which the secret is dropped and asked again.
pub(crate) const MAX_FAILURES: u8 = 3;
/// The peer accepts 16 to 128 visible ASCII characters.
const SHORTEST: usize = 16;
const LONGEST: usize = 128;

/// A terminal secret. Its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    /// The secret if it is one the peer could accept.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let visible = text.bytes().all(|byte| byte.is_ascii_graphic());
        (visible && (SHORTEST..=LONGEST).contains(&text.len())).then(|| Self(text.to_owned()))
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

struct Held {
    failures: u8,
    secret: Secret,
}

/// The secrets given this session, by the peer's host.
#[derive(Default)]
pub(crate) struct Secrets {
    by_host: HashMap<String, Held>,
}

/// Kept for the app's life, so quitting drops every secret with it.
impl gpui::Global for Secrets {}

/// Which hosts hold a secret, never the secrets.
impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secrets")
            .field("held", &self.by_host.len())
            .finish()
    }
}

impl Secrets {
    pub(crate) fn set(&mut self, host: &str, secret: Secret) {
        self.by_host.insert(
            host.to_owned(),
            Held {
                failures: 0,
                secret,
            },
        );
    }

    pub(crate) fn get(&self, host: &str) -> Option<&Secret> {
        self.by_host.get(host).map(|held| &held.secret)
    }

    /// The peer took it: the count of refusals starts again.
    pub(crate) fn accepted(&mut self, host: &str) {
        if let Some(held) = self.by_host.get_mut(host) {
            held.failures = 0;
        }
    }

    /// The peer refused it; whether that was the last allowed refusal, after
    /// which it is gone and must be asked for again.
    pub(crate) fn refused(&mut self, host: &str) -> bool {
        let Some(held) = self.by_host.get_mut(host) else {
            return false;
        };
        held.failures += 1;
        if held.failures < MAX_FAILURES {
            return false;
        }
        self.by_host.remove(host);
        true
    }

    /// The peer was forgotten.
    /// The secret held for `host`, copied for a background job.
    pub(crate) fn copy(&self, host: &str) -> Option<Secret> {
        self.get(host).cloned()
    }

    pub(crate) fn forget(&mut self, host: &str) {
        self.by_host.remove(host);
    }
}
