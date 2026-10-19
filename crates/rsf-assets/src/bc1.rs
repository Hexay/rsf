//! BC1 (DXT1) range-fit encoder: palette ends are the corners of the block's colour bbox.
//! `verify` scores the result with `texture2ddecoder`, an independent decoder.

/// Alpha at or below this becomes a punch-through hole.
const ALPHA_CUTOFF: u8 = 128;

pub fn block_bytes(width: usize, height: usize) -> usize {
    width.div_ceil(4) * height.div_ceil(4) * 8
}

/// Encodes RGBA to BC1 blocks, left-to-right, top-to-bottom.
pub fn encode(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(block_bytes(width, height));
    let mut block = [[0u8; 4]; 16];
    for by in (0..height).step_by(4) {
        for bx in (0..width).step_by(4) {
            for y in 0..4 {
                for x in 0..4 {
                    // Edge blocks repeat the last real pixel; zeros would drag the palette dark.
                    let sx = (bx + x).min(width - 1);
                    let sy = (by + y).min(height - 1);
                    let at = (sy * width + sx) * 4;
                    block[y * 4 + x].copy_from_slice(&rgba[at..at + 4]);
                }
            }
            out.extend_from_slice(&encode_block(&block));
        }
    }
    out
}

fn encode_block(block: &[[u8; 4]; 16]) -> [u8; 8] {
    let punch = block.iter().any(|p| p[3] <= ALPHA_CUTOFF);
    let opaque: Vec<[u8; 4]> = block
        .iter()
        .copied()
        .filter(|p| p[3] > ALPHA_CUTOFF)
        .collect();
    if opaque.is_empty() {
        return [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
    }

    let (lo, hi) = extremes(&opaque);
    let (mut c0, mut c1) = (to565(hi), to565(lo));
    // Endpoint order selects the mode (c0 <= c1 is punch-through).
    if punch {
        if c0 > c1 {
            std::mem::swap(&mut c0, &mut c1);
        }
    } else if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    } else if c0 == c1 {
        // Equal endpoints would select punch-through and make index 3 a hole in solid colour.
        if c0 > 0 {
            c1 = c0 - 1;
        } else {
            c0 = 1;
        }
    }

    let palette = palette(c0, c1, punch);
    let mut bits = 0u32;
    for (i, p) in block.iter().enumerate() {
        let index = if punch && p[3] <= ALPHA_CUTOFF {
            3
        } else {
            nearest(&palette, *p, punch)
        };
        bits |= (index as u32) << (i * 2);
    }
    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..8].copy_from_slice(&bits.to_le_bytes());
    out
}

fn extremes(pixels: &[[u8; 4]]) -> ([u8; 3], [u8; 3]) {
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for p in pixels {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    (lo, hi)
}

fn to565(c: [u8; 3]) -> u16 {
    ((c[0] as u16 >> 3) << 11) | ((c[1] as u16 >> 2) << 5) | (c[2] as u16 >> 3)
}

fn from565(v: u16) -> [u8; 3] {
    let (r, g, b) = ((v >> 11) & 0x1f, (v >> 5) & 0x3f, v & 0x1f);
    // High-bit replication, as the hardware expands; a plain shift never reaches 255.
    [
        ((r << 3) | (r >> 2)) as u8,
        ((g << 2) | (g >> 4)) as u8,
        ((b << 3) | (b >> 2)) as u8,
    ]
}

fn palette(c0: u16, c1: u16, punch: bool) -> [[u8; 3]; 4] {
    let a = from565(c0);
    let b = from565(c1);
    let mut out = [a, b, [0; 3], [0; 3]];
    for c in 0..3 {
        let (x, y) = (a[c] as u16, b[c] as u16);
        if punch {
            out[2][c] = ((x + y) / 2) as u8;
        } else {
            out[2][c] = ((2 * x + y) / 3) as u8;
            out[3][c] = ((x + 2 * y) / 3) as u8;
        }
    }
    out
}

fn nearest(palette: &[[u8; 3]; 4], p: [u8; 4], punch: bool) -> u8 {
    let usable = if punch { 3 } else { 4 };
    let distance = |c: &[u8; 3]| -> u32 {
        (0..3)
            .map(|k| (p[k] as i32 - c[k] as i32).pow(2) as u32)
            .sum()
    };
    let best = palette
        .iter()
        .take(usable)
        .enumerate()
        .min_by_key(|(_, c)| distance(c));
    best.map_or(0, |(i, _)| i as u8)
}

/// Blocks encoded in punch-through mode, read back from the output.
pub fn punch_blocks(encoded: &[u8]) -> usize {
    encoded
        .as_chunks::<8>()
        .0
        .iter()
        .filter(|b| u16::from_le_bytes([b[0], b[1]]) <= u16::from_le_bytes([b[2], b[3]]))
        .count()
}

/// RMS error per channel (0..255) between `rgba` and its decoded BC1 encoding, over
/// non-transparent source pixels.
pub fn verify(rgba: &[u8], width: usize, height: usize, encoded: &[u8]) -> Option<f64> {
    let mut argb = vec![0u32; width * height];
    texture2ddecoder::decode_bc1(encoded, width, height, &mut argb).ok()?;
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for (i, px) in argb.iter().enumerate() {
        if rgba[i * 4 + 3] <= ALPHA_CUTOFF {
            continue;
        }
        for (k, shift) in [16, 8, 0].into_iter().enumerate() {
            let e = ((px >> shift) & 0xff) as f64 - rgba[i * 4 + k] as f64;
            sum += e * e;
            n += 1;
        }
    }
    (n > 0).then(|| (sum / n as f64).sqrt())
}
