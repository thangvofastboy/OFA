#![allow(dead_code)]

//! Listening ports classification and quick-action dashboard.

use serde::{Deserialize, Serialize};

/// Type of network service running on a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceKind {
    FrontendWeb,
    BackendApi,
    Database,
    MetricsOrAdmin,
    Unknown,
}

/// A classified active port with quick-action metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortServiceItem {
    pub port: u16,
    pub kind: ServiceKind,
    pub local_url: String,
    pub process: Option<String>,
    pub recommended_action: String,
}

/// Classifies a port number into a service kind and recommended action.
pub fn classify_port(port: u16, process_name: Option<&str>) -> PortServiceItem {
    let local_url = format!("http://localhost:{}", port);

    let (kind, action) = match port {
        3000 | 5173 | 4321 | 8080 | 8000 => (
            ServiceKind::FrontendWeb,
            "Open in internal browser tab".to_string(),
        ),
        4000 | 5000 | 8081 | 9000 => (
            ServiceKind::BackendApi,
            "Send test GET health check request".to_string(),
        ),
        5432 | 3306 | 6379 | 27017 => (
            ServiceKind::Database,
            "Database socket - verify connection credentials".to_string(),
        ),
        9090 | 9100 | 3001 => (
            ServiceKind::MetricsOrAdmin,
            "Open telemetry / admin dashboard".to_string(),
        ),
        _ => (
            ServiceKind::Unknown,
            "Inspect port with lsof / curl".to_string(),
        ),
    };

    PortServiceItem {
        port,
        kind,
        local_url,
        process: process_name.map(|s| s.to_string()),
        recommended_action: action,
    }
}

/// Generates a quick curl health-check command for a given port.
pub fn curl_health_command(port: u16) -> String {
    format!("curl -Is http://localhost:{} | head -n 5", port)
}
