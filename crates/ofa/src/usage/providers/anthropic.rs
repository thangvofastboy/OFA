//! Anthropic API organization spend via the Admin cost report endpoint.
use crate::i18n::{tr, trf, trk};
use crate::{
    Result,
    usage::{
        model::{Account, Balance, Provider, Report, Section, Unit},
        probe::{Probe, Request, Secret},
        service::{Meta, Service, Setting, json, number},
        values::{https_base, usd},
    },
};
use serde::Deserialize;

const BASE: &str = "https://api.anthropic.com";
const DEFAULT_DAYS: u32 = 30;
const ANTHROPIC_VERSION: &str = "2023-06-01";

pub(crate) struct Anthropic;

static META: Meta = Meta::new("anthropic", "Anthropic API")
    .dashboard("https://console.anthropic.com/settings/cost")
    .status_page("https://status.anthropic.com")
    .settings(&[
        Setting::new(
            "admin_api_key",
            &["ANTHROPIC_ADMIN_API_KEY"],
            trk(
                "An Anthropic organization Admin API key (sk-ant-admin...) from \
                 https://console.anthropic.com/settings/admin-keys.",
            ),
        ),
        Setting::new(
            "days",
            &["ANTHROPIC_USAGE_DAYS"],
            trk("Optional. Days of organization API spend to total, 1 to 365. Defaults to 30."),
        ),
        Setting::new(
            "base_url",
            &["ANTHROPIC_API_URL"],
            trk("Optional HTTPS API URL for a proxy. Defaults to https://api.anthropic.com."),
        ),
    ]);

impl Service for Anthropic {
    fn meta(&self) -> &'static Meta {
        &META
    }

    fn fetch(&self, probe: &mut Probe) -> Option<Result<Report>> {
        let key = probe
            .setting("admin_api_key")
            .or_else(|| probe.env("ANTHROPIC_ADMIN_API_KEY"))?;
        Some(fetch(probe, &key))
    }
}

fn fetch(probe: &mut Probe, key: &Secret) -> Result<Report> {
    let base = https_base(probe.text_setting("base_url"), BASE)?;
    let days = probe
        .text_setting("days")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(DEFAULT_DAYS)
        .clamp(1, 365);
    let now = chrono::Utc::now();
    let start = (now - chrono::Duration::days(i64::from(days))).format("%Y-%m-%dT00:00:00Z");
    let end = now.format("%Y-%m-%dT23:59:59Z");
    let url = format!(
        "{base}/v1/organizations/cost_report?starting_at={start}&ending_at={end}&bucket_width=1d"
    );
    let request = Request::get(url)
        .secret_header("x-api-key", "", key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .header("Accept", "application/json");
    probe
        .body(request)
        .and_then(|body| parse_cost_report(&body, days))
}

/// Parses Anthropic's `/v1/organizations/cost_report` daily USD-cents response.
pub(crate) fn parse_cost_report(body: &str, days: u32) -> Result<Report> {
    let answer: CostReport = json(body)?;
    let mut daily_usd: Vec<f64> = Vec::with_capacity(answer.data.len());
    for bucket in &answer.data {
        let mut cents = 0.0;
        for line in &bucket.results {
            if let Some(val) = line.amount.filter(|v| v.is_finite()) {
                cents += val.max(0.0);
            }
        }
        daily_usd.push(cents / 100.0);
    }
    let today = daily_usd.last().copied().unwrap_or(0.0);
    let last_7d: f64 = daily_usd.iter().rev().take(7).sum();
    let total: f64 = daily_usd.iter().sum();

    let mut report = Report::new(Provider(&Anthropic), Account::default(), Vec::new())
        .with_balances([Balance::new(
            tr("Spend today"),
            today,
            Unit::Currency("USD".into()),
        )])
        .with_sections([Section::Facts {
            title: tr("Spend").into(),
            facts: vec![
                (tr("Last 7 days").into(), usd(last_7d)),
                (trf("Spend, last {} days", &[&days]), usd(total)),
            ],
        }]);
    report.balances[0].label = tr("Spend today").into();
    Ok(report)
}

#[derive(Deserialize)]
struct CostReport {
    #[serde(default)]
    data: Vec<CostBucket>,
}

#[derive(Deserialize)]
struct CostBucket {
    #[serde(default)]
    results: Vec<CostLine>,
}

#[derive(Deserialize)]
struct CostLine {
    #[serde(default, deserialize_with = "number")]
    amount: Option<f64>,
}
