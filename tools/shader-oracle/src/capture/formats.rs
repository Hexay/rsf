//! RenderDoc format names (`ResourceFormat.Name()`) -> DXGI formats, texel sizes, and decoding a
//! render target's raw bytes to floats for comparison.

use crate::assets::Res;
use windows::Win32::Graphics::Dxgi::Common::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Texel {
    /// Per-channel unsigned normalised bits.
    Unorm(&'static [u32]),
    F16(u32),
    F32(u32),
    /// R10G10B10A2.
    Rgb10A2,
    R11G11B10,
    /// D24 in the low 24 bits, stencil high.
    D24S8,
    Uint32,
    /// Block-compressed: bytes per 4x4 block.
    Block(u32),
}

pub struct Format {
    pub dxgi: DXGI_FORMAT,
    pub texel: Texel,
    /// Bytes per texel (per block for block formats).
    pub bytes: u32,
}

impl Format {
    pub fn row_pitch(&self, width: u32) -> u32 {
        match self.texel {
            Texel::Block(b) => width.div_ceil(4) * b,
            _ => width * self.bytes,
        }
    }

    pub fn rows(&self, height: u32) -> u32 {
        match self.texel {
            Texel::Block(_) => height.div_ceil(4),
            _ => height,
        }
    }
}

const U8_4: &[u32] = &[8, 8, 8, 8];
const U8_2: &[u32] = &[8, 8];
const U8_1: &[u32] = &[8];
const U16_4: &[u32] = &[16, 16, 16, 16];

pub fn parse(name: &str) -> Res<Format> {
    let n = name.to_ascii_uppercase().replace("_TYPELESS", "_UNORM");
    // The sRGB flag documents the table; the DXGI format already carries it.
    let f = |dxgi, texel, _srgb: bool, bytes| Format { dxgi, texel, bytes };
    Ok(match n.as_str() {
        "R8G8B8A8_UNORM" => f(DXGI_FORMAT_R8G8B8A8_UNORM, Texel::Unorm(U8_4), false, 4),
        "R8G8B8A8_SRGB" | "R8G8B8A8_UNORM_SRGB" => {
            f(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, Texel::Unorm(U8_4), true, 4)
        }
        "B8G8R8A8_UNORM" => f(DXGI_FORMAT_B8G8R8A8_UNORM, Texel::Unorm(U8_4), false, 4),
        "B8G8R8A8_SRGB" | "B8G8R8A8_UNORM_SRGB" => {
            f(DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, Texel::Unorm(U8_4), true, 4)
        }
        "R8G8_UNORM" => f(DXGI_FORMAT_R8G8_UNORM, Texel::Unorm(U8_2), false, 2),
        "R8_UNORM" | "A8_UNORM" => f(DXGI_FORMAT_R8_UNORM, Texel::Unorm(U8_1), false, 1),
        "R16G16B16A16_UNORM" => f(
            DXGI_FORMAT_R16G16B16A16_UNORM,
            Texel::Unorm(U16_4),
            false,
            8,
        ),
        "R16G16B16A16_FLOAT" => f(DXGI_FORMAT_R16G16B16A16_FLOAT, Texel::F16(4), false, 8),
        "R16G16_FLOAT" => f(DXGI_FORMAT_R16G16_FLOAT, Texel::F16(2), false, 4),
        "R16_FLOAT" => f(DXGI_FORMAT_R16_FLOAT, Texel::F16(1), false, 2),
        "R32G32B32A32_FLOAT" => f(DXGI_FORMAT_R32G32B32A32_FLOAT, Texel::F32(4), false, 16),
        "R32G32B32_FLOAT" => f(DXGI_FORMAT_R32G32B32_FLOAT, Texel::F32(3), false, 12),
        "R32G32_FLOAT" => f(DXGI_FORMAT_R32G32_FLOAT, Texel::F32(2), false, 8),
        "R32_FLOAT" => f(DXGI_FORMAT_R32_FLOAT, Texel::F32(1), false, 4),
        "R32_UINT" => f(DXGI_FORMAT_R32_UINT, Texel::Uint32, false, 4),
        "R10G10B10A2_UNORM" => f(DXGI_FORMAT_R10G10B10A2_UNORM, Texel::Rgb10A2, false, 4),
        "R11G11B10_FLOAT" => f(DXGI_FORMAT_R11G11B10_FLOAT, Texel::R11G11B10, false, 4),
        "D32" | "D32_FLOAT" | "D32_SFLOAT" => f(DXGI_FORMAT_D32_FLOAT, Texel::F32(1), false, 4),
        "D24S8" | "D24_UNORM_S8_UINT" => f(DXGI_FORMAT_D24_UNORM_S8_UINT, Texel::D24S8, false, 4),
        "BC1_UNORM" => f(DXGI_FORMAT_BC1_UNORM, Texel::Block(8), false, 8),
        "BC1_SRGB" | "BC1_UNORM_SRGB" => f(DXGI_FORMAT_BC1_UNORM_SRGB, Texel::Block(8), true, 8),
        "BC3_UNORM" => f(DXGI_FORMAT_BC3_UNORM, Texel::Block(16), false, 16),
        "BC3_SRGB" | "BC3_UNORM_SRGB" => f(DXGI_FORMAT_BC3_UNORM_SRGB, Texel::Block(16), true, 16),
        "BC4_UNORM" => f(DXGI_FORMAT_BC4_UNORM, Texel::Block(8), false, 8),
        "BC5_UNORM" => f(DXGI_FORMAT_BC5_UNORM, Texel::Block(16), false, 16),
        "BC6H_UFLOAT" | "BC6H_UF16" => f(DXGI_FORMAT_BC6H_UF16, Texel::Block(16), false, 16),
        "BC7_UNORM" => f(DXGI_FORMAT_BC7_UNORM, Texel::Block(16), false, 16),
        "BC7_SRGB" | "BC7_UNORM_SRGB" => f(DXGI_FORMAT_BC7_UNORM_SRGB, Texel::Block(16), true, 16),
        _ => return Err(format!("format {name} not supported by replay").into()),
    })
}

/// A depth format's typeless resource format and shader-readable view format (for the DSV
/// texture), or None for colour formats.
pub fn depth_typeless(f: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match f {
        DXGI_FORMAT_D32_FLOAT => Some(DXGI_FORMAT_R32_TYPELESS),
        DXGI_FORMAT_D24_UNORM_S8_UINT => Some(DXGI_FORMAT_R24G8_TYPELESS),
        _ => None,
    }
}

fn f11(bits: u32, mant: u32) -> f32 {
    let e = (bits >> mant) & 31;
    let m = bits & ((1 << mant) - 1);
    let mf = m as f32 / (1 << mant) as f32;
    match e {
        0 => mf * 2f32.powi(-14),
        31 => f32::INFINITY,
        _ => (1.0 + mf) * 2f32.powi(e as i32 - 15),
    }
}

/// One texel to up to 4 floats, as stored (sRGB values stay encoded: compare like with like).
pub fn decode_texel(f: &Format, t: &[u8]) -> [f32; 4] {
    let u32_at = |i: usize| u32::from_le_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]);
    let mut out = [0.0f32; 4];
    match f.texel {
        Texel::Unorm(bits) => {
            let step = (bits[0] / 8) as usize;
            for (c, b) in bits.iter().enumerate() {
                let v = if step == 1 {
                    u32::from(t[c])
                } else {
                    u32::from(u16::from_le_bytes([t[2 * c], t[2 * c + 1]]))
                };
                out[c] = v as f32 / ((1u64 << b) - 1) as f32;
            }
        }
        Texel::F16(n) => {
            for (c, o) in out.iter_mut().enumerate().take(n as usize) {
                let h = u16::from_le_bytes([t[2 * c], t[2 * c + 1]]);
                *o = half_to_f32(h);
            }
        }
        Texel::F32(n) => {
            for (c, o) in out.iter_mut().enumerate().take(n as usize) {
                *o = f32::from_bits(u32_at(4 * c));
            }
        }
        Texel::Rgb10A2 => {
            let v = u32_at(0);
            out = [
                (v & 1023) as f32 / 1023.0,
                ((v >> 10) & 1023) as f32 / 1023.0,
                ((v >> 20) & 1023) as f32 / 1023.0,
                (v >> 30) as f32 / 3.0,
            ];
        }
        Texel::R11G11B10 => {
            let v = u32_at(0);
            out = [
                f11(v & 2047, 6),
                f11((v >> 11) & 2047, 6),
                f11(v >> 22, 5),
                1.0,
            ];
        }
        Texel::D24S8 => {
            let v = u32_at(0);
            out = [
                (v & 0xff_ffff) as f32 / 16_777_215.0,
                (v >> 24) as f32,
                0.0,
                0.0,
            ];
        }
        Texel::Uint32 => out[0] = u32_at(0) as f32,
        Texel::Block(_) => {}
    }
    out
}

fn half_to_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = (h >> 10) & 31;
    let m = f32::from(h & 1023) / 1024.0;
    s * match e {
        0 => m * 2f32.powi(-14),
        31 if m == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + m) * 2f32.powi(i32::from(e) - 15),
    }
}

/// A whole target's raw bytes (tightly packed rows) to floats; block formats are not targets.
pub fn decode_target(f: &Format, w: u32, h: u32, bytes: &[u8]) -> Res<Vec<[f32; 4]>> {
    let need = (f.row_pitch(w) * f.rows(h)) as usize;
    if bytes.len() < need || matches!(f.texel, Texel::Block(_)) {
        return Err(format!("target bytes {} < {need} or block format", bytes.len()).into());
    }
    Ok(bytes[..need]
        .chunks_exact(f.bytes as usize)
        .map(|t| decode_texel(f, t))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_common_targets() -> Res<()> {
        let f = parse("R10G10B10A2_UNORM")?;
        let v: u32 = 1023 | (512 << 10) | (3 << 30);
        assert_eq!(decode_texel(&f, &v.to_le_bytes())[0], 1.0);
        let f = parse("R16G16B16A16_FLOAT")?;
        let px = [0x00, 0x3c, 0x00, 0xc0, 0, 0, 0, 0]; // 1.0, -2.0
        assert_eq!(decode_texel(&f, &px)[..2], [1.0, -2.0]);
        assert!(parse("NOPE").is_err());
        Ok(())
    }
}
