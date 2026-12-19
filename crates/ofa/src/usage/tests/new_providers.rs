use super::*;
use crate::usage::{
    model::{Section, Unit},
    providers::{anthropic, minimax, moonshot, siliconflow},
};

#[test]
fn anthropic_cost_report_parses_daily_spend_and_totals() {
    let body = r#"{
        "data": [
            {"results": [{"amount": "150.0"}, {"amount": "50.0"}]},
            {"results": [{"amount": "425.0"}]}
        ]
    }"#;
    let report = anthropic::parse_cost_report(body, 30).unwrap();
    assert_eq!(report.provider, provider("anthropic"));
    assert_eq!(report.balances.len(), 1);
    assert!((report.balances[0].amount - 4.25).abs() < 1e-6);
    assert_eq!(report.balances[0].unit, Unit::Currency("USD".into()));
    let Section::Facts { facts, .. } = &report.sections[0] else {
        panic!("expected Facts section");
    };
    assert_eq!(facts.len(), 2);
    assert_eq!(facts[0].1, "$6.25");
    assert_eq!(facts[1].1, "$6.25");
}

#[test]
fn moonshot_balance_parses_and_rejects_errors() {
    let ok = r#"{
        "code": 0,
        "status": true,
        "data": {
            "available_balance": 24.5,
            "cash_balance": 14.5,
            "voucher_balance": 10.0
        }
    }"#;
    let report = moonshot::parse_balance(ok).unwrap();
    assert_eq!(report.provider, provider("moonshot"));
    assert!((report.balances[0].amount - 24.5).abs() < 1e-6);

    let bad = r#"{"code": 401, "status": false}"#;
    assert!(matches!(
        moonshot::parse_balance(bad),
        Err(Error::UsageRejected)
    ));
}

#[test]
fn siliconflow_user_info_extracts_account_and_balance() {
    let ok = r#"{
        "code": 20000,
        "status": true,
        "data": {
            "name": "Dev Team",
            "email": "dev@example.com",
            "balance": "12.00",
            "chargeBalance": "30.00",
            "totalBalance": "42.00"
        }
    }"#;
    let report = siliconflow::parse_user_info(ok).unwrap();
    assert_eq!(report.provider, provider("siliconflow"));
    assert_eq!(report.account.email.as_deref(), Some("dev@example.com"));
    assert_eq!(report.account.plan.as_deref(), Some("Dev Team"));
    assert!((report.balances[0].amount - 42.0).abs() < 1e-6);
}

#[test]
fn minimax_coding_plan_parses_windows_and_checks_status() {
    let ok = r#"{
        "base_resp": {"status_code": 0, "status_msg": "success"},
        "model_remains": [
            {
                "model_name": "MiniMax-M2.5",
                "current_interval_total_count": 1000,
                "current_interval_usage_count": 250,
                "end_time": 1790324400000
            },
            {
                "model_name": "MiniMax-M2.5-Highspeed",
                "current_interval_total_count": 500,
                "current_interval_usage_count": 100,
                "end_time": 1790324400
            }
        ]
    }"#;
    let report = minimax::parse_coding_plan(ok).unwrap();
    assert_eq!(report.provider, provider("minimax"));
    assert_eq!(report.windows.len(), 2);
    assert_eq!(report.windows[0].kind, Kind::Session);
    assert_eq!(report.windows[0].percent(), 25);
    assert_eq!(
        report.windows[1].kind,
        Kind::Named("MiniMax-M2.5-Highspeed".into())
    );
    assert_eq!(report.windows[1].percent(), 20);

    let rejected = r#"{"base_resp": {"status_code": 1004, "status_msg": "unauthorized"}}"#;
    assert!(matches!(
        minimax::parse_coding_plan(rejected),
        Err(Error::UsageRejected)
    ));
}
