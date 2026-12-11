// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/control/server/hosts/security.rs.
// Changes: Dependabot alerts only, answered app-wide from `security::Last`, filtered by repository
// and severity before the bound applies.
//! `security`: the Dependabot alerts the Security tab last read. It starts
//! no read of its own, and the answer stays within the control socket's
//! message bound: counts alone cannot bound it, since each field is capped
//! in characters, which are up to four bytes and JSON escapes some to six.
use crate::{
    control::protocol::{
        Call, ErrorCode, MAX_MESSAGE, Response,
        security::{Reply, Repository, SecurityOp, State},
    },
    security::{Alerts, Last, Repo, Severity, valid_name},
};
use gpui::App;

/// The most alerts one answer carries; each repository's `total` still
/// counts them all.
pub(super) const MAX_ALERTS: usize = 200;
/// Room for the repositories in one answer, short of the message bound by
/// the envelope.
const BUDGET: usize = MAX_MESSAGE - 4096;

pub(super) fn serve(call: Call<SecurityOp>, cx: &mut App) -> Response {
    let SecurityOp::List { repo, min_severity } = call.op;
    if repo.as_deref().is_some_and(|name| !valid_name(name)) {
        return Response::error(ErrorCode::InvalidRequest, "Name a repository as owner/name");
    }
    let (read_at, repositories, cut) = match cx.try_global::<Last>() {
        None => (None, Vec::new(), false),
        Some(last) => {
            let wanted = last.repos.iter().filter(|kept| {
                repo.as_deref()
                    .is_none_or(|name| kept.name.eq_ignore_ascii_case(name))
            });
            let (repositories, cut) = within(wanted, min_severity, BUDGET);
            (last.read_at, repositories, cut)
        }
    };
    Response::Security {
        reply: Reply::List {
            read_at,
            repositories,
            cut,
        },
    }
}

/// Each repository with its alerts at least as severe as `min`, up to
/// [`MAX_ALERTS`] in all and within `budget` bytes of JSON, and whether any
/// were left out.
pub(super) fn within<'a>(
    repos: impl IntoIterator<Item = &'a Repo>,
    min: Option<Severity>,
    budget: usize,
) -> (Vec<Repository>, bool) {
    let mut left = MAX_ALERTS;
    let mut used = 0usize;
    let mut cut = false;
    let mut repositories = Vec::new();
    // Each item is charged its JSON and the comma before it.
    let mut fits = |size: usize| {
        let after = used.saturating_add(size).saturating_add(1);
        if after > budget {
            return false;
        }
        used = after;
        true
    };
    for repo in repos {
        let mut info = shell(repo);
        if !fits(json_len(&info)) {
            cut = true;
            break;
        }
        let listed = repo
            .open()
            .iter()
            .filter(|alert| min.is_none_or(|min| alert.severity <= min));
        for alert in listed {
            if left == 0 || !fits(json_len(alert)) {
                cut = true;
                break;
            }
            left -= 1;
            info.alerts.push(alert.clone());
        }
        repositories.push(info);
    }
    (repositories, cut)
}

fn json_len(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |bytes| bytes.len())
}

/// The repository's state, without its alerts yet. A failure's text is the
/// display text the tab shows.
fn shell(repo: &Repo) -> Repository {
    let (state, total, error) = match &repo.alerts {
        Ok(Alerts::Open { total, .. }) => (State::Open, *total, None),
        Ok(Alerts::Off) => (State::Off, 0, None),
        Ok(Alerts::Hidden) => (State::Hidden, 0, None),
        Err(error) => (State::Failed, 0, Some(error.to_string())),
    };
    Repository {
        name: repo.name.clone(),
        url: repo.alerts_url(),
        state,
        total,
        error,
        alerts: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
