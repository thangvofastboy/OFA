use super::{
    fetch::checked,
    model::{Alert, Alerts, Severity, ghsa, parse, valid_name},
};
use serde_json::json;

#[test]
fn parses_graphql_alerts_and_sorts_most_severe_first() {
    let fixture = json!({
        "data": {
            "repository": {
                "hasVulnerabilityAlertsEnabled": true,
                "vulnerabilityAlerts": {
                    "totalCount": 2,
                    "nodes": [
                        {
                            "number": 11,
                            "createdAt": "2026-01-10T12:00:00Z",
                            "vulnerableManifestPath": "Cargo.lock",
                            "securityVulnerability": {
                                "severity": "MODERATE",
                                "vulnerableVersionRange": "< 1.2.3",
                                "firstPatchedVersion": { "identifier": "1.2.3" },
                                "package": { "name": "small-pkg", "ecosystem": "RUST" },
                                "advisory": { "ghsaId": "GHSA-aaaa-bbbb-cccc", "summary": "Moderate issue" }
                            }
                        },
                        {
                            "number": 12,
                            "createdAt": "2026-01-12T12:00:00Z",
                            "vulnerableManifestPath": "package.json",
                            "securityVulnerability": {
                                "severity": "CRITICAL",
                                "vulnerableVersionRange": "< 4.17.21",
                                "firstPatchedVersion": { "identifier": "4.17.21" },
                                "package": { "name": "lodash", "ecosystem": "NPM" },
                                "advisory": { "ghsaId": "GHSA-1111-2222-3333", "summary": "Prototype pollution\u{202E}" }
                            }
                        }
                    ]
                }
            }
        }
    });

    let parsed = parse(&fixture).unwrap();
    let Alerts::Open { alerts, total } = parsed else {
        panic!("expected Open alerts");
    };
    assert_eq!(total, 2);
    assert_eq!(alerts.len(), 2);
    assert_eq!(alerts[0].severity, Severity::Critical);
    assert_eq!(alerts[0].package, "lodash");
    assert_eq!(alerts[0].ecosystem, "npm");
    assert!(!alerts[0].summary.contains('\u{202E}'));
    assert_eq!(alerts[1].severity, Severity::Moderate);
    assert_eq!(
        alerts[0].fix_prompt(),
        "Fix Dependabot alert GHSA-1111-2222-3333: upgrade lodash to >= 4.17.21 in package.json"
    );
}

#[test]
fn parses_disabled_and_missing_repository() {
    let off = json!({
        "data": {
            "repository": {
                "hasVulnerabilityAlertsEnabled": false,
                "vulnerabilityAlerts": null
            }
        }
    });
    assert_eq!(parse(&off).unwrap(), Alerts::Off);

    let missing = json!({ "data": { "repository": null } });
    assert!(matches!(parse(&missing), Err(super::Error::Output)));
}

#[test]
fn validates_repo_names_ghsa_and_hidden_rest_mapping() {
    assert!(valid_name("owner/repo-1.0"));
    assert!(!valid_name("../evil"));
    assert!(!valid_name("only-one"));
    assert!(!valid_name("a/b/c"));

    assert!(ghsa("GHSA-abcd-1234-wxyz"));
    assert!(!ghsa("GHSA-short-1234-wxyz"));
    assert!(!ghsa("CVE-2026-0001"));

    let empty = Alerts::Open {
        alerts: Vec::new(),
        total: 0,
    };
    assert_eq!(
        checked(empty.clone(), Err(crate::Error::GitHubForbidden)),
        Alerts::Hidden
    );
    assert_eq!(
        checked(empty.clone(), Err(crate::Error::GitHubStatus(404))),
        Alerts::Hidden
    );
    assert_eq!(checked(empty.clone(), Ok(())), empty);

    let no_patch = Alert {
        number: 7,
        severity: Severity::High,
        package: "foo;rm -rf /".into(),
        ecosystem: "npm".into(),
        vulnerable: "< 2.0".into(),
        patched: None,
        manifest: "package.json".into(),
        advisory: "bad".into(),
        summary: "x".into(),
        created_at: None,
    };
    assert_eq!(
        no_patch.fix_prompt(),
        "Fix Dependabot alert #7: upgrade foorm-rf/ to a patched version in package.json"
    );
}
