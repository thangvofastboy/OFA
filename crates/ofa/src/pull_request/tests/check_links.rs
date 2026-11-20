use super::*;

fn links(checks: serde_json::Value) -> Vec<Option<String>> {
    let mut wire = response();
    wire[0]["statusCheckRollup"] = checks;
    let pr = parse(&wire.to_string(), "example", "project", "feature")
        .unwrap()
        .unwrap();
    pr.check_details()
        .map(|(_, _, url)| url.map(str::to_owned))
        .collect()
}

#[test]
fn a_check_keeps_its_https_log_link_from_either_kind() {
    let kept = links(serde_json::json!([
        {"__typename":"CheckRun","name":"a","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/example/project/actions/runs/1"},
        {"__typename":"StatusContext","context":"b","state":"FAILURE","targetUrl":"https://ci.example/b"},
        {"__typename":"CheckRun","name":"c","status":"COMPLETED","conclusion":"SUCCESS"}
    ]));
    assert_eq!(
        kept,
        [
            Some("https://github.com/example/project/actions/runs/1".to_owned()),
            Some("https://ci.example/b".to_owned()),
            None
        ]
    );
}

#[test]
fn a_link_that_is_not_a_short_https_url_is_dropped() {
    let long = format!("https://ci.example/{}", "a".repeat(600));
    let dropped = links(serde_json::json!([
        {"__typename":"CheckRun","name":"a","detailsUrl":"http://ci.example/a"},
        {"__typename":"CheckRun","name":"b","detailsUrl":"javascript:alert(1)"},
        {"__typename":"CheckRun","name":"c","detailsUrl":"https://ci.example/a b"},
        {"__typename":"CheckRun","name":"d","detailsUrl":"https://ci.example/\u{1b}[2J"},
        {"__typename":"CheckRun","name":"e","detailsUrl":long},
        {"__typename":"CheckRun","name":"f","detailsUrl":null}
    ]));
    assert!(dropped.iter().all(Option::is_none), "{dropped:?}");
}
