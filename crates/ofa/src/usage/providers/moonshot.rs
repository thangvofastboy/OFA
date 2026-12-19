//! Moonshot Open Platform balance (`/v1/users/me/balance`).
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

const GLOBAL_BASE: &str = "https://api.moonshot.ai";
const CHINA_BASE: &str = "https://api.moonshot.cn";

pub(crate) struct Moonshot;

static META: Meta = Meta::new("moonshot", "Moonshot")
    .dashboard("https://platform.moonshot.ai/console/info")
    .status_page("https://status.moonshot.cn")
    .settings(&[
        Setting::new(
            "api_key",
            &["MOONSHOT_API_KEY"],
            trk("A Moonshot Open Platform API key from platform.moonshot.ai or platform.moonshot.cn."),
        ),
        Setting::new(
            "region",
            &["MOONSHOT_REGION"],
            trk("\"international\" for api.moonshot.ai (default) or \"china\" for api.moonshot.cn."),
        ),
        Setting::new(
            "base_url",
            &["MOONSHOT_API_URL"],
            trk("Optional HTTPS API URL override for Moonshot or a proxy."),
        ),
    ]);

impl Service for Moonshot {
    fn meta(&self) -> &'static Meta {
        &META
    }

    fn fetch(&self, probe: &mut Probe) -> Option<Result<Report>> {
        let key = probe
            .setting("api_key")
            .or_else(|| probe.env("MOONSHOT_API_KEY"))?;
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
    let currency = if is_china || base.contains(".cn") {
        "CNY"
    } else {
        "USD"
    };
    let request = Request::get(format!("{base}/v1/users/me/balance"))
        .bearer(key)
        .header("Accept", "application/json");
    probe
        .body(request)
        .and_then(|body| parse_balance_in(&body, currency))
}

/// Parses Moonshot's `/v1/users/me/balance` JSON response.
#[cfg(test)]
pub(crate) fn parse_balance(body: &str) -> Result<Report> {
    parse_balance_in(body, "USD")
}

pub(crate) fn parse_balance_in(body: &str, currency: &str) -> Result<Report> {
    let answer: BalanceResponse = json(body)?;
    if matches!(answer.status, Some(false)) || matches!(answer.code, Some(c) if c != 0) {
        return Err(Error::UsageRejected);
    }
    let data = answer.data.ok_or_else(invalid)?;
    let available = data
        .available_balance
        .filter(|v| v.is_finite())
        .ok_or_else(invalid)?;
    let cash = data.cash_balance.filter(|v| v.is_finite()).unwrap_or(0.0);
    let voucher = data
        .voucher_balance
        .filter(|v| v.is_finite())
        .unwrap_or(0.0);

    let unit = Unit::Currency(currency.to_owned());
    let facts = vec![
        (
            tr("Paid").into(),
            Balance::new(tr("Paid"), cash, unit.clone()).amount_text(),
        ),
        (
            tr("Granted").into(),
            Balance::new(tr("Granted"), voucher, unit.clone()).amount_text(),
        ),
    ];

    Ok(
        Report::new(Provider(&Moonshot), Account::default(), Vec::new())
            .with_balances([Balance::new(tr("Balance"), available, unit)])
            .with_sections([Section::Facts {
                title: tr("Credits").into(),
                facts,
            }]),
    )
}

#[derive(Deserialize)]
struct BalanceResponse {
    code: Option<i64>,
    status: Option<bool>,
    data: Option<BalanceData>,
}

#[derive(Deserialize)]
struct BalanceData {
    #[serde(default, deserialize_with = "number")]
    available_balance: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    cash_balance: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    voucher_balance: Option<f64>,
}
