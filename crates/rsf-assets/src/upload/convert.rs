//! The byte conversions an upload may need: texel swizzles to RGBA8, block decode for sizes the
//! GPU can't take as blocks, and Unity normal maps to two-channel RG8.

use super::format::{GpuFormat, Swizzle};

/// Reorders a whole tightly packed chain (any number of mips/layers) to RGBA8.
pub fn swizzle_to_rgba8(s: Swizzle, src: &[u8]) -> Vec<u8> {
    let n = src.len() / s.source_bytes();
    let mut out = Vec::with_capacity(n * 4);
    match s {
        Swizzle::Rgb24 => {
            for p in src.as_chunks::<3>().0 {
                out.extend([p[0], p[1], p[2], 255]);
            }
        }
        Swizzle::Argb32 => {
            for p in src.as_chunks::<4>().0 {
                out.extend([p[1], p[2], p[3], p[0]]);
            }
        }
        Swizzle::Bgra32 => {
            for p in src.as_chunks::<4>().0 {
                out.extend([p[2], p[1], p[0], p[3]]);
            }
        }
    }
    out
}

/// One block-compressed mip as RGBA8, or None for a format this can't decode (BC6H).
pub fn decode_block_mip(
    format: GpuFormat,
    data: &[u8],
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    if format == GpuFormat::Bc3 {
        return super::bc3::decode(data, w, h);
    }
    let mut argb = vec![0u32; w * h];
    let ok = match format {
        GpuFormat::Bc1 => texture2ddecoder::decode_bc1(data, w, h, &mut argb),
        GpuFormat::Bc4 => texture2ddecoder::decode_bc4(data, w, h, &mut argb),
        GpuFormat::Bc5 => texture2ddecoder::decode_bc5(data, w, h, &mut argb),
        GpuFormat::Bc7 => texture2ddecoder::decode_bc7(data, w, h, &mut argb),
        _ => return None,
    };
    ok.ok()?;
    // Unity's DXT1 has no alpha: the punch-through index means opaque black.
    let opaque = format == GpuFormat::Bc1;
    let mut out = Vec::with_capacity(w * h * 4);
    for px in argb {
        let a = if opaque { 255 } else { (px >> 24) as u8 };
        out.extend([(px >> 16) as u8, (px >> 8) as u8, px as u8, a]);
    }
    Some(out)
}

/// Unity's `UnpackNormalmapRGorAG` input as RG8: `x = r * a`, `y = g`. Covers BC5 (a = 1),
/// DXT5nm (r = 1, x in alpha) and plain RGB maps (a = 1).
pub fn rgba8_to_normal_rg8(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 2);
    for p in rgba.as_chunks::<4>().0 {
        let x = (p[0] as u32 * p[3] as u32 + 127) / 255;
        out.extend([x as u8, p[1]]);
    }
    out
}

/// Applies `f` to every (layer, mip) of a layer-major chain, concatenating the results.
pub fn map_chain(
    format: GpuFormat,
    data: &[u8],
    (width, height, layers, mips): (u32, u32, u32, u32),
    mut f: impl FnMut(&[u8], u32, u32) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    for _ in 0..layers {
        for m in 0..mips {
            let (w, h) = ((width >> m).max(1), (height >> m).max(1));
            let len = format.mip_bytes(w, h);
            out.extend(f(data.get(at..at + len)?, w, h)?);
            at += len;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swizzles_put_channels_in_rgba_order() {
        assert_eq!(
            swizzle_to_rgba8(Swizzle::Rgb24, &[1, 2, 3, 4, 5, 6]),
            [1, 2, 3, 255, 4, 5, 6, 255]
        );
        assert_eq!(
            swizzle_to_rgba8(Swizzle::Argb32, &[9, 1, 2, 3]),
            [1, 2, 3, 9]
        );
        assert_eq!(
            swizzle_to_rgba8(Swizzle::Bgra32, &[3, 2, 1, 9]),
            [1, 2, 3, 9]
        );
    }

    #[test]
    fn normal_packing_matches_unity_unpack() {
        // DXT5nm: r = 1, x in alpha.
        assert_eq!(rgba8_to_normal_rg8(&[255, 100, 7, 200]), [200, 100]);
        // BC5/RGB: alpha 1, x in red.
        assert_eq!(rgba8_to_normal_rg8(&[60, 100, 255, 255]), [60, 100]);
    }

    #[test]
    fn chains_walk_every_layer_and_mip() {
        // 8x4 BC1: mips 8x4 (2 blocks), 4x2 (1), 2x1 (1) = 32 bytes per layer.
        let data = vec![0u8; 64];
        let mut seen = Vec::new();
        let out = map_chain(GpuFormat::Bc1, &data, (8, 4, 2, 3), |d, w, h| {
            seen.push((d.len(), w, h));
            Some(vec![0])
        });
        assert_eq!(out.map(|o| o.len()), Some(6));
        assert_eq!(seen[..3], [(16, 8, 4), (8, 4, 2), (8, 2, 1)]);
        assert!(
            map_chain(GpuFormat::Bc1, &data[..40], (8, 4, 2, 3), |_, _, _| Some(
                vec![]
            ))
            .is_none()
        );
    }
}
