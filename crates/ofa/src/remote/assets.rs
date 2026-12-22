//! The phone's web app, embedded in the executable: a page, its scripts and
//! styles (the task hub in its own pair), a web app manifest, and the icons. They never change at run time
//! and carry no secret, so they are served without a token.
use super::http::Response;

/// One embedded file.
pub(super) struct Asset {
    body: &'static [u8],
    content_type: &'static str,
}

/// Locks the page to its own files: no inline script or style, no other
/// origin, no framing.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
    connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const ASSETS: &[(&str, Asset)] = &[
    (
        "/vendor/xterm.js",
        Asset {
            body: include_bytes!("../../assets/remote/vendor/xterm.js"),
            content_type: "text/javascript; charset=utf-8",
        },
    ),
    (
        "/vendor/xterm.css",
        Asset {
            body: include_bytes!("../../assets/remote/vendor/xterm.css"),
            content_type: "text/css; charset=utf-8",
        },
    ),
    (
        "/",
        Asset {
            body: include_bytes!("../../assets/remote/index.html"),
            content_type: "text/html; charset=utf-8",
        },
    ),
    (
        "/index.html",
        Asset {
            body: include_bytes!("../../assets/remote/index.html"),
            content_type: "text/html; charset=utf-8",
        },
    ),
    (
        "/app.js",
        Asset {
            body: include_bytes!("../../assets/remote/app.js"),
            content_type: "text/javascript; charset=utf-8",
        },
    ),
    (
        "/app.css",
        Asset {
            body: include_bytes!("../../assets/remote/app.css"),
            content_type: "text/css; charset=utf-8",
        },
    ),
    (
        "/tasks.js",
        Asset {
            body: include_bytes!("../../assets/remote/tasks.js"),
            content_type: "text/javascript; charset=utf-8",
        },
    ),
    (
        "/tasks.css",
        Asset {
            body: include_bytes!("../../assets/remote/tasks.css"),
            content_type: "text/css; charset=utf-8",
        },
    ),
    (
        "/manifest.webmanifest",
        Asset {
            body: include_bytes!("../../assets/remote/manifest.webmanifest"),
            content_type: "application/manifest+json",
        },
    ),
    (
        "/icon.svg",
        Asset {
            body: include_bytes!("../../../../assets/icons/herdr-ui-icon-clean.svg"),
            content_type: "image/svg+xml",
        },
    ),
    (
        "/icon-192.png",
        Asset {
            body: include_bytes!("../../../../assets/icons/ofa-pwa-192.png"),
            content_type: "image/png",
        },
    ),
    (
        "/icon-512.png",
        Asset {
            body: include_bytes!("../../../../assets/icons/ofa-pwa-512.png"),
            content_type: "image/png",
        },
    ),
];

/// The asset served at `path`.
pub(super) fn find(path: &str) -> Option<&'static Asset> {
    ASSETS
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, asset)| asset)
}

impl Asset {
    pub(super) fn response(&self) -> Response {
        Response {
            body: self.body.to_vec(),
            headers: vec![
                ("Content-Type", self.content_type.to_owned()),
                ("Content-Security-Policy", CSP.to_owned()),
                ("X-Content-Type-Options", "nosniff".to_owned()),
                ("Referrer-Policy", "no-referrer".to_owned()),
                ("Cache-Control", "no-cache".to_owned()),
            ],
            status: 200,
        }
    }
}

/// Whether `path` is one of the embedded files.
#[cfg(test)]
pub(super) fn has(path: &str) -> bool {
    find(path).is_some()
}
