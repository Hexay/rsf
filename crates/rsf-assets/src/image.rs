//! Mip addressing for block-compressed textures, RGBA decode of one mip, and resampling.

use crate::texture::Format;

/// Bytes per 4x4 block, or None for a format this cannot decode.
pub fn block_size(format: Format) -> Option<usize> {
    match format {
        Format::Dxt1 => Some(8),
        Format::Dxt5 | Format::Bc7 => Some(16),
        _ => None,
    }
}

/// Bytes one mip occupies; block formats never store less than one 4x4 block.
pub fn mip_bytes(format: Format, width: u32, height: u32) -> usize {
    let Some(block) = block_size(format) else {
        return 0;
    };
    let blocks = |v: u32| (v.max(1) as usize).div_ceil(4);
    blocks(width) * blocks(height) * block
}

/// Byte offset of `mip` in a chain stored largest first.
pub fn mip_offset(format: Format, width: u32, height: u32, mip: u32) -> u64 {
    (0..mip)
        .map(|m| mip_bytes(format, width >> m, height >> m) as u64)
        .sum()
}

/// The coarsest existing mip still at least `target` on its longest edge.
pub fn pick_mip(width: u32, height: u32, mips: u32, target: u32) -> u32 {
    let mut mip = 0;
    while mip + 1 < mips.max(1)
        && (width >> (mip + 1)).max(height >> (mip + 1)) >= target
        && (width >> (mip + 1)) >= 4
        && (height >> (mip + 1)) >= 4
    {
        mip += 1;
    }
    mip
}

/// Decodes a block-compressed mip to RGBA8.
pub fn decode(format: Format, data: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let mut argb = vec![0u32; w * h];
    let ok = match format {
        Format::Dxt1 => texture2ddecoder::decode_bc1(data, w, h, &mut argb),
        Format::Dxt5 => texture2ddecoder::decode_bc3(data, w, h, &mut argb),
        Format::Bc7 => texture2ddecoder::decode_bc7(data, w, h, &mut argb),
        _ => return None,
    };
    ok.ok()?;
    // Unity DXT1 has no alpha: the decoder's punch-through index means opaque black here.
    let opaque = format == Format::Dxt1;
    let mut out = vec![0u8; w * h * 4];
    for (px, o) in argb.iter().zip(out.as_chunks_mut::<4>().0) {
        o[0] = (px >> 16) as u8;
        o[1] = (px >> 8) as u8;
        o[2] = *px as u8;
        o[3] = if opaque { 255 } else { (px >> 24) as u8 };
    }
    Some(out)
}

/// Box-filtered resample. Colour is alpha-weighted so cutout holes (RGB 0) don't darken
/// surviving texels; a cell with no coverage falls back to the plain mean.
pub fn resize(rgba: &[u8], width: usize, height: usize, tw: usize, th: usize) -> Vec<u8> {
    if width == tw && height == th {
        return rgba.to_vec();
    }
    let mut out = vec![0u8; tw * th * 4];
    for y in 0..th {
        let y0 = y * height / th;
        let y1 = ((y + 1) * height).div_ceil(th).max(y0 + 1).min(height);
        for x in 0..tw {
            let x0 = x * width / tw;
            let x1 = ((x + 1) * width).div_ceil(tw).max(x0 + 1).min(width);
            let mut weighted = [0u64; 3];
            let mut plain = [0u32; 3];
            let (mut alpha, mut n) = (0u32, 0u32);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = (sy * width + sx) * 4;
                    let a = rgba[at + 3] as u64;
                    for c in 0..3 {
                        weighted[c] += rgba[at + c] as u64 * a;
                        plain[c] += rgba[at + c] as u32;
                    }
                    alpha += rgba[at + 3] as u32;
                    n += 1;
                }
            }
            let at = (y * tw + x) * 4;
            for c in 0..3 {
                out[at + c] = if alpha > 0 {
                    (weighted[c] / alpha as u64) as u8
                } else {
                    (plain[c] / n.max(1)) as u8
                };
            }
            out[at + 3] = (alpha / n.max(1)) as u8;
        }
    }
    out
}

/// Mip chain of a square RGBA image, from the image itself down to 4px.
pub fn chain(rgba: &[u8], size: usize) -> Vec<(usize, Vec<u8>)> {
    let mut out = vec![(size, rgba.to_vec())];
    let (mut current, mut prev) = (size, rgba.to_vec());
    while current > 4 {
        let next = current / 2;
        prev = resize(&prev, current, current, next, next);
        out.push((next, prev.clone()));
        current = next;
    }
    out
}
