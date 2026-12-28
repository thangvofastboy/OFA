//! The phone's Clean up paths, each with its own gate: the drawer's view,
//! open, removal, cancel and AI pick, and automatic clean up's routes. A
//! path asked with the wrong method is answered here too.
use super::{
    super::{cleanup, cleanup_auto, cleanup_junk},
    Api, Device, Request, Response, error,
    route_spec::{PreLogin, RouteSpec},
};
use std::time::Instant;

/// Every route [`Api::cleanup_route`] answers. Each acts under a phone
/// exception or opens the computer's drawer, so it waits for login and an
/// approved device; only the drawer's view is a read.
pub(super) const ROUTES: &[RouteSpec] = &[
    // keep-sorted start
    RouteSpec::get("/api/cleanup").before_login(PreLogin::Allow),
    RouteSpec::post("/api/cleanup/ai-pick"),
    RouteSpec::post("/api/cleanup/ask"),
    RouteSpec::post("/api/cleanup/auto"),
    RouteSpec::post("/api/cleanup/auto/cancel"),
    RouteSpec::post("/api/cleanup/auto/run"),
    RouteSpec::post("/api/cleanup/cancel"),
    RouteSpec::post("/api/cleanup/junk"),
    RouteSpec::post("/api/cleanup/junk/run"),
    RouteSpec::post("/api/cleanup/open"),
    RouteSpec::post("/api/cleanup/remove"),
    // keep-sorted end
];

impl Api {
    pub(super) fn cleanup_route(
        &self,
        path: &str,
        get: bool,
        request: &Request,
        device: &Device,
        now: Instant,
    ) -> Response {
        let gate = || self.secret_gate(request, now);
        let (setting, backend) = (self.settings.phone_cleanup, self.backend());
        if cleanup_auto::ROUTES.contains(&path) {
            return self
                .cleanup
                .auto_route(path, get, setting, backend, gate, request, &device.id, now);
        }
        if cleanup_junk::ROUTES.contains(&path) {
            return self
                .cleanup
                .junk_route(path, get, setting, backend, gate, request, &device.id, now);
        }
        match (path, get) {
            ("/api/cleanup", true) => cleanup::view(&self.cleanup, setting, backend, gate, now),
            ("/api/cleanup", false) => error(405, "method", "Use GET"),
            (_, true) => error(405, "method", "Use POST"),
            ("/api/cleanup/ask" | "/api/cleanup/open", false) => {
                self.cleanup.open(setting, backend, now)
            }
            ("/api/cleanup/remove", false) => {
                self.cleanup
                    .remove(setting, backend, gate, request, &device.name, now)
            }
            ("/api/cleanup/cancel", false) => cleanup::cancel(setting, backend, gate, request),
            ("/api/cleanup/ai-pick", false) => cleanup::ai_pick(setting, backend, gate),
            _ => error(404, "not_found", "No such clean up path"),
        }
    }
}
