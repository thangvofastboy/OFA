use crate::listening_ports::dashboard::*;
use core::prelude::v1::test;

#[test]
fn classifies_web_and_db_ports() {
    let web = classify_port(5173, Some("vite"));
    assert_eq!(web.kind, ServiceKind::FrontendWeb);
    assert_eq!(web.local_url, "http://localhost:5173");
    assert!(web.recommended_action.contains("Open in internal browser"));

    let db = classify_port(5432, Some("postgres"));
    assert_eq!(db.kind, ServiceKind::Database);

    let curl = curl_health_command(3000);
    assert_eq!(curl, "curl -Is http://localhost:3000 | head -n 5");
}
