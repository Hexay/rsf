//! Small structs shared by several classes.

use super::cursor::Cursor;
use crate::unityfs::Bundle;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub center: [f32; 3],
    pub extent: [f32; 3],
}

impl Aabb {
    pub(crate) fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        Ok(Self {
            center: c.floats()?,
            extent: c.floats()?,
        })
    }
}

/// `m_StreamData`: where the bulk bytes live when they aren't inline.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamInfo<'a> {
    pub offset: u64,
    pub size: u32,
    /// Empty when the data is inline. Names a `.resS` node in the same bundle.
    pub path: Cow<'a, str>,
}

impl<'a> StreamInfo<'a> {
    pub(crate) fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        Ok(Self {
            offset: c.u64()?,
            size: c.u32()?,
            path: c.string()?,
        })
    }

    pub fn is_streamed(&self) -> bool {
        !self.path.is_empty()
    }

    /// `inline` when not streamed, else the referenced range of the bundle's `.resS` node.
    pub fn resolve<'b, B: AsRef<[u8]>>(
        &self,
        bundle: &'b Bundle<B>,
        inline: &'b [u8],
    ) -> io::Result<Cow<'b, [u8]>> {
        if !self.is_streamed() {
            return Ok(Cow::Borrowed(inline));
        }
        bundle.stream_bytes(&self.path, self.offset, self.size as u64)
    }
}

/// `GLTextureSettings`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextureSettings {
    /// 0 point, 1 bilinear, 2 trilinear.
    pub filter_mode: i32,
    pub aniso: i32,
    pub mip_bias: f32,
    /// 0 repeat, 1 clamp, 2 mirror, 3 mirror once.
    pub wrap_u: i32,
    pub wrap_v: i32,
    pub wrap_w: i32,
}

impl TextureSettings {
    pub(crate) fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        Ok(Self {
            filter_mode: c.i32()?,
            aniso: c.i32()?,
            mip_bias: c.f32()?,
            wrap_u: c.i32()?,
            wrap_v: c.i32()?,
            wrap_w: c.i32()?,
        })
    }
}
