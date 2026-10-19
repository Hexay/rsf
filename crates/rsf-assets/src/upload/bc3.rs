//! BC3 (DXT5) decode to RGBA8. The colour half always uses the 4-colour palette, as D3D decodes
//! BC2/BC3; texture2ddecoder 0.1.2 reuses BC1's endpoint-order switch to 3-colour mode, which
//! turns index 3 into black whenever c0 <= c1.

fn expand565(v: u16) -> [u16; 3] {
    let (r, g, b) = ((v >> 11) & 0x1f, (v >> 5) & 0x3f, v & 0x1f);
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

fn color_palette(c0: u16, c1: u16) -> [[u8; 3]; 4] {
    let (a, b) = (expand565(c0), expand565(c1));
    let mix = |wa: u16, wb: u16| std::array::from_fn(|k| ((wa * a[k] + wb * b[k]) / 3) as u8);
    [mix(3, 0), mix(0, 3), mix(2, 1), mix(1, 2)]
}

fn alpha_palette(a0: u8, a1: u8) -> [u8; 8] {
    let (a, b) = (a0 as u16, a1 as u16);
    let mut p = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for i in 1..7u16 {
            p[i as usize + 1] = (((7 - i) * a + i * b) / 7) as u8;
        }
    } else {
        for i in 1..5u16 {
            p[i as usize + 1] = (((5 - i) * a + i * b) / 5) as u8;
        }
        p[6] = 0;
    }
    p
}

/// One 16-byte block -> 16 RGBA8 texels, row-major.
fn decode_block(block: &[u8; 16]) -> [[u8; 4]; 16] {
    let alpha = alpha_palette(block[0], block[1]);
    let mut abits = u64::from_le_bytes(*block.first_chunk::<8>().unwrap_or(&[0; 8])) >> 16;
    let c0 = u16::from_le_bytes([block[8], block[9]]);
    let c1 = u16::from_le_bytes([block[10], block[11]]);
    let colors = color_palette(c0, c1);
    let mut cbits = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
    std::array::from_fn(|_| {
        let [r, g, b] = colors[(cbits & 3) as usize];
        let a = alpha[(abits & 7) as usize];
        cbits >>= 2;
        abits >>= 3;
        [r, g, b, a]
    })
}

/// A `width` x `height` BC3 mip as RGBA8; `None` when `data` is short.
pub fn decode(data: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
    let blocks = data.get(..bw * bh * 16)?.as_chunks::<16>().0;
    let mut out = vec![0u8; width * height * 4];
    for (i, block) in blocks.iter().enumerate() {
        let (bx, by) = (i % bw * 4, i / bw * 4);
        for (t, texel) in decode_block(block).iter().enumerate() {
            let (x, y) = (bx + t % 4, by + t / 4);
            if x < width && y < height {
                let at = (y * width + x) * 4;
                out[at..at + 4].copy_from_slice(texel);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// c0 = pure blue (0x001f) <= c1 = pure red (0xf800): BC1 would pick 3-colour mode.
    fn block(color_bits: u32, alpha: [u8; 2], alpha_bits: u64) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[0] = alpha[0];
        b[1] = alpha[1];
        b[2..8].copy_from_slice(&alpha_bits.to_le_bytes()[..6]);
        b[8..10].copy_from_slice(&0x001fu16.to_le_bytes());
        b[10..12].copy_from_slice(&0xf800u16.to_le_bytes());
        b[12..16].copy_from_slice(&color_bits.to_le_bytes());
        b
    }

    #[test]
    fn colour_half_is_always_four_colour() {
        // Texel 0..4 use indices 0, 1, 2, 3; the rest index 0.
        let bits = 0b11_10_01_00;
        let px = decode_block(&block(bits, [255, 0], 0));
        let texel = |i: usize| [px[i][0], px[i][1], px[i][2]];
        assert_eq!(texel(0), [0, 0, 255]);
        assert_eq!(texel(1), [255, 0, 0]);
        assert_eq!(texel(2), [85, 0, 170]);
        // 3-colour mode would give black here.
        assert_eq!(texel(3), [170, 0, 85]);

        let mut theirs = vec![0u32; 16];
        let ok = texture2ddecoder::decode_bc3(&block(bits, [255, 0], 0), 4, 4, &mut theirs);
        assert!(ok.is_ok());
        assert_eq!(theirs[3] & 0x00ff_ffff, 0, "texture2ddecoder's 3-colour mode");
    }

    #[test]
    fn alpha_half_follows_both_modes() {
        // Texel 0 index 2, texel 1 index 7.
        let bits = 2 | (7 << 3);
        let eight = decode_block(&block(0, [210, 0], bits));
        assert_eq!((eight[0][3], eight[1][3]), (180, 30));
        let six = decode_block(&block(0, [0, 200], bits));
        assert_eq!((six[0][3], six[1][3]), (40, 255));
    }

    #[test]
    fn partial_blocks_clip_and_short_data_fails() {
        let px = decode(&block(0b01, [255, 255], 0), 2, 1);
        assert_eq!(px, Some(vec![255, 0, 0, 255, 0, 0, 255, 255]));
        assert!(decode(&[0; 15], 4, 4).is_none());
    }
}
