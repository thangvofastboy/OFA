use super::super::parse::{alerts, dashboards};

/// Shaped like Grafana 11.2's `/api/alertmanager/grafana/api/v2/alerts`
/// (captured live), trimmed to the fields read.
const ALERTS: &[u8] = br#"[{"annotations":{"summary":"5xx above 2%"},
  "endsAt":"2026-11-07T20:35:10.000Z","startsAt":"2026-11-07T20:30:10.000Z",
  "status":{"inhibitedBy":[],"silencedBy":[],"state":"active"},
  "labels":{"alertname":"HighErrorRate","grafana_folder":"ofa-check","team":"web"},
  "generatorURL":"http://localhost:3000/alerting/grafana/x/view"}]"#;

/// Shaped like Grafana 11.2's `/api/search?type=dash-db` (captured live).
const SEARCH: &[u8] =
    br#"[{"id":1,"uid":"chk-lat","title":"Checkout latency","uri":"db/checkout-latency",
  "url":"/d/chk-lat/checkout-latency","slug":"","type":"dash-db","tags":[]},
  {"id":2,"uid":"f1","title":"A folder","url":"/dashboards/f/f1/x","type":"dash-folder"}]"#;

#[test]
fn a_firing_alert_reads_its_name_summary_state_and_start() {
    let rows = alerts(ALERTS).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "HighErrorRate");
    assert_eq!(rows[0].summary, "5xx above 2%");
    assert_eq!(rows[0].state, "active");
    assert_eq!(
        rows[0].since.map(|at| at.to_rfc3339()),
        Some("2026-11-07T20:30:10+00:00".into())
    );
}

#[test]
fn a_bare_alert_without_labels_still_lists() {
    let rows = alerts(br#"[{}]"#).unwrap();
    assert_eq!((rows[0].name.as_str(), rows[0].since), ("", None));
}

#[test]
fn the_search_keeps_dashboards_and_drops_folders() {
    let rows = dashboards(SEARCH).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Checkout latency");
    assert_eq!(rows[0].url, "/d/chk-lat/checkout-latency");
}

#[test]
fn an_answer_that_is_not_json_is_an_error() {
    assert!(alerts(b"<html>").is_err());
    assert!(dashboards(b"{}").is_err());
}

#[test]
fn a_dashboard_link_to_another_host_is_dropped() {
    let json = br#"[{"title":"x","url":"//evil.example/x","type":"dash-db"},{"title":"ok","url":"/d/ok/ok","type":"dash-db"}]"#;
    let rows = dashboards(json).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "ok");
}
