//! Control socket handler for `ofa security`: serves the last background scan
//! held in `security::Latest` with bounded alerts per repo.

use crate::{
    control::protocol::{
        Call, ErrorCode, Response,
        security::{
            MAX_CLI_ALERTS_PER_REPO, Reply, SecurityAlertInfo, SecurityOp, SecurityRepoInfo,
        },
    },
    security::{
        Latest,
        model::{Alerts, FetchOutcome, Severity},
    },
};
use gpui::App;

pub(super) fn serve(call: Call<SecurityOp>, cx: &mut App) -> Response {
    let SecurityOp::List { repo, min_severity } = call.op;
    let limit = match min_severity.as_deref() {
        Some(raw) => match Severity::parse(raw) {
            Some(sev) => Some(sev),
            None => {
                return Response::error(
                    ErrorCode::InvalidRequest,
                    format!("Unknown severity {raw:?}"),
                );
            }
        },
        None => None,
    };
    let Some(latest) = cx.try_global::<Latest>() else {
        return Response::Security {
            reply: Reply::Alerts {
                repos: Vec::new(),
                updated_at: None,
            },
        };
    };
    let needle = repo.as_deref().map(str::to_ascii_lowercase);
    let repos = latest
        .repos
        .iter()
        .filter(|entry| {
            needle
                .as_deref()
                .is_none_or(|q| entry.name.to_ascii_lowercase().contains(q))
        })
        .map(|entry| match &entry.alerts {
            FetchOutcome::Loaded(Alerts::Off) => SecurityRepoInfo {
                name: entry.name.clone(),
                status: "off".into(),
                error: None,
                total: 0,
                alerts: Vec::new(),
            },
            FetchOutcome::Loaded(Alerts::Hidden) => SecurityRepoInfo {
                name: entry.name.clone(),
                status: "hidden".into(),
                error: None,
                total: 0,
                alerts: Vec::new(),
            },
            FetchOutcome::Failed(err) => SecurityRepoInfo {
                name: entry.name.clone(),
                status: "error".into(),
                error: Some(err.clone()),
                total: 0,
                alerts: Vec::new(),
            },
            FetchOutcome::Loaded(Alerts::Open { alerts, total }) => {
                let kept: Vec<SecurityAlertInfo> = alerts
                    .iter()
                    .filter(|alert| limit.is_none_or(|min| alert.severity <= min))
                    .take(MAX_CLI_ALERTS_PER_REPO)
                    .map(|alert| SecurityAlertInfo {
                        number: alert.number,
                        severity: alert.severity.as_str().to_owned(),
                        package: alert.package.clone(),
                        ecosystem: alert.ecosystem.clone(),
                        vulnerable: alert.vulnerable.clone(),
                        patched: alert.patched.clone(),
                        manifest: alert.manifest.clone(),
                        advisory: alert.advisory.clone(),
                        summary: alert.summary.clone(),
                        url: entry.alert_url(alert),
                    })
                    .collect();
                SecurityRepoInfo {
                    name: entry.name.clone(),
                    status: "open".into(),
                    error: None,
                    total: *total,
                    alerts: kept,
                }
            }
        })
        .collect();
    Response::Security {
        reply: Reply::Alerts {
            repos,
            updated_at: latest.updated_at.map(|ts| ts.to_rfc3339()),
        },
    }
}
