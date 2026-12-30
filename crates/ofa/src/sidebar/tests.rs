#![allow(clippy::unwrap_used)]

use super::{
    STATUS_DOT_UNKNOWN, STATUS_WIDTH, agent_name,
    agents::{
        Indicators, agent_labels, agent_place, status_indicator, status_style, status_symbol,
    },
    layout_tests,
    render::header,
    workspace_label,
    workspaces::workspace_entries,
};
use crate::{
    config::{FontConfig, Theme},
    contrast::Contrast,
    herdr_settings::IndicatorStyle,
};
use herdr_client::protocol::{
    AgentStatus, ClientShellAgent, ClientShellSnapshot, ClientShellWorkspace,
};

mod agent_extra;
mod agent_order;
mod company_budget;
mod company_switcher;
mod hierarchy;
mod host_mark;
mod row_text;
mod search_vietnamese;
mod statuses;
mod sticky_hosts;
mod sub_agent_rows;
mod sub_agent_rows_all;
mod sub_agents;
mod sub_agents_all;
