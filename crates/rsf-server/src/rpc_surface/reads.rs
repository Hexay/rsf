//! A handler's reads replayed over its arguments as `Network.NetRead` makes them, to tell whether
//! the C# handler would throw on them (see `rsf_net::NetReader::game_*` for which reads throw).

use rsf_net::{BYTES_MAX, NetReader, NetResult, SEGMENT_MAX};

/// One surface.json `read` whose wire layout is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// `BufferStream.Read<T>` of `n` bytes.
    Fixed(usize),
    String,
    BytesWithSize,
    BytesSegment,
    TemporaryBytes,
    VarUInt32,
}

impl Read {
    /// `None` for reads whose layout the surface cannot give (`Proto`, `StringRaw`, a raw `Read`,
    /// a helper the walker did not enter): the replay stops there.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            // ReadByte returns -1 at the end instead of throwing; the surface folds it into UInt8.
            "Int8" | "UInt8" | "Bool" | "Bit" | "PacketID" => Self::Fixed(1),
            "Int16" | "UInt16" => Self::Fixed(2),
            "Int32" | "UInt32" | "Float" | "GroupID" | "Color32" => Self::Fixed(4),
            "Int64" | "UInt64" | "Double" | "EntityID" | "ItemID" | "ItemContainerID" => Self::Fixed(8),
            "Vector3" => Self::Fixed(12),
            "Quaternion" | "Color" => Self::Fixed(16),
            "Ray" => Self::Fixed(24),
            "String" | "StringMultiLine" => Self::String,
            "BytesWithSize" => Self::BytesWithSize,
            "BytesSegmentWithSize" => Self::BytesSegment,
            "TemporaryBytesWithSize" => Self::TemporaryBytes,
            "VarUInt32" => Self::VarUInt32,
            _ => return None,
        })
    }

    fn apply(self, r: &mut NetReader) -> NetResult<()> {
        match self {
            Self::Fixed(n) => r.take(n).map(drop),
            Self::String => r.game_string(usize::MAX).map(drop),
            Self::BytesWithSize => r.game_bytes(BYTES_MAX).map(drop),
            Self::BytesSegment => r.game_bytes(SEGMENT_MAX).map(drop),
            Self::TemporaryBytes => r.game_temp_bytes().map(drop),
            Self::VarUInt32 => r.var_u32().map(drop),
        }
    }
}

/// `true` when making `reads` in order over `args` throws (a read past the end).
pub fn throws(reads: &[Read], args: &[u8]) -> bool {
    let mut r = NetReader::new(args);
    reads.iter().any(|read| read.apply(&mut r).is_err())
}
