//! This computer's Ed25519 identity for the peer link. A controlling
//! computer reads the public key over SSH (`ofa remote status --json`),
//! before it sends anything through its forward, and asks for a signature of
//! a fresh nonce on every connect. A process that took the peer port, which
//! `127.0.0.1` lets any local user do while the peer listener is down, holds
//! no key and gets no code, token or secret. Only the peer listener signs,
//! so the phone listener cannot be used to relay a proof.
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "remote-peer-key.json";
const MAX_FILE: u64 = 1024;
/// What is signed, ahead of the nonce, so a signature made here proves only
/// a peer hello and can be taken for nothing else.
const CONTEXT: &[u8] = b"ofa-peer-hello-v1\0";
pub(crate) const NONCE_LEN: usize = 32;
pub(crate) const PUBLIC_LEN: usize = 32;
pub(crate) const SIGNATURE_LEN: usize = 64;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    /// The signing key's 32-byte seed, hex.
    seed: String,
}

/// Lowercase hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Exactly `N` bytes from lowercase or uppercase hex; anything else is none.
pub(crate) fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.as_bytes();
    if text.len() != N * 2 {
        return None;
    }
    let digit = |byte: u8| {
        char::from(byte)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let mut out = [0u8; N];
    for (slot, pair) in out.iter_mut().zip(text.chunks_exact(2)) {
        *slot = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(out)
}

/// The key kept in `state_dir`, if there is a readable one. Blocks.
pub(crate) fn load(state_dir: &Path) -> Option<SigningKey> {
    let bytes = crate::state_file::read(&state_dir.join(FILE), MAX_FILE)
        .ok()
        .flatten()?;
    let saved: Saved = serde_json::from_slice(&bytes).ok()?;
    from_hex::<32>(&saved.seed).map(|seed| SigningKey::from_bytes(&seed))
}

/// Makes the key when there is none; the confirm of the peer link does,
/// so `ofa remote status` can show its public half before anyone pairs.
/// Blocks.
pub(crate) fn ensure(state_dir: &Path) -> super::Result<()> {
    if load(state_dir).is_some() {
        return Ok(());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(super::Error::Random)?;
    let path = state_dir.join(FILE);
    // `state_file::write` renames a 0600 temporary file into place.
    crate::state_file::write(&path, &Saved { seed: hex(&seed) }).map_err(|error| {
        super::Error::StateWrite {
            path,
            source: match error {
                crate::Error::Io(source) => source,
                other => std::io::Error::other(other),
            },
        }
    })
}

/// The public key, hex, for `ofa remote status`; none before the confirm.
/// Blocks.
pub(crate) fn public(state_dir: &Path) -> Option<String> {
    load(state_dir).map(|key| hex(key.verifying_key().as_bytes()))
}

fn message(nonce: &[u8; NONCE_LEN]) -> Vec<u8> {
    [CONTEXT, nonce.as_slice()].concat()
}

pub(crate) fn sign(key: &SigningKey, nonce: &[u8; NONCE_LEN]) -> [u8; SIGNATURE_LEN] {
    key.sign(&message(nonce)).to_bytes()
}

/// Whether `signature` is the holder of `public`'s signature of `nonce`.
pub(crate) fn verify(
    public: &[u8; PUBLIC_LEN],
    nonce: &[u8; NONCE_LEN],
    signature: &[u8; SIGNATURE_LEN],
) -> bool {
    VerifyingKey::from_bytes(public).is_ok_and(|key| {
        key.verify_strict(&message(nonce), &Signature::from_bytes(signature))
            .is_ok()
    })
}
