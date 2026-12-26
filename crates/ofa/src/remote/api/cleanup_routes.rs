//! The phone's Clean up paths, each with its own gate: the drawer's view,
//! open, removal, cancel and AI pick, and automatic clean up's routes. A
//! path asked with the wrong method is answered here too.
use super::{
    super::{cleanup, cleanup_auto},
    Api, Device, Request, Response, error,
};
use std::time::Instant;

/// Every path [`Api::cleanup_route`] answers.
pub(super) const PATHS: [&str; 9] = [
    "/api/cleanup",
    "/api/cleanup/ai-pick",
    "/api/cleanup/ask",
    "/api/cleanup/auto",
    "/api/cleanup/auto/cancel",
    "/api/cleanup/auto/run",
    "/api/cleanup/cancel",
    "/api/cleanup/open",
    "/api/cleanup/remove",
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
        match (path, get) {
            ("/api/cleanup", true) => {
                cleanup::view(&self.cleanup.view, setting, backend, gate, now)
            }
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
