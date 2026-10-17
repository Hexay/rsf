use std::time::Duration;

use bytes::Bytes;

use crate::profile::Profile;

#[derive(Debug, Clone)]
pub struct Config {
    pub guid: u64,
    pub profile: Profile,
    pub connect_timeout: Duration,
    pub idle_timeout: Duration,
    pub ping_interval: Duration,
}

impl Config {
    pub fn new(guid: u64, profile: Profile) -> Self {
        Self {
            guid,
            profile,
            connect_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(10),
            ping_interval: Duration::from_secs(2),
        }
    }
}

/// Send-side scheduling, never on the wire. Facepunch maps `Priority.Immediate` to RakNet's
/// IMMEDIATE and everything else to MEDIUM.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Priority {
    /// Ahead of every normal message still queued (resends included).
    Immediate,
    #[default]
    Normal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisconnectReason {
    ConnectTimeout,
    Timeout,
    ServerClosed,
    /// A server's peer sent a disconnection notification.
    ClientClosed,
    LocalClose,
    IncompatibleProtocol,
    AlreadyConnected,
    ServerFull,
    Banned,
    RecentlyConnected,
    Protocol(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Connected {
        mtu: u16,
    },
    /// A message from the server; its first byte is the message ID.
    Message(Bytes),
    Disconnected(DisconnectReason),
}
