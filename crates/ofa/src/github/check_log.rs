//! The end of a GitHub Actions job's log, and a clean excerpt of it ending on
//! the failure. GitHub answers a log request with a redirect to storage that
//! needs no token, so the token is sent only to `api.github.com`. Log text is
//! untrusted: timestamps, ANSI escapes, and bidi/control characters are
//! stripped before anything leaves GitHub transport.

use super::http::{agent, authorization};
use super::log;
use secrecy::SecretString;
use std::{
    collections::VecDeque,
    io::{self, Read},
    time::Duration,
};

#[cfg(test)]
mod tests;

/// Bytes of an excerpt at most.
pub(crate) const MAX_EXCERPT: usize = 8 * 1024;
/// Lines of an excerpt before the failure it ends on.
const LINES_BEFORE: usize = 80;
/// Bytes kept of the end of a log.
const TAIL: usize = 256 * 1024;
/// Bytes of a log read at most: past them its end is out of reach.
const READ_LIMIT: u64 = 64 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
const ERROR_MARK: &str = "##[error]";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("GitHub did not give a secure log address")]
    Location,
    #[error("Could not read the check log: {0}")]
    Read(#[from] io::Error),
    #[error("The check log is over 64 MiB; open it on GitHub instead")]
    TooLong,
}

/// Parses `https://github.com/<owner>/<repo>/actions/runs/<run>/job/<job>`
/// from a pull request check's details URL. Refuses any other host, scheme,
/// or path shape so log fetches cannot target arbitrary addresses.
pub(crate) fn parse_actions_job_url(url: &str) -> Option<(String, String, u64)> {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let rest = without_query.strip_prefix("https://github.com/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    let [owner, repo, "actions", "runs", run, "job", job] = parts.as_slice() else {
        return None;
    };
    let valid_slug = |segment: &str| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    if !valid_slug(owner) || !valid_slug(repo) {
        return None;
    }
    let _run: u64 = run.parse().ok()?;
    let job: u64 = job.parse().ok()?;
    Some(((*owner).to_owned(), (*repo).to_owned(), job))
}

/// Reads the bounded tail of a GitHub Actions job log. Blocking: call off the UI thread.
pub(crate) fn job_log(
    token: &SecretString,
    owner: &str,
    repo: &str,
    job: u64,
) -> crate::Result<String> {
    let agent = agent(TIMEOUT);
    let context = "check_log";
    let reply = agent
        .get(format!(
            "https://api.github.com/repos/{owner}/{repo}/actions/jobs/{job}/logs"
        ))
        .header("User-Agent", "Herdr-GPUI")
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("Authorization", authorization(token)?)
        .call()
        .map_err(log::network(context))?;
    let status = reply.status().as_u16();
    let location = reply
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok());
    let Some(location) = storage(status, location) else {
        return Err(refusal(status));
    };
    let mut log_reply = agent
        .get(location)
        .header("User-Agent", "Herdr-GPUI")
        .call()
        .map_err(log::network(context))?;
    let status = log_reply.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(crate::Error::GitHubStatus(status));
    }
    let tail_bytes = tail(log_reply.body_mut().as_reader(), TAIL, READ_LIMIT)?;
    Ok(String::from_utf8_lossy(&tail_bytes).into_owned())
}

fn storage(status: u16, location: Option<&str>) -> Option<&str> {
    location.filter(|url| (300..400).contains(&status) && url.starts_with("https://"))
}

fn refusal(status: u16) -> crate::Error {
    match status {
        401 => crate::Error::GitHubAuthentication,
        403 => crate::Error::GitHubForbidden,
        300..=399 => Error::Location.into(),
        status => crate::Error::GitHubStatus(status),
    }
}

fn tail(reader: impl Read, keep: usize, limit: u64) -> Result<Vec<u8>, Error> {
    let mut reader = reader.take(limit.saturating_add(1));
    let mut kept = VecDeque::with_capacity(keep);
    let mut chunk = [0; 16 * 1024];
    let mut total = 0;
    loop {
        let read = reader.read(&mut chunk).map_err(Error::Read)?;
        if read == 0 {
            return Ok(kept.into());
        }
        total += read as u64;
        if total > limit {
            return Err(Error::TooLong);
        }
        kept.extend(&chunk[..read]);
        kept.drain(..kept.len().saturating_sub(keep));
    }
}

/// Clean plain-text excerpt ending at the last `##[error]` line (or end),
/// capped at [`MAX_EXCERPT`] bytes; returns `(excerpt, truncated)`.
pub(crate) fn excerpt(log: &str) -> (String, bool) {
    let lines: Vec<String> = log.lines().map(plain).collect();
    let end = lines
        .iter()
        .rposition(|line| line.contains(ERROR_MARK))
        .map_or(lines.len(), |line| line + 1);
    let start = end.saturating_sub(LINES_BEFORE + 1);
    let dropped_edges = start > 0 || end < lines.len();
    let text = lines[start..end].join("\n");
    let mut from = text.len().saturating_sub(MAX_EXCERPT);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let kept = &text[from..];
    let kept = match kept.split_once('\n') {
        Some((_, rest)) if from > 0 => rest,
        _ => kept,
    };
    (kept.trim().to_owned(), dropped_edges || from > 0)
}

fn plain(line: &str) -> String {
    let line = line.strip_prefix('\u{feff}').unwrap_or(line);
    let line = match line.split_once(' ') {
        Some((stamp, rest)) if timestamp(stamp) => rest,
        _ => line,
    };
    let mut text = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                chars.find(|c| ('\u{40}'..='\u{7e}').contains(c));
            }
        } else if c == '\t' {
            text.push_str("    ");
        } else if !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            text.push(c);
        }
    }
    text
}

fn timestamp(word: &str) -> bool {
    word.len() >= 20 && word.ends_with('Z') && word.as_bytes()[10] == b'T'
}
