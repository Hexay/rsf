//! `NetWrite` (Facepunch.Network/Network/NetWrite.cs).

use rsf_proto::{EncodeError, Message, Writer};

use crate::{MAX_WRITE_BYTES, MessageType, NetResult, Vector3};

/// Builds one packet. Finishing consumes the writer, so a protobuf can only be the last item.
pub struct NetWriter {
    buf: Vec<u8>,
}

macro_rules! write_le {
    ($($name:ident: $t:ty),*) => {$(
        pub fn $name(&mut self, v: $t) -> &mut Self {
            self.buf.extend_from_slice(&v.to_le_bytes());
            self
        }
    )*};
}

impl NetWriter {
    /// `NetWrite.PacketID`.
    pub fn new(t: MessageType) -> Self {
        Self {
            buf: vec![t.wire()],
        }
    }

    write_le!(u8: u8, u16: u16, u32: u32, u64: u64, i8: i8, i16: i16, i32: i32, i64: i64, f64: f64);

    /// `NetWrite.Float`: the argument went through Mono's eval stack ([`rsf_cast::f32_load`]).
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.u32(rsf_cast::f32_load(v).to_bits())
    }

    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.u8(u8::from(v))
    }

    /// `NetWrite.Vector3`: a raw struct write, sNaN kept.
    pub fn vector3(&mut self, v: &Vector3) -> &mut Self {
        self.u32(v.x.to_bits()).u32(v.y.to_bits()).u32(v.z.to_bits())
    }

    pub fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(b);
        self
    }

    /// `NetWrite.String` / `StringRaw`'s writer: empty is length 0.
    pub fn string(&mut self, s: &str) -> &mut Self {
        self.bytes_with_size(s.as_bytes())
    }

    pub fn bytes_with_size(&mut self, b: &[u8]) -> &mut Self {
        if b.len() > MAX_WRITE_BYTES {
            return self.u32(0);
        }
        self.u32(b.len() as u32).raw(b)
    }

    pub fn finish(self) -> Vec<u8> {
        self.buf
    }

    /// `NetWrite.Proto(p)`: no length prefix.
    pub fn finish_proto<M: Message>(self, m: &M) -> NetResult<Vec<u8>> {
        self.finish_with(|w| m.encode(w))
    }

    /// `NetWrite.ProtoDelta(p, previous)` → `WriteToStreamDelta`: a null `previous` is `Serialize`.
    pub fn finish_proto_delta<M: Message>(self, m: &M, prev: Option<&M>) -> NetResult<Vec<u8>> {
        self.finish_with(|w| match prev {
            Some(prev) => m.encode_delta(w, prev),
            None => m.encode(w),
        })
    }

    fn finish_with(
        self,
        f: impl FnOnce(&mut Writer) -> Result<(), EncodeError>,
    ) -> NetResult<Vec<u8>> {
        let mut w = Writer::appending(self.buf);
        f(&mut w)?;
        Ok(w.into_bytes())
    }
}

/// `NetRead.StringInternal`: cut to `max` UTF-16 units and turn control chars (but `\n` when
/// `multiline`) into spaces. Gotcha: C# can split a surrogate pair at the cut; this cuts before it.
pub fn sanitize(s: &str, max: usize, multiline: bool) -> String {
    let mut units = 0;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        units += c.len_utf16();
        if units > max {
            break;
        }
        out.push(if c.is_control() && !(multiline && c == '\n') {
            ' '
        } else {
            c
        });
    }
    out
}
