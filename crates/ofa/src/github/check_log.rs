// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-github/src/check_log.rs.
// Changes: OFA's `github::http` agent and root errors, a `cut` flag for the phone, no GitHub
// Enterprise host (OFA only reaches api.github.com).
//! The end of a GitHub Actions job's log, and the excerpt of it a phone
//! shows. GitHub answers a log request with a redirect to storage that needs
//! no token, so the token goes to api.github.com alone. A failure is written
//! last, so the reader keeps a log's tail rather than its start, and refuses
//! a log too long to reach the end of. Log text is untrusted.

use super::{
    http::{agent, authorization},
    log,
};
use secrecy::SecretString;
use std::{collections::VecDeque, io::Read, time::Duration};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

/// Why a job's log could not be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("GitHub did not say where the job's log is.")]
    Location,
    #[error("The job's log could not be read.")]
    Read(#[source] std::io::Error),
    #[error("The job's log is too long to read to its end.")]
    TooLong,
    // keep-sorted end
}

/// Bytes of an excerpt at most.
pub(crate) const MAX_EXCERPT: usize = 8 * 1024;
/// Lines of an excerpt before the failure it ends on.
const LINES_BEFORE: usize = 80;
/// Bytes kept of the end of a log.
const TAIL: usize = 256 * 1024;
/// Bytes of a log read at most: past them its end, and so its failure, is
/// out of reach.
const READ_LIMIT: u64 = 64 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
/// What GitHub Actions writes before a line that failed the step.
const ERROR_MARK: &str = "##[error]";

/// The end of job `job`'s log in `owner/repo`, which the caller took from a
/// verified pull request, and whether its start was cut off. Blocking: never
/// call it on the UI thread.
pub(crate) fn job_log(
    token: &SecretString,
    owner: &str,
    repo: &str,
    job: u64,
) -> crate::Result<(String, bool)> {
    let agent = agent(TIMEOUT);
    let reply = agent
        .get(format!(
            "https://api.github.com/repos/{owner}/{repo}/actions/jobs/{job}/logs"
        ))
        .header("User-Agent", "Herdr-GPUI")
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("Authorization", authorization(token)?)
        .call()
        .map_err(log::network("check_log"))?;
    let status = reply.status().as_u16();
    let location = reply
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok());
    let Some(location) = storage(status, location) else {
        return Err(refusal(status));
    };
    // The agent follows no redirect, so the token never reaches storage.
    let mut stored = agent
        .get(location)
        .header("User-Agent", "Herdr-GPUI")
        .call()
        .map_err(log::network("check_log"))?;
    let status = stored.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(crate::Error::GitHubStatus(status));
    }
    let (tail, cut) = tail(stored.body_mut().as_reader(), TAIL, READ_LIMIT)?;
    Ok((String::from_utf8_lossy(&tail).into_owned(), cut))
}

/// The GitHub Actions job a check's link names, when it is a job of
/// `owner/repo`: `https://github.com/<owner>/<repo>/actions/runs/<run>/job/<job>`.
/// Any other link has no log OFA reads.
pub(crate) fn actions_job(url: &str, owner: &str, repo: &str) -> Option<u64> {
    let path = url
        .strip_prefix("https://github.com/")?
        .split(['?', '#'])
        .next()?;
    let parts: Vec<&str> = path.split('/').collect();
    let [found_owner, found_repo, "actions", "runs", run, "job", job] = parts.as_slice() else {
        return None;
    };
    let number = |text: &str| {
        !text.is_empty() && text.len() <= 20 && text.bytes().all(|b| b.is_ascii_digit())
    };
    if !found_owner.eq_ignore_ascii_case(owner)
        || !found_repo.eq_ignore_ascii_case(repo)
        || !number(*run)
        || !number(*job)
    {
        return None;
    }
    job.parse().ok()
}

/// Where a log request's redirect leads. It carries no token, but a plain
/// address would still let the network rewrite the log.
pub(super) fn storage(status: u16, location: Option<&str>) -> Option<&str> {
    location.filter(|url| (300..400).contains(&status) && url.starts_with("https://"))
}

pub(super) fn refusal(status: u16) -> crate::Error {
    match status {
        401 => crate::Error::GitHubAuthentication,
        403 => crate::Error::GitHubForbidden,
        300..=399 => Error::Location.into(),
        status => crate::Error::GitHubStatus(status),
    }
}

/// The last `keep` bytes of `reader`, and whether bytes before them were
/// dropped. A reader that does not end within `limit` bytes is refused:
/// what is read by then is not the end, and would pass for it.
pub(super) fn tail(reader: impl Read, keep: usize, limit: u64) -> Result<(Vec<u8>, bool), Error> {
    let mut reader = reader.take(limit.saturating_add(1));
    let mut kept = VecDeque::with_capacity(keep);
    let mut chunk = [0; 16 * 1024];
    let mut total = 0;
    loop {
        let read = reader.read(&mut chunk).map_err(Error::Read)?;
        if read == 0 {
            return Ok((kept.into(), total > keep as u64));
        }
        total += read as u64;
        if total > limit {
            return Err(Error::TooLong);
        }
        kept.extend(&chunk[..read]);
        kept.drain(..kept.len().saturating_sub(keep));
    }
}

/// What a phone shows of `log`: the lines leading to its last error, or its
/// end when it marks none, as plain text within [`MAX_EXCERPT`], and whether
/// any of the log was left out.
pub(crate) fn excerpt(log: &str) -> (String, bool) {
    let lines: Vec<String> = log.lines().map(plain).collect();
    let end = lines
        .iter()
        .rposition(|line| line.contains(ERROR_MARK))
        .map_or(lines.len(), |line| line + 1);
    let start = end.saturating_sub(LINES_BEFORE + 1);
    let text = lines[start..end].join("\n");
    let mut from = text.len().saturating_sub(MAX_EXCERPT);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let kept = &text[from..];
    // A cut line reads as a mistake; the next whole one starts better.
    let kept = match kept.split_once('\n') {
        Some((_, rest)) if from > 0 => rest,
        _ => kept,
    };
    let left_out = start > 0 || end < lines.len() || from > 0;
    (kept.trim().to_owned(), left_out)
}

/// A log line without its timestamp, colors, or anything else that is not
/// text.
pub(super) fn plain(line: &str) -> String {
    let line = line.strip_prefix('\u{feff}').unwrap_or(line);
    let line = match line.split_once(' ') {
        Some((stamp, rest)) if timestamp(stamp) => rest,
        _ => line,
    };
    let mut text = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // A color: `ESC [`, parameters, then one final letter.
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

/// Whether `word` is the time GitHub Actions starts each line with.
fn timestamp(word: &str) -> bool {
    word.len() >= 20 && word.ends_with('Z') && word.as_bytes()[10] == b'T'
}
