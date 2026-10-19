//! Texture2D (28), Cubemap (89), Texture2DArray (187): headers plus the raw image bytes,
//! inline or in `.resS`. No block decoding here.

use super::Decode;
use super::common::{StreamInfo, TextureSettings};
use super::cursor::Cursor;
use crate::object::AssetRef;
use crate::serialized::{CLASS_CUBEMAP, CLASS_TEXTURE2D, CLASS_TEXTURE2DARRAY};
use crate::texture::Format;
use crate::unityfs::Bundle;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct Texture2D<'a> {
    pub name: Cow<'a, str>,
    pub is_alpha_channel_optional: bool,
    pub width: i32,
    pub height: i32,
    pub complete_image_size: u32,
    pub mips_stripped: i32,
    /// Unity `TextureFormat`; see [`Texture2D::format`].
    pub texture_format: i32,
    pub mip_count: i32,
    pub is_readable: bool,
    pub is_preprocessed: bool,
    pub ignore_mipmap_limit: bool,
    pub mipmap_limit_group_name: Cow<'a, str>,
    pub streaming_mipmaps: bool,
    pub streaming_mipmaps_priority: i32,
    /// Faces/slices in the image data: 1 for a 2D texture, 6 for a cubemap.
    pub image_count: i32,
    pub texture_dimension: i32,
    pub settings: TextureSettings,
    pub lightmap_format: i32,
    /// 0 linear, 1 sRGB.
    pub color_space: i32,
    pub platform_blob: &'a [u8],
    /// The inline mip chain; empty when streamed.
    pub image_data: &'a [u8],
    pub stream: StreamInfo<'a>,
}

impl<'a> Texture2D<'a> {
    pub fn format(&self) -> Format {
        Format::from_id(self.texture_format)
    }

    pub fn is_srgb(&self) -> bool {
        self.color_space == 1
    }

    /// The whole mip chain (every face for a cubemap), still in its block format.
    pub fn data<'b, B: AsRef<[u8]>>(&self, bundle: &'b Bundle<B>) -> io::Result<Cow<'b, [u8]>>
    where
        'a: 'b,
    {
        self.stream.resolve(bundle, self.image_data)
    }

    fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let is_alpha_channel_optional = c.bool()?;
        c.align()?;
        let width = c.i32()?;
        let height = c.i32()?;
        let complete_image_size = c.u32()?;
        let mips_stripped = c.i32()?;
        let texture_format = c.i32()?;
        let mip_count = c.i32()?;
        let is_readable = c.bool()?;
        let is_preprocessed = c.bool()?;
        let ignore_mipmap_limit = c.bool()?;
        c.align()?;
        let mipmap_limit_group_name = c.string()?;
        let streaming_mipmaps = c.bool()?;
        c.align()?;
        Ok(Self {
            name,
            is_alpha_channel_optional,
            width,
            height,
            complete_image_size,
            mips_stripped,
            texture_format,
            mip_count,
            is_readable,
            is_preprocessed,
            ignore_mipmap_limit,
            mipmap_limit_group_name,
            streaming_mipmaps,
            streaming_mipmaps_priority: c.i32()?,
            image_count: c.i32()?,
            texture_dimension: c.i32()?,
            settings: TextureSettings::read(c)?,
            lightmap_format: c.i32()?,
            color_space: c.i32()?,
            platform_blob: c.bytes()?,
            image_data: c.bytes()?,
            stream: StreamInfo::read(c)?,
        })
    }
}

impl<'a> Decode<'a> for Texture2D<'a> {
    const CLASS_ID: i32 = CLASS_TEXTURE2D;
    const NAME: &'static str = "Texture2D";
    const HASHES: &'static [u64] = &[0x67a2_a2d8_b5ac_434e];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        Texture2D::read(c)
    }
}

/// A Texture2D layout with six faces, plus the source textures it was built from.
#[derive(Debug, Clone, PartialEq)]
pub struct Cubemap<'a> {
    pub texture: Texture2D<'a>,
    pub source_textures: Vec<AssetRef>,
}

impl<'a> Decode<'a> for Cubemap<'a> {
    const CLASS_ID: i32 = CLASS_CUBEMAP;
    const NAME: &'static str = "Cubemap";
    const HASHES: &'static [u64] = &[0xd020_68e2_1a69_b87c];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        Ok(Self {
            texture: Texture2D::read(c)?,
            source_textures: c.pptrs()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Texture2DArray<'a> {
    pub name: Cow<'a, str>,
    pub is_alpha_channel_optional: bool,
    /// 0 linear, 1 sRGB.
    pub color_space: i32,
    /// Unity `GraphicsFormat`, not `TextureFormat`.
    pub graphics_format: i32,
    pub width: i32,
    pub height: i32,
    pub depth: i32,
    pub mip_count: i32,
    pub mips_stripped: i32,
    pub data_size: u32,
    pub settings: TextureSettings,
    pub usage_mode: i32,
    pub is_readable: bool,
    pub ignore_mipmap_limit: bool,
    pub mipmap_limit_group_name: Cow<'a, str>,
    pub image_data: &'a [u8],
    pub stream: StreamInfo<'a>,
}

impl<'a> Texture2DArray<'a> {
    /// Every slice's mip chain, still in its block format.
    pub fn data<'b, B: AsRef<[u8]>>(&self, bundle: &'b Bundle<B>) -> io::Result<Cow<'b, [u8]>>
    where
        'a: 'b,
    {
        self.stream.resolve(bundle, self.image_data)
    }
}

impl<'a> Decode<'a> for Texture2DArray<'a> {
    const CLASS_ID: i32 = CLASS_TEXTURE2DARRAY;
    const NAME: &'static str = "Texture2DArray";
    const HASHES: &'static [u64] = &[0xb1c6_e13a_48da_1e54];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let is_alpha_channel_optional = c.bool()?;
        c.align()?;
        let color_space = c.i32()?;
        let graphics_format = c.i32()?;
        let width = c.i32()?;
        let height = c.i32()?;
        let depth = c.i32()?;
        let mip_count = c.i32()?;
        let mips_stripped = c.i32()?;
        let data_size = c.u32()?;
        let settings = TextureSettings::read(c)?;
        let usage_mode = c.i32()?;
        let is_readable = c.bool()?;
        let ignore_mipmap_limit = c.bool()?;
        c.align()?;
        Ok(Self {
            name,
            is_alpha_channel_optional,
            color_space,
            graphics_format,
            width,
            height,
            depth,
            mip_count,
            mips_stripped,
            data_size,
            settings,
            usage_mode,
            is_readable,
            ignore_mipmap_limit,
            mipmap_limit_group_name: c.string()?,
            image_data: c.bytes()?,
            stream: StreamInfo::read(c)?,
        })
    }
}
