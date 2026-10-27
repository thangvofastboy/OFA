use super::*;
use std::path::PathBuf;

mod checks;
mod controller;
mod decide;
mod report;
mod risk;
mod runner;
mod sanitize;
mod setup;
mod status;

/// An e2e report with `failed` failures among `results`.
pub(super) fn e2e_report(failed: u64, flaky: u64, results: &str) -> Vec<u8> {
    format!(
        r#"{{"schemaVersion":"report-1","run":{{"summary":{{"passed":3,"failed":{failed},"flaky":{flaky}}},"results":[{results}]}}}}"#
    )
    .into_bytes()
}

/// A failed e2e result.
pub(super) const FAILED_RESULT: &str = r#"{"title":"checkout keeps the cart","status":"failed","error":{"message":"expected 2 items, got 0"},"trace":".e2e/gate-1/checkout/trace.md"}"#;

/// An ocr report with `status` and `comments`.
pub(super) fn ocr_report(status: &str, comments: &str) -> Vec<u8> {
    format!(r#"{{"status":"{status}","thinking":"ignore me","comments":[{comments}]}}"#)
        .into_bytes()
}

pub(super) const HIGH_COMMENT: &str = r#"{"path":"src/cart.rs","start_line":10,"end_line":14,"content":"The total ignores discounts.","category":"correctness","severity":"high","suggestion_code":"total -= discount;"}"#;
pub(super) const LOW_COMMENT: &str = r#"{"path":"src/cart.rs","start_line":3,"content":"Rename this.","category":"style","severity":"low"}"#;

pub(super) fn path() -> PathBuf {
    PathBuf::from("report.json")
}

/// A failed test finding.
pub(super) fn finding(title: &str) -> Finding {
    Finding {
        title: title.to_owned(),
        detail: "boom".to_owned(),
        ..Finding::default()
    }
}
