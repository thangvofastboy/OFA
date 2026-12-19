//! SiliconFlow user account & wallet balance (`/v1/user/info`).
use crate::i18n::{tr, trk};
use crate::{
    Error, Result,
    usage::{
        model::{Account, Balance, Provider, Report, Section, Unit},
        probe::{Probe, Request, Secret},
        service::{Meta, Service, Setting, json, number},
        values::{https_base, invalid},
    },
};
use serde::Deserialize;

const CHINA_BASE: &str = "https://api.siliconflow.cn";
const GLOBAL_BASE: &str = "https://api.siliconflow.com";

pub(crate) struct Siliconflow;

static META: Meta = Meta::new("siliconflow", "SiliconFlow")
    .dashboard("https://cloud.siliconflow.cn/bills")
    .settings(&[
        Setting::new(
            "api_key",
            &["SILICONFLOW_API_KEY"],
            trk("A SiliconFlow API key from https://cloud.siliconflow.cn/account/ak."),
        ),
        Setting::new(
            "region",
            &["SILICONFLOW_REGION"],
            trk("\"china\" for api.siliconflow.cn (default) or \"international\" for api.siliconflow.com."),
        ),
        Setting::new(
            "base_url",
            &["SILICONFLOW_API_URL"],
            trk("Optional HTTPS API URL override for SiliconFlow or a proxy."),
        ),
    ]);

impl Service for Siliconflow {
    fn meta(&self) -> &'static Meta {
        &META
    }

    fn fetch(&self, probe: &mut Probe) -> Option<Result<Report>> {
        let key = probe
            .setting("api_key")
            .or_else(|| probe.env("SILICONFLOW_API_KEY"))?;
        Some(fetch(probe, &key))
    }
}

fn fetch(probe: &mut Probe, key: &Secret) -> Result<Report> {
    let region = probe
        .text_setting("region")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let is_global = region == "international" || region == "global";
    let default_base = if is_global { GLOBAL_BASE } else { CHINA_BASE };
    let base = https_base(probe.text_setting("base_url"), default_base)?;
    let currency = if is_global || base.contains(".com") {
        "USD"
    } else {
        "CNY"
    };
    let request = Request::get(format!("{base}/v1/user/info"))
        .bearer(key)
        .header("Accept", "application/json");
    probe
        .body(request)
        .and_then(|body| parse_user_info_in(&body, currency))
}

/// Parses SiliconFlow's `/v1/user/info` JSON response.
#[cfg(test)]
pub(crate) fn parse_user_info(body: &str) -> Result<Report> {
    parse_user_info_in(body, "CNY")
}

pub(crate) fn parse_user_info_in(body: &str, currency: &str) -> Result<Report> {
    let answer: UserInfoResponse = json(body)?;
    if matches!(answer.status, Some(false))
        || matches!(answer.code, Some(c) if c != 20000 && c != 0)
    {
        return Err(Error::UsageRejected);
    }
    let data = answer.data.ok_or_else(invalid)?;
    let total = data
        .total_balance
        .or(data.balance)
        .filter(|v| v.is_finite())
        .ok_or_else(invalid)?;
    let gift = data.balance.filter(|v| v.is_finite()).unwrap_or(total);
    let charge = data.charge_balance.filter(|v| v.is_finite()).unwrap_or(0.0);

    let unit = Unit::Currency(currency.to_owned());
    let account = Account {
        email: data.email.filter(|s| !s.trim().is_empty()),
        plan: data.name.filter(|s| !s.trim().is_empty()),
    };
    let facts = vec![
        (
            tr("Paid").into(),
            Balance::new(tr("Paid"), charge, unit.clone()).amount_text(),
        ),
        (
            tr("Granted").into(),
            Balance::new(tr("Granted"), gift, unit.clone()).amount_text(),
        ),
    ];

    Ok(Report::new(Provider(&Siliconflow), account, Vec::new())
        .with_balances([Balance::new(tr("Balance"), total, unit)])
        .with_sections([Section::Facts {
            title: tr("Credits").into(),
            facts,
        }]))
}

#[derive(Deserialize)]
struct UserInfoResponse {
    code: Option<i64>,
    status: Option<bool>,
    data: Option<UserInfoData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserInfoData {
    name: Option<String>,
    email: Option<String>,
    #[serde(default, deserialize_with = "number")]
    balance: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    charge_balance: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    total_balance: Option<f64>,
}
