//! `NetRead` (Facepunch.Network/Network/NetRead.cs) and the shared error type: raw little-endian
//! primitives, u32-length strings and blobs, and a protobuf tail that must come last.
//!
//! Strict decode: every input the game would throw on, or would desync on (an over-limit
//! `StringRaw`/`BytesWithSize` returns empty *without consuming* the body), is an error, and so are
//! trailing bytes and invalid UTF-8 (the game ignores the first and decodes the second lossily).

use std::fmt;

use rsf_proto::{DecodeError, EncodeError, Limits, Message, Reader};

use crate::MessageType;

/// `NetRead.byteBuffer` size: `String()` returns "" for longer bodies.
pub const STRING_BUFFER: u32 = 4_195_328;
/// `NetWrite.BytesWithSize`: longer blobs are written as length 0 (and logged).
pub const MAX_WRITE_BYTES: usize = 10_485_760;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    EmptyPacket,
    /// Byte 0 is below 140 or past `PackedSyncVar`.
    UnknownId(u8),
    WrongType {
        expected: MessageType,
        got: MessageType,
    },
    /// `BufferStream.Read<T>`: "Attempted to read past the end of the BufferStream".
    EndOfPacket {
        at: usize,
        need: usize,
    },
    /// A length over the read's limit: the game yields empty/null and leaves the body unread.
    LengthTooLarge {
        len: u32,
        max: u32,
    },
    LengthExceedsRemaining {
        len: u32,
        remaining: usize,
    },
    TrailingBytes(usize),
    /// No payload layout in this direction: the server kicks "Sent Unhandled Message"
    /// (ServerMgr.cs:335-348), or never sends it.
    Unhandled(MessageType),
    /// A value the handler rejects before touching game state (kick/exception in C#).
    Rejected(&'static str),
    Proto(DecodeError),
    Encode(EncodeError),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Proto(e) => write!(f, "proto: {e}"),
            Self::Encode(e) => write!(f, "proto encode: {e}"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for NetError {}

impl From<DecodeError> for NetError {
    fn from(e: DecodeError) -> Self {
        Self::Proto(e)
    }
}

impl From<EncodeError> for NetError {
    fn from(e: EncodeError) -> Self {
        Self::Encode(e)
    }
}

pub type NetResult<T> = Result<T, NetError>;

/// Reads one packet's payload (the bytes after the id).
pub struct NetReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

macro_rules! read_le {
    ($($name:ident: $t:ty),*) => {$(
        pub fn $name(&mut self) -> NetResult<$t> {
            let b = self.take(std::mem::size_of::<$t>())?;
            let mut a = [0u8; std::mem::size_of::<$t>()];
            a.copy_from_slice(b);
            Ok(<$t>::from_le_bytes(a))
        }
    )*};
}

impl<'a> NetReader<'a> {
    pub fn new(payload: &'a [u8]) -> Self {
        Self {
            buf: payload,
            pos: 0,
        }
    }

    /// Checks byte 0 against `expected` and returns a reader over the rest.
    pub fn packet(packet: &'a [u8], expected: MessageType) -> NetResult<Self> {
        let got = packet_type(packet)?;
        if got != expected {
            return Err(NetError::WrongType { expected, got });
        }
        Ok(Self::new(&packet[1..]))
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn take(&mut self, n: usize) -> NetResult<&'a [u8]> {
        if n > self.remaining() {
            return Err(NetError::EndOfPacket {
                at: self.pos,
                need: n,
            });
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    read_le!(u8: u8, u16: u16, u32: u32, u64: u64, i8: i8, i16: i16, i32: i32, i64: i64, f64: f64);

    /// `NetRead.Float`: the value comes back through Mono's eval stack ([`rsf_cast::f32_load`]).
    pub fn f32(&mut self) -> NetResult<f32> {
        Ok(rsf_cast::f32_load(self.f32_raw()?))
    }

    fn f32_raw(&mut self) -> NetResult<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    /// `NetRead.Bool`: any nonzero byte is true.
    pub fn bool(&mut self) -> NetResult<bool> {
        Ok(self.u8()? != 0)
    }

    /// `NetRead.Vector3`: a raw struct read, sNaN kept.
    pub fn vector3(&mut self) -> NetResult<Vector3> {
        Ok(Vector3 {
            x: self.f32_raw()?,
            y: self.f32_raw()?,
            z: self.f32_raw()?,
        })
    }

    fn body(&mut self, len: u32) -> NetResult<&'a [u8]> {
        let remaining = self.remaining();
        if len as usize > remaining {
            return Err(NetError::LengthExceedsRemaining { len, remaining });
        }
        self.take(len as usize)
    }

    /// `NetRead.String(max)`. The raw string is kept; [`sanitize`] applies the game's truncation.
    pub fn string(&mut self) -> NetResult<String> {
        let len = self.u32()?;
        if len > STRING_BUFFER {
            return Err(NetError::LengthTooLarge {
                len,
                max: STRING_BUFFER,
            });
        }
        utf8(self.body(len)?)
    }

    /// `NetRead.StringRaw(max)`: `max` is in bytes, and an over-max length desyncs the game's stream.
    pub fn string_raw(&mut self, max: u32) -> NetResult<String> {
        let len = self.u32()?;
        if len > max {
            return Err(NetError::LengthTooLarge { len, max });
        }
        utf8(self.body(len)?)
    }

    /// `NetRead.BytesWithSize(max)`; length 0 (the game's null) is an empty vec.
    pub fn bytes_with_size(&mut self, max: u32) -> NetResult<Vec<u8>> {
        let len = self.u32()?;
        if len > max {
            return Err(NetError::LengthTooLarge { len, max });
        }
        Ok(self.body(len)?.to_vec())
    }

    /// The rest of the packet, uninterpreted (RPC arguments, sync-var values).
    pub fn rest(self) -> Vec<u8> {
        self.buf[self.pos..].to_vec()
    }

    /// The unread bytes, left unread.
    pub fn peek_rest(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }

    /// `NetRead.Proto<T>`: `Deserialize(stream)` to the end or a 0x00 key; bytes after it are trailing.
    pub fn proto<M: Message>(self, limits: Limits) -> NetResult<M> {
        let tail = &self.buf[self.pos..];
        let mut r = Reader::new(tail, limits);
        let mut m = M::default();
        rsf_proto::merge_stream(&mut m, &mut r, false)?;
        trailing(tail.len() - r.position())?;
        Ok(m)
    }

    /// `NetRead.ProtoDelta<T>`: merge into a copy of `baseline`.
    pub fn proto_delta<M: Message + Clone>(self, baseline: &M, limits: Limits) -> NetResult<M> {
        let tail = &self.buf[self.pos..];
        let mut r = Reader::new(tail, limits);
        let mut m = baseline.clone();
        rsf_proto::merge_stream(&mut m, &mut r, true)?;
        trailing(tail.len() - r.position())?;
        Ok(m)
    }

    /// End of a fixed layout.
    pub fn finish(self) -> NetResult<()> {
        trailing(self.remaining())
    }
}

fn trailing(n: usize) -> NetResult<()> {
    if n == 0 {
        Ok(())
    } else {
        Err(NetError::TrailingBytes(n))
    }
}

/// `Encoding.UTF8.GetString`/`GetChars`: an invalid sequence becomes U+FFFD, never an error.
fn utf8(b: &[u8]) -> NetResult<String> {
    Ok(String::from_utf8_lossy(b).into_owned())
}

pub fn packet_type(packet: &[u8]) -> NetResult<MessageType> {
    let &b = packet.first().ok_or(NetError::EmptyPacket)?;
    MessageType::from_wire(b).ok_or(NetError::UnknownId(b))
}

pub use rsf_proto::generated::unityengine::Vector3;
