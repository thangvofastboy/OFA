//! Why the peer link on the controlling computer failed. Nested under the
//! remote module's `Error`, as its other features are.
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Several paired computers are called {name}; name the SSH device instead")]
    Ambiguous { name: String },
    #[error("The other computer answered the pairing with something OFA does not read")]
    BadPairing,
    #[error("The other computer did not prove it is the OFA paired here")]
    BadProof,
    #[error("The other computer's status over SSH is not one OFA reads")]
    BadStatus(#[source] serde_json::Error),
    #[error("Cancelled")]
    Cancelled,
    #[error("The forward to the other computer failed")]
    Forward(#[source] herdr_client::Error),
    #[error("The forward to the other computer did not start listening in time")]
    ForwardTimedOut,
    #[error("The other computer's peer key changed since it was paired; forget it and pair again")]
    KeyChanged,
    #[error("Too many failed attempts on the other computer; wait a minute")]
    Locked,
    #[error("The other computer has not approved this one yet; approve it in OFA's Settings there")]
    NeedsApproval,
    #[error("This computer is not paired with that one")]
    NotPaired,
    #[error("The other computer cannot be paired with now: {0}")]
    NotReady(#[from] super::link::Unready),
    #[error("Send 1 to {words} words, at most {bytes} bytes in all")]
    PeerRunSize { bytes: usize, words: usize },
    #[error("{path} is not a regular file owned by you with mode 0600; OFA will not read it")]
    PeersFileUnsafe { path: PathBuf },
    #[error("Cannot read {path}")]
    PeersRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is damaged")]
    PeersShape {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{path} is larger than OFA reads")]
    PeersSize { path: PathBuf },
    #[error("Cannot save {path}")]
    PeersWrite {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("The other computer refused the request ({status})")]
    Refused { status: u16 },
    #[error("The other computer wants its terminal secret key for this")]
    SecretRefused,
    #[error("Running OFA on the other computer over SSH failed")]
    Ssh(#[source] herdr_client::Error),
    #[error("At most {limit} computers can be paired here")]
    TooMany { limit: usize },
    #[error("The other computer did not accept this computer's token or code")]
    Unauthorized,
    #[error("The other computer could not be reached through the forward")]
    Unreachable(#[source] Box<ureq::Error>),
    #[error("The peer link reaches its peer through SSH, which this system cannot do here")]
    Unsupported,
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;
