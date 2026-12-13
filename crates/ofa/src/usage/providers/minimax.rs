//! MiniMax Coding Plan quota windows (`/v1/api/openplatform/coding_plan/remains`).
use crate::i18n::trk;
use crate::{
    Error, Result,
    usage::{
        model::{Account, Kind, Provider, Report, SESSION, Window},
        probe::{Probe, Request, Secret},
        service::{Meta, Service, Setting, json, number},
        values::{https_base, invalid},
    },
};
use serde::Deserialize;
use std::time::{Duration, SystemTime};

const GLOBAL_BASE: &str = "https://api.minimax.io";
const CHINA_BASE: &str = "https://api.minimaxi.com";

pub(crate) struct Minimax;

static META: Meta = Meta::new("minimax", "MiniMax")
    .dashboard("https://platform.minimax.io/user-center/payment/coding-plan")
    .settings(&[
        Setting::new(
            "api_key",
            &["MINIMAX_API_KEY"],
            trk("A MiniMax Coding Plan API key from platform.minimax.io or platform.minimaxi.com."),
        ),
        Setting::new(
            "region",
            &["MINIMAX_REGION"],
            trk("\"international\" for api.minimax.io (default) or \"china\" for api.minimaxi.com."),
        ),
        Setting::new(
            "base_url",
            &["MINIMAX_API_URL"],
            trk("Optional HTTPS API URL override for MiniMax or a proxy."),
        ),
    ]);

impl Service for Minimax {
    fn meta(&self) -> &'static Meta {
        &META
    }

    fn fetch(&self, probe: &mut Probe) -> Option<Result<Report>> {
        let key = probe
            .setting("api_key")
            .or_else(|| probe.env("MINIMAX_API_KEY"))?;
        Some(fetch(probe, &key))
    }
}

fn fetch(probe: &mut Probe, key: &Secret) -> Result<Report> {
    let region = probe
        .text_setting("region")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let is_china = region == "china" || region == "cn";
    let default_base = if is_china { CHINA_BASE } else { GLOBAL_BASE };
    let base = https_base(probe.text_setting("base_url"), default_base)?;
    let request = Request::get(format!("{base}/v1/api/openplatform/coding_plan/remains"))
        .bearer(key)
        .header("Accept", "application/json");
    probe
        .body(request)
        .and_then(|body| parse_coding_plan(&body))
}

/// Parses MiniMax's Coding Plan `/v1/api/openplatform/coding_plan/remains` response.
pub(crate) fn parse_coding_plan(body: &str) -> Result<Report> {
    let answer: CodingPlanResponse = json(body)?;
    if let Some(resp) = &answer.base_resp
        && let Some(code) = resp.status_code
        && code != 0
    {
        return Err(if matches!(code, 1004 | 2049) {
            Error::UsageRejected
        } else {
            invalid()
        });
    }
    let models = answer.model_remains;
    if models.is_empty() {
        return Err(invalid());
    }
    let windows: Vec<Window> = models
        .into_iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let total = entry.current_interval_total_count?;
            if !total.is_finite() || total <= 0.0 {
                return None;
            }
            let used = entry
                .current_interval_usage_count
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            let pct = (used / total * 100.0).clamp(0.0, 100.0);
            let resets_at = entry
                .end_time
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|raw| {
                    let secs = if raw > 1e11 { raw / 1000.0 } else { raw };
                    SystemTime::UNIX_EPOCH + Duration::from_secs_f64(secs)
                });
            let kind = if idx == 0 {
                Kind::Session
            } else {
                Kind::Named(entry.model_name.unwrap_or_else(|| format!("Model {idx}")))
            };
            Some(Window::new(kind, pct, resets_at, Some(SESSION)))
        })
        .collect();
    if windows.is_empty() {
        return Err(invalid());
    }
    Ok(Report::new(
        Provider(&Minimax),
        Account::default(),
        windows,
    ))
}

#[derive(Deserialize)]
struct CodingPlanResponse {
    base_resp: Option<BaseResp>,
    #[serde(default)]
    model_remains: Vec<ModelRemain>,
}

#[derive(Deserialize)]
struct BaseResp {
    status_code: Option<i64>,
}

#[derive(Deserialize)]
struct ModelRemain {
    model_name: Option<String>,
    #[serde(default, deserialize_with = "number")]
    current_interval_total_count: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    current_interval_usage_count: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    end_time: Option<f64>,
}
