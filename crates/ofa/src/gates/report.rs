//! The two tools' JSON reports, read through typed subsets of their
//! schemas, and what an exit code and report together decide. Fields the
//! gate does not use, such as a reviewer's `thinking`, are never read.
use super::{EnvError, Finding, Outcome, ReportError};
use crate::company::Severity;
use serde::Deserialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The largest report read.
pub(crate) const MAX_REPORT: u64 = 8 * 1024 * 1024;
/// The e2e report schema this build reads.
pub(crate) const E2E_SCHEMA: &str = "report-1";
/// Findings kept from one report; a fix task quotes fewer still.
const MAX_FINDINGS: usize = 200;

/// `report.json` as e2e writes it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct E2eReport {
    pub(crate) schema_version: String,
    pub(crate) run: E2eRun,
    /// Some versions list results beside `run` rather than in it.
    #[serde(default)]
    pub(crate) results: Vec<E2eResult>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct E2eRun {
    pub(crate) summary: E2eSummary,
    #[serde(default)]
    pub(crate) results: Vec<E2eResult>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct E2eSummary {
    #[serde(default)]
    pub(crate) failed: u64,
    #[serde(default)]
    pub(crate) flaky: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct E2eResult {
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) error: Option<E2eError>,
    #[serde(default, alias = "tracePath")]
    pub(crate) trace: Option<String>,
}

/// An error as a message, or an object holding one.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum E2eError {
    Text(String),
    Object {
        #[serde(default)]
        message: String,
    },
}

impl E2eError {
    fn message(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Object { message } => message,
        }
    }
}

impl E2eResult {
    fn failed(&self) -> bool {
        matches!(
            self.status.as_str(),
            "failed" | "fail" | "error" | "timedOut" | "timed_out"
        )
    }
}

/// The JSON `ocr review --format json` writes.
#[derive(Debug, Deserialize)]
pub(crate) struct OcrReport {
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) comments: Vec<OcrComment>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct OcrComment {
    #[serde(default)]
    pub(crate) path: Option<String>,
    #[serde(default)]
    pub(crate) start_line: Option<u64>,
    #[serde(default)]
    pub(crate) end_line: Option<u64>,
    #[serde(default)]
    pub(crate) content: String,
    #[serde(default)]
    pub(crate) category: Option<String>,
    #[serde(default)]
    pub(crate) severity: Option<String>,
    #[serde(default)]
    pub(crate) suggestion_code: Option<String>,
}

/// Parses an e2e report, refusing another schema version.
pub(crate) fn parse_e2e(bytes: &[u8]) -> Result<E2eReport, ReportError> {
    let report: E2eReport = serde_json::from_slice(bytes)?;
    if report.schema_version != E2E_SCHEMA {
        return Err(ReportError::Schema {
            found: report.schema_version,
            expected: E2E_SCHEMA,
        });
    }
    Ok(report)
}

pub(crate) fn parse_ocr(bytes: &[u8]) -> Result<OcrReport, ReportError> {
    Ok(serde_json::from_slice(bytes)?)
}

/// The file at `path`, at most [`MAX_REPORT`] bytes, written no earlier
/// than `since` so a report a previous run left is never taken for this
/// one's. Blocks.
pub(crate) fn read(path: &Path, since: Option<SystemTime>) -> Result<Vec<u8>, ReportError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ReportError::Missing);
        }
        Err(error) => return Err(error.into()),
    };
    if let Some(since) = since
        && file.metadata()?.modified()? < since
    {
        return Err(ReportError::Missing);
    }
    let mut bytes = Vec::new();
    file.take(MAX_REPORT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_REPORT {
        return Err(ReportError::TooLarge { limit: MAX_REPORT });
    }
    Ok(bytes)
}

/// The e2e gate's verdict from its exit code and its report: exit 0 with
/// no failed test passes, exit 1 fails with the failed tests, exits 2 to 4
/// are the environment's, and an unreadable report is never a pass.
pub(crate) fn e2e_verdict(
    code: Option<i32>,
    output: String,
    report: Result<Vec<u8>, ReportError>,
    path: PathBuf,
) -> Outcome {
    let code = match code {
        Some(code @ (0 | 1)) => code,
        Some(code @ 2..=4) => return Outcome::EnvError(EnvError::E2e { code, output }),
        Some(code) => {
            return Outcome::EnvError(EnvError::Exit {
                tool: "e2e",
                code,
                output,
            });
        }
        None => return Outcome::EnvError(EnvError::Signal { tool: "e2e" }),
    };
    let report = match report.and_then(|bytes| parse_e2e(&bytes)) {
        Ok(report) => report,
        Err(source) => {
            return Outcome::EnvError(EnvError::Report {
                tool: "e2e",
                path,
                source,
            });
        }
    };
    let summary = &report.run.summary;
    if code == 0 && summary.failed == 0 {
        return Outcome::Pass {
            flaky: summary.flaky,
        };
    }
    let findings: Vec<Finding> = report
        .run
        .results
        .iter()
        .chain(&report.results)
        .filter(|result| result.failed())
        .take(MAX_FINDINGS)
        .map(|result| Finding {
            title: result.title.clone(),
            detail: result
                .error
                .as_ref()
                .map(|error| error.message().to_owned())
                .unwrap_or_default(),
            location: result.trace.clone(),
            ..Finding::default()
        })
        .collect();
    if findings.is_empty() {
        // Failed per the summary or the exit code, with no result naming a
        // test: still a failure, told by its count.
        let failed = summary.failed.max(1);
        return Outcome::Fail(vec![Finding {
            title: format!("{failed} test(s) failed"),
            detail: "The report lists no failed test by name; run the tests to see them.".into(),
            ..Finding::default()
        }]);
    }
    Outcome::Fail(findings)
}

/// The review gate's verdict: exit 0, a status other than
/// `completed_with_errors`, and no comment at or above `threshold` pass,
/// as does a `skipped` review; any other exit, or a report that cannot be
/// read, is the environment's.
pub(crate) fn review_verdict(
    code: Option<i32>,
    output: String,
    report: Result<Vec<u8>, ReportError>,
    path: PathBuf,
    threshold: Severity,
) -> Outcome {
    match code {
        Some(0) => {}
        Some(code) => {
            return Outcome::EnvError(EnvError::Exit {
                tool: "ocr",
                code,
                output,
            });
        }
        None => return Outcome::EnvError(EnvError::Signal { tool: "ocr" }),
    }
    let report = match report.and_then(|bytes| parse_ocr(&bytes)) {
        Ok(report) => report,
        Err(source) => {
            return Outcome::EnvError(EnvError::Report {
                tool: "ocr",
                path,
                source,
            });
        }
    };
    match report.status.as_str() {
        "skipped" => return Outcome::Pass { flaky: 0 },
        "completed_with_errors" | "failed" | "error" => {
            return Outcome::EnvError(EnvError::CompletedWithErrors {
                status: report.status,
            });
        }
        _ => {}
    }
    let findings: Vec<Finding> = report
        .comments
        .into_iter()
        .map(|comment| {
            let severity = comment
                .severity
                .as_deref()
                .map_or(Severity::Medium, Severity::lenient);
            (severity, comment)
        })
        .filter(|(severity, _)| *severity >= threshold)
        .take(MAX_FINDINGS)
        .map(|(severity, comment)| Finding {
            title: comment.category.unwrap_or_default(),
            detail: comment.content,
            location: lines(comment.start_line, comment.end_line),
            file: comment.path,
            severity: Some(severity),
            suggestion: comment.suggestion_code,
        })
        .collect();
    if findings.is_empty() {
        Outcome::Pass { flaky: 0 }
    } else {
        Outcome::Fail(findings)
    }
}

fn lines(start: Option<u64>, end: Option<u64>) -> Option<String> {
    match (start, end) {
        (Some(start), Some(end)) if end > start => Some(format!("lines {start}-{end}")),
        (Some(line), _) | (None, Some(line)) => Some(format!("line {line}")),
        (None, None) => None,
    }
}
