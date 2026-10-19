//! Unity's crunch variant (`DXT1Crunched`, `DXT5Crunched`) unpacked straight to BC blocks, every
//! level, so crunched textures upload as BC1/BC3 with no RGBA round trip.
//!
//! Vendored and adapted from texture2ddecoder 0.1.2 `src/unitycrunch` + `src/crunch`
//! (<https://github.com/UniversalGameExtraction/texture2ddecoder>, MIT OR Apache-2.0, used here
//! under MIT), itself a port of Unity-Technologies/crunch (zlib). Its public API only decodes
//! level 0 to RGBA. Changes: block output exposed, all levels, ETC paths dropped, the four DXT
//! unpackers merged, bounds checks return errors instead of panicking, past-the-end reads
//! return zero as in crnlib.

mod codec;
mod header;
mod huffman;
mod palette;
mod unpack;

use header::{Header, MAX_LEVELS};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub &'static str);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Error {}

impl From<Error> for std::io::Error {
    fn from(e: Error) -> Self {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    }
}

/// The block format a crunch file unpacks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockFormat {
    Bc1,
    Bc3,
    Bc4,
    Bc5,
}

impl BlockFormat {
    pub fn block_bytes(self) -> usize {
        match self {
            BlockFormat::Bc1 | BlockFormat::Bc4 => 8,
            BlockFormat::Bc3 | BlockFormat::Bc5 => 16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub format: BlockFormat,
    /// crnlib's `crn_format` (2..=6 are DXT5 and its swizzled variants).
    pub crn_format: u32,
}

impl Info {
    pub fn level_size(&self, level: u32) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }

    pub fn level_blocks(&self, level: u32) -> (u32, u32) {
        let (w, h) = self.level_size(level);
        (w.div_ceil(4), h.div_ceil(4))
    }

    pub fn level_bytes(&self, level: u32) -> usize {
        let (bx, by) = self.level_blocks(level);
        (bx * by) as usize * self.format.block_bytes()
    }
}

fn read_info(h: &Header) -> Result<Info, Error> {
    let format = match h.format {
        0 => BlockFormat::Bc1,
        2..=6 => BlockFormat::Bc3,
        7 | 8 => BlockFormat::Bc5,
        9 => BlockFormat::Bc4,
        _ => return Err(Error("crunch format is not a DXT/BC format")),
    };
    if h.faces != 1 {
        return Err(Error("crunch file with more than one face"));
    }
    Ok(Info {
        width: h.width,
        height: h.height,
        levels: h.levels,
        format,
        crn_format: h.format,
    })
}

pub fn info(data: &[u8]) -> Result<Info, Error> {
    read_info(&Header::parse(data)?)
}

/// Every level's blocks, largest first, concatenated (the layout a GPU upload wants).
pub fn unpack(data: &[u8]) -> Result<(Info, Vec<u8>), Error> {
    unpack_from(data, 0)
}

/// Like [`unpack`] from level `first` down; levels are coded independently, so skipped ones
/// cost nothing. `Info` still describes the whole texture.
pub fn unpack_from(data: &[u8], first: u32) -> Result<(Info, Vec<u8>), Error> {
    let h = Header::parse(data)?;
    let info = read_info(&h)?;
    let palettes = palette::Palettes::read(data, &h)?;
    let levels = info.levels.min(MAX_LEVELS as u32);
    let total: usize = (first..levels).map(|l| info.level_bytes(l)).sum();
    let mut out = Vec::with_capacity(total);
    let mut columns = Vec::new();
    for level in first..levels {
        let start = h.level_ofs[level as usize];
        let end = h
            .level_ofs
            .get(level as usize + 1)
            .copied()
            .unwrap_or(data.len() as u32);
        if end <= start {
            return Err(Error("crunch level offsets out of order"));
        }
        let mut codec = codec::Codec::start(data, start, end - start)?;
        let (bx, by) = info.level_blocks(level);
        out.extend(unpack::level(
            &palettes,
            &mut codec,
            info.format,
            bx,
            by,
            &mut columns,
        )?);
    }
    Ok((info, out))
}

#[cfg(test)]
mod tests;
