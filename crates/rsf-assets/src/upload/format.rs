//! GPU-side formats (a subset of wgpu's, named the same way) and how Unity's texture formats
//! map onto them.

use crate::texture::Format;

/// What the uploaded bytes are. Block formats are 4x4 blocks, the rest tightly packed texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GpuFormat {
    Bc1,
    Bc3,
    Bc4,
    Bc5,
    /// Unsigned float.
    Bc6h,
    Bc7,
    Rgba8,
    R8,
    Rg8,
    R16f,
    Rg16f,
    Rgba16f,
    R32f,
    Rg32f,
    Rgba32f,
}

impl GpuFormat {
    /// Bytes per 4x4 block for block formats.
    pub fn block_bytes(self) -> Option<usize> {
        match self {
            GpuFormat::Bc1 | GpuFormat::Bc4 => Some(8),
            GpuFormat::Bc3 | GpuFormat::Bc5 | GpuFormat::Bc6h | GpuFormat::Bc7 => Some(16),
            _ => None,
        }
    }

    pub fn texel_bytes(self) -> usize {
        match self {
            GpuFormat::R8 => 1,
            GpuFormat::Rg8 | GpuFormat::R16f => 2,
            GpuFormat::Rgba8 | GpuFormat::Rg16f | GpuFormat::R32f => 4,
            GpuFormat::Rgba16f | GpuFormat::Rg32f => 8,
            GpuFormat::Rgba32f => 16,
            _ => 0,
        }
    }

    /// Whether wgpu has an sRGB twin of this format.
    pub fn has_srgb(self) -> bool {
        matches!(
            self,
            GpuFormat::Bc1 | GpuFormat::Bc3 | GpuFormat::Bc7 | GpuFormat::Rgba8
        )
    }

    /// One mip of one layer; block formats never store less than one block per axis.
    pub fn mip_bytes(self, width: u32, height: u32) -> usize {
        let (w, h) = (width.max(1) as usize, height.max(1) as usize);
        match self.block_bytes() {
            Some(b) => w.div_ceil(4) * h.div_ceil(4) * b,
            None => w * h * self.texel_bytes(),
        }
    }

    /// One layer's chain of `mips` levels, largest first.
    pub fn chain_bytes(self, width: u32, height: u32, mips: u32) -> usize {
        (0..mips)
            .map(|m| self.mip_bytes(width >> m, height >> m))
            .sum()
    }
}

/// Per-texel reorders into RGBA8 for formats wgpu has no equivalent of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swizzle {
    Rgb24,
    Argb32,
    Bgra32,
}

impl Swizzle {
    pub fn source_bytes(self) -> usize {
        match self {
            Swizzle::Rgb24 => 3,
            Swizzle::Argb32 | Swizzle::Bgra32 => 4,
        }
    }
}

/// How a Unity `TextureFormat`'s stored bytes become upload bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Pass(GpuFormat),
    /// Unpacked to BC blocks by `crunch`.
    Crunch,
    Swizzle(Swizzle),
}

pub fn source(f: Format) -> Option<Source> {
    use GpuFormat as G;
    Some(match f {
        Format::Dxt1 => Source::Pass(G::Bc1),
        Format::Dxt5 => Source::Pass(G::Bc3),
        Format::Bc4 => Source::Pass(G::Bc4),
        Format::Bc5 => Source::Pass(G::Bc5),
        Format::Bc6h => Source::Pass(G::Bc6h),
        Format::Bc7 => Source::Pass(G::Bc7),
        Format::Dxt1Crunched | Format::Dxt5Crunched => Source::Crunch,
        Format::Rgba32 => Source::Pass(G::Rgba8),
        // Value in R; consumers read it as alpha.
        Format::Alpha8 | Format::R8 => Source::Pass(G::R8),
        Format::Rg16 => Source::Pass(G::Rg8),
        Format::RHalf => Source::Pass(G::R16f),
        Format::RgHalf => Source::Pass(G::Rg16f),
        Format::RgbaHalf => Source::Pass(G::Rgba16f),
        Format::RFloat => Source::Pass(G::R32f),
        Format::RgFloat => Source::Pass(G::Rg32f),
        Format::RgbaFloat => Source::Pass(G::Rgba32f),
        Format::Rgb24 => Source::Swizzle(Swizzle::Rgb24),
        Format::Argb32 => Source::Swizzle(Swizzle::Argb32),
        Format::Bgra32 => Source::Swizzle(Swizzle::Bgra32),
        _ => return None,
    })
}

/// Unity `GraphicsFormat` (Texture2DArray's `m_Format`) -> format and sRGB.
pub fn graphics_format(id: i32) -> Option<(GpuFormat, bool)> {
    use GpuFormat as G;
    Some(match id {
        4 => (G::Rgba8, true),
        8 => (G::Rgba8, false),
        5 => (G::R8, false),
        6 => (G::Rg8, false),
        96 => (G::Bc1, true),
        97 => (G::Bc1, false),
        100 => (G::Bc3, true),
        101 => (G::Bc3, false),
        102 => (G::Bc4, false),
        104 => (G::Bc5, false),
        106 => (G::Bc6h, false),
        108 => (G::Bc7, true),
        109 => (G::Bc7, false),
        _ => return None,
    })
}
