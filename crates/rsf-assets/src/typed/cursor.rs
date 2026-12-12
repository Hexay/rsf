//! The cursor typed decoders read with. Alignment is relative to the serialized file start, as
//! in the generic reader; decoders call `align` exactly where their tree's meta flag has 0x4000.

use crate::object::AssetRef;
use crate::reader::{Reader, bad};
use std::borrow::Cow;
use std::io;

pub struct Cursor<'a> {
    r: Reader<'a>,
    end: usize,
}

impl<'a> Cursor<'a> {
    /// A cursor over `data[start..end]`, aligning relative to `data`'s start.
    pub fn new(data: &'a [u8], start: usize, end: usize) -> io::Result<Self> {
        Ok(Self {
            r: Reader::window(data, start, end)?,
            end,
        })
    }

    pub fn pos(&self) -> usize {
        self.r.pos()
    }

    /// Fails unless the object was consumed exactly; a short read means the layout is wrong.
    pub fn finish(&self) -> io::Result<()> {
        match self.end - self.r.pos() {
            0 => Ok(()),
            left => Err(bad(format!("{left} bytes left after the last field"))),
        }
    }

    pub fn align(&mut self) -> io::Result<()> {
        self.r.align(4)
    }

    pub fn u8(&mut self) -> io::Result<u8> {
        self.r.u8()
    }
    pub fn bool(&mut self) -> io::Result<bool> {
        Ok(self.r.u8()? != 0)
    }
    pub fn u16(&mut self) -> io::Result<u16> {
        self.r.u16_le()
    }
    pub fn i16(&mut self) -> io::Result<i16> {
        self.r.i16_le()
    }
    pub fn u32(&mut self) -> io::Result<u32> {
        self.r.u32_le()
    }
    pub fn i32(&mut self) -> io::Result<i32> {
        self.r.i32_le()
    }
    pub fn u64(&mut self) -> io::Result<u64> {
        self.r.u64_le()
    }
    pub fn f32(&mut self) -> io::Result<f32> {
        self.r.f32_le()
    }

    pub fn floats<const N: usize>(&mut self) -> io::Result<[f32; N]> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = self.f32()?;
        }
        Ok(out)
    }

    pub fn pptr(&mut self) -> io::Result<AssetRef> {
        Ok(AssetRef {
            file_id: self.r.i32_le()?,
            path_id: self.r.i64_le()?,
        })
    }

    /// An array length whose elements take at least `min_size` bytes each, checked against
    /// what's left so a misparse can't trigger a huge allocation.
    pub fn count(&mut self, min_size: usize) -> io::Result<usize> {
        let n = self.r.i32_le()?;
        let left = self.end - self.r.pos();
        match usize::try_from(n) {
            Ok(n) if n.saturating_mul(min_size) <= left => Ok(n),
            _ => Err(bad(format!(
                "implausible array length {n} ({left} bytes left)"
            ))),
        }
    }

    /// A `string`: its char array carries the align flag, so the cursor aligns after it.
    pub fn string(&mut self) -> io::Result<Cow<'a, str>> {
        let n = self.count(1)?;
        let b = self.r.take(n)?;
        self.align()?;
        Ok(String::from_utf8_lossy(b))
    }

    /// A one-byte-element array or `TypelessData`, borrowed. Every such field in the trees these
    /// decoders target aligns after its bytes.
    pub fn bytes(&mut self) -> io::Result<&'a [u8]> {
        let n = self.count(1)?;
        let b = self.r.take(n)?;
        self.align()?;
        Ok(b)
    }

    /// `count` elements of `size` bytes each, borrowed.
    pub fn raw(&mut self, size: usize) -> io::Result<&'a [u8]> {
        let n = self.count(size)?;
        self.r.take(n * size)
    }

    /// An array of `min_size`-or-larger elements decoded by `f`; the caller aligns after it
    /// when the Array node says so.
    pub fn vec<T>(
        &mut self,
        min_size: usize,
        mut f: impl FnMut(&mut Self) -> io::Result<T>,
    ) -> io::Result<Vec<T>> {
        let n = self.count(min_size.max(1))?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(f(self)?);
        }
        Ok(out)
    }

    /// `vector<string>` with an aligning Array node.
    pub fn strings(&mut self) -> io::Result<Vec<Cow<'a, str>>> {
        let out = self.vec(4, Self::string)?;
        self.align()?;
        Ok(out)
    }

    /// `vector<PPtr<..>>` with an aligning Array node.
    pub fn pptrs(&mut self) -> io::Result<Vec<AssetRef>> {
        let out = self.vec(12, Self::pptr)?;
        self.align()?;
        Ok(out)
    }

    /// `vector<unsigned int>` / `vector<float>` with an aligning Array node, as raw words.
    pub fn u32s(&mut self) -> io::Result<Vec<u32>> {
        let out = self.vec(4, Self::u32)?;
        self.align()?;
        Ok(out)
    }

    /// `vector<int>`; 4-byte elements never need an align after them.
    pub fn i32s(&mut self) -> io::Result<Vec<i32>> {
        self.vec(4, Self::i32)
    }

    pub fn f32s(&mut self) -> io::Result<Vec<f32>> {
        self.vec(4, Self::f32)
    }
}
