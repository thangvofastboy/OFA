//! `POST /api/peer/hello`: the peer listener signs a controlling computer's
//! fresh nonce with this computer's identity, before any token, code or
//! secret is sent. It is answered before authentication, only on the peer
//! listener: the phone listener has no such route, so a process holding the
//! peer port cannot relay the challenge there for a proof.
use super::{Api, error, json_response, parse_body};
use crate::remote::{
    http::{Listener, Method, Request, Response},
    peer_identity::{self, NONCE_LEN},
};
use serde_json::{Value, json};

pub(super) const PATH: &str = "/api/peer/hello";

impl Api {
    pub(super) fn peer_hello(&self, request: &Request) -> Response {
        if request.listener != Listener::Peer {
            return error(404, "not_found", "Not found");
        }
        if request.method != Method::Post {
            return error(405, "method", "Use POST");
        }
        let Some(nonce) = parse_body(request)
            .as_ref()
            .and_then(|body| body.get("nonce"))
            .and_then(Value::as_str)
            .and_then(peer_identity::from_hex::<NONCE_LEN>)
        else {
            return error(400, "bad_request", "Send {\"nonce\"} as 64 hex digits");
        };
        let Some(key) = self.peer_key() else {
            return error(503, "no_key", "The peer link has no identity yet");
        };
        let signature = peer_identity::sign(key, &nonce);
        json_response(200, &json!({ "signature": peer_identity::hex(&signature) }))
    }

    /// The identity, read from the state directory once it exists. Reading
    /// it runs on the connection's thread, never the UI thread.
    fn peer_key(&self) -> Option<&ed25519_dalek::SigningKey> {
        if let Some(key) = self.peer_key.get() {
            return Some(key);
        }
        let key = peer_identity::load(self.store.dir()?)?;
        Some(self.peer_key.get_or_init(|| key))
    }
}
