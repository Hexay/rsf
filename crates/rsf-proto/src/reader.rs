//! The game's `BufferStream` + `ProtocolParser` read side, rule for rule (see docs/proto/PROTO-PIPELINE.md).

use crate::{DecodeError, Limits};

/// A protobuf key. `field` is not range-checked, as in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub field: u32,
    pub wire: u8,
}

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    limits: Limits,
    ops_left: Option<u32>,
    repeated_left: Option<u32>,
    /// Fields skipped as unknown or with a mismatched wire type; nonzero means schema drift.
    pub unknown_fields: u32,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8], limits: Limits) -> Self {
        Self {
            buf,
            pos: 0,
            limits,
            ops_left: limits.field_ops,
            repeated_left: limits.repeated_elements,
            unknown_fields: 0,
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn read_byte(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn byte(&mut self) -> Result<u8, DecodeError> {
        self.read_byte().ok_or(DecodeError::EndOfStream)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if n > self.remaining() {
            return Err(DecodeError::OutOfBounds);
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn consume_field_op(&mut self, context: &'static str) -> Result<(), DecodeError> {
        match &mut self.ops_left {
            None => Ok(()),
            Some(0) => Err(DecodeError::FieldBudget {
                limit: self.limits.field_ops.unwrap_or(0),
                context,
            }),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
        }
    }

    pub fn consume_repeated(&mut self) -> Result<(), DecodeError> {
        match &mut self.repeated_left {
            None => Ok(()),
            Some(0) => Err(DecodeError::RepeatedBudget),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
        }
    }

    /// `ValidateFieldOrder`: a no-op (not even updating `last`) unless order validation is on.
    pub fn order(
        &mut self,
        last: &mut u32,
        field: u32,
        repeated: bool,
        context: &'static str,
    ) -> Result<(), DecodeError> {
        if self.limits.validate_order {
            if field < *last || (field == *last && !repeated) {
                return Err(DecodeError::FieldOrder {
                    context,
                    previous: *last,
                    received: field,
                });
            }
            *last = field;
        }
        Ok(())
    }

    /// The 5th byte may carry only 4 payload bits and no continuation.
    pub fn read_u32(&mut self) -> Result<u32, DecodeError> {
        let mut v = 0u32;
        for i in 0..5 {
            let b = self.byte()?;
            if i == 4 && b & 0xf0 != 0 {
                return Err(DecodeError::Varint32Overflow);
            }
            v |= u32::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(DecodeError::Varint32Overflow)
    }

    /// The 10th byte may be only 0 or 1.
    pub fn read_u64(&mut self) -> Result<u64, DecodeError> {
        let mut v = 0u64;
        for i in 0..10 {
            let b = self.byte()?;
            if i == 9 && b & 0xfe != 0 {
                return Err(DecodeError::Varint64Overflow);
            }
            v |= u64::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(DecodeError::Varint64Overflow)
    }

    pub fn read_zigzag32(&mut self) -> Result<i32, DecodeError> {
        let n = self.read_u32()?;
        Ok((n >> 1) as i32 ^ -((n & 1) as i32))
    }

    pub fn read_zigzag64(&mut self) -> Result<i64, DecodeError> {
        let n = self.read_u64()?;
        Ok((n >> 1) as i64 ^ -((n & 1) as i64))
    }

    pub fn read_fixed32(&mut self) -> Result<i32, DecodeError> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    pub fn read_fixed64(&mut self) -> Result<i64, DecodeError> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    /// `ProtocolParser.ReadSingle`: returned through a float local, so sNaN quieted ([`rsf_cast::f32_load`]).
    pub fn read_f32(&mut self) -> Result<f32, DecodeError> {
        let v = f32::from_le_bytes(self.array()?);
        if self.limits.reject_non_finite && !v.is_finite() {
            return Err(DecodeError::NonFinite);
        }
        Ok(rsf_cast::f32_load(v))
    }

    pub fn read_f64(&mut self) -> Result<f64, DecodeError> {
        let v = f64::from_le_bytes(self.array()?);
        if self.limits.reject_non_finite && !v.is_finite() {
            return Err(DecodeError::NonFinite);
        }
        Ok(v)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }

    pub fn read_bool(&mut self) -> Result<bool, DecodeError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(DecodeError::InvalidBool),
        }
    }

    /// `ReadLength`: unlike a nested message's length, a string/bytes length is bounds-checked first.
    fn read_len(&mut self) -> Result<usize, DecodeError> {
        let n = self.read_u32()? as usize;
        if n > self.remaining() {
            return Err(DecodeError::LengthExceedsRemaining);
        }
        Ok(n)
    }

    /// Invalid UTF-8 becomes U+FFFD, never an error (`Encoding.UTF8.GetString`).
    pub fn read_string(&mut self) -> Result<String, DecodeError> {
        let n = self.read_len()?;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    pub fn read_bytes(&mut self) -> Result<Vec<u8>, DecodeError> {
        let n = self.read_len()?;
        Ok(self.take(n)?.to_vec())
    }

    /// `ReadKey(firstByte)`: a first byte ≥ 0x80 contributes its low 4 field bits, the rest is a u32 varint.
    pub fn read_key(&mut self, first: u8) -> Result<Key, DecodeError> {
        let wire = first & 7;
        if first < 0x80 {
            return Ok(Key {
                field: u32::from(first >> 3),
                wire,
            });
        }
        Ok(Key {
            field: (self.read_u32()? << 4) | u32::from((first >> 3) & 0xf),
            wire,
        })
    }

    pub fn skip(&mut self, key: Key) -> Result<(), DecodeError> {
        match key.wire {
            0 => loop {
                // ReadSkipVarInt has no length cap.
                if self.byte()? & 0x80 == 0 {
                    return Ok(());
                }
            },
            1 => self.take(8).map(drop),
            2 => {
                let n = self.read_len()?;
                self.take(n).map(drop)
            }
            5 => self.take(4).map(drop),
            w => Err(DecodeError::UnknownWireType(w)),
        }
    }

    /// A known field number with a wrong wire type (keys < 16): skipped after the order check.
    pub fn skip_known(
        &mut self,
        last: &mut u32,
        key: Key,
        repeated: bool,
        context: &'static str,
    ) -> Result<(), DecodeError> {
        self.order(last, key.field, repeated, context)?;
        self.unknown_fields += 1;
        self.skip(key)
    }

    /// An unknown field number: the default arm validates it as repeated, then skips.
    pub fn skip_unknown(
        &mut self,
        last: &mut u32,
        key: Key,
        context: &'static str,
    ) -> Result<(), DecodeError> {
        self.order(last, key.field, true, context)?;
        self.unknown_fields += 1;
        self.skip(key)
    }

    /// A known field ≥ 16 with a wrong wire type: the game reads nothing and does not skip, so the
    /// value's bytes are parsed as the next key.
    pub fn wire_mismatch(&mut self) {
        self.unknown_fields += 1;
    }
}
