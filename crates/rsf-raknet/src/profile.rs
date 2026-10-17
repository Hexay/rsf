//! Everything that differs between the RakNet flavours we speak. The rest is stock RakNet 4.x.
//! Evidence for each Rust value: `docs/net/RAKNET.md`.

use crate::reliability::RecvLimits;
use crate::wire::Format;
use crate::wire::offline::MIN_MTU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    /// Byte order and datagram timestamps: the build switches that change every packet.
    pub format: Format,
    /// `RAKNET_PROTOCOL_VERSION`: byte 17 of open-connection request 1.
    pub protocol_version: u8,
    /// MTUs a client tries, largest first; the first is also the most a server grants.
    pub mtu_sizes: &'static [u16],
    /// `MAXIMUM_NUMBER_OF_INTERNAL_IDS`: the fixed address list in ConnectionRequestAccepted and
    /// NewIncomingConnection. Readers do not skip a variable list, so this must match the peer.
    pub internal_addresses: usize,
    /// Reply 1 carries a cookie that request 2 must echo (Bedrock protocol 11). A stock client
    /// never echoes one, so it cannot connect to a server with this on.
    pub cookies: bool,
    /// The unconnected pong payload is a u16 BE length plus bytes (Bedrock's MOTD) rather than
    /// the raw bytes stock RakNet appends.
    pub pong_length_prefix: bool,
    /// Whether our client sends under the congestion window. Stock RakNet always does; the
    /// Bedrock client bursts, and acacia mimics that.
    pub client_congestion_window: bool,
    /// What a server lets each peer make it buffer.
    pub server_recv_limits: RecvLimits,
    /// What a client lets the server make it buffer.
    pub client_recv_limits: RecvLimits,
}

impl Profile {
    /// Facepunch's RakNet.dll (Rust): 4.x with native-endian BitStream and datagram timestamps,
    /// no security, IPv4.
    pub const RUST: Self = Self {
        format: Format::RUST,
        protocol_version: 6,
        mtu_sizes: &[1400, 1200, 576],
        internal_addresses: 10,
        cookies: false,
        pong_length_prefix: false,
        client_congestion_window: true,
        // The Rust server drops messages over 4 MiB: 8192 parts covers that at the 576 floor.
        server_recv_limits: RecvLimits {
            max_split_parts: 8192,
            max_splits: 16,
            max_buffered_bytes: 8 << 20,
        },
        client_recv_limits: RecvLimits {
            max_split_parts: 65_536,
            max_splits: 64,
            max_buffered_bytes: 64 << 20,
        },
    };

    /// Minecraft: Bedrock Edition (acacia-raknet's original behaviour).
    pub const BEDROCK: Self = Self {
        format: Format::BEDROCK,
        protocol_version: 11,
        mtu_sizes: &[1492, 1200, 576],
        internal_addresses: 20,
        cookies: true,
        pong_length_prefix: true,
        client_congestion_window: false,
        // A Bedrock client's largest message is the login, well under 1 MiB.
        server_recv_limits: RecvLimits {
            max_split_parts: 512,
            max_splits: 16,
            max_buffered_bytes: 2 << 20,
        },
        // Servers send multi-megabyte messages (resource packs, chunks) back to back.
        client_recv_limits: RecvLimits {
            max_split_parts: 8192,
            max_splits: 64,
            max_buffered_bytes: 64 << 20,
        },
    };

    pub fn max_mtu(&self) -> u16 {
        self.mtu_sizes
            .first()
            .copied()
            .unwrap_or(MIN_MTU)
            .max(MIN_MTU)
    }
}
