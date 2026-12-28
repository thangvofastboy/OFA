//! The calls that move files, pictures and ports between the phone and this
//! machine. Each is judged by [`Api::terminal_gate`] first.

use super::{
    Api, Instant, Request, Response, Value, error, failure_response, host_refused, json_response,
    parse_body, write_headers,
};
use crate::remote::{devices::Device, files, screen::MAX_PANE_ID};
use serde_json::json;

/// A picture's format, from its content type, checked against its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageKind {
    Jpeg,
    Png,
    Webp,
}

impl ImageKind {
    pub(super) fn from_mime(mime: &str) -> Option<Self> {
        match mime.split(';').next().map(str::trim) {
            Some("image/jpeg") => Some(Self::Jpeg),
            Some("image/png") => Some(Self::Png),
            Some("image/webp") => Some(Self::Webp),
            _ => None,
        }
    }

    /// Whether `bytes` start as this format's files do.
    pub(crate) fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Jpeg => bytes.starts_with(&[0xff, 0xd8, 0xff]),
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Webp => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        }
    }
}

/// A picture the phone sends to a pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) kind: ImageKind,
    pub(crate) bytes: Vec<u8>,
    /// The pane to paste into; the focused one without it.
    pub(crate) pane: Option<String>,
}

impl Api {
    /// Judges an upload on its head, before its megabytes are read: the same
    /// checks, in the same order, that answering it runs first, so a request
    /// without a valid token or terminal key is refused unread and counts
    /// once toward the lockout.
    pub(crate) fn admit(&self, request: &Request, now: Instant) -> Result<(), Response> {
        if !self.host_permitted(request) {
            return Err(host_refused());
        }
        write_headers(request)?;
        let device = self.authenticate(request, now)?;
        if device.kind == crate::remote::devices::Kind::Peer {
            self.peer_secret(request, now)?;
        }
        self.terminal_gate(request, now)
    }

    /// Keeps a file from the phone on this machine, then pastes its path into
    /// a pane. The file is written here, off the UI thread, in a directory
    /// only this user reads; the newest [`files::KEEP`] stay.
    pub(super) fn file(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        if request.body.is_empty() {
            return error(400, "bad_request", "Send the file's bytes");
        }
        let pane = match pane_header(request) {
            Ok(pane) => pane,
            Err(response) => return response,
        };
        let name = request.header("x-ofa-file-name").unwrap_or("file");
        let path = match files::keep(name, &request.body) {
            Ok(path) => path,
            Err(failure) => return error(507, "file", &failure.to_string()),
        };
        match self.backend.paste_file(path.clone(), pane) {
            Ok(value) => json_response(200, &value),
            Err(failure) => {
                // Not pasted, so not needed: it would only crowd out kept files.
                let _ = std::fs::remove_file(&path);
                failure_response(failure)
            }
        }
    }

    /// The listening ports, and which of them this phone has opened. A page of
    /// this machine is as private as its terminal, so the same gate applies.
    pub(super) fn ports(&self, request: &Request, device: &Device, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        self.shares.forget_unpaired();
        match self.backend.ports() {
            Ok(mut value) => {
                let shared: Vec<Value> = self
                    .shares
                    .list(&device.id)
                    .into_iter()
                    .map(|(port, public)| json!({ "port": port, "public": public }))
                    .collect();
                value["shared"] = shared.into();
                json_response(200, &value)
            }
            Err(failure) => failure_response(failure),
        }
    }

    /// Opens (`open`) or closes a relay from the remote-control address to a
    /// port of this machine, for the paired phone `device` and no one else.
    pub(super) fn share(
        &self,
        request: &Request,
        device: &Device,
        now: Instant,
        open: bool,
    ) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        self.shares.forget_unpaired();
        let port = parse_body(request)
            .and_then(|body| body.get("port").and_then(Value::as_u64))
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0);
        let Some(port) = port else {
            return error(400, "bad_request", "Send {\"port\"}: 1 to 65535");
        };
        let Some(phone) = request.peer else {
            return error(403, "share", "Cannot tell which phone asked");
        };
        if !open {
            return match self.shares.close(port, &device.id) {
                Ok(closed) => json_response(200, &json!({ "closed": closed })),
                Err(failure) => error(403, "share", &failure.to_string()),
            };
        }
        // Only a server this machine's workspaces run, as /api/ports lists:
        // never a database or a service that listens on the loopback alone.
        let listed = self.backend.ports().is_ok_and(|ports| {
            ports["ports"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|entry| entry["port"].as_u64() == Some(u64::from(port)))
            })
        });
        if !listed {
            return error(403, "share", "Only a server a workspace runs can be opened");
        }
        match self
            .shares
            .open(self.settings.bind, port, &device.id, phone)
        {
            Ok(public) => json_response(200, &json!({ "port": port, "public": public })),
            Err(failure) => error(409, "share", &failure.to_string()),
        }
    }

    /// Pastes the phone's picture into a pane. Its bytes must be the format the
    /// content type names; the pane, when given, a short id.
    pub(super) fn image(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(kind) = request
            .header("content-type")
            .map(str::to_ascii_lowercase)
            .as_deref()
            .and_then(ImageKind::from_mime)
        else {
            return error(400, "bad_request", "Send a PNG, JPEG or WebP picture");
        };
        if request.body.is_empty() || !kind.matches(&request.body) {
            return error(400, "bad_request", "The picture is not the type it says");
        }
        let pane = match pane_header(request) {
            Ok(pane) => pane,
            Err(response) => return response,
        };
        let image = Image {
            kind,
            bytes: request.body.clone(),
            pane,
        };
        match self.backend.send_image(image) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}

/// The pane a picture or file goes to, from `X-OFA-Pane-Id`; none for the
/// focused one.
fn pane_header(request: &Request) -> Result<Option<String>, Response> {
    match request.header("x-ofa-pane-id") {
        None => Ok(None),
        Some(id) if !id.is_empty() && id.len() <= MAX_PANE_ID => Ok(Some(id.to_owned())),
        Some(_) => Err(error(
            400,
            "bad_request",
            "X-OFA-Pane-Id must be a short id",
        )),
    }
}
