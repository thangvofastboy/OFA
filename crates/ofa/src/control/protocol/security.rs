//! Control socket protocol messages for `ofa security`.

use serde::{Deserialize, Serialize};

pub(crate) const MAX_CLI_ALERTS_PER_REPO: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum SecurityOp {
    List {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_severity: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SecurityAlertInfo {
    pub number: u64,
    pub severity: String,
    pub package: String,
    pub ecosystem: String,
    pub vulnerable: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patched: Option<String>,
    pub manifest: String,
    pub advisory: String,
    pub summary: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SecurityRepoInfo {
    pub name: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub total: u64,
    pub alerts: Vec<SecurityAlertInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    Alerts {
        repos: Vec<SecurityRepoInfo>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        updated_at: Option<String>,
    },
}
