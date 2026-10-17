use std::fmt;
use std::net::SocketAddr;

use rsf_net::NetError;

#[derive(Debug)]
pub enum ClientError {
    /// Only loopback servers may be joined (docs/design/M1.md, "Client vs vanilla").
    NonLocalTarget(SocketAddr),
    BadTarget(String),
    Auth(String),
    Io(std::io::Error),
    /// The transport never connected or dropped (RakNet-level reason).
    Transport(String),
    /// The server sent `DisconnectReason` (kick/reject text, e.g. "Steam Auth Failed").
    Kicked(String),
    Codec(NetError),
    Protocol(String),
    Timeout(&'static str),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonLocalTarget(a) => write!(
                f,
                "refusing {a}: the headless client only joins servers on this machine (loopback)"
            ),
            Self::BadTarget(s) => write!(f, "bad server address: {s}"),
            Self::Auth(s) => write!(f, "auth: {s}"),
            Self::Io(e) => write!(f, "io: {e}"),
            Self::Transport(s) => write!(f, "transport: {s}"),
            Self::Kicked(s) => write!(f, "server disconnected us: {s}"),
            Self::Codec(e) => write!(f, "codec: {e}"),
            Self::Protocol(s) => write!(f, "protocol: {s}"),
            Self::Timeout(what) => write!(f, "timed out waiting for {what}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<NetError> for ClientError {
    fn from(e: NetError) -> Self {
        Self::Codec(e)
    }
}

impl From<std::io::Error> for ClientError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T, E = ClientError> = std::result::Result<T, E>;
