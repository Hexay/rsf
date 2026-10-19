// Vendored from texture2ddecoder 0.1.2 (MIT OR Apache-2.0); provenance in crunch/mod.rs.
//! The per-file state every level shares: Huffman models plus the endpoint/selector palettes,
//! already in DXT bit layout (Unity's crunch variant).

use super::Error;
use super::codec::Codec;
use super::header::{Header, Palette};
use super::huffman::Model;

const DXT5_FROM_LINEAR: [u8; 8] = [0, 2, 3, 4, 5, 6, 7, 1];

/// Models are indexed by channel kind: 0 colour, 1 alpha.
pub(super) struct Palettes {
    pub reference: Model,
    pub endpoint_delta: [Model; 2],
    pub selector_delta: [Model; 2],
    /// `c0 | c1 << 16` (RGB565 each).
    pub color_endpoints: Vec<u32>,
    /// 16 two-bit DXT1 indices.
    pub color_selectors: Vec<u32>,
    /// `a0 | a1 << 8`.
    pub alpha_endpoints: Vec<u16>,
    /// 48 bits of three-bit DXT5 alpha indices per entry, as three u16.
    pub alpha_selectors: Vec<u16>,
}

impl Palettes {
    pub fn read(data: &[u8], h: &Header) -> Result<Self, Error> {
        let has_color = h.color_endpoints.num != 0;
        let has_alpha = h.alpha_endpoints.num != 0;
        if !has_color && !has_alpha {
            return Err(Error("crunch file has no endpoints"));
        }
        let mut c = Codec::start(data, h.tables_ofs, h.tables_size)?;
        let reference = c.receive_model()?;
        let mut endpoint_delta = [Model::default(), Model::default()];
        let mut selector_delta = [Model::default(), Model::default()];
        for (kind, present) in [(0, has_color), (1, has_alpha)] {
            if present {
                endpoint_delta[kind] = c.receive_model()?;
                selector_delta[kind] = c.receive_model()?;
            }
        }
        let mut p = Self {
            reference,
            endpoint_delta,
            selector_delta,
            color_endpoints: Vec::new(),
            color_selectors: Vec::new(),
            alpha_endpoints: Vec::new(),
            alpha_selectors: Vec::new(),
        };
        if has_color {
            p.color_endpoints = color_endpoints(data, &h.color_endpoints)?;
            p.color_selectors = color_selectors(data, &h.color_selectors)?;
        }
        if has_alpha {
            p.alpha_endpoints = alpha_endpoints(data, &h.alpha_endpoints)?;
            p.alpha_selectors = alpha_selectors(data, &h.alpha_selectors)?;
        }
        Ok(p)
    }
}

fn color_endpoints(data: &[u8], pal: &Palette) -> Result<Vec<u32>, Error> {
    let mut c = Codec::start(data, pal.ofs, pal.size)?;
    let dm = [c.receive_model()?, c.receive_model()?];
    let mut v = [0u32; 6];
    // R, G, B of the first endpoint then the second; G uses the 6-bit model.
    const MODEL: [usize; 6] = [0, 1, 0, 0, 1, 0];
    const MASK: [u32; 6] = [31, 63, 31, 31, 63, 31];
    (0..pal.num)
        .map(|_| {
            for i in 0..6 {
                v[i] = (v[i] + c.decode(&dm[MODEL[i]])?) & MASK[i];
            }
            let [a, b, cc, d, e, f] = v;
            Ok(cc | (b << 5) | (a << 11) | (f << 16) | (e << 21) | (d << 27))
        })
        .collect()
}

fn color_selectors(data: &[u8], pal: &Palette) -> Result<Vec<u32>, Error> {
    let mut c = Codec::start(data, pal.ofs, pal.size)?;
    let dm = c.receive_model()?;
    let mut s = 0u32;
    (0..pal.num)
        .map(|_| {
            for j in (0..32).step_by(4) {
                s ^= c.decode(&dm)? << j;
            }
            // Linear selector order to DXT1's (0, 2, 3, 1).
            Ok(((s ^ (s << 1)) & 0xAAAA_AAAA) | ((s >> 1) & 0x5555_5555))
        })
        .collect()
}

fn alpha_endpoints(data: &[u8], pal: &Palette) -> Result<Vec<u16>, Error> {
    let mut c = Codec::start(data, pal.ofs, pal.size)?;
    let dm = c.receive_model()?;
    let (mut a, mut b) = (0u32, 0u32);
    (0..pal.num)
        .map(|_| {
            a = (a + c.decode(&dm)?) & 0xFF;
            b = (b + c.decode(&dm)?) & 0xFF;
            Ok((a | (b << 8)) as u16)
        })
        .collect()
}

fn alpha_selectors(data: &[u8], pal: &Palette) -> Result<Vec<u16>, Error> {
    let mut c = Codec::start(data, pal.ofs, pal.size)?;
    let dm = c.receive_model()?;
    let from_linear: [u32; 64] =
        std::array::from_fn(|i| (DXT5_FROM_LINEAR[i & 7] | (DXT5_FROM_LINEAR[i >> 3] << 3)) as u32);
    let mut linear = [0u32; 2];
    let mut out = Vec::with_capacity(pal.num as usize * 3);
    for _ in 0..pal.num {
        let mut s = [0u32; 2];
        for (half, lin) in s.iter_mut().zip(linear.iter_mut()) {
            for j in (0..24).step_by(6) {
                *lin ^= c.decode(&dm)? << j;
                *half |= from_linear[((*lin >> j) & 0x3F) as usize] << j;
            }
        }
        out.extend([
            s[0] as u16,
            ((s[0] >> 16) | (s[1] << 8)) as u16,
            (s[1] >> 8) as u16,
        ]);
    }
    Ok(out)
}
