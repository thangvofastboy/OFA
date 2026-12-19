#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{
    Reading, UsageConfig,
    cookies::CookieJar,
    model::{Account, Kind, Provider, Report, WEEK, Window},
    probe::{Consent, Exec, Probe},
    registry,
};
use crate::Error;
use std::time::{Duration, Instant, SystemTime};

#[cfg(unix)]
mod browser_cookies;
#[cfg(unix)]
mod claude_keychain;
mod detect;
mod failed_reads;
mod footer_fit;
mod hover;
mod keychain_access;
mod labels;
mod new_providers;
#[cfg(unix)]
mod opencode_auth;
mod provider_data;
mod provider_settings;
mod refresh;
mod refresh_interval;
#[cfg(unix)]
mod remote_hosts;
mod saved_settings;
mod shown_providers;
mod status_bar_room;
mod swap_labels;

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn provider(id: &str) -> Provider {
    registry::find(id).unwrap()
}

fn report(provider: Provider, used: f64) -> Report {
    Report::new(
        provider,
        Account::default(),
        vec![Window::new(Kind::Session, used, None, None)],
    )
}

fn begin(usage: &mut super::Usage, host: &super::Host, now: Instant) {
    usage.host = Some(host.clone());
    usage.begin(host.clone(), now);
}
