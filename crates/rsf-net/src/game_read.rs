//! `NetRead` as the game server runs it on inbound RPC arguments, where only what `BufferStream`
//! throws on fails: a fixed-size read or a length prefix past the end, a varint past the end or
//! over 32 bits, a malformed proto. Everything else yields a default: an empty, oversized or
//! overrunning string is "", an unfit blob is null, a proto stops at a 0 key and ignores what
//! follows. The strict reads in `codec` are for captures, where those inputs are decode bugs.

use rsf_proto::{Limits, Message, Reader};

use crate::codec::{NetError, NetReader, NetResult, STRING_BUFFER};

/// `NetRead.BytesWithSize`'s default `maxSize`.
pub const BYTES_MAX: u32 = 10_485_760;
/// `NetRead.BytesSegmentWithSize`'s default `maxSize`.
pub const SEGMENT_MAX: u32 = 4_194_304;

impl<'a> NetReader<'a> {
    /// port: Network.NetRead.String — `StringInternal` over `BytesWithSize(byteBuffer, …)`: a
    /// length of 0 or over [`STRING_BUFFER`] is "" with the body unread; one past the end is ""
    /// with the rest consumed (`Read` clips). Invalid UTF-8 is replaced, control characters
    /// become spaces, `max` UTF-16 units are kept.
    pub fn game_string(&mut self, max: usize) -> NetResult<String> {
        self.game_string_lines(max, false)
    }

    /// port: Network.NetRead.StringMultiLine — [`Self::game_string`] keeping `\n`.
    pub fn game_string_multiline(&mut self, max: usize) -> NetResult<String> {
        self.game_string_lines(max, true)
    }

    fn game_string_lines(&mut self, max: usize, multiline: bool) -> NetResult<String> {
        let len = self.u32()?;
        if len == 0 || len > STRING_BUFFER {
            return Ok(String::new());
        }
        if len as usize > self.remaining() {
            self.take(self.remaining())?;
            return Ok(String::new());
        }
        let body = self.take(len as usize)?;
        Ok(crate::sanitize(&String::from_utf8_lossy(body), max, multiline))
    }

    /// port: Network.NetRead.BytesWithSize(uint,bool) — `maxSize` = `max`; `None` (body
    /// unread) for a length of 0, over `max` or over the rest.
    /// port: Network.NetRead.BytesSegmentWithSize
    pub fn game_bytes(&mut self, max: u32) -> NetResult<Option<&'a [u8]>> {
        let len = self.u32()?;
        if len == 0 || len > max || len as usize > self.remaining() {
            return Ok(None);
        }
        self.take(len as usize).map(Some)
    }

    /// port: Network.NetRead.TemporaryBytesWithSize — `None` for 0 or over the shared buffer
    /// (unread); a length past the end consumes the rest and is `None`.
    pub fn game_temp_bytes(&mut self) -> NetResult<Option<&'a [u8]>> {
        let len = self.u32()?;
        if len == 0 || len > STRING_BUFFER {
            return Ok(None);
        }
        let n = (len as usize).min(self.remaining());
        let body = self.take(n)?;
        Ok((n == len as usize).then_some(body))
    }

    /// port: Network.NetRead.VarUInt32 → ProtocolParser.ReadUInt32 — throws past the end
    /// ("Stream ended too early") and on more than 32 bits.
    pub fn var_u32(&mut self) -> NetResult<u32> {
        let mut v = 0u32;
        for i in 0..5 {
            let b = self.u8()?;
            if i == 4 && b & 0xF0 != 0 {
                break;
            }
            v |= u32::from(b & 0x7F) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(NetError::Rejected("Got larger VarInt than 32bit unsigned"))
    }

    /// port: Network.NetRead.Proto<T> — `Deserialize` to the end or a 0 key; the rest stays
    /// unread and is no error.
    pub fn game_proto<M: Message>(&mut self, limits: Limits) -> NetResult<M> {
        let tail = self.peek_rest();
        let mut r = Reader::new(tail, limits);
        let mut m = M::default();
        rsf_proto::merge_stream(&mut m, &mut r, false)?;
        self.take(r.position())?;
        Ok(m)
    }
}
