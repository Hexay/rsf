//! Scene render-target formats (vanilla's G-buffer encodings) and their readback as linear RGBA
//! floats: sRGB RGBA8 decoded, RGB10A2 and half floats unpacked, R32 depth replicated.

use super::device::Dx;
use crate::assets::Res;
use crate::scene::Target;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtFormat {
    /// R8G8B8A8_UNORM_SRGB (RT0, RT1).
    Rgba8Srgb,
    /// R10G10B10A2_UNORM (RT2).
    Rgb10A2,
    /// R16G16B16A16_FLOAT (camera colour, HDR scratch).
    Rgba16f,
    /// D32 depth read through its R32 typeless resource.
    Depth32,
    /// R16G16B16A16_UNORM (the cloud weather maps).
    Rgba16Unorm,
}

impl RtFormat {
    pub fn dxgi(self) -> DXGI_FORMAT {
        match self {
            RtFormat::Rgba8Srgb => DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            RtFormat::Rgb10A2 => DXGI_FORMAT_R10G10B10A2_UNORM,
            RtFormat::Rgba16f => DXGI_FORMAT_R16G16B16A16_FLOAT,
            RtFormat::Depth32 => DXGI_FORMAT_R32_TYPELESS,
            RtFormat::Rgba16Unorm => DXGI_FORMAT_R16G16B16A16_UNORM,
        }
    }

    fn texel_bytes(self) -> usize {
        match self {
            RtFormat::Rgba16f | RtFormat::Rgba16Unorm => 8,
            _ => 4,
        }
    }
}

fn srgb_decode(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn half(bits: u16) -> f32 {
    let (s, e, m) = (
        (bits >> 15) as u32,
        ((bits >> 10) & 31) as u32,
        (bits & 1023) as u32,
    );
    let mag = match e {
        0 => m as f32 * 2f32.powi(-24),
        31 => {
            if m == 0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => f32::from_bits(((e + 112) << 23) | (m << 13)),
    };
    if s == 1 { -mag } else { mag }
}

/// One texel of `f` as linear RGBA.
pub fn decode(f: RtFormat, b: &[u8]) -> [f32; 4] {
    let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    match f {
        RtFormat::Rgba8Srgb => [
            srgb_decode(b[0]),
            srgb_decode(b[1]),
            srgb_decode(b[2]),
            f32::from(b[3]) / 255.0,
        ],
        RtFormat::Rgb10A2 => {
            let w = word(0);
            let c = |at: u32| ((w >> at) & 1023) as f32 / 1023.0;
            [c(0), c(10), c(20), (w >> 30) as f32 / 3.0]
        }
        RtFormat::Rgba16f => {
            std::array::from_fn(|i| half(u16::from_le_bytes([b[2 * i], b[2 * i + 1]])))
        }
        RtFormat::Rgba16Unorm => {
            std::array::from_fn(|i| f32::from(u16::from_le_bytes([b[2 * i], b[2 * i + 1]])) / 65535.0)
        }
        RtFormat::Depth32 => {
            let d = f32::from_bits(word(0));
            [d, d, d, 1.0]
        }
    }
}

/// Copies `tex` (format `f`, `w` x `h`) to a staging texture and decodes every texel.
pub fn read(dx: &Dx, tex: &ID3D11Texture2D, f: RtFormat, w: u32, h: u32) -> Res<Target> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: f.dxgi(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let n = f.texel_bytes();
    let mut pixels = Vec::with_capacity((w * h) as usize);
    // SAFETY: the mapped pointer is valid for RowPitch * h bytes until Unmap.
    unsafe {
        let mut s = None;
        dx.device.CreateTexture2D(&desc, None, Some(&mut s))?;
        let s = s.ok_or("staging texture")?;
        dx.ctx.CopyResource(&s, tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        dx.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        for y in 0..h as usize {
            let row = std::slice::from_raw_parts(
                (m.pData as *const u8).add(y * m.RowPitch as usize),
                w as usize * n,
            );
            pixels.extend(row.chunks_exact(n).map(|t| decode(f, t)));
        }
        dx.ctx.Unmap(&s, 0);
    }
    Ok(Target {
        width: w,
        height: h,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_each_format() {
        let p = decode(RtFormat::Rgba8Srgb, &[255, 0, 188, 51]);
        assert!((p[0] - 1.0).abs() < 1e-6 && p[1] == 0.0 && (p[2] - 0.5029).abs() < 1e-3);
        assert!((p[3] - 0.2).abs() < 1e-6);
        let w: u32 = 1023 | (511 << 10) | (1 << 30);
        let p = decode(RtFormat::Rgb10A2, &w.to_le_bytes());
        assert!(p[0] == 1.0 && (p[1] - 511.0 / 1023.0).abs() < 1e-7 && p[2] == 0.0);
        assert!((p[3] - 1.0 / 3.0).abs() < 1e-7);
        let h = [0x3c00u16, 0xc000, 0x3800, 0]
            .map(u16::to_le_bytes)
            .concat();
        assert_eq!(decode(RtFormat::Rgba16f, &h), [1.0, -2.0, 0.5, 0.0]);
    }
}
