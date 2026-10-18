use super::*;
use crate::company::Severity;
use crate::gates::report::{self as reports, e2e_verdict, parse_e2e, review_verdict};

fn e2e(code: Option<i32>, report: Vec<u8>) -> Outcome {
    e2e_verdict(code, String::new(), Ok(report), path())
}

fn review(code: Option<i32>, report: Vec<u8>, threshold: Severity) -> Outcome {
    review_verdict(code, String::new(), Ok(report), path(), threshold)
}

#[test]
fn e2e_passes_on_exit_zero_with_no_failures_and_counts_flaky_tests() {
    assert!(matches!(
        e2e(Some(0), e2e_report(0, 2, "")),
        Outcome::Pass { flaky: 2 }
    ));
}

#[test]
fn e2e_fails_with_each_failed_test_title_error_and_trace() {
    let Outcome::Fail(findings) = e2e(Some(1), e2e_report(1, 0, FAILED_RESULT)) else {
        panic!("not a failure");
    };
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].title, "checkout keeps the cart");
    assert_eq!(findings[0].detail, "expected 2 items, got 0");
    assert_eq!(
        findings[0].location.as_deref(),
        Some(".e2e/gate-1/checkout/trace.md")
    );
}

#[test]
fn e2e_exit_zero_with_failures_in_the_summary_is_no_pass() {
    let Outcome::Fail(findings) = e2e(Some(0), e2e_report(2, 0, "")) else {
        panic!("not a failure");
    };
    // No result names a test, so the count stands in.
    assert_eq!(findings.len(), 1);
    assert!(findings[0].title.starts_with("2 test"));
}

#[test]
fn e2e_exit_codes_two_to_four_are_environment_errors() {
    for code in 2..=4 {
        match e2e(Some(code), e2e_report(1, 0, FAILED_RESULT)) {
            Outcome::EnvError(EnvError::E2e { code: found, .. }) => assert_eq!(found, code),
            other => panic!("exit {code} gave {other:?}"),
        }
    }
    assert!(
        EnvError::E2e {
            code: 3,
            output: String::new()
        }
        .to_string()
        .contains("API key")
    );
    assert!(matches!(
        e2e(Some(9), Vec::new()),
        Outcome::EnvError(EnvError::Exit { code: 9, .. })
    ));
    assert!(matches!(
        e2e(None, Vec::new()),
        Outcome::EnvError(EnvError::Signal { .. })
    ));
}

#[test]
fn e2e_refuses_another_schema_and_an_unreadable_report() {
    let wrong = br#"{"schemaVersion":"report-2","run":{"summary":{"failed":0}}}"#;
    assert!(matches!(
        parse_e2e(wrong),
        Err(ReportError::Schema { found, .. }) if found == "report-2"
    ));
    match e2e(Some(0), wrong.to_vec()) {
        Outcome::EnvError(EnvError::Report { source, .. }) => {
            assert!(matches!(source, ReportError::Schema { .. }));
        }
        other => panic!("{other:?}"),
    }
    let missing = e2e_verdict(Some(0), String::new(), Err(ReportError::Missing), path());
    assert!(matches!(
        missing,
        Outcome::EnvError(EnvError::Report {
            source: ReportError::Missing,
            ..
        })
    ));
    assert!(matches!(
        e2e(Some(1), b"not json".to_vec()),
        Outcome::EnvError(EnvError::Report {
            source: ReportError::Json(_),
            ..
        })
    ));
}

#[test]
fn e2e_results_may_sit_beside_the_run() {
    let report = format!(
        r#"{{"schemaVersion":"report-1","run":{{"summary":{{"failed":1}}}},"results":[{FAILED_RESULT}]}}"#
    );
    let Outcome::Fail(findings) = e2e(Some(1), report.into_bytes()) else {
        panic!("not a failure");
    };
    assert_eq!(findings[0].title, "checkout keeps the cart");
}

#[test]
fn review_passes_below_the_threshold_and_when_skipped() {
    assert!(matches!(
        review(
            Some(0),
            ocr_report("completed", LOW_COMMENT),
            Severity::High
        ),
        Outcome::Pass { .. }
    ));
    assert!(matches!(
        review(Some(0), ocr_report("skipped", HIGH_COMMENT), Severity::High),
        Outcome::Pass { .. }
    ));
}

#[test]
fn review_fails_on_comments_at_or_above_the_threshold() {
    let comments = format!("{HIGH_COMMENT},{LOW_COMMENT}");
    let Outcome::Fail(findings) =
        review(Some(0), ocr_report("completed", &comments), Severity::High)
    else {
        panic!("not a failure");
    };
    assert_eq!(findings.len(), 1);
    let found = &findings[0];
    assert_eq!(found.file.as_deref(), Some("src/cart.rs"));
    assert_eq!(found.location.as_deref(), Some("lines 10-14"));
    assert_eq!(found.severity, Some(Severity::High));
    assert_eq!(found.suggestion.as_deref(), Some("total -= discount;"));
    let Outcome::Fail(findings) =
        review(Some(0), ocr_report("completed", &comments), Severity::Low)
    else {
        panic!("not a failure");
    };
    assert_eq!(findings.len(), 2);
}

#[test]
fn review_errors_are_never_a_pass() {
    assert!(matches!(
        review(
            Some(0),
            ocr_report("completed_with_errors", ""),
            Severity::High
        ),
        Outcome::EnvError(EnvError::CompletedWithErrors { .. })
    ));
    assert!(matches!(
        review(Some(2), ocr_report("completed", ""), Severity::High),
        Outcome::EnvError(EnvError::Exit { code: 2, .. })
    ));
    assert!(matches!(
        review(Some(0), b"{".to_vec(), Severity::High),
        Outcome::EnvError(EnvError::Report { .. })
    ));
    let missing = review_verdict(
        Some(0),
        String::new(),
        Err(ReportError::Missing),
        path(),
        Severity::High,
    );
    assert!(matches!(
        missing,
        Outcome::EnvError(EnvError::Report { .. })
    ));
}

#[test]
fn reports_are_read_bounded_and_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    assert!(matches!(
        reports::read(&file, None),
        Err(ReportError::Missing)
    ));
    std::fs::write(&file, b"{}").unwrap();
    assert_eq!(reports::read(&file, None).unwrap(), b"{}");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    assert!(matches!(
        reports::read(&file, Some(later)),
        Err(ReportError::Missing)
    ));
    let big = vec![b' '; usize::try_from(reports::MAX_REPORT).unwrap() + 1];
    std::fs::write(&file, big).unwrap();
    assert!(matches!(
        reports::read(&file, None),
        Err(ReportError::TooLarge { .. })
    ));
}

#[test]
fn severities_read_generously_from_reports() {
    assert_eq!(Severity::lenient("CRITICAL"), Severity::Critical);
    assert_eq!(Severity::lenient("major"), Severity::High);
    assert_eq!(Severity::lenient("nit"), Severity::Low);
    assert_eq!(Severity::lenient("whatever"), Severity::Medium);
}
