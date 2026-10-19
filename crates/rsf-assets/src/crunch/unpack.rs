// Vendored from texture2ddecoder 0.1.2 (MIT OR Apache-2.0); provenance in crunch/mod.rs.
//! One level's block stream -> DXT blocks. The four DXT unpackers of the original share one
//! walk here, parameterised by which channels a block carries.

use super::palette::Palettes;
use super::{BlockFormat, Error};

const CORRUPT: Error = Error("corrupt crunch level");

/// A block's channels in decode order; `COLOR` uses model/palette 0, `ALPHA` model 1.
const COLOR: usize = 0;
const ALPHA: usize = 1;

struct Layout {
    channels: &'static [usize],
    /// Indices into `channels`, in the order their 8-byte halves are written.
    output: &'static [usize],
}

fn layout(format: BlockFormat) -> Layout {
    match format {
        BlockFormat::Bc1 => Layout {
            channels: &[COLOR],
            output: &[0],
        },
        // Decoded colour-first, stored alpha-first.
        BlockFormat::Bc3 => Layout {
            channels: &[COLOR, ALPHA],
            output: &[1, 0],
        },
        BlockFormat::Bc4 => Layout {
            channels: &[ALPHA],
            output: &[0],
        },
        BlockFormat::Bc5 => Layout {
            channels: &[ALPHA, ALPHA],
            output: &[0, 1],
        },
    }
}

/// What a block column remembers for the row below it.
#[derive(Clone, Copy, Default)]
pub(super) struct Column {
    reference: u32,
    endpoints: [usize; 2],
}

/// Unpacks one level of `blocks_x * blocks_y` blocks. `columns` persists across levels as in
/// crnlib, where one context unpacks every level in turn.
pub(super) fn level(
    p: &Palettes,
    codec: &mut super::codec::Codec<'_>,
    format: BlockFormat,
    blocks_x: u32,
    blocks_y: u32,
    columns: &mut Vec<Column>,
) -> Result<Vec<u8>, Error> {
    let lay = layout(format);
    let block_bytes = format.block_bytes();
    let num_endpoints = [p.color_endpoints.len(), p.alpha_endpoints.len()];
    // Blocks are coded in 2x2 groups, so the walk covers even dimensions.
    let (width, height) = ((blocks_x + 1) & !1, (blocks_y + 1) & !1);
    if columns.len() < width as usize {
        columns.resize(width as usize, Column::default());
    }
    let mut out = vec![0u8; (blocks_x * blocks_y) as usize * block_bytes];
    let mut endpoint = [0usize; 2];
    let mut group = 0u32;
    for y in 0..height {
        for (x, col) in columns.iter_mut().take(width as usize).enumerate() {
            if y & 1 == 0 && x & 1 == 0 {
                group = codec.decode(&p.reference)?;
            }
            let reference = if y & 1 == 1 {
                col.reference
            } else {
                let r = group & 3;
                col.reference = (group >> 2) & 3;
                group >>= 4;
                r
            };
            for (i, &kind) in lay.channels.iter().enumerate() {
                match reference {
                    0 => {
                        endpoint[i] += codec.decode(&p.endpoint_delta[kind])? as usize;
                        if endpoint[i] >= num_endpoints[kind] {
                            endpoint[i] -= num_endpoints[kind];
                        }
                        col.endpoints[i] = endpoint[i];
                    }
                    1 => col.endpoints[i] = endpoint[i],
                    _ => endpoint[i] = col.endpoints[i],
                }
            }
            let mut selector = [0usize; 2];
            for (i, &kind) in lay.channels.iter().enumerate() {
                selector[i] = codec.decode(&p.selector_delta[kind])? as usize;
            }
            if y >= blocks_y || x >= blocks_x as usize {
                continue;
            }
            let at = (y as usize * blocks_x as usize + x) * block_bytes;
            for (half, &i) in lay.output.iter().enumerate() {
                let dst = &mut out[at + half * 8..at + half * 8 + 8];
                let kind = lay.channels[i];
                write_half(p, kind, endpoint[i], selector[i], dst)?;
            }
        }
    }
    Ok(out)
}

fn write_half(
    p: &Palettes,
    kind: usize,
    endpoint: usize,
    selector: usize,
    dst: &mut [u8],
) -> Result<(), Error> {
    let (lo, hi) = if kind == COLOR {
        let e = *p.color_endpoints.get(endpoint).ok_or(CORRUPT)?;
        let s = *p.color_selectors.get(selector).ok_or(CORRUPT)?;
        (e, s)
    } else {
        let e = *p.alpha_endpoints.get(endpoint).ok_or(CORRUPT)? as u32;
        let s = p
            .alpha_selectors
            .get(selector * 3..selector * 3 + 3)
            .ok_or(CORRUPT)?;
        (e | (s[0] as u32) << 16, s[1] as u32 | (s[2] as u32) << 16)
    };
    dst[..4].copy_from_slice(&lo.to_le_bytes());
    dst[4..].copy_from_slice(&hi.to_le_bytes());
    Ok(())
}
