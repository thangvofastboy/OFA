//! Estimated spend of the agents, per run: Claude Code and Codex
//! transcripts on this machine and on the SSH hosts runs were dispatched to
//! ([`remote`]) are scanned incrementally ([`scan`]), their tokens
//! priced from a bundled, overridable list ([`pricing`]), attributed to the
//! dispatched run whose worktree they ran in ([`attribute`]), and recorded in
//! OFA's ledger by a background thread ([`worker`]).
//!
//! Prices are list-price estimates, not invoices: a subscription plan pays
//! differently, and the bundled list ages.

mod attribute;
mod error;
mod pricing;
mod remote;
mod scan;
mod worker;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub use error::{Error, Result};
pub(crate) use pricing::override_path as pricing_path;
pub(crate) use worker::{Spend, claude_roots, install, refresh, remote_spend, spend};

/// `micro` millionths of a dollar as the user reads it: "$1,234.56", "<$0.01".
pub(crate) fn usd(micro: i64) -> String {
    match micro {
        ..=0 => "$0.00".into(),
        1..10_000 => "<$0.01".into(),
        _ => format!("${}", crate::usage::money(micro as f64 / 1e6)),
    }
}

/// A token count, shortened: "950", "12.3k", "4.5M".
pub(crate) fn tokens(count: u64) -> String {
    match count {
        ..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{:.1}k", count as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", count as f64 / 1e6),
        _ => format!("{:.1}B", count as f64 / 1e9),
    }
}
