//! Unity's `UnityFS` container: header, block table and node table. Rust ships every bundle as
//! UnityFS v8 with flags `0x243` (LZ4HC directory at the front, padded to 16).
//! [`Bundle`] maps the file and serves node bytes; see its docs for the block read path.

mod bundle;

pub use bundle::Bundle;

use crate::reader::{Reader, bad};
use std::io;

const FLAG_INFO_AT_END: u32 = 0x80;
const FLAG_INFO_PADDED: u32 = 0x200;

pub struct Header {
    pub version: u32,
    pub unity_version: String,
    pub revision: String,
    pub size: u64,
    pub compressed_blocks_info: u32,
    pub uncompressed_blocks_info: u32,
    pub flags: u32,
}

impl Header {
    /// Low six bits of `flags` select the directory codec; the rest are layout hints.
    pub fn compression(&self) -> u8 {
        (self.flags & 0x3f) as u8
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Block {
    pub compressed: u32,
    pub uncompressed: u32,
    pub flags: u16,
}

impl Block {
    pub fn codec(&self) -> u8 {
        (self.flags & 0x3f) as u8
    }
    pub fn stored(&self) -> bool {
        self.codec() == 0 && self.compressed == self.uncompressed
    }
}

/// One file inside the bundle, addressed in the concatenated decompressed block stream.
#[derive(Debug, Clone)]
pub struct Node {
    pub offset: u64,
    pub size: u64,
    pub flags: u32,
    pub name: String,
}

impl Node {
    /// `.resS` (texture/mesh payload) and `.resource` (audio) nodes are raw, not SerializedFiles.
    pub fn is_serialized(&self) -> bool {
        !self.name.ends_with(".resS") && !self.name.ends_with(".resource")
    }
}

pub struct Directory {
    pub header: Header,
    pub blocks: Vec<Block>,
    pub nodes: Vec<Node>,
    /// File offset just past the header and front directory, before the 0x200 pad.
    pub info_end: u64,
    /// File offset of block 0's first byte.
    pub data_start: u64,
}

fn align16(pos: u64) -> u64 {
    (pos + 15) & !15
}

/// Parses the header and directory from the start of a bundle file.
pub fn parse_directory(file: &[u8]) -> io::Result<Directory> {
    let mut r = Reader::new(file);
    let signature = r.cstring()?;
    if signature != "UnityFS" {
        return Err(bad(format!("not a UnityFS bundle: {signature:?}")));
    }
    let version = r.u32_be()?;
    let unity_version = r.cstring()?;
    let revision = r.cstring()?;
    let header = Header {
        version,
        unity_version,
        revision,
        size: r.u64_be()?,
        compressed_blocks_info: r.u32_be()?,
        uncompressed_blocks_info: r.u32_be()?,
        flags: r.u32_be()?,
    };

    let mut pos = r.pos() as u64;
    if header.version >= 7 {
        pos = align16(pos);
    }
    let info_len = header.compressed_blocks_info as u64;
    let info_at = if header.flags & FLAG_INFO_AT_END != 0 {
        header
            .size
            .checked_sub(info_len)
            .ok_or_else(|| bad("directory larger than the file"))?
    } else {
        pos
    };
    let raw = slice(file, info_at, info_len)?;
    let info = decompress(
        raw,
        header.uncompressed_blocks_info as usize,
        header.compression(),
    )?;
    let (blocks, nodes) = parse_tables(&info)?;

    let info_end = if header.flags & FLAG_INFO_AT_END != 0 {
        pos
    } else {
        pos + info_len
    };
    // Without this pad every node reads 2-13 bytes early (the old reader's per-bundle "skew").
    let data_start = if header.flags & FLAG_INFO_PADDED != 0 {
        align16(info_end)
    } else {
        info_end
    };
    Ok(Directory {
        header,
        blocks,
        nodes,
        info_end,
        data_start,
    })
}

/// Directory body: 16-byte hash, block table, node table, all big-endian.
fn parse_tables(info: &[u8]) -> io::Result<(Vec<Block>, Vec<Node>)> {
    let mut r = Reader::new(info);
    r.skip(16)?;
    let count = r.u32_be()? as usize;
    let mut blocks = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let uncompressed = r.u32_be()?;
        let compressed = r.u32_be()?;
        blocks.push(Block {
            compressed,
            uncompressed,
            flags: r.u16_be()?,
        });
    }
    let count = r.u32_be()? as usize;
    let mut nodes = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let offset = r.u64_be()?;
        let size = r.u64_be()?;
        let flags = r.u32_be()?;
        nodes.push(Node {
            offset,
            size,
            flags,
            name: r.cstring()?,
        });
    }
    Ok((blocks, nodes))
}

pub(crate) fn slice(file: &[u8], at: u64, len: u64) -> io::Result<&[u8]> {
    let end = at.checked_add(len).filter(|&e| e <= file.len() as u64);
    match end {
        Some(end) => Ok(&file[at as usize..end as usize]),
        None => Err(bad(format!(
            "range {at}+{len} past the end of a {} byte file",
            file.len()
        ))),
    }
}

pub(crate) fn decompress(input: &[u8], expected: usize, codec: u8) -> io::Result<Vec<u8>> {
    match codec {
        0 => Ok(input.to_vec()),
        // LZ4 and LZ4HC share the block format.
        2 | 3 => lz4_flex::block::decompress(input, expected).map_err(|e| bad(e.to_string())),
        other => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("block compression {other} is not supported"),
        )),
    }
}
