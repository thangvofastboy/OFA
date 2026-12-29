use super::*;

mod link;
mod run;
mod secret;
mod source;
mod store;

use crate::remote::peer::store::{PairedWith, Peer, Token};
use std::num::NonZeroU16;

const TOKEN: &str = "peer-token-0123456789abcdef";

fn peer(host: &str) -> Peer {
    Peer {
        device_id: format!("id-{host}"),
        host: host.to_owned(),
        name: host.to_owned(),
        paired: 1_700_000_000,
        paired_with: PairedWith::SshCode,
        peer_port: NonZeroU16::new(7879).unwrap(),
        server_key: "ab".repeat(32),
        token: Token::new(TOKEN.to_owned()),
    }
}
