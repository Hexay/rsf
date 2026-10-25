//! Texture2D / Cubemap / Texture2DArray -> GPU-ready bytes: a format, sizes and the full mip
//! chain, layer-major. Block data passes through untouched, crunch is unpacked to BC blocks,
//! and only formats the GPU can't take (RGB24, ARGB32, BGRA32, normal maps for a two-channel
//! consumer, block textures whose size isn't a multiple of 4) are converted.
//!
//! Row order: Unity stores the bottom row first, at V = 0, and the GPU samples the first row at
//! V = 0, so the bytes go up as stored and Unity UVs sample them correctly.

mod bc3;
mod convert;
mod format;

pub use convert::swizzle_to_rgba8 as swizzle_rgba8;
pub use format::{GpuFormat, Source, Swizzle, graphics_format, source};

use crate::crunch;
use crate::typed::{Texture2D, Texture2DArray, TextureSettings};
use crate::unityfs::Bundle;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    D2,
    Cube,
    Array,
}

/// What the consumer samples the texture as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Color,
    /// Two-channel tangent-space normal (RG8); see `convert::rgba8_to_normal_rg8`.
    Normal,
}

#[derive(Debug)]
pub struct GpuTexture {
    pub name: String,
    pub kind: Kind,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub mips: u32,
    pub format: GpuFormat,
    pub srgb: bool,
    /// Layer-major: every mip of layer 0, then layer 1, ...
    pub data: Vec<u8>,
    pub settings: TextureSettings,
    /// Set when the bytes were converted rather than passed through, with the reason.
    pub converted: Option<&'static str>,
}

fn bad(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

impl GpuTexture {
    fn bytes_per_layer(&self) -> usize {
        self.format.chain_bytes(self.width, self.height, self.mips)
    }

    fn dims(&self) -> (u32, u32, u32, u32) {
        (self.width, self.height, self.layers, self.mips)
    }

    /// Cuts `data` to exactly the chain, or fails if it is short.
    fn fit(mut self) -> io::Result<Self> {
        let want = self.bytes_per_layer() * self.layers as usize;
        if self.data.len() < want {
            return Err(bad(format!(
                "{}: {} bytes, {want} needed for {}x{}x{} {:?} with {} mips",
                self.name,
                self.data.len(),
                self.width,
                self.height,
                self.layers,
                self.format,
                self.mips
            )));
        }
        self.data.truncate(want);
        Ok(self)
    }

    /// Decodes every mip to RGBA8 (then RG8 for normals) where blocks can't be uploaded as-is.
    fn finish(mut self, role: Role) -> io::Result<Self> {
        let unaligned = self.format.block_bytes().is_some()
            && (!self.width.is_multiple_of(4) || !self.height.is_multiple_of(4));
        let (target, why) = match role {
            Role::Normal => (GpuFormat::Rg8, "normal map to RG8"),
            Role::Color if unaligned => (GpuFormat::Rgba8, "block size not a multiple of 4"),
            Role::Color => return Ok(self),
        };
        let rgba = if self.format == GpuFormat::Rgba8 {
            Some(std::mem::take(&mut self.data))
        } else {
            convert::map_chain(self.format, &self.data, self.dims(), |d, w, h| {
                convert::decode_block_mip(self.format, d, w, h)
            })
        };
        let rgba =
            rgba.ok_or_else(|| bad(format!("{}: can't decode {:?}", self.name, self.format)))?;
        self.data = match target {
            GpuFormat::Rg8 => convert::rgba8_to_normal_rg8(&rgba),
            _ => rgba,
        };
        self.format = target;
        self.srgb &= target.has_srgb();
        self.converted = Some(why);
        Ok(self)
    }
}

/// A Texture2D (or a Cubemap's texture) ready to upload.
pub fn texture2d<B: AsRef<[u8]>>(
    t: &Texture2D<'_>,
    bundle: &Bundle<B>,
    role: Role,
) -> io::Result<GpuTexture> {
    texture2d_mips(t, bundle, role, 0)
}

/// How many top levels [`texture2d_mips`] can drop: always keeps at least one level, and the
/// new top of a block format at least one block wide.
pub fn max_skip(width: u32, height: u32, mips: u32) -> u32 {
    let mut skip = 0;
    while skip + 1 < mips && (width >> (skip + 1)) >= 4 && (height >> (skip + 1)) >= 4 {
        skip += 1;
    }
    skip
}

/// Like [`texture2d`] without the `skip` largest levels (clamped by [`max_skip`]): the texture
/// comes out `2^skip` times smaller per axis. Skipped crunch levels aren't decoded.
pub fn texture2d_mips<B: AsRef<[u8]>>(
    t: &Texture2D<'_>,
    bundle: &Bundle<B>,
    role: Role,
    skip: u32,
) -> io::Result<GpuTexture> {
    let (w, h, mips) = (t.width as u32, t.height as u32, t.mip_count.max(1) as u32);
    let skip = skip.min(max_skip(w, h, mips));
    let name = t.name.to_string();
    let src = source(t.format())
        .ok_or_else(|| bad(format!("{name}: unsupported format {}", t.format().label())))?;
    let bytes = t.data(bundle)?;
    let layers = t.image_count.max(1) as u32;
    // Cubemap objects store 6 images with dimension 2 (Tex2D) in this build, not 4 (Cube).
    let kind = match layers {
        1 => Kind::D2,
        6 => Kind::Cube,
        _ => {
            return Err(bad(format!(
                "{name}: {layers} images, dimension {}",
                t.texture_dimension
            )));
        }
    };
    let mut out = GpuTexture {
        name,
        kind,
        width: (w >> skip).max(1),
        height: (h >> skip).max(1),
        layers,
        mips: mips - skip,
        format: GpuFormat::Rgba8,
        srgb: false,
        data: Vec::new(),
        settings: t.settings,
        converted: None,
    };
    // Per layer: the bytes of the levels kept, given a per-texel/per-block size function.
    let kept = |bytes: &[u8], chain: &dyn Fn(u32) -> usize| -> Vec<u8> {
        let (layer, dropped) = (chain(mips), chain(skip));
        (0..layers as usize)
            .flat_map(|l| {
                let at = (l * layer + dropped).min(bytes.len());
                bytes[at..((l + 1) * layer).min(bytes.len())]
                    .iter()
                    .copied()
            })
            .collect()
    };
    match src {
        Source::Pass(f) => {
            out.format = f;
            out.data = if skip == 0 {
                bytes.to_vec()
            } else {
                kept(&bytes, &|n| f.chain_bytes(w, h, n))
            };
        }
        Source::Crunch => {
            if layers != 1 {
                return Err(bad(format!("{}: crunched cubemap", out.name)));
            }
            let info = crunch::info(&bytes).map_err(|e| bad(format!("{}: {e}", out.name)))?;
            let skip = skip.min(max_skip(info.width, info.height, info.levels));
            let (_, blocks) =
                crunch::unpack_from(&bytes, skip).map_err(|e| bad(format!("{}: {e}", out.name)))?;
            out.format = match info.format {
                crunch::BlockFormat::Bc1 => GpuFormat::Bc1,
                crunch::BlockFormat::Bc3 => GpuFormat::Bc3,
                crunch::BlockFormat::Bc4 => GpuFormat::Bc4,
                crunch::BlockFormat::Bc5 => GpuFormat::Bc5,
            };
            let (lw, lh) = info.level_size(skip);
            (out.width, out.height, out.mips) = (lw, lh, info.levels - skip);
            out.data = blocks;
        }
        Source::Swizzle(s) => {
            let texels = |n| GpuFormat::R8.chain_bytes(w, h, n) * s.source_bytes();
            out.data = convert::swizzle_to_rgba8(s, &kept(&bytes, &texels));
        }
    }
    out.srgb = t.is_srgb() && out.format.has_srgb();
    out.fit()?.finish(role)
}

/// A Texture2DArray ready to upload; its `m_Format` is a GraphicsFormat.
pub fn texture2d_array<B: AsRef<[u8]>>(
    a: &Texture2DArray<'_>,
    bundle: &Bundle<B>,
) -> io::Result<GpuTexture> {
    let name = a.name.to_string();
    let (format, srgb) = graphics_format(a.graphics_format).ok_or_else(|| {
        bad(format!(
            "{name}: unsupported GraphicsFormat {}",
            a.graphics_format
        ))
    })?;
    let out = GpuTexture {
        name,
        kind: Kind::Array,
        width: a.width as u32,
        height: a.height as u32,
        layers: a.depth.max(1) as u32,
        mips: a.mip_count.max(1) as u32,
        format,
        srgb,
        data: a.data(bundle)?.to_vec(),
        settings: a.settings,
        converted: None,
    };
    out.fit()?.finish(Role::Color)
}

#[cfg(test)]
mod tests {
    use super::max_skip;

    #[test]
    fn skip_keeps_a_block_and_a_level() {
        assert_eq!(max_skip(1024, 1024, 11), 8, "stops at 4x4");
        assert_eq!(max_skip(1024, 256, 11), 6, "the short side decides");
        assert_eq!(max_skip(1024, 1024, 1), 0, "a single level stays");
        assert_eq!(max_skip(1024, 1024, 3), 2);
        assert_eq!(max_skip(4, 4, 3), 0);
    }
}
