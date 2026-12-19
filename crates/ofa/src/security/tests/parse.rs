use super::*;
use crate::security::model::parse;

#[test]
fn a_recorded_answer_lists_the_most_severe_first() {
    let answer: serde_json::Value = serde_json::from_str(ANSWER).unwrap();
    let Alerts::Open { alerts, total } = parse(&answer).unwrap() else {
        panic!("alerts are on in the recording");
    };
    assert_eq!(total, 104, "GitHub's count, past the page read");
    let numbers: Vec<u64> = alerts.iter().map(|alert| alert.number).collect();
    // The alert without a vulnerability and the null node are left out.
    assert_eq!(numbers, [12, 9, 7]);
    let severities: Vec<Severity> = alerts.iter().map(|alert| alert.severity).collect();
    assert_eq!(
        severities,
        [Severity::Critical, Severity::High, Severity::Moderate]
    );
    let lodash = &alerts[0];
    assert_eq!(lodash.ecosystem, "npm");
    assert_eq!(lodash.patched.as_deref(), Some("4.17.21"));
    assert_eq!(lodash.manifest, "package.json");
    assert!(
        !lodash
            .summary
            .chars()
            .any(|c| c.is_control() || c == '\u{202e}'),
        "{:?}",
        lodash.summary
    );
    assert_eq!(alerts[1].patched, None);
}

#[test]
fn alerts_turned_off_and_an_empty_listing_are_told_apart() {
    let off = serde_json::json!({"data": {"repository": {
        "hasVulnerabilityAlertsEnabled": false, "vulnerabilityAlerts": null
    }}});
    assert_eq!(parse(&off).unwrap(), Alerts::Off);
    let empty = serde_json::json!({"data": {"repository": {
        "hasVulnerabilityAlertsEnabled": true,
        "vulnerabilityAlerts": {"totalCount": 0, "nodes": []}
    }}});
    assert_eq!(
        parse(&empty).unwrap(),
        Alerts::Open {
            alerts: Vec::new(),
            total: 0
        }
    );
}

#[test]
fn an_unknown_severity_reads_as_moderate_and_keeps_the_repository() {
    let answer = serde_json::json!({"data": {"repository": {
        "hasVulnerabilityAlertsEnabled": true,
        "vulnerabilityAlerts": {"totalCount": 1, "nodes": [{
            "number": 3, "createdAt": null, "vulnerableManifestPath": "Cargo.lock",
            "securityVulnerability": {
                "severity": "UNKNOWN", "vulnerableVersionRange": "< 1.0",
                "firstPatchedVersion": null,
                "package": {"name": "x", "ecosystem": "RUST"},
                "advisory": {"ghsaId": "GHSA-aaaa-bbbb-cccc", "summary": "s"}
            }
        }]}
    }}});
    let Alerts::Open { alerts, .. } = parse(&answer).unwrap() else {
        panic!("alerts are on");
    };
    assert_eq!(alerts[0].severity, Severity::Moderate);
}

#[test]
fn an_answer_without_its_repository_is_refused() {
    for answer in [
        serde_json::json!({"data": {"repository": null}}),
        serde_json::json!({"errors": []}),
    ] {
        assert!(matches!(parse(&answer), Err(Error::Output)), "{answer}");
    }
    let shape =
        serde_json::json!({"data": {"repository": {"hasVulnerabilityAlertsEnabled": "yes"}}});
    assert!(matches!(parse(&shape), Err(Error::Json(_))));
}

#[test]
fn severities_sort_most_severe_first_and_parse_their_names() {
    let mut shuffled = vec![
        Severity::Low,
        Severity::Critical,
        Severity::Moderate,
        Severity::High,
    ];
    shuffled.sort();
    assert_eq!(shuffled, Severity::ALL);
    for &severity in Severity::ALL {
        assert_eq!(Severity::parse(severity.name()), Some(severity));
        assert!(Severity::LISTED.contains(severity.name()));
    }
    assert_eq!(Severity::parse("HIGH"), Some(Severity::High));
    assert_eq!(Severity::parse("urgent"), None);
    // The wire uses the lowercase name; GitHub's capitals still read.
    assert_eq!(serde_json::to_string(&Severity::High).unwrap(), r#""high""#);
    assert_eq!(
        serde_json::from_str::<Severity>(r#""CRITICAL""#).unwrap(),
        Severity::Critical
    );
}

#[test]
fn only_plain_owner_and_name_pairs_are_repositories() {
    for good in ["octo/hello-world", "a/b.c", "A_1/x"] {
        assert!(valid_name(good), "{good}");
    }
    for bad in [
        "octo", "octo/", "/x", "a/b/c", "a/..", "a/b c", "a/b?x=1", "",
    ] {
        assert!(!valid_name(bad), "{bad}");
    }
}
