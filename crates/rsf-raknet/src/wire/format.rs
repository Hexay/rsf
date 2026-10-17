//! The two build-time switches of RakNet that change bytes on the wire. Evidence for the Rust
//! values: `docs/net/RAKNET.md` (read off Facepunch's RakNet.dll by `tests/interop`).

/// Byte order of `BitStream` integers (`__BITSTREAM_NATIVE_END`): GUIDs, times, MTUs, frame bit
/// lengths, ACK record counts, split headers. Fixed whatever the build: u24 indices little
/// endian, IPv4 ports big endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    Big,
    Little,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub byte_order: ByteOrder,
    /// `INCLUDE_TIMESTAMP_WITH_DATAGRAMS`: a u32 send time (µs, wrapping) follows the flags of
    /// every data datagram and ACK; an ACK echoes the newest datagram it covers. NACKs carry none.
    pub datagram_timestamps: bool,
}

impl Format {
    /// Stock RakNet 4.x as Mojang builds it.
    pub const BEDROCK: Self = Self {
        byte_order: ByteOrder::Big,
        datagram_timestamps: false,
    };
    /// Facepunch's RakNet.dll.
    pub const RUST: Self = Self {
        byte_order: ByteOrder::Little,
        datagram_timestamps: true,
    };

    /// Flags, the optional timestamp and the u24 sequence number.
    pub const fn data_header_len(&self) -> usize {
        4 + self.timestamp_len()
    }

    pub const fn timestamp_len(&self) -> usize {
        if self.datagram_timestamps { 4 } else { 0 }
    }
}
