//! Two-way link between an agent's tab and a Discord channel. A bot the user
//! made reads the channel over Discord's gateway: a message from an allowed
//! user is typed into the linked agent's pane, and the agent's status changes
//! are posted back. The bot token lives in the system keyring. Nothing here
//! runs unless `[discord] enabled = true`, and only a user named in
//! `allowed_users` is ever obeyed.
mod bridge;
mod error;
mod gateway;
mod pump;
mod report;
mod rest;
mod settings;
mod token;
mod wire;

#[cfg(test)]
mod tests;

pub(crate) use bridge::Bridge;
pub use error::Error;
#[cfg(all(test, unix))]
pub(crate) use pump::{Discord, Link, install_idle_bridge};
pub(crate) use pump::{PendingLink, confirm_link, install};
#[cfg(unix)]
pub(crate) use pump::{prepare_link, unlink};
pub(crate) use report::{Report, Token, report, update_settings};
pub(crate) use settings::Settings;
pub(crate) use token::{clear as clear_token, load as load_token, save as save_token};
pub(crate) use wire::Inbound;
