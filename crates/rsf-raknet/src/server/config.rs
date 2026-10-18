use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;

use super::cookie::random_secret;
use crate::profile::Profile;
use crate::reliability::RecvLimits;
use crate::types::DisconnectReason;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub guid: u64,
    pub profile: Profile,
    /// Answer to unconnected pings (Bedrock: `MCPE;...`; Rust: empty); see
    /// [`super::Server::set_pong_data`].
    pub pong_data: Bytes,
    /// Defaults to the profile's largest MTU.
    pub max_mtu: u16,
    pub idle_timeout: Duration,
    pub ping_interval: Duration,
    pub recv_limits: RecvLimits,
    /// Make clients prove their address with a cookie before a connection exists (`cookie.rs`).
    /// Defaults to the profile's; see [`Profile::cookies`].
    pub cookies: bool,
    /// Keys the cookies; random per `ServerConfig::new`, so cookies do not outlive a restart.
    pub cookie_secret: u128,
    /// Peers held at once, handshaking ones included; a request 2 beyond it is told the server is full.
    pub max_peers: usize,
    /// Time a peer gets from reply 2 to its NewIncomingConnection, however busily it keeps talking.
    pub handshake_timeout: Duration,
    /// Hand datagrams with the Source-engine connectionless header (`FF FF FF FF`, e.g. Steam A2S
    /// queries sharing the game port) to the caller as [`ServerEvent::Unconnected`].
    pub pass_connectionless: bool,
}

impl ServerConfig {
    /// `guid` should be stable for the process: a Rust client pins it from the handshake.
    pub fn new(guid: u64, profile: Profile) -> Self {
        Self {
            guid,
            profile,
            pong_data: Bytes::new(),
            max_mtu: profile.max_mtu(),
            idle_timeout: Duration::from_secs(10),
            ping_interval: Duration::from_secs(2),
            recv_limits: profile.server_recv_limits,
            cookies: profile.cookies,
            cookie_secret: random_secret(),
            max_peers: 1024,
            handshake_timeout: Duration::from_secs(5),
            pass_connectionless: false,
        }
    }
}

/// A snapshot of one peer, from [`super::Server::stats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerStats {
    pub guid: u64,
    pub mtu: u16,
    /// Smoothed round trip of our datagrams to their ACKs; `None` until the first ACK.
    pub rtt: Option<Duration>,
    /// Message bytes queued but not yet sent (or waiting to be resent): what to throttle on.
    pub queued_bytes: usize,
    /// Datagrams sent and not yet acknowledged; at most `window`.
    pub in_flight: usize,
    /// The congestion window in datagrams (`reliability/congestion.rs`).
    pub window: usize,
    /// Datagrams lost so far, by NACK or by timeout.
    pub resent: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerEvent {
    /// `guid` is what the client claimed in request 2; nothing makes it unique or stable.
    Connected {
        addr: SocketAddr,
        guid: u64,
        mtu: u16,
    },
    /// A message from a connected peer; its first byte is the message ID.
    Message(SocketAddr, Bytes),
    Disconnected(SocketAddr, DisconnectReason),
    /// A connectionless (non-RakNet) datagram, whole; only with `pass_connectionless`.
    Unconnected(SocketAddr, Bytes),
}
