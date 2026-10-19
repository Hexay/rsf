//! Bounds-checked cursor over a byte slice, shared by every on-disk structure in a bundle.
//! Alignment is relative to the slice start, which callers set to the containing file.

use std::io;

pub(crate) fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    /// Reads stop here; a misparse fails instead of running into the next object.
    end: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            end: data.len(),
        }
    }

    /// A cursor at `pos` that may not read past `end`, aligning relative to `data`'s start.
    pub fn window(data: &'a [u8], pos: usize, end: usize) -> io::Result<Self> {
        if pos > end || end > data.len() {
            return Err(bad("window outside the data"));
        }
        Ok(Self { data, pos, end })
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let to = self
            .pos
            .checked_add(n)
            .filter(|&to| to <= self.end)
            .ok_or_else(|| bad("read past the end"))?;
        let out = &self.data[self.pos..to];
        self.pos = to;
        Ok(out)
    }

    pub fn skip(&mut self, n: usize) -> io::Result<()> {
        self.take(n).map(|_| ())
    }

    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub fn align(&mut self, to: usize) -> io::Result<()> {
        let pad = (to - self.pos % to) % to;
        self.skip(pad)
    }

    pub fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16_le(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    pub fn i16_le(&mut self) -> io::Result<i16> {
        Ok(i16::from_le_bytes(self.array()?))
    }
    pub fn u32_le(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub fn i32_le(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    pub fn u64_le(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    pub fn i64_le(&mut self) -> io::Result<i64> {
        Ok(i64::from_le_bytes(self.array()?))
    }
    pub fn f32_le(&mut self) -> io::Result<f32> {
        Ok(f32::from_le_bytes(self.array()?))
    }
    pub fn f64_le(&mut self) -> io::Result<f64> {
        Ok(f64::from_le_bytes(self.array()?))
    }
    pub fn u16_be(&mut self) -> io::Result<u16> {
        Ok(u16::from_be_bytes(self.array()?))
    }
    pub fn u32_be(&mut self) -> io::Result<u32> {
        Ok(u32::from_be_bytes(self.array()?))
    }
    pub fn u64_be(&mut self) -> io::Result<u64> {
        Ok(u64::from_be_bytes(self.array()?))
    }
    pub fn i64_be(&mut self) -> io::Result<i64> {
        Ok(i64::from_be_bytes(self.array()?))
    }

    pub fn cstring(&mut self) -> io::Result<String> {
        let rest = &self.data[self.pos..self.end];
        let len = rest
            .iter()
            .position(|&c| c == 0)
            .ok_or_else(|| bad("unterminated string"))?;
        let s = String::from_utf8_lossy(&rest[..len]).into_owned();
        self.pos += len + 1;
        Ok(s)
    }
}
