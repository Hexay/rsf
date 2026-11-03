use crate::error::{Error, Result};

#[derive(Clone)]
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self
            .buf
            .get(self.pos..self.pos.saturating_add(n))
            .ok_or(Error::Truncated { want: n, have: self.remaining() })?;
        self.pos += n;
        Ok(s)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let s = self.bytes(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(s);
        Ok(out)
    }

    pub fn u32_le(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i64_le(&mut self) -> Result<i64> {
        self.array().map(i64::from_le_bytes)
    }

    /// LEB128; lz4net chunk headers and protobuf share it.
    pub fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let [b] = self.array()?;
            value |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::VarintOverflow)
    }
}

pub(crate) enum Field<'a> {
    Varint(u64),
    Fixed32(u32),
    Fixed64(u64),
    Bytes(&'a [u8]),
}

impl<'a> Field<'a> {
    pub fn as_u32(&self) -> u32 {
        match self {
            Field::Varint(v) | Field::Fixed64(v) => *v as u32,
            Field::Fixed32(v) => *v,
            Field::Bytes(_) => 0,
        }
    }

    pub fn as_i32(&self) -> i32 {
        self.as_u32() as i32
    }

    pub fn as_f32(&self) -> f32 {
        match self {
            Field::Fixed32(v) => f32::from_bits(*v),
            _ => 0.0,
        }
    }

    pub fn as_bool(&self) -> bool {
        matches!(self, Field::Varint(v) if *v != 0)
    }

    pub fn as_bytes(&self) -> &'a [u8] {
        match self {
            Field::Bytes(b) => b,
            _ => &[],
        }
    }

    pub fn as_string(&self) -> Result<String> {
        std::str::from_utf8(self.as_bytes())
            .map(str::to_owned)
            .map_err(|_| Error::BadUtf8)
    }
}

/// Unknown fields are skipped by wire type, so fields Facepunch adds don't break parsing.
pub(crate) fn each_field<'a>(
    buf: &'a [u8],
    mut f: impl FnMut(u32, Field<'a>) -> Result<()>,
) -> Result<()> {
    let mut r = Reader::new(buf);
    while !r.is_empty() {
        let tag = r.varint()?;
        let value = match (tag & 0x7) as u8 {
            0 => Field::Varint(r.varint()?),
            1 => Field::Fixed64(u64::from_le_bytes(r.array()?)),
            2 => {
                let len = r.varint()? as usize;
                Field::Bytes(r.bytes(len)?)
            }
            5 => Field::Fixed32(u32::from_le_bytes(r.array()?)),
            w => return Err(Error::BadWireType(w)),
        };
        f((tag >> 3) as u32, value)?;
    }
    Ok(())
}
