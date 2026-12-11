//! Caller side of `ofa security [list] [--repo REPO] [--min-severity LEVEL]`.

use super::{Context, Output, unexpected};
use crate::{
    cli::control::SecurityCommand,
    control::protocol::{
        Request, Response,
        security::{Reply, SecurityOp},
    },
};
use std::fmt::Write as _;

pub(super) fn security(command: SecurityCommand, context: &Context) -> crate::Result<Output> {
    let SecurityCommand::List { repo, min_severity } = command;
    match context.call(Request::Security, SecurityOp::List { repo, min_severity })? {
        Response::Security {
            reply: Reply::Alerts { repos, updated_at },
        } => {
            let empty = repos.is_empty()
                || repos
                    .iter()
                    .all(|repo| repo.alerts.is_empty() && repo.status == "open");
            let mut text = String::new();
            if repos.is_empty() {
                text.push_str("No security alerts read yet");
            } else {
                for repo in &repos {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    let _ = writeln!(text, "# {} ({})", repo.name, repo.status);
                    if let Some(err) = &repo.error {
                        let _ = writeln!(text, "  error: {err}");
                        continue;
                    }
                    if repo.alerts.is_empty() {
                        let _ = writeln!(text, "  no open alerts");
                        continue;
                    }
                    for alert in &repo.alerts {
                        let version = match &alert.patched {
                            Some(patched) => format!("{} -> {patched}", alert.vulnerable),
                            None => alert.vulnerable.clone(),
                        };
                        let _ = writeln!(
                            text,
                            "  {:<8} {:<20} {:<18} {:<24} {}",
                            alert.severity, alert.package, version, alert.manifest, alert.advisory
                        );
                    }
                }
            }
            let output = Output::data(
                text.trim_end().to_owned(),
                &serde_json::json!({ "repos": repos, "updated_at": updated_at }),
            )?;
            Ok(if empty { output.nothing() } else { output })
        }
        response => Err(unexpected(response)),
    }
}
