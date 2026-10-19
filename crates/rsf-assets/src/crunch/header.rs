// Vendored from texture2ddecoder 0.1.2 (MIT OR Apache-2.0); provenance in crunch/mod.rs.
//! The CRN file header: big-endian packed integers at fixed offsets.

use super::Error;

/// Header bytes up to and including the first level offset.
const MIN_SIZE: usize = 74;
const SIGNATURE: u32 = 0x4878; // "Hx"
pub(super) const MAX_LEVELS: usize = 16;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Palette {
    pub ofs: u32,
    pub size: u32,
    pub num: u32,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Header {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub faces: u32,
    pub format: u32,
    pub color_endpoints: Palette,
    pub color_selectors: Palette,
    pub alpha_endpoints: Palette,
    pub alpha_selectors: Palette,
    pub tables_size: u32,
    pub tables_ofs: u32,
    pub level_ofs: Vec<u32>,
}

fn be(data: &[u8], at: usize, n: usize) -> u32 {
    data[at..at + n]
        .iter()
        .fold(0u32, |v, &b| (v << 8) | b as u32)
}

fn palette(data: &[u8], at: usize) -> Palette {
    Palette {
        ofs: be(data, at, 3),
        size: be(data, at + 3, 3),
        num: be(data, at + 6, 2),
    }
}

impl Header {
    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        if data.len() < MIN_SIZE {
            return Err(Error("crunch data shorter than its header"));
        }
        if be(data, 0, 2) != SIGNATURE {
            return Err(Error("not a crunch file (bad signature)"));
        }
        let header_size = be(data, 2, 2) as usize;
        let data_size = be(data, 6, 4) as usize;
        if header_size < MIN_SIZE || data.len() < data_size {
            return Err(Error("crunch header or data size out of range"));
        }
        let levels = be(data, 16, 1);
        if levels == 0 || levels as usize > MAX_LEVELS || 70 + 4 * levels as usize > data.len() {
            return Err(Error("crunch level count out of range"));
        }
        Ok(Self {
            width: be(data, 12, 2),
            height: be(data, 14, 2),
            levels,
            faces: be(data, 17, 1),
            format: be(data, 18, 1),
            color_endpoints: palette(data, 33),
            color_selectors: palette(data, 41),
            alpha_endpoints: palette(data, 49),
            alpha_selectors: palette(data, 57),
            tables_size: be(data, 65, 2),
            tables_ofs: be(data, 67, 3),
            level_ofs: (0..levels as usize)
                .map(|i| be(data, 70 + 4 * i, 4))
                .collect(),
        })
    }
}
