//! The game's `ProtocolParser` write side, including the padded length prefixes of nested messages.

use crate::EncodeError;

/// `ProtocolParser`'s thread-static UTF-8 buffer; WriteString throws on anything longer.
const STRING_BUFFER: usize = 131_072;

#[derive(Debug, Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

/// A length prefix reserved by [`Writer::begin`].
#[must_use]
pub struct Reserved {
    at: usize,
    width: usize,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes after `buf`'s bytes (a packet header); length prefixes stay relative to their own.
    pub fn appending(buf: Vec<u8>) -> Self {
        Self { buf }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Precomputed key bytes, written raw (`WriteByte(k)` per byte).
    pub fn tag(&mut self, key: &[u8]) {
        self.buf.extend_from_slice(key);
    }

    pub fn u32(&mut self, mut v: u32) {
        while v >= 0x80 {
            self.buf.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    pub fn u64(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.buf.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    pub fn zigzag32(&mut self, v: i32) {
        self.u32(((v << 1) ^ (v >> 31)) as u32);
    }

    pub fn zigzag64(&mut self, v: i64) {
        self.u64(((v << 1) ^ (v >> 63)) as u64);
    }

    pub fn fixed32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn fixed64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// `ProtocolParser.WriteSingle`: a float argument, so sNaN quieted ([`rsf_cast::f32_load`]).
    pub fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&rsf_cast::f32_load(v).to_le_bytes());
    }

    pub fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub fn string(&mut self, s: &str) -> Result<(), EncodeError> {
        if s.len() > STRING_BUFFER {
            return Err(EncodeError::StringTooLong);
        }
        self.bytes(s.as_bytes());
        Ok(())
    }

    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.buf.extend_from_slice(b);
    }

    /// `GetRange(width)`: reserve a length prefix in front of a nested body.
    pub fn begin(&mut self, width: usize) -> Reserved {
        let at = self.buf.len();
        self.buf.resize(at + width, 0);
        Reserved { at, width }
    }

    /// Back-patch the body length into the reserved prefix. A varint shorter than the reservation is
    /// padded to full width with continuation bytes (`83 80 80 80 00` for 3 in 5 bytes); a body too
    /// long for a reservation under 5 bytes is an error, as in the game.
    pub fn end(&mut self, r: Reserved, field: &'static str) -> Result<(), EncodeError> {
        let len = self.buf.len() - r.at - r.width;
        if r.width < 5 && len >> (7 * r.width) != 0 {
            return Err(EncodeError::ReserveOverflow(field));
        }
        let span = &mut self.buf[r.at..r.at + r.width];
        let mut v = len as u32;
        let mut n = 0;
        while n < span.len() {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            span[n] = if v == 0 { b } else { b | 0x80 };
            n += 1;
            if v == 0 {
                break;
            }
        }
        if n < r.width {
            span[n - 1] |= 0x80;
            for b in &mut span[n..r.width - 1] {
                *b = 0x80;
            }
            span[r.width - 1] = 0;
        }
        Ok(())
    }
}
