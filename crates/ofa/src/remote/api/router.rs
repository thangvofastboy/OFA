//! The phone API's route table and the dispatch that reads it. Every route
//! answered after authentication has a [`RouteSpec`], here or in its group's
//! `ROUTES`, and a path with none answers 404 before any handler runs, so a
//! route left out of a table fails closed. Each row also carries the two
//! policy columns (before login, approval) that the headless launch and
//! device approval apply.
#[cfg(target_os = "linux")]
use super::parse_body;
use super::{
    Api, Device, FILE_PATH, IMAGE_PATH, Method, Request, Response, STREAM_PATH, claude_commands,
    cleanup_routes, error, failure_response, json_response,
    route_spec::{PreLogin::Allow, PreLogin::AllowSshCode, RouteSpec},
    waiting_for_login,
};
#[cfg(target_os = "linux")]
use crate::remote::{desk, prelogin_history::Action};
use crate::remote::{devloop, peek, tab_rename::Renamed, tasks};
use serde_json::json;
use std::time::Instant;

/// Who answers a route once the router has found its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::remote) enum Group {
    Api,
    Cleanup,
    ClaudeCommands,
    Tasks,
    Devloop,
    Peek,
}

/// One group's rows.
#[derive(Debug)]
pub(in crate::remote) struct Table {
    pub(in crate::remote) group: Group,
    pub(in crate::remote) specs: &'static [RouteSpec],
}

/// Every table the router reads, the API's own first and the groups after
/// it in the order they were tried before the table.
pub(in crate::remote) const TABLES: &[Table] = &[
    Table {
        group: Group::Api,
        specs: ROUTES,
    },
    Table {
        group: Group::Cleanup,
        specs: cleanup_routes::ROUTES,
    },
    Table {
        group: Group::ClaudeCommands,
        specs: claude_commands::ROUTES,
    },
    Table {
        group: Group::Tasks,
        specs: tasks::ROUTES,
    },
    Table {
        group: Group::Devloop,
        specs: devloop::ROUTES,
    },
    Table {
        group: Group::Peek,
        specs: peek::ROUTES,
    },
];

/// The API's own routes. `/api/pair` and `/api/peer/hello` are answered
/// before authentication and `/api/stream` by [`Api::reply`]; all have rows
/// so their policy is set.
const ROUTES: &[RouteSpec] = &[
    // keep-sorted start
    RouteSpec::get("/api/agents").before_login(Allow),
    RouteSpec::get("/api/agents/{pane}/chat").before_login(Allow),
    RouteSpec::get("/api/agents/{pane}/last-reply").before_login(Allow),
    RouteSpec::get("/api/agents/{pane}/prompt").before_login(Allow),
    RouteSpec::get("/api/changes").before_login(Allow),
    RouteSpec::get("/api/health").before_login(Allow),
    RouteSpec::get("/api/notifications").before_login(Allow),
    RouteSpec::get("/api/overview").before_login(Allow),
    RouteSpec::get("/api/ports").before_login(Allow),
    RouteSpec::get("/api/pr").before_login(Allow),
    RouteSpec::get("/api/pr/log/{index}").before_login(Allow),
    RouteSpec::get("/api/processes").before_login(Allow),
    RouteSpec::get("/api/queue").before_login(Allow),
    RouteSpec::get("/api/terminal").before_login(Allow),
    RouteSpec::get("/api/wake-info").before_login(Allow),
    RouteSpec::get(STREAM_PATH).before_login(Allow),
    RouteSpec::post("/api/agents/favorite").any_device(),
    RouteSpec::post("/api/agents/{pane}/prompt").before_login(Allow),
    RouteSpec::post("/api/command")
        .any_device()
        .before_login(Allow),
    // Classified inside: only reads, small actions and terminal commands run.
    RouteSpec::post("/api/control")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/decide"),
    RouteSpec::post("/api/pair")
        .any_device()
        .before_login(AllowSshCode),
    RouteSpec::post("/api/panes/rename").any_device(),
    RouteSpec::post("/api/peer/hello")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/pr/merge"),
    RouteSpec::post("/api/profile"),
    RouteSpec::post("/api/share"),
    RouteSpec::post("/api/stop")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/tabs/rename").any_device(),
    RouteSpec::post("/api/terminal/click")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/terminal/focus")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/terminal/input")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/terminal/scroll")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/unpair")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/unshare"),
    RouteSpec::post("/api/usage/refresh")
        .any_device()
        .before_login(Allow),
    RouteSpec::post("/api/workspaces/rename").any_device(),
    RouteSpec::post("/api/worktrees/new").any_device(),
    RouteSpec::post(FILE_PATH).any_device().before_login(Allow),
    RouteSpec::post(IMAGE_PATH).any_device().before_login(Allow),
    // keep-sorted end
];

/// Where a request's path and method lead.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::remote) enum Lookup<'a> {
    /// The route's row, the group that answers it and the segment its
    /// pattern's `{name}` holds.
    Found {
        group: Group,
        param: Option<&'a str>,
        spec: &'static RouteSpec,
    },
    /// A group's path asked with a method it has no row for: the group
    /// answers, refusing it in its own order (gate or 405 first). `spec` is
    /// [`RouteSpec::strictest`] for the row's pattern, and enforcing either
    /// column must treat this outcome as that strictest spec, never as the
    /// other method's row.
    GroupMethod { group: Group, spec: RouteSpec },
    /// One of the API's own paths asked with another method, the one given.
    WrongMethod(Method),
    /// No table has the path.
    Unknown,
}

/// Finds `path` asked with `method` in `tables`.
pub(in crate::remote) fn lookup<'a>(tables: &[Table], path: &'a str, method: Method) -> Lookup<'a> {
    let mut other = None;
    for table in tables {
        for spec in table.specs {
            let Some(param) = spec.capture(path) else {
                continue;
            };
            if spec.method == method {
                return Lookup::Found {
                    group: table.group,
                    param,
                    spec,
                };
            }
            other.get_or_insert((table.group, spec));
        }
    }
    match other {
        None => Lookup::Unknown,
        Some((Group::Api, row)) => Lookup::WrongMethod(row.method),
        Some((group, row)) => Lookup::GroupMethod {
            group,
            spec: RouteSpec::strictest(row.path, method),
        },
    }
}

pub(super) fn not_found() -> Response {
    error(404, "not_found", "Not found")
}

pub(super) fn wrong_method(takes: Method) -> Response {
    match takes {
        Method::Get => error(405, "method", "Use GET"),
        Method::Post => error(405, "method", "Use POST"),
    }
}

impl Api {
    /// Answers an authenticated request, keeping a write made before login
    /// in the pre-login history.
    pub(super) fn route(&self, request: &Request, device: &Device, now: Instant) -> Response {
        // The UI thread is busy closing and reopening windows; the load still reads.
        #[cfg(target_os = "linux")]
        if request.path != "/api/health" && self.switching() {
            return super::switching();
        }
        let response = self.answer(request, device, now);
        #[cfg(target_os = "linux")]
        if request.method == Method::Post
            && self.waiting_for_login()
            && let Some(action) = self.action_of(request)
        {
            self.record_before_login(action, Some(&device.name), Some(response.status));
        }
        response
    }

    /// What a write is in the pre-login history: its command, or its row's
    /// pattern, never what it carried. A path no table has is not kept.
    #[cfg(target_os = "linux")]
    fn action_of(&self, request: &Request) -> Option<Action> {
        if request.path == "/api/command" {
            let body = parse_body(request);
            let asked = body.as_ref().and_then(|body| body.get("command")?.as_str());
            let named = desk::ALLOWED
                .iter()
                .find(|(name, _)| Some(*name) == asked)
                .map(|(name, _)| Action::Command(name));
            if named.is_some() {
                return named;
            }
        }
        match lookup(self.routes, &request.path, request.method) {
            Lookup::Found { spec, .. } => Some(spec.path),
            Lookup::GroupMethod { spec, .. } => Some(spec.path),
            Lookup::WrongMethod(_) | Lookup::Unknown => None,
        }
        .map(|path| Action::Route {
            method: request.method,
            path,
        })
    }

    /// Answers an authenticated request from the row its path and method have.
    fn answer(&self, request: &Request, device: &Device, now: Instant) -> Response {
        let found = lookup(self.routes, &request.path, request.method);
        let spec = match &found {
            Lookup::Found { spec, .. } => Some(**spec),
            Lookup::GroupMethod { spec, .. } => Some(*spec),
            Lookup::WrongMethod(_) | Lookup::Unknown => None,
        };
        // `AllowSshCode` marks only `/api/pair`, answered before
        // authentication; here it waits like any route not marked `Allow`.
        if spec.is_some_and(|spec| spec.pre_login != Allow) && self.waiting_for_login() {
            return waiting_for_login();
        }
        // With remote control off before login, only the health check answers.
        if request.path != "/api/health" && self.closed_until_login() {
            return waiting_for_login();
        }
        if let Some(spec) = spec
            && let Err(refused) = self.device_gate(&spec, request, device, now)
        {
            return refused;
        }
        let group = match found {
            Lookup::Unknown => return not_found(),
            // Asked with POST, these two answered 404 before the table, not 405.
            Lookup::WrongMethod(_)
                if matches!(request.path.as_str(), "/api/ports" | STREAM_PATH) =>
            {
                return not_found();
            }
            Lookup::WrongMethod(takes) => return wrong_method(takes),
            Lookup::GroupMethod { group, .. } => group,
            Lookup::Found {
                group: Group::Api,
                param,
                spec,
            } => return self.api_route(spec.path, param.unwrap_or(""), request, device, now),
            Lookup::Found { group, .. } => group,
        };
        let answered = match group {
            Group::Api => None,
            Group::Cleanup => {
                let get = request.method == Method::Get;
                Some(self.cleanup_route(&request.path, get, request, device, now))
            }
            Group::ClaudeCommands => self.claude_commands(request, now),
            Group::Tasks => tasks::route(self, request, now),
            Group::Devloop => devloop::route(self, request, now),
            Group::Peek => peek::route(self, request, now),
        };
        answered.unwrap_or_else(not_found)
    }

    /// Answers one of the API's own routes, `pattern` being its row's path.
    fn api_route(
        &self,
        pattern: &str,
        param: &str,
        request: &Request,
        device: &Device,
        now: Instant,
    ) -> Response {
        let result = match pattern {
            "/api/agents/{pane}/prompt" => return self.prompt(request, param, now),
            "/api/agents/{pane}/last-reply" => return self.last_reply(request, param, now),
            "/api/agents/{pane}/chat" => return self.agent_chat(request, param, now),
            "/api/pr/log/{index}" => return self.pr_log(request, param, now),
            "/api/overview" => self.overview_for(&device.name),
            "/api/queue" => self.backend.queue(),
            "/api/health" => {
                return match self.health.read(now) {
                    Some(reading) => json_response(200, &reading),
                    None => error(503, "unavailable", "This computer's load could not be read"),
                };
            }
            "/api/processes" => {
                return match self.processes.read(now) {
                    Some(reading) => json_response(200, &reading),
                    None => error(
                        503,
                        "unavailable",
                        "This computer's processes could not be read",
                    ),
                };
            }
            "/api/agents" => self.backend.agents(),
            "/api/notifications" => {
                tasks::scan(self.settings.allow_terminal);
                Ok(crate::remote::notices::snapshot())
            }
            "/api/agents/favorite" => return self.favorite(request),
            "/api/pr" => return self.pr_overview(),
            "/api/pr/merge" => return self.pr_merge(request, device),
            "/api/wake-info" => Ok(json!({ "wake": self.wake_info() })),
            "/api/stop" => self.backend.stop(),
            "/api/decide" => return self.decide(request),
            "/api/terminal" => return self.screen(request, now),
            "/api/terminal/input" => return self.type_in(request, now),
            "/api/terminal/focus" => return self.focus(request, now),
            "/api/command" => return self.create(request, now),
            "/api/control" => return self.control(request, device, now),
            "/api/tabs/rename" => return self.rename_tab(request, now),
            "/api/panes/rename" => return self.rename(request, now, Renamed::Pane),
            "/api/workspaces/rename" => return self.rename(request, now, Renamed::Workspace),
            "/api/worktrees/new" => return self.new_worktree(request, now),
            IMAGE_PATH => return self.image(request, now),
            FILE_PATH => return self.file(request, now),
            "/api/ports" => return self.ports(request, device, now),
            "/api/changes" => {
                if let Err(response) = self.terminal_gate(request, now) {
                    return response;
                }
                self.backend.changes()
            }
            "/api/share" => return self.share(request, device, now, true),
            "/api/unshare" => return self.share(request, device, now, false),
            "/api/terminal/scroll" => return self.scroll(request, now),
            "/api/terminal/click" => return self.click(request, now),
            "/api/usage/refresh" => self.backend.refresh_usage(),
            "/api/profile" => return self.switch_profile(request),
            "/api/unpair" => {
                self.store.revoke(&device.id);
                self.forget_tickets(&device.id);
                self.shares.forget_unpaired();
                let saved = self.store.save();
                return json_response(200, &json!({ "unpaired": true, "saved": saved.is_ok() }));
            }
            // `/api/pair` and `/api/peer/hello` are answered before
            // authentication and the live feed by `reply`; none is a call
            // here, as before the table.
            _ => return not_found(),
        };
        match result {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}
