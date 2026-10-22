//! Posting to a channel over Discord's HTTP API.
use super::Error;
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use std::time::Duration;

const API: &str = "https://discord.com/api/v10";
const TIMEOUT: Duration = Duration::from_secs(10);
/// Discord refuses a message longer than this many characters.
const LIMIT: usize = 2_000;

/// Whether `id` is a channel id: digits only, so it can sit in a URL path.
pub(crate) fn valid_id(id: &str) -> bool {
    (15..=25).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Splits `text` into messages Discord accepts, on character boundaries.
pub(super) fn chunks(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(LIMIT)
        .map(|part| part.iter().collect::<String>())
        .filter(|part| !part.trim().is_empty())
        .collect()
}

/// Posts `text` to `channel`. Mentions are switched off, so a message cannot
/// ping `@everyone` through the bot. Blocks: call it from a worker.
pub(super) fn post(token: &SecretString, channel: &str, text: &str) -> Result<(), Error> {
    if !valid_id(channel) {
        return Err(Error::Protocol);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    for part in chunks(text) {
        let url = format!("{API}/channels/{channel}/messages");
        let body = json!({ "content": part, "allowed_mentions": { "parse": [] } }).to_string();
        let send = || {
            agent
                .post(&url)
                .header("Authorization", format!("Bot {}", token.expose_secret()))
                .header("User-Agent", "DiscordBot (ofa, 1)")
                .header("Content-Type", "application/json")
                .send(&body)
        };
        let mut response = send()?;
        if response.status().as_u16() == 429 {
            // One patient retry; a bot that keeps hitting the limit gives up.
            std::thread::sleep(Duration::from_secs(2));
            response = send()?;
        }
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(Error::Status { status });
        }
    }
    Ok(())
}
